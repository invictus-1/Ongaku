//! The player: a decoder thread that reads ahead across tracks, and an output thread that drives
//! the device. They share audio as chunks tagged with a generation number; a seek or a jump bumps
//! the generation, so the output drops stale audio at once instead of draining it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use anyhow::Result;
use crossbeam_channel::{Receiver, Sender, TryRecvError, bounded, unbounded};

use crate::source::{Format, Source};
use crate::stretch::Stretcher;

/// Frames per chunk sent from the decoder to the output (about 46 ms at 44.1 kHz).
const CHUNK_FRAMES: usize = 2048;
/// The loudest the volume goes: 125%.
pub const MAX_VOLUME: f32 = 1.25;
/// Chunks buffered ahead of the output: about two seconds of read-ahead.
const AHEAD_CHUNKS: usize = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Stopped,
    Playing,
    Paused,
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub state: State,
    /// Index into the queue of the track being heard.
    pub track: Option<usize>,
    /// Seconds into that track, corrected for what is still in the device buffer.
    pub position: f64,
    pub duration: Option<f64>,
    pub format: Option<Format>,
    /// What the output device is doing, once a track has opened it.
    pub output: Option<OutputInfo>,
}

/// Where and how to play.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutputConfig {
    /// Device id from [`crate::output_devices`]. `None` follows the Windows default device.
    pub device: Option<String>,
    /// Exclusive mode: the device plays each track at its own rate and depth, bit-perfect at 100% volume.
    /// Falls back to shared mode, with a note in [`OutputInfo`], when the device can't.
    pub exclusive: bool,
}

/// The output as it is actually running.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputInfo {
    pub device: String,
    pub exclusive: bool,
    /// The device's sample rate and format. In shared mode Windows converts to its mix format.
    pub rate: u32,
    pub bits: u16,
    pub float: bool,
    pub channels: u16,
    /// Why the output differs from what was asked for, if it does.
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A new track became audible.
    TrackChanged(usize),
    /// The last track in the queue finished.
    QueueEnded,
    /// A track could not be played; playback moved on.
    TrackFailed { index: usize, error: String },
    /// The output device can't be opened. Playback waits and retries until it can.
    OutputError(String),
    /// The output (re)opened: a new track format, a device change, or a new [`OutputConfig`].
    OutputChanged(OutputInfo),
}

/// Where audio goes.
pub enum Backend {
    /// The default Windows render device, shared mode, event driven.
    Wasapi,
    /// Every sample, as fast as it is decoded. For tests.
    Capture(Sender<Vec<f32>>),
}

enum Cmd {
    Queue { paths: Vec<PathBuf>, start: usize, generation: u64 },
    Edit { paths: Vec<PathBuf> },
    Jump { index: usize, generation: u64 },
    Seek { index: usize, seconds: f64, generation: u64 },
    Quit,
}

pub(crate) struct Chunk {
    pub(crate) generation: u64,
    pub(crate) track: usize,
    /// Frame index (within the track) of the first frame in `data`.
    pub(crate) first_frame: u64,
    pub(crate) format: Format,
    pub(crate) duration: Option<f64>,
    pub(crate) data: Vec<f32>,
    /// The queue ends after this chunk.
    pub(crate) last: bool,
    /// Source frames per frame of `data`: 1 unless the audio was sped up or slowed down.
    pub(crate) speed: f64,
    /// The track's ReplayGain tags.
    pub(crate) loudness: crate::dsp::Loudness,
    /// Two songs mixed (a crossfade): may go past full scale, so never passed through bit-perfect.
    pub(crate) mixed: bool,
}

/// Crossfade between songs: its length (seconds, f32 bits; 0 is off) and whether songs from the
/// same folder (an album) keep playing gaplessly instead.
pub(crate) struct Fade {
    secs: AtomicU32,
    keep_albums: AtomicBool,
}

struct Shared {
    fade: Arc<Fade>,
    generation: AtomicU64,
    quit: AtomicBool,
    /// Set when the output must reopen: a new config, or the default device changed.
    reopen: AtomicBool,
    config: Mutex<OutputConfig>,
    paused: AtomicBool,
    volume: AtomicU32,
    /// Playback speed (f32 bits); pitch is kept.
    speed: Arc<AtomicU32>,
    status: Mutex<Status>,
    tap: Mutex<Tap>,
    /// The equalizer and ReplayGain, and a count bumped on every change.
    dsp: Mutex<crate::dsp::Dsp>,
    dsp_rev: AtomicU64,
}

/// Frames of mono audio kept for analysis: enough for a 4096-point FFT plus slack.
const TAP_FRAMES: usize = 1 << 14;

/// The last few hundred milliseconds sent to the device, mixed to mono before the volume, and
/// where in it the listener is. The visualizer reads what is audible, not what was just written.
pub(crate) struct Tap {
    ring: Vec<f32>,
    /// Frames pushed since the player started (the ring holds the last `TAP_FRAMES` of them).
    end: u64,
    /// The frame being heard now, on the same count.
    audible: u64,
    rate: u32,
}

impl Tap {
    fn new() -> Self {
        Self { ring: vec![0.0; TAP_FRAMES], end: 0, audible: 0, rate: 44_100 }
    }

    /// Appends interleaved frames, mixed to mono.
    pub(crate) fn push(&mut self, frames: &[f32], channels: usize, rate: u32) {
        self.rate = rate;
        let k = 1.0 / channels as f32;
        for f in frames.chunks_exact(channels) {
            self.ring[(self.end as usize) % TAP_FRAMES] = f.iter().sum::<f32>() * k;
            self.end += 1;
        }
    }

    pub(crate) fn push_silence(&mut self, frames: usize) {
        for _ in 0..frames {
            self.ring[(self.end as usize) % TAP_FRAMES] = 0.0;
            self.end += 1;
        }
    }

    /// `behind` frames are written but not heard yet.
    pub(crate) fn set_behind(&mut self, behind: u64) {
        self.audible = self.end.saturating_sub(behind);
    }
}

pub struct Player {
    cmd: Sender<Cmd>,
    shared: Arc<Shared>,
    events: Receiver<Event>,
    queue_len: Mutex<usize>,
    threads: Vec<thread::JoinHandle<()>>,
}

impl Player {
    pub fn new() -> Result<Self> {
        Self::with_backend(Backend::Wasapi)
    }

    pub fn with_backend(backend: Backend) -> Result<Self> {
        let shared = Arc::new(Shared {
            fade: Arc::new(Fade { secs: AtomicU32::new(0f32.to_bits()), keep_albums: AtomicBool::new(true) }),
            generation: AtomicU64::new(0),
            quit: AtomicBool::new(false),
            reopen: AtomicBool::new(false),
            config: Mutex::new(OutputConfig::default()),
            paused: AtomicBool::new(false),
            volume: AtomicU32::new(1.0f32.to_bits()),
            speed: Arc::new(AtomicU32::new(1.0f32.to_bits())),
            status: Mutex::new(Status::default()),
            tap: Mutex::new(Tap::new()),
            dsp: Mutex::new(crate::dsp::Dsp::default()),
            dsp_rev: AtomicU64::new(0),
        });
        let (cmd_tx, cmd_rx) = unbounded();
        let (chunk_tx, chunk_rx) = bounded::<Chunk>(AHEAD_CHUNKS);
        let (recycle_tx, recycle_rx) = bounded::<Vec<f32>>(AHEAD_CHUNKS + 4);
        let (ev_tx, ev_rx) = unbounded();

        let dec = {
            let ev = ev_tx.clone();
            let speed = shared.speed.clone();
            let fade = shared.fade.clone();
            thread::Builder::new()
                .name("ongaku-decode".into())
                .spawn(move || decode_thread(cmd_rx, chunk_tx, recycle_rx, ev, speed, fade))?
        };
        let out = {
            let shared = shared.clone();
            thread::Builder::new().name("ongaku-output".into()).spawn(move || match backend {
                Backend::Wasapi => {
                    if let Err(e) = crate::output::run(chunk_rx, recycle_tx, shared_view(&shared), ev_tx.clone()) {
                        let _ = ev_tx.send(Event::OutputError(format!("{e:#}")));
                    }
                }
                Backend::Capture(sink) => capture_thread(chunk_rx, recycle_tx, shared, ev_tx, sink),
            })?
        };
        Ok(Self { cmd: cmd_tx, shared, events: ev_rx, queue_len: Mutex::new(0), threads: vec![dec, out] })
    }

    fn bump(&self) -> u64 {
        self.shared.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Replaces the queue and starts playing `start`.
    pub fn set_queue(&self, paths: Vec<PathBuf>, start: usize) {
        *self.queue_len.lock().unwrap() = paths.len();
        let generation = self.bump();
        self.shared.paused.store(false, Ordering::SeqCst);
        {
            let mut st = self.shared.status.lock().unwrap();
            let output = st.output.take();
            *st = Status { state: State::Playing, track: Some(start), output, ..Default::default() };
        }
        let _ = self.cmd.send(Cmd::Queue { paths, start, generation });
    }

    /// Loads a queue without playing: `start` waits at `seconds`, paused, until [`Player::play`].
    /// For restoring the last session.
    pub fn set_queue_paused(&self, paths: Vec<PathBuf>, start: usize, seconds: f64) {
        *self.queue_len.lock().unwrap() = paths.len();
        let generation = self.bump();
        self.shared.paused.store(true, Ordering::SeqCst);
        {
            let mut st = self.shared.status.lock().unwrap();
            let output = st.output.take();
            *st = Status { state: State::Paused, track: Some(start), position: seconds.max(0.0), output, ..Default::default() };
        }
        let _ = self.cmd.send(Cmd::Queue { paths, start, generation });
        if seconds > 0.0 {
            let _ = self.cmd.send(Cmd::Seek { index: start, seconds, generation });
        }
    }

    /// Changes what comes after the track being heard without interrupting it: play next, add to
    /// queue, remove upcoming. Entries up to and including the current track must stay where they
    /// are, so indices already reported keep their meaning.
    pub fn edit_queue(&self, paths: Vec<PathBuf>) {
        *self.queue_len.lock().unwrap() = paths.len();
        let _ = self.cmd.send(Cmd::Edit { paths });
    }

    pub fn play(&self) {
        self.shared.paused.store(false, Ordering::SeqCst);
        let mut st = self.shared.status.lock().unwrap();
        if st.state == State::Paused {
            st.state = State::Playing;
        }
    }

    pub fn pause(&self) {
        self.shared.paused.store(true, Ordering::SeqCst);
        let mut st = self.shared.status.lock().unwrap();
        if st.state == State::Playing {
            st.state = State::Paused;
        }
    }

    pub fn toggle(&self) {
        if self.shared.paused.load(Ordering::SeqCst) { self.play() } else { self.pause() }
    }

    /// Seeks within the track being heard.
    pub fn seek(&self, seconds: f64) {
        let Some(index) = self.status().track else { return };
        let generation = self.bump();
        {
            let mut st = self.shared.status.lock().unwrap();
            st.position = seconds.max(0.0);
        }
        let _ = self.cmd.send(Cmd::Seek { index, seconds, generation });
    }

    pub fn jump(&self, index: usize) {
        if index >= *self.queue_len.lock().unwrap() {
            return;
        }
        let generation = self.bump();
        {
            let mut st = self.shared.status.lock().unwrap();
            st.track = Some(index);
            st.position = 0.0;
            if st.state == State::Stopped {
                st.state = State::Playing;
            }
        }
        let _ = self.cmd.send(Cmd::Jump { index, generation });
    }

    pub fn next(&self) {
        if let Some(t) = self.status().track {
            self.jump(t + 1);
        }
    }

    /// Restarts the track if more than 3 s in, otherwise goes to the previous one.
    pub fn prev(&self) {
        let st = self.status();
        match st.track {
            Some(t) if st.position > 3.0 || t == 0 => self.seek(0.0),
            Some(t) => self.jump(t - 1),
            None => {}
        }
    }

    /// Volume on the slider's scale: 0..1, up to 1.25 to boost quiet recordings (a limiter keeps
    /// the boost from clipping). The engine maps it to a perceptual (cubic) gain.
    pub fn set_volume(&self, v: f32) {
        self.shared.volume.store(v.clamp(0.0, MAX_VOLUME).to_bits(), Ordering::SeqCst);
    }

    /// Crossfades `secs` long between songs that follow on by themselves (0: gapless, no fade).
    /// With `keep_albums`, songs from the same folder still meet gaplessly. Only at 1× speed, and
    /// only between songs with the same rate and channels; takes effect from the next song.
    pub fn set_crossfade(&self, secs: f32, keep_albums: bool) {
        self.shared.fade.secs.store(secs.clamp(0.0, 20.0).to_bits(), Ordering::Relaxed);
        self.shared.fade.keep_albums.store(keep_albums, Ordering::Relaxed);
    }

    pub fn volume(&self) -> f32 {
        f32::from_bits(self.shared.volume.load(Ordering::SeqCst))
    }

    /// Playback speed, 0.5× to 3×, with the pitch kept. Takes effect at once; at exactly 1× the
    /// samples pass through untouched.
    pub fn set_speed(&self, speed: f32) {
        let speed = if (speed - 1.0).abs() < 0.001 { 1.0 } else { speed.clamp(0.5, 3.0) };
        let old = self.shared.speed.swap(speed.to_bits(), Ordering::SeqCst);
        if f32::from_bits(old) == speed {
            return;
        }
        // Audio already decoded at the old speed is dropped by seeking to where the listener is.
        let st = self.status();
        if st.track.is_some() && st.state != State::Stopped {
            self.seek(st.position);
        }
    }

    pub fn speed(&self) -> f32 {
        f32::from_bits(self.shared.speed.load(Ordering::SeqCst))
    }

    /// Changes the output device or mode. Playback continues from what you were hearing.
    pub fn set_output(&self, config: OutputConfig) {
        {
            let mut c = self.shared.config.lock().unwrap();
            if *c == config {
                return;
            }
            *c = config;
        }
        self.shared.reopen.store(true, Ordering::SeqCst);
        let st = self.status();
        if st.track.is_some() && st.state != State::Stopped {
            self.seek(st.position);
        }
    }

    /// The equalizer and ReplayGain. Heard within a few milliseconds; nothing is re-decoded.
    pub fn set_dsp(&self, dsp: crate::dsp::Dsp) {
        let mut d = self.shared.dsp.lock().unwrap();
        if *d != dsp {
            *d = dsp;
            self.shared.dsp_rev.fetch_add(1, Ordering::SeqCst);
        }
    }

    pub fn output(&self) -> OutputConfig {
        self.shared.config.lock().unwrap().clone()
    }

    pub fn status(&self) -> Status {
        self.shared.status.lock().unwrap().clone()
    }

    pub fn events(&self) -> &Receiver<Event> {
        &self.events
    }

    /// Copies the last `frames` frames of audible audio (mono, before the volume) into `out`
    /// and returns their sample rate. Silence when nothing plays. Cheap: call it every frame.
    pub fn recent_audio(&self, out: &mut Vec<f32>, frames: usize) -> u32 {
        let frames = frames.min(TAP_FRAMES / 2);
        out.clear();
        let t = self.shared.tap.lock().unwrap();
        let start = t.audible.saturating_sub(frames as u64);
        let oldest = t.end.saturating_sub(TAP_FRAMES as u64);
        for i in start..t.audible {
            out.push(if i < oldest { 0.0 } else { t.ring[(i as usize) % TAP_FRAMES] });
        }
        out.resize(frames, 0.0);
        if start == 0 && t.audible < frames as u64 {
            out.rotate_right(frames - t.audible as usize);
        }
        t.rate
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.quit.store(true, Ordering::SeqCst);
        let _ = self.cmd.send(Cmd::Quit);
        self.shared.generation.fetch_add(1, Ordering::SeqCst);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

// ---------- decoder thread ----------

fn decode_thread(cmd: Receiver<Cmd>, out: Sender<Chunk>, recycle: Receiver<Vec<f32>>, ev: Sender<Event>, speed: Arc<AtomicU32>, fade_cfg: Arc<Fade>) {
    let mut queue: Vec<PathBuf> = Vec::new();
    let mut generation = 0u64;
    let mut current: Option<(usize, Source)> = None;
    // Crossfade: the next song, opened early, and how far the fade has gone (frames in all,
    // frames done, whether the outgoing song has more, its decoded frames not mixed yet). A song
    // the fade was ruled out for isn't tried again.
    let mut incoming: Option<(usize, Source)> = None;
    let mut fading: Option<Crossfade> = None;
    let mut no_fade: Option<usize> = None;
    // Speed: a stretcher for the track being decoded, the source frame it started at, and the
    // frames it has produced. Any jump in the source starts a new one.
    let mut stretch: Option<(usize, Stretcher, u64, u64)> = None;
    let mut stretched: Vec<f32> = Vec::with_capacity(CHUNK_FRAMES * 8);

    // Opens `index`, skipping tracks that fail. Returns None at the end of the queue.
    let open = |queue: &[PathBuf], mut index: usize, ev: &Sender<Event>| -> Option<(usize, Source)> {
        while index < queue.len() {
            match Source::open(&queue[index]) {
                Ok(s) => return Some((index, s)),
                Err(e) => {
                    let _ = ev.send(Event::TrackFailed { index, error: format!("{e:#}") });
                    index += 1;
                }
            }
        }
        None
    };

    loop {
        // Block for a command when there is nothing to decode; otherwise just poll.
        let next = if current.is_none() {
            match cmd.recv() {
                Ok(c) => Some(c),
                Err(_) => return,
            }
        } else {
            match cmd.try_recv() {
                Ok(c) => Some(c),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => return,
            }
        };
        if let Some(c) = next {
            if !matches!(c, Cmd::Edit { .. }) {
                stretch = None;
                incoming = None;
                fading = None;
                no_fade = None;
            } else if let Cmd::Edit { paths } = &c
                && incoming.as_ref().is_some_and(|(i, _)| queue.get(*i) != paths.get(*i))
            {
                // The song fading in is no longer next: let the current one play out.
                incoming = None;
                fading = None;
                no_fade = current.as_ref().map(|c| c.0);
            }
            match c {
                Cmd::Quit => return,
                Cmd::Queue { paths, start, generation: g } => {
                    queue = paths;
                    generation = g;
                    current = open(&queue, start, &ev);
                }
                Cmd::Edit { paths } => {
                    // Read-ahead may already have opened the next track; reopen it if that entry changed.
                    let reopen = current.as_ref().is_some_and(|(i, _)| queue.get(*i) != paths.get(*i));
                    queue = paths;
                    if reopen {
                        let i = current.as_ref().map(|c| c.0).unwrap_or(0);
                        current = open(&queue, i, &ev);
                    }
                }
                Cmd::Jump { index, generation: g } => {
                    generation = g;
                    current = open(&queue, index, &ev);
                }
                Cmd::Seek { index, seconds, generation: g } => {
                    generation = g;
                    if current.as_ref().map(|c| c.0) != Some(index) {
                        current = open(&queue, index, &ev);
                    }
                    if let Some((_, src)) = current.as_mut() {
                        if let Err(e) = src.seek(seconds) {
                            log::warn!("seek failed: {e:#}");
                        }
                    }
                }
            }
            continue;
        }

        let rate = f32::from_bits(speed.load(Ordering::Relaxed)) as f64;
        // Near the end of a song, open the next one and start fading.
        let fade_secs = f32::from_bits(fade_cfg.secs.load(Ordering::Relaxed)) as f64;
        if fade_secs > 0.0
            && rate == 1.0
            && incoming.is_none()
            && let Some((index, src)) = current.as_ref()
            && no_fade != Some(*index)
            && let Some(total) = src.frames
        {
            let fade_frames = (fade_secs * src.format.rate as f64) as u64;
            let left = total.saturating_sub(src.position);
            if left <= fade_frames {
                let index = *index;
                no_fade = Some(index);
                let next = queue.get(index + 1);
                let same_folder = next.is_some_and(|n| n.parent() == queue[index].parent());
                if let Some(n) = next
                    && left > CHUNK_FRAMES as u64
                    && !(same_folder && fade_cfg.keep_albums.load(Ordering::Relaxed))
                    && let Ok(b) = Source::open(n)
                    && b.format == src.format
                    && b.frames.is_none_or(|t| t > left * 2)
                {
                    incoming = Some((index + 1, b));
                    fading = Some(Crossfade { total: left, done: 0, more: true, pending: Vec::new() });
                }
            }
        }
        if let (Some((_, a)), Some((bi, b)), Some(f)) = (current.as_mut(), incoming.as_mut(), fading.as_mut()) {
            // The fade: the incoming song sets the pace, the outgoing one is mixed under it.
            let ch = b.format.channels as usize;
            let mut data = recycle.try_recv().unwrap_or_else(|_| Vec::with_capacity(CHUNK_FRAMES * 8));
            data.clear();
            let first_frame = b.position;
            let (format, duration, loudness, track) = (b.format, b.duration(), b.loudness, *bi);
            let more_b = match b.read(&mut data, CHUNK_FRAMES) {
                Ok(m) => m,
                Err(e) => {
                    let _ = ev.send(Event::TrackFailed { index: track, error: format!("{e:#}") });
                    false
                }
            };
            let n = data.len() / ch;
            while f.more && f.pending.len() / ch < n {
                let want = n - f.pending.len() / ch;
                f.more = a.read(&mut f.pending, want).unwrap_or(false);
            }
            let take = n.min(f.pending.len() / ch);
            for i in 0..n {
                let k = ((f.done + i as u64) as f64 / f.total as f64).min(1.0);
                let (ga, gb) = equal_power(k);
                for c in 0..ch {
                    let s = &mut data[i * ch + c];
                    let under = if i < take { f.pending[i * ch + c] } else { 0.0 };
                    *s = *s * gb + under * ga;
                }
            }
            f.pending.drain(..take * ch);
            f.done += n as u64;
            // Ends on schedule even if the outgoing song ran dry early (its length was an
            // estimate), so the incoming one never jumps in loudness.
            let a_done = f.done >= f.total;
            let mut last = false;
            if !more_b {
                // A song shorter than the fade: on to the one after it.
                current = open(&queue, track + 1, &ev);
                last = current.is_none();
                incoming = None;
                fading = None;
            } else if a_done {
                current = incoming.take();
                fading = None;
            }
            if data.is_empty() && !last {
                continue;
            }
            let mut chunk = Chunk { generation, track, first_frame, format, duration, data, last, speed: 1.0, loudness, mixed: true };
            loop {
                match out.send_timeout(chunk, Duration::from_millis(15)) {
                    Ok(()) => break,
                    Err(crossbeam_channel::SendTimeoutError::Timeout(c)) => {
                        if !cmd.is_empty() {
                            break;
                        }
                        chunk = c;
                    }
                    Err(crossbeam_channel::SendTimeoutError::Disconnected(_)) => return,
                }
            }
            continue;
        }

        let Some((index, src)) = current.as_mut() else { continue };
        let mut data = recycle.try_recv().unwrap_or_else(|_| Vec::with_capacity(CHUNK_FRAMES * 8));
        data.clear();
        let mut first_frame = src.position;
        let (format, duration, loudness) = (src.format, src.duration(), src.loudness);
        let more = match src.read(&mut data, CHUNK_FRAMES) {
            Ok(m) => m,
            Err(e) => {
                let _ = ev.send(Event::TrackFailed { index: *index, error: format!("{e:#}") });
                false
            }
        };
        let track = *index;
        let mut chunk_speed = 1.0;
        if rate != 1.0 {
            if stretch.as_ref().is_none_or(|s| s.0 != track || s.1.speed() != rate) {
                stretch = Some((track, Stretcher::new(format.channels as usize, format.rate, rate), first_frame, 0));
            }
            let (_, st, from, made) = stretch.as_mut().unwrap();
            stretched.clear();
            st.push(&data, &mut stretched);
            if !more {
                st.finish(&mut stretched);
            }
            first_frame = *from + (*made as f64 * rate).round() as u64;
            *made += (stretched.len() / format.channels as usize) as u64;
            std::mem::swap(&mut data, &mut stretched);
            chunk_speed = rate;
        } else {
            stretch = None;
        }
        let mut last = false;
        if !more {
            // Gapless: open the next track now so its first samples follow this chunk directly.
            current = open(&queue, track + 1, &ev);
            last = current.is_none();
        }
        if data.is_empty() && !last {
            continue;
        }
        let mut chunk = Chunk { generation, track, first_frame, format, duration, data, last, speed: chunk_speed, loudness, mixed: false };
        // Send, but keep answering commands while the output is full.
        loop {
            match out.send_timeout(chunk, Duration::from_millis(15)) {
                Ok(()) => break,
                Err(crossbeam_channel::SendTimeoutError::Timeout(c)) => {
                    if !cmd.is_empty() {
                        break; // a command supersedes this chunk
                    }
                    chunk = c;
                }
                Err(crossbeam_channel::SendTimeoutError::Disconnected(_)) => return,
            }
        }
    }
}

/// A crossfade under way (see the decoder thread).
struct Crossfade {
    total: u64,
    done: u64,
    more: bool,
    pending: Vec<f32>,
}

/// Gains for the outgoing and incoming songs `k` of the way through a fade: equal power, so
/// the loudness holds steady through the middle.
fn equal_power(k: f64) -> (f32, f32) {
    let a = k.clamp(0.0, 1.0) * std::f64::consts::FRAC_PI_2;
    (a.cos() as f32, a.sin() as f32)
}

// ---------- capture backend (tests) ----------

fn capture_thread(chunks: Receiver<Chunk>, recycle: Sender<Vec<f32>>, shared: Arc<Shared>, ev: Sender<Event>, sink: Sender<Vec<f32>>) {
    let mut heard: Option<usize> = None;
    while let Ok(c) = chunks.recv() {
        // Like a device, hold still while paused.
        while shared.paused.load(Ordering::SeqCst) && !shared.quit.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(1));
        }
        if c.generation != shared.generation.load(Ordering::SeqCst) {
            let _ = recycle.try_send(c.data);
            continue;
        }
        if heard != Some(c.track) {
            heard = Some(c.track);
            let _ = ev.send(Event::TrackChanged(c.track));
        }
        {
            let mut st = shared.status.lock().unwrap();
            st.track = Some(c.track);
            st.format = Some(c.format);
            st.duration = c.duration;
            st.position = (c.first_frame as f64 + (c.data.len() / c.format.channels as usize) as f64 * c.speed) / c.format.rate as f64;
        }
        {
            let mut t = shared.tap.lock().unwrap();
            t.push(&c.data, c.format.channels as usize, c.format.rate);
            t.set_behind(0);
        }
        let _ = sink.send(c.data.clone());
        let _ = recycle.try_send(c.data);
        if c.last {
            shared.status.lock().unwrap().state = State::Stopped;
            let _ = ev.send(Event::QueueEnded);
        }
    }
}

// ---------- what the output thread sees ----------

pub(crate) struct SharedView {
    inner: Arc<Shared>,
}

fn shared_view(s: &Arc<Shared>) -> SharedView {
    SharedView { inner: s.clone() }
}

impl SharedView {
    pub fn generation(&self) -> u64 {
        self.inner.generation.load(Ordering::SeqCst)
    }
    pub fn quit(&self) -> bool {
        self.inner.quit.load(Ordering::SeqCst)
    }
    pub fn paused(&self) -> bool {
        self.inner.paused.load(Ordering::SeqCst)
    }
    pub fn config(&self) -> OutputConfig {
        self.inner.config.lock().unwrap().clone()
    }
    /// Takes the reopen request, if there is one.
    pub fn take_reopen(&self) -> bool {
        self.inner.reopen.swap(false, Ordering::SeqCst)
    }
    /// A handle that device notifications can use to ask for a reopen.
    pub fn reopen_flag(&self) -> ReopenFlag {
        ReopenFlag(self.inner.clone())
    }
    /// Perceptual gain for the slider value.
    pub fn gain(&self) -> f32 {
        let v = f32::from_bits(self.inner.volume.load(Ordering::Relaxed));
        v * v * v
    }
    pub fn update(&self, f: impl FnOnce(&mut Status)) {
        f(&mut self.inner.status.lock().unwrap());
    }
    pub fn tap(&self) -> std::sync::MutexGuard<'_, Tap> {
        self.inner.tap.lock().unwrap()
    }
    pub fn dsp_rev(&self) -> u64 {
        self.inner.dsp_rev.load(Ordering::SeqCst)
    }
    pub fn dsp(&self) -> crate::dsp::Dsp {
        self.inner.dsp.lock().unwrap().clone()
    }
}

pub(crate) type OutChunk = Chunk;

/// Lets a device-notification callback (on a Windows thread) ask the output to reopen.
#[derive(Clone)]
pub(crate) struct ReopenFlag(Arc<Shared>);
impl ReopenFlag {
    pub fn raise(&self) {
        self.0.reopen.store(true, Ordering::SeqCst);
    }
    /// The device the user chose, if any.
    pub fn chosen(&self) -> Option<String> {
        self.0.config.lock().unwrap().device.clone()
    }
}
