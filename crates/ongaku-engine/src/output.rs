//! WASAPI output: shared mode, event driven. The stream is opened in the track's own format and
//! Windows converts to the mix format, so consecutive tracks in one format play with no gap and a
//! format change costs one short reopen.

use std::collections::VecDeque;
use std::time::Duration;

use anyhow::{Context, Result};
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, TryRecvError};
use wasapi::{AudioClient, AudioRenderClient, DeviceEnumerator, Direction, Handle, SampleType, StreamMode, WaveFormat};

use crate::player::{Event, OutChunk, SharedView, State};
use crate::source::Format;

/// Device buffer length. Long enough to ride out a busy system, short enough that seeks feel instant.
const BUFFER_HNS: i64 = 400_000; // 40 ms

struct Stream {
    client: AudioClient,
    render: AudioRenderClient,
    event: Handle,
    format: Format,
    running: bool,
}

impl Stream {
    fn open(enumerator: &DeviceEnumerator, format: Format) -> Result<Self> {
        let device = enumerator.get_default_device(Direction::Render).context("no output device")?;
        let mut client = device.get_iaudioclient()?;
        let wf = WaveFormat::new(32, 32, SampleType::Float, format.rate as usize, format.channels as usize, None);
        client
            .initialize_client(&wf, Direction::Render, StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: BUFFER_HNS }, None)
            .context("can't open the output device")?;
        let event = client.set_get_eventhandle()?;
        let render = client.get_audiorenderclient()?;
        log::info!("output: {} Hz, {} ch on {}", format.rate, format.channels, device.get_friendlyname().unwrap_or_default());
        Ok(Self { client, render, event, format, running: false })
    }

    fn stop_and_flush(&mut self) {
        if self.running {
            let _ = self.client.stop_stream();
            self.running = false;
        }
        let _ = self.client.reset_stream();
    }
}

/// A run of frames written to the device from one track, used to work out what is audible.
struct Segment {
    start: u64,
    track: usize,
    first_frame: u64,
    rate: u32,
    duration: Option<f64>,
}

pub(crate) fn run(chunks: Receiver<OutChunk>, recycle: Sender<Vec<f32>>, sh: SharedView, ev: Sender<Event>) -> Result<()> {
    let _ = wasapi::initialize_mta();
    let enumerator = DeviceEnumerator::new()?;
    let mut dev: Option<Stream> = None;
    let mut cur: Option<OutChunk> = None;
    let mut offset = 0usize; // samples of `cur` already written
    let mut seen_gen = sh.generation();
    let mut written: u64 = 0; // frames written since the stream (re)started
    let mut segments: VecDeque<Segment> = VecDeque::new();
    let mut heard: Option<usize> = None;
    let mut draining_last = false; // the final chunk is in the device; report the end when it plays out
    let mut gain = sh.gain();
    let mut bytes: Vec<u8> = Vec::new();

    loop {
        if sh.quit() {
            if let Some(d) = dev.as_mut() {
                d.stop_and_flush();
            }
            return Ok(());
        }
        // A seek, jump or new queue: drop everything stale, including what the device still holds.
        let g = sh.generation();
        if g != seen_gen {
            seen_gen = g;
            if let Some(c) = cur.take() {
                let _ = recycle.try_send(c.data);
            }
            if let Some(d) = dev.as_mut() {
                d.stop_and_flush();
            }
            written = 0;
            segments.clear();
            draining_last = false;
        }

        // Take the next chunk of the current generation.
        if cur.is_none() {
            loop {
                match chunks.try_recv() {
                    Ok(c) if c.generation != seen_gen => {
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

        // Open or reopen the device when the format changes, after the old audio has played out.
        if let Some(c) = &cur {
            if dev.as_ref().map(|d| d.format) != Some(c.format) {
                if let Some(d) = dev.as_mut() {
                    if d.running && d.client.get_current_padding().unwrap_or(0) > 0 {
                        let _ = d.event.wait_for_event(20);
                        continue;
                    }
                    d.stop_and_flush();
                }
                dev = Some(Stream::open(&enumerator, c.format)?);
                written = 0;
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

        if sh.paused() {
            if d.running {
                d.client.stop_stream()?;
                d.running = false;
            }
            std::thread::sleep(Duration::from_millis(8));
            continue;
        }

        // Fill the free space with audio of the device's format.
        let free = d.client.get_available_space_in_frames()? as usize;
        let ch = d.format.channels as usize;
        let target = sh.gain();
        let mut frames_out = 0usize;
        bytes.clear();
        while frames_out < free {
            let Some(c) = cur.as_mut() else {
                match chunks.try_recv() {
                    Ok(c) if c.generation != seen_gen => {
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
            if c.format != d.format {
                break; // reopen after this audio plays out
            }
            if offset == 0 {
                let continues = segments.back().is_some_and(|s| s.track == c.track);
                if !continues {
                    segments.push_back(Segment { start: written + frames_out as u64, track: c.track, first_frame: c.first_frame, rate: c.format.rate, duration: c.duration });
                }
            }
            let take = ((c.data.len() - offset) / ch).min(free - frames_out);
            for frame in c.data[offset..offset + take * ch].chunks_exact(ch) {
                gain += (target - gain) * 0.003; // ~7 ms ramp, no zipper noise
                for s in frame {
                    bytes.extend_from_slice(&(s * gain).to_le_bytes());
                }
            }
            offset += take * ch;
            frames_out += take;
            if offset >= c.data.len() {
                let done = cur.take().unwrap();
                if done.last {
                    draining_last = true;
                }
                let _ = recycle.try_send(done.data);
            }
        }
        if frames_out > 0 {
            d.render.write_to_device(&bytes, None)?;
            written += frames_out as u64;
        }
        if !d.running && written > 0 {
            d.client.start_stream()?;
            d.running = true;
        }

        // What is audible now: frames written minus what the device still holds.
        let padding = d.client.get_current_padding().unwrap_or(0) as u64;
        let audible = written.saturating_sub(padding);
        while segments.len() > 1 && segments[1].start <= audible {
            segments.pop_front();
        }
        if let Some(s) = segments.front() {
            let pos = (s.first_frame + audible.saturating_sub(s.start)) as f64 / s.rate as f64;
            if heard != Some(s.track) {
                heard = Some(s.track);
                let _ = ev.send(Event::TrackChanged(s.track));
            }
            let fmt = d.format;
            let (track, duration) = (s.track, s.duration);
            sh.update(|st| {
                st.track = Some(track);
                st.position = pos;
                st.duration = duration;
                st.format = Some(fmt);
                if st.state == State::Stopped {
                    st.state = State::Playing;
                }
            });
        }
        if draining_last && cur.is_none() && padding == 0 {
            draining_last = false;
            d.stop_and_flush();
            written = 0;
            segments.clear();
            heard = None;
            sh.update(|st| st.state = State::Stopped);
            let _ = ev.send(Event::QueueEnded);
        }

        if d.running {
            let _ = d.event.wait_for_event(100);
        } else {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
