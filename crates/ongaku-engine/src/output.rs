//! WASAPI output, event driven.
//!
//! - **Shared**: the stream opens in the track's own format and Windows converts to the mix format,
//!   so consecutive tracks in one format play with no gap and a format change costs one short reopen.
//! - **Exclusive**: the device plays the track's rate directly, in the best sample format it takes
//!   (32-bit int, float, 24-in-32, packed 24, 16). Samples pass through untouched at 100% volume,
//!   which makes it bit-perfect. If the device refuses (busy, rate unsupported, exclusive disallowed)
//!   the track plays in shared mode and [`OutputInfo::note`] says why.
//!
//! The output follows the default device when no device is chosen, and survives a device being
//! unplugged: it falls back to the default and returns to the chosen device when it comes back.

use ongaku_words::{fill, tr};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, TryRecvError};
use wasapi::{
    AudioClient, AudioClock, AudioRenderClient, Device, DeviceEnumerator, DeviceEventCallbacks, DeviceState, Direction, Handle, Role,
    SampleType, StreamMode, WasapiError, WaveFormat,
};

use crate::player::{Event, OutChunk, OutputConfig, OutputInfo, SharedView, State};
use crate::source::Format;

/// Shared-mode buffer. Long enough to ride out a busy system, short enough that seeks feel instant.
const SHARED_BUFFER_HNS: i64 = 400_000; // 40 ms
/// Exclusive-mode period wanted (the device rounds it). Each event delivers one period.
const EXCLUSIVE_PERIOD_HNS: i64 = 200_000; // 20 ms

const AUDCLNT_E_DEVICE_INVALIDATED: u32 = 0x8889_0004;
const AUDCLNT_E_DEVICE_IN_USE: u32 = 0x8889_000A;
const AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED: u32 = 0x8889_000E;
const AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED: u32 = 0x8889_0019;

fn hresult(e: &WasapiError) -> Option<u32> {
    match e {
        WasapiError::Windows(w) => Some(w.code().0 as u32),
        _ => None,
    }
}

/// Windows' own number for what went wrong, if there is one.
pub(crate) fn code(e: &anyhow::Error) -> Option<i32> {
    e.chain().find_map(|e| e.downcast_ref()).and_then(hresult).map(|n| n as i32)
}

/// An output device, from [`output_devices`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// The active playback devices. Runs on its own thread, so it is safe to call from a UI thread.
pub fn output_devices() -> Result<Vec<OutputDevice>> {
    std::thread::spawn(|| -> Result<Vec<OutputDevice>> {
        let _ = wasapi::initialize_mta();
        let en = DeviceEnumerator::new()?;
        let default = en.get_default_device(Direction::Render).ok().and_then(|d| d.get_id().ok());
        let mut out = Vec::new();
        for d in &en.get_device_collection(Direction::Render)? {
            let d = d?;
            if d.get_state().ok() != Some(DeviceState::Active) {
                continue;
            }
            let id = d.get_id()?;
            out.push(OutputDevice { is_default: default.as_deref() == Some(id.as_str()), name: d.get_friendlyname().unwrap_or_else(|_| id.clone()), id });
        }
        Ok(out)
    })
    .join()
    .map_err(|_| anyhow!("device listing panicked"))?
}

// ---------- sample encoding ----------

/// The device's sample format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sample {
    F32,
    I32,
    /// 24 valid bits, left-aligned in a 32-bit container.
    I24In32,
    /// Packed 3-byte samples.
    I24,
    I16,
}

impl Sample {
    /// In order of preference for exclusive mode.
    const EXCLUSIVE: [Sample; 5] = [Sample::I32, Sample::F32, Sample::I24In32, Sample::I24, Sample::I16];

    fn wave_format(self, rate: u32, channels: u16) -> WaveFormat {
        let (store, valid, ty) = match self {
            Sample::F32 => (32, 32, SampleType::Float),
            Sample::I32 => (32, 32, SampleType::Int),
            Sample::I24In32 => (32, 24, SampleType::Int),
            Sample::I24 => (24, 24, SampleType::Int),
            Sample::I16 => (16, 16, SampleType::Int),
        };
        WaveFormat::new(store, valid, ty, rate as usize, channels as usize, None)
    }

    fn bits(self) -> u16 {
        match self {
            Sample::F32 | Sample::I32 => 32,
            Sample::I24In32 | Sample::I24 => 24,
            Sample::I16 => 16,
        }
    }

    /// Appends `s` in this format. Decoded integer audio (16 or 24 bit, scaled by symphonia to
    /// ±1.0) maps back to the exact same integers, so a gain of 1.0 is bit-perfect.
    #[inline]
    pub(crate) fn push(self, s: f32, out: &mut Vec<u8>) {
        let s = s as f64;
        match self {
            Sample::F32 => out.extend_from_slice(&(s as f32).to_le_bytes()),
            Sample::I32 => out.extend_from_slice(&((s * 2_147_483_648.0).round().clamp(i32::MIN as f64, i32::MAX as f64) as i32).to_le_bytes()),
            Sample::I24In32 => {
                let v = (s * 8_388_608.0).round().clamp(-8_388_608.0, 8_388_607.0) as i32;
                out.extend_from_slice(&(v << 8).to_le_bytes())
            }
            Sample::I24 => {
                let v = (s * 8_388_608.0).round().clamp(-8_388_608.0, 8_388_607.0) as i32;
                out.extend_from_slice(&v.to_le_bytes()[..3])
            }
            Sample::I16 => out.extend_from_slice(&((s * 32_768.0).round().clamp(-32_768.0, 32_767.0) as i16).to_le_bytes()),
        }
    }

    fn silence(self, frames: usize, channels: usize, out: &mut Vec<u8>) {
        let bytes = match self {
            Sample::I24 => 3,
            Sample::I16 => 2,
            _ => 4,
        };
        out.resize(out.len() + frames * channels * bytes, 0);
    }
}

// ---------- the device stream ----------

struct Stream {
    id: Option<String>,
    client: AudioClient,
    render: AudioRenderClient,
    event: Handle,
    clock: Option<AudioClock>,
    /// The track format this stream was opened for.
    src: Format,
    sample: Sample,
    exclusive: bool,
    info: OutputInfo,
    running: bool,
    /// Exclusive streams keep one period queued while paused; resume starts before writing again.
    primed: bool,
}

/// Picks the device: the chosen one if it is there, otherwise the default. Returns a note on fallback.
fn pick_device(en: &DeviceEnumerator, cfg: &OutputConfig) -> Result<(Device, Option<String>)> {
    if let Some(id) = &cfg.device {
        match en.get_device(id) {
            Ok(d) if d.get_state().ok() == Some(DeviceState::Active) => return Ok((d, None)),
            _ => {
                let d = en.get_default_device(Direction::Render).context(tr("no output device"))?;
                return Ok((d, Some(tr("The chosen device isn't connected, so the default device is playing.").into())));
            }
        }
    }
    Ok((en.get_default_device(Direction::Render).context(tr("no output device"))?, None))
}

impl Stream {
    fn open(en: &DeviceEnumerator, cfg: &OutputConfig, src: Format) -> Result<Self> {
        let (device, mut note) = pick_device(en, cfg)?;
        let name = device.get_friendlyname().unwrap_or_else(|_| "Output".into());
        let id = device.get_id().ok();
        if cfg.exclusive {
            match Self::open_exclusive(&device, src) {
                Ok((client, sample)) => return Self::finish(id, client, src, sample, true, name, note),
                Err(why) => {
                    log::info!("exclusive mode unavailable: {why}");
                    note = Some(why);
                }
            }
        }
        let mut client = device.get_iaudioclient()?;
        let wf = Sample::F32.wave_format(src.rate, src.channels);
        client
            .initialize_client(&wf, Direction::Render, StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: SHARED_BUFFER_HNS }, None)
            .context(tr("can't open the output device"))?;
        Self::finish(id, client, src, Sample::F32, false, name, note)
    }

    /// Opens exclusive mode, or says in plain words why it can't.
    fn open_exclusive(device: &Device, src: Format) -> std::result::Result<(AudioClient, Sample), String> {
        let client = device.get_iaudioclient().map_err(|e| e.to_string())?;
        let mut chosen = None;
        for s in Sample::EXCLUSIVE {
            if let Ok(wf) = client.is_supported_exclusive_with_quirks(&s.wave_format(src.rate, src.channels)) {
                chosen = Some((s, wf));
                break;
            }
        }
        let Some((sample, wf)) = chosen else {
            return Err(fill("The device can't play {rate} Hz in exclusive mode, so Windows converts it in shared mode.", &[("rate", &src.rate)]));
        };
        let reason = |e: &WasapiError| match hresult(e) {
            Some(AUDCLNT_E_DEVICE_IN_USE) => tr("Another app is using the device in exclusive mode, so this plays in shared mode.").to_string(),
            Some(AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED) => {
                tr("Exclusive mode is turned off for this device in Windows sound settings, so this plays in shared mode.").to_string()
            }
            _ => fill("Exclusive mode failed ({error}), so this plays in shared mode.", &[("error", e)]),
        };
        let period = client.calculate_aligned_period_near(EXCLUSIVE_PERIOD_HNS, Some(128), &wf).map_err(|e| reason(&e))?;
        let mut client = client;
        match client.initialize_client(&wf, Direction::Render, StreamMode::EventsExclusive { period_hns: period }, None) {
            Ok(()) => {}
            Err(e) if hresult(&e) == Some(AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED) => {
                // The driver wants a different buffer size: it told us which, so retry with it.
                let frames = client.get_buffer_size().map_err(|e| reason(&e))?;
                let period = wasapi::calculate_period_100ns(frames as i64, src.rate as i64);
                client = device.get_iaudioclient().map_err(|e| reason(&e))?;
                client
                    .initialize_client(&wf, Direction::Render, StreamMode::EventsExclusive { period_hns: period }, None)
                    .map_err(|e| reason(&e))?;
            }
            Err(e) => return Err(reason(&e)),
        }
        Ok((client, sample))
    }

    fn finish(id: Option<String>, client: AudioClient, src: Format, sample: Sample, exclusive: bool, device: String, note: Option<String>) -> Result<Self> {
        let event = client.set_get_eventhandle()?;
        let render = client.get_audiorenderclient()?;
        let clock = client.get_audioclock().ok();
        let info = OutputInfo { device, exclusive, rate: src.rate, bits: sample.bits(), float: sample == Sample::F32, channels: src.channels, note };
        log::info!("output: {} Hz, {} ch, {:?}, {} on {}", src.rate, src.channels, sample, if exclusive { "exclusive" } else { "shared" }, info.device);
        Ok(Self { id, client, render, event, clock, src, sample, exclusive, info, running: false, primed: false })
    }

    fn stop_and_flush(&mut self) {
        if self.running {
            let _ = self.client.stop_stream();
            self.running = false;
        }
        let _ = self.client.reset_stream();
        self.primed = false;
    }

    /// Frames played since the last flush.
    fn audible(&self, written: u64) -> Result<u64, WasapiError> {
        if self.exclusive {
            // Exclusive streams always hold a full buffer, so ask the device clock instead.
            if let Some(clock) = &self.clock {
                let freq = clock.get_frequency()?.max(1);
                let (pos, _) = clock.get_position()?;
                let frames = (pos as u128 * self.src.rate as u128 / freq as u128) as u64;
                return Ok(frames.min(written));
            }
        }
        Ok(written.saturating_sub(self.client.get_current_padding()? as u64))
    }
}

/// A run of frames written to the device from one track, used to work out what is audible.
struct Segment {
    start: u64,
    track: usize,
    play: u64,
    first_frame: u64,
    rate: u32,
    duration: Option<f64>,
    /// Source frames per device frame.
    speed: f64,
}

#[link(name = "avrt")]
unsafe extern "system" {
    fn AvSetMmThreadCharacteristicsW(task: *const u16, index: *mut u32) -> isize;
}

/// Exclusive mode keeps other apps silent, so a paused player lets go of the device after this.
const LET_GO: Duration = Duration::from_secs(5);

pub(crate) fn run(chunks: Receiver<OutChunk>, recycle: Sender<Vec<f32>>, sh: SharedView, ev: Sender<Event>) -> Result<()> {
    let _ = wasapi::initialize_mta();
    // Windows keeps audio threads running smoothly when a game or a build takes every core.
    let task: Vec<u16> = "Pro Audio\0".encode_utf16().collect();
    unsafe { AvSetMmThreadCharacteristicsW(task.as_ptr(), &mut 0) };
    let enumerator = DeviceEnumerator::new()?;

    // Reopen when the device in use or the chosen device comes or goes, and when the default
    // changes while we play on the default. Reopening prefers the chosen device, so this also
    // returns to it when it is plugged back in. Other devices never interrupt playback.
    let playing_id: Arc<Mutex<Option<String>>> = Arc::default();
    let _notifications = {
        let mut cb = DeviceEventCallbacks::new();
        let (flag, playing) = (sh.reopen_flag(), playing_id.clone());
        cb.set_default_device_callback(move |dir, role, _| {
            let on_default = match flag.chosen() {
                None => true,
                Some(id) => playing.lock().unwrap().as_deref() != Some(id.as_str()),
            };
            if dir == Direction::Render && role == Role::Console && on_default {
                flag.raise();
            }
        });
        let (flag, playing) = (sh.reopen_flag(), playing_id.clone());
        cb.set_device_state_callback(move |id, _| {
            if flag.chosen().as_deref() == Some(id.as_str()) || playing.lock().unwrap().as_deref() == Some(id.as_str()) {
                flag.raise();
            }
        });
        enumerator.register_notification_callback(cb).ok()
    };

    let mut dev: Option<Stream> = None;
    let mut cur: Option<OutChunk> = None;
    let mut offset = 0usize; // samples of `cur` already written
    let mut seen_gen = sh.generation();
    let mut written: u64 = 0; // frames written since the stream (re)started
    let mut real_end: u64 = 0; // where the last real audio ends, once the queue's last chunk is written
    let mut drain_to: Option<u64> = None; // before a format change: play out up to here, then reopen
    let mut segments: VecDeque<Segment> = VecDeque::new();
    let mut heard: Option<u64> = None;
    // The queue's last audio is written; the value says whether files failed.
    let mut draining_last: Option<bool> = None;
    let mut paused_at: Option<std::time::Instant> = None;
    let mut gain = sh.gain();
    let mut bytes: Vec<u8> = Vec::new();
    let mut tapped: Vec<f32> = Vec::new(); // this pass's audio, for the analysis tap
    let mut open_error: Option<String> = None;
    let mut last_info: Option<OutputInfo> = None;
    // The equalizer and ReplayGain: rebuilt when they change or the stream's format does.
    let mut dsp_rev = u64::MAX;
    let mut dsp = crate::dsp::Dsp::default();
    let mut eq: Option<(crate::source::Format, crate::dsp::Equalizer)> = None;
    let mut frame_buf: Vec<f32> = Vec::new();
    let mut limiter: Option<(u32, crate::dsp::Limiter)> = None;

    // A device call failed: the device went away. Drop it and reopen on the next pass.
    macro_rules! device_try {
        ($e:expr) => {
            match $e {
                Ok(v) => v,
                Err(e) => {
                    let e: WasapiError = e;
                    if hresult(&e) == Some(AUDCLNT_E_DEVICE_INVALIDATED) {
                        log::info!("output device went away; reopening");
                    } else {
                        log::warn!("output device error: {e}");
                    }
                    dev = None;
                    written = 0;
                    real_end = 0;
                    drain_to = None;
                    segments.clear();
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                }
            }
        };
    }

    loop {
        if sh.quit() {
            if let Some(d) = dev.as_mut() {
                d.stop_and_flush();
            }
            return Ok(());
        }

        // A new config or a device change: close the stream; it reopens below with the next audio.
        if sh.take_reopen() {
            if let Some(mut d) = dev.take() {
                d.stop_and_flush();
            }
            written = 0;
            real_end = 0;
            drain_to = None;
            segments.clear();
        }

        // A seek, jump or new queue: drop everything stale, including what the device still holds.
        let g = sh.generation();
        if g != seen_gen {
            seen_gen = g;
            if let Some((_, e)) = eq.as_mut() {
                e.reset();
            }
            // A chunk already of this generation (taken while no device was open) is the new
            // song's first: keep it.
            if let Some(c) = cur.take_if(|c| c.generation != g) {
                let _ = recycle.try_send(c.data);
            }
            if let Some(d) = dev.as_mut() {
                d.stop_and_flush();
            }
            written = 0;
            real_end = 0;
            drain_to = None;
            segments.clear();
            draining_last = None;
            limiter = None;
        }
        // A queue edit replaced the song this chunk is from.
        if let Some(c) = cur.take_if(|c| sh.cancelled(c)) {
            let _ = recycle.try_send(c.data);
        }

        // Take the next chunk of the current generation.
        if cur.is_none() {
            loop {
                match chunks.try_recv() {
                    Ok(c) if c.generation != seen_gen || sh.cancelled(&c) => {
                        let _ = recycle.try_send(c.data);
                    }
                    Ok(c) => {
                        cur = Some(c);
                        offset = 0;
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return Ok(()),
                }
            }
        }

        // Nothing left to hear and nothing to come (no file opened, for one): the queue is over.
        if let Some(c) = cur.take_if(|c| c.last_only() && segments.is_empty()) {
            if sh.ends(&c) {
                heard = None;
                sh.finish(seen_gen);
                let _ = ev.send(Event::QueueEnded { failed: c.failed });
            }
            continue;
        }

        // Paused with no device open: leave it free for other apps if it would be exclusive.
        let paused = sh.paused();
        if !paused {
            paused_at = None;
        }
        if paused && cur.is_some() && dev.is_none() && sh.config().exclusive {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }

        // Open, or reopen for a new format once the old audio has played out.
        if let Some(c) = &cur {
            if dev.as_ref().map(|d| d.src) != Some(c.format) {
                if let Some(d) = dev.as_mut() {
                    let audible = device_try!(d.audible(written));
                    // The real audio ends where it ends now; silence written while draining doesn't count.
                    let target = *drain_to.get_or_insert(written);
                    if d.running && audible < target {
                        if d.exclusive {
                            // Exclusive streams need a full period every event: pad with silence while draining.
                            bytes.clear();
                            let free = device_try!(d.client.get_available_space_in_frames()) as usize;
                            d.sample.silence(free, d.src.channels as usize, &mut bytes);
                            device_try!(d.render.write_to_device(&bytes, None));
                            written += free as u64;
                        }
                        let _ = d.event.wait_for_event(40);
                        continue;
                    }
                    d.stop_and_flush();
                }
                dev = None;
                drain_to = None;
                match Stream::open(&enumerator, &sh.config(), c.format) {
                    Ok(d) => {
                        open_error = None;
                        if last_info.as_ref() != Some(&d.info) {
                            last_info = Some(d.info.clone());
                            let _ = ev.send(Event::OutputChanged(d.info.clone()));
                        }
                        let info = d.info.clone();
                        sh.update(|st| st.output = Some(info));
                        *playing_id.lock().unwrap() = d.id.clone();
                        dev = Some(d);
                    }
                    Err(e) => {
                        let msg = format!("{e:#}");
                        if open_error.as_deref() != Some(msg.as_str()) {
                            let _ = ev.send(Event::OutputError { error: msg.clone(), code: code(&e) });
                            open_error = Some(msg);
                        }
                        std::thread::sleep(Duration::from_millis(500));
                        continue;
                    }
                }
                written = 0;
                real_end = 0;
                segments.clear();
            }
        }

        let Some(d) = dev.as_mut() else {
            // Nothing playing yet: wait for the first chunk.
            match chunks.recv_timeout(Duration::from_millis(50)) {
                Ok(c) if c.generation == sh.generation() => {
                    cur = Some(c);
                    offset = 0;
                }
                Ok(c) => {
                    let _ = recycle.try_send(c.data);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
            continue;
        };

        if paused {
            if d.running {
                device_try!(d.client.stop_stream());
                d.running = false;
                d.primed = d.exclusive;
            }
            let since = paused_at.get_or_insert_with(std::time::Instant::now).elapsed();
            if d.exclusive && since > LET_GO {
                // A period (20 ms) of sound is lost with it.
                dev = None;
                written = 0;
                real_end = 0;
                drain_to = None;
                segments.clear();
            }
            std::thread::sleep(Duration::from_millis(if since > Duration::from_secs(1) { 30 } else { 8 }));
            continue;
        }
        if !d.running && d.primed {
            // Resume an exclusive stream: its buffer is still full, so start it and write on the next event.
            device_try!(d.client.start_stream());
            d.running = true;
            d.primed = false;
            let _ = d.event.wait_for_event(100);
            continue;
        }

        // Fill the free space (exclusive: one whole period) with audio in the device's format.
        let free = device_try!(d.client.get_available_space_in_frames()) as usize;
        let ch = d.src.channels as usize;
        let volume = sh.gain();
        if sh.dsp_rev() != dsp_rev {
            dsp_rev = sh.dsp_rev();
            dsp = sh.dsp();
            eq = None;
        }
        if !dsp.eq_active() {
            eq = None;
        } else if eq.as_ref().is_none_or(|e| e.0 != d.src) {
            eq = Some((d.src, crate::dsp::Equalizer::new(&dsp.bands, d.src.rate, ch)));
        }
        if limiter.as_ref().is_none_or(|l| l.0 != d.src.rate) {
            limiter = Some((d.src.rate, crate::dsp::Limiter::new(d.src.rate)));
        }
        let lim = &mut limiter.as_mut().unwrap().1;
        let mut frames_out = 0usize;
        bytes.clear();
        tapped.clear();
        while frames_out < free {
            let Some(c) = cur.as_mut() else {
                match chunks.try_recv() {
                    Ok(c) if c.generation != seen_gen || sh.cancelled(&c) => {
                        let _ = recycle.try_send(c.data);
                        continue;
                    }
                    Ok(c) => {
                        cur = Some(c);
                        offset = 0;
                        continue;
                    }
                    Err(_) => break, // underrun or end: write what we have
                }
            };
            if c.format != d.src {
                break; // reopen after this audio plays out
            }
            if offset == 0 && !c.data.is_empty() {
                // The queue went on after all.
                draining_last = None;
                let continues = segments.back().is_some_and(|s| s.play == c.play && s.track == c.track && s.speed == c.speed);
                if !continues {
                    segments.push_back(Segment { start: written + frames_out as u64, track: c.track, play: c.play, first_frame: c.first_frame, rate: c.format.rate, duration: c.duration, speed: c.speed });
                }
            }
            let take = ((c.data.len() - offset) / ch).min(free - frames_out);
            let frames = &c.data[offset..offset + take * ch];
            tapped.extend_from_slice(frames);
            let target = volume * c.loudness.factor(dsp.replay_gain, dsp.preamp);
            // Never carry a broken gain into the next song.
            if !gain.is_finite() {
                gain = if target.is_finite() { target } else { 1.0 };
            }
            if let Some((_, e)) = eq.as_mut() {
                frame_buf.resize(ch, 0.0);
                for frame in frames.chunks_exact(ch) {
                    gain += (target - gain) * 0.003;
                    if (target - gain).abs() < 1e-5 {
                        gain = target;
                    }
                    frame_buf.copy_from_slice(frame);
                    e.frame(&mut frame_buf);
                    for s in frame_buf.iter_mut() {
                        *s *= gain;
                    }
                    lim.frame(&mut frame_buf);
                    for &s in &frame_buf {
                        d.sample.push(s.clamp(-1.0, 1.0), &mut bytes);
                    }
                }
            } else if gain == 1.0 && target == 1.0 && !c.mixed {
                // Untouched samples: bit-perfect.
                for &s in frames {
                    d.sample.push(s, &mut bytes);
                }
            } else {
                for frame in frames.chunks_exact(ch) {
                    gain += (target - gain) * 0.003; // ~7 ms ramp, no zipper noise
                    if (target - gain).abs() < 1e-5 {
                        gain = target;
                    }
                    frame_buf.resize(ch, 0.0);
                    for (o, &s) in frame_buf.iter_mut().zip(frame) {
                        *o = s * gain;
                    }
                    if gain > 1.0 || c.mixed {
                        lim.frame(&mut frame_buf);
                    }
                    for &s in &frame_buf {
                        d.sample.push(s.clamp(-1.0, 1.0), &mut bytes);
                    }
                }
            }
            offset += take * ch;
            frames_out += take;
            if offset >= c.data.len() {
                let done = cur.take().unwrap();
                if sh.ends(&done) {
                    draining_last = Some(done.failed);
                    real_end = written + frames_out as u64;
                }
                let _ = recycle.try_send(done.data);
            }
        }
        if d.exclusive && frames_out < free && (frames_out > 0 || d.running) {
            // Exclusive mode takes whole periods only: pad an underrun or the very end with silence.
            d.sample.silence(free - frames_out, ch, &mut bytes);
            frames_out = free;
        }
        if frames_out > 0 {
            device_try!(d.render.write_to_device(&bytes, None));
            written += frames_out as u64;
            let mut t = sh.tap();
            t.push(&tapped, ch, d.src.rate);
            t.push_silence(frames_out - tapped.len() / ch);
        }
        if !d.running && written > 0 {
            device_try!(d.client.start_stream());
            d.running = true;
        }

        // What is audible now, mapped back to a track and a position in it.
        let audible = device_try!(d.audible(written));
        sh.tap().set_behind(written - audible.min(written));
        while segments.len() > 1 && segments[1].start <= audible {
            segments.pop_front();
        }
        if let Some(s) = segments.front() {
            let pos = (s.first_frame as f64 + audible.saturating_sub(s.start) as f64 * s.speed) / s.rate as f64;
            // A jump may have come since the top of this pass: what it set must stay.
            if heard != Some(s.play) && sh.generation() == seen_gen {
                heard = Some(s.play);
                let _ = ev.send(Event::TrackChanged(s.track));
            }
            let fmt = d.src;
            let (track, duration) = (s.track, s.duration);
            sh.update(|st| {
                if sh.generation() != seen_gen {
                    return;
                }
                st.track = Some(track);
                st.position = pos;
                st.duration = duration;
                st.format = Some(fmt);
                if st.state == State::Stopped {
                    st.state = State::Playing;
                }
            });
        }
        if let Some(failed) = draining_last
            && cur.is_none()
            && audible >= real_end
        {
            draining_last = None;
            d.stop_and_flush();
            written = 0;
            real_end = 0;
            segments.clear();
            heard = None;
            sh.finish(seen_gen);
            let _ = ev.send(Event::QueueEnded { failed });
            if d.exclusive {
                dev = None;
                continue;
            }
        }

        if d.running {
            let _ = d.event.wait_for_event(100);
        } else if cur.is_none() {
            // Stopped: sleep until there is something to play.
            match chunks.recv_timeout(Duration::from_millis(200)) {
                Ok(c) => {
                    cur = Some(c);
                    offset = 0;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        } else {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Sample;

    /// Decoded 16- and 24-bit audio arrives as i/2^15 and i/2^23; encoding at gain 1 must give back i.
    #[test]
    fn integer_audio_passes_through_exactly() {
        for i in [-32768i32, -12345, -1, 0, 1, 777, 32767] {
            let s = i as f32 / 32768.0;
            let mut b = Vec::new();
            Sample::I16.push(s, &mut b);
            assert_eq!(i16::from_le_bytes([b[0], b[1]]) as i32, i);
            b.clear();
            Sample::I32.push(s, &mut b);
            assert_eq!(i32::from_le_bytes(b[..4].try_into().unwrap()), i << 16);
        }
        for i in [-8_388_608i32, -1_234_567, -1, 0, 1, 4_000_001, 8_388_607] {
            let s = i as f32 / 8_388_608.0;
            let mut b = Vec::new();
            Sample::I24.push(s, &mut b);
            let v = i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8;
            assert_eq!(v, i);
            b.clear();
            Sample::I24In32.push(s, &mut b);
            assert_eq!(i32::from_le_bytes(b[..4].try_into().unwrap()) >> 8, i);
            b.clear();
            Sample::I32.push(s, &mut b);
            assert_eq!(i32::from_le_bytes(b[..4].try_into().unwrap()), i << 8);
        }
    }

    #[test]
    fn full_scale_clips_instead_of_wrapping() {
        let mut b = Vec::new();
        Sample::I16.push(1.5, &mut b);
        Sample::I16.push(-1.5, &mut b);
        assert_eq!(i16::from_le_bytes([b[0], b[1]]), i16::MAX);
        assert_eq!(i16::from_le_bytes([b[2], b[3]]), i16::MIN);
    }
}
