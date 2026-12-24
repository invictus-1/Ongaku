//! The player: a decoder thread that reads ahead across tracks, and an output thread that drives
//! the device. They share audio as chunks tagged with a generation number; a seek or a jump bumps
//! the generation, so the output drops stale audio at once instead of draining it.

use std::collections::{HashMap, VecDeque};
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
    /// The queue ended. `failed`: because files couldn't be read (in strict mode, the first one
    /// that fails), not because the last one finished.
    QueueEnded { failed: bool },
    /// A track could not be played; playback moved on.
    TrackFailed { index: usize, error: String },
    /// The output device can't be opened. Playback waits and retries until it can.
    /// `code` is Windows' own number for it.
    OutputError { error: String, code: Option<i32> },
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
    /// `from`: the first entry after the one being heard. `ended`: the queue had finished playing.
    Edit { paths: Vec<PathBuf>, from: usize, ended: bool },
    Jump { index: usize, generation: u64 },
    Seek { index: usize, seconds: f64, generation: u64 },
    Quit,
}

pub(crate) struct Chunk {
    pub(crate) generation: u64,
    /// The queue edits made before it was decoded (see [`Shared::cancels`]).
    pub(crate) epoch: u64,
    pub(crate) track: usize,
    /// The playthrough it belongs to: a track that repeats starts another.
    pub(crate) play: u64,
    /// Frame index (within the track) of the first frame in `data`.
    pub(crate) first_frame: u64,
    pub(crate) format: Format,
    pub(crate) duration: Option<f64>,
    pub(crate) data: Vec<f32>,
    /// The queue ends after this chunk.
    pub(crate) last: bool,
    /// With `last`: it ends because files couldn't be read.
    pub(crate) failed: bool,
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
    fade: Fade,
    /// Plays the same song again and again.
    repeat_one: AtomicBool,
    /// A file that can't be read ends the queue instead of being skipped.
    strict: AtomicBool,
    /// Queue edits that changed entries already decoded: (edit number, first entry changed). Audio
    /// from before such an edit is dropped.
    cancels: Mutex<Vec<(u64, usize)>>,
    generation: AtomicU64,
    /// Which generation each `QueueEnded` sent was about, in order.
    ends: Mutex<VecDeque<u64>>,
    quit: AtomicBool,
    /// Set when the output must reopen: a new config, or the default device changed.
    reopen: AtomicBool,
    config: Mutex<OutputConfig>,
    paused: AtomicBool,
    volume: AtomicU32,
    /// Playback speed (f32 bits); pitch is kept.
    speed: AtomicU32,
    status: Mutex<Status>,
    tap: Mutex<Tap>,
    /// The equalizer and ReplayGain, and a count bumped on every change.
    dsp: Mutex<crate::dsp::Dsp>,
    dsp_rev: AtomicU64,
}

impl Shared {
    fn cancel(&self, epoch: u64, from: usize) {
        let mut c = self.cancels.lock().unwrap();
        // Far more edits than the two seconds of audio a chunk can wait.
        if c.len() >= 256 {
            c.remove(0);
        }
        c.push((epoch, from));
    }

    /// The chunk's song was replaced by a later queue edit.
    fn cancelled(&self, c: &Chunk) -> bool {
        !c.last_only() && self.cancels.lock().unwrap().iter().any(|&(e, from)| e > c.epoch && c.track >= from)
    }

    /// The queue ends after this chunk, and no later edit made it go on.
    fn ends(&self, c: &Chunk) -> bool {
        c.last && !self.cancels.lock().unwrap().iter().any(|&(e, _)| e > c.epoch)
    }
}

impl Chunk {
    /// No audio, only the end of the queue.
    pub(crate) fn last_only(&self) -> bool {
        self.last && self.data.is_empty()
    }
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
    output: Option<thread::JoinHandle<()>>,
}

impl Player {
    pub fn new() -> Result<Self> {
        Self::with_backend(Backend::Wasapi)
    }

    pub fn with_backend(backend: Backend) -> Result<Self> {
        let shared = Arc::new(Shared {
            fade: Fade { secs: AtomicU32::new(0f32.to_bits()), keep_albums: AtomicBool::new(true) },
            repeat_one: AtomicBool::new(false),
            strict: AtomicBool::new(false),
            cancels: Mutex::default(),
            generation: AtomicU64::new(0),
            ends: Mutex::default(),
            quit: AtomicBool::new(false),
            reopen: AtomicBool::new(false),
            config: Mutex::new(OutputConfig::default()),
            paused: AtomicBool::new(false),
            volume: AtomicU32::new(1.0f32.to_bits()),
            speed: AtomicU32::new(1.0f32.to_bits()),
            status: Mutex::new(Status::default()),
            tap: Mutex::new(Tap::new()),
            dsp: Mutex::new(crate::dsp::Dsp::default()),
            dsp_rev: AtomicU64::new(0),
        });
        let (cmd_tx, cmd_rx) = unbounded();
        let (chunk_tx, chunk_rx) = bounded::<Chunk>(AHEAD_CHUNKS);
        let (recycle_tx, recycle_rx) = bounded::<Vec<f32>>(AHEAD_CHUNKS + 4);
        let (ev_tx, ev_rx) = unbounded();

        {
            // Never joined: at quit it may be waiting for a drive that is gone.
            let (ev, shared) = (ev_tx.clone(), shared.clone());
            thread::Builder::new().name("ongaku-decode".into()).spawn(move || decode_thread(cmd_rx, chunk_tx, recycle_rx, ev, shared))?;
        }
        let out = {
            let shared = shared.clone();
            thread::Builder::new().name("ongaku-output".into()).spawn(move || match backend {
                Backend::Wasapi => {
                    if let Err(e) = crate::output::run(chunk_rx, recycle_tx, shared_view(&shared), ev_tx.clone()) {
                        let _ = ev_tx.send(Event::OutputError { error: format!("{e:#}"), code: crate::output::code(&e) });
                    }
                }
                Backend::Capture(sink) => capture_thread(chunk_rx, recycle_tx, shared, ev_tx, sink),
            })?
        };
        Ok(Self { cmd: cmd_tx, shared, events: ev_rx, queue_len: Mutex::new(0), output: Some(out) })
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
        let st = self.status();
        let _ = self.cmd.send(Cmd::Edit { paths, from: st.track.map_or(0, |t| t + 1), ended: st.state == State::Stopped });
    }

    /// Plays the song being heard again each time it ends.
    pub fn set_repeat_one(&self, on: bool) {
        self.shared.repeat_one.store(on, Ordering::SeqCst);
    }

    /// For audiobooks: a file that can't be read ends the queue (with `failed`) instead of being
    /// skipped, so a drive that goes away can't move the listener on.
    pub fn set_strict(&self, on: bool) {
        self.shared.strict.store(on, Ordering::SeqCst);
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
        self.seek_to(index, seconds);
    }

    /// Goes to `seconds` in queue entry `index`.
    pub fn seek_to(&self, index: usize, seconds: f64) {
        if index >= *self.queue_len.lock().unwrap() {
            return;
        }
        let generation = self.bump();
        {
            let mut st = self.shared.status.lock().unwrap();
            st.track = Some(index);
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

    /// Whether the `QueueEnded` just taken from `events` is about the queue playing now. One sent just
    /// before another song was chosen is about the queue before. Ask once for each.
    pub fn end_is_current(&self) -> bool {
        self.shared.ends.lock().unwrap().pop_front() == Some(self.shared.generation.load(Ordering::SeqCst))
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
        if let Some(t) = self.output.take() {
            let _ = t.join();
        }
    }
}

// ---------- decoder thread ----------

/// One playthrough of a track: its place in the queue, a number of its own (a track that repeats
/// gets a new one, a seek keeps it) and the open file.
type Playing = (usize, u64, Source);

enum Opened {
    Track(Playing),
    /// The queue ends here. `failed`: because files couldn't be opened.
    End { failed: bool },
    /// A newer command is waiting; it decides what plays.
    Superseded,
}

struct Decoder {
    cmd: Receiver<Cmd>,
    /// Commands taken while a chunk was waiting to be sent, oldest first.
    held: VecDeque<Cmd>,
    out: Sender<Chunk>,
    ev: Sender<Event>,
    shared: Arc<Shared>,
    generation: u64,
    /// How many queue edits were handled (see [`Shared::cancels`]).
    epoch: u64,
    plays: u64,
    /// The last playthrough of each queue entry, so seeking back into it is not a new one.
    recent: HashMap<usize, u64>,
}

/// What became of a chunk offered to the output.
enum Sent {
    Yes,
    /// A command that makes it stale came first.
    Stale,
    /// The output is gone.
    Gone,
}

impl Decoder {
    /// Takes waiting commands in; true if one of them replaces what is being decoded.
    fn superseded(&mut self) -> bool {
        self.held.extend(self.cmd.try_iter());
        self.held.iter().any(|c| !matches!(c, Cmd::Edit { .. }))
    }

    /// Opens `index`. Files that fail are skipped, or end the queue in strict mode (a book must
    /// never move on by itself because a drive went away).
    fn open(&mut self, queue: &[PathBuf], mut index: usize, seek: bool) -> Opened {
        let mut failed = false;
        while index < queue.len() {
            match Source::open(&queue[index]) {
                Ok(s) => {
                    let old = self.recent.get(&index).copied().filter(|_| seek);
                    let play = old.unwrap_or_else(|| {
                        self.plays += 1;
                        self.plays
                    });
                    self.recent.insert(index, play);
                    return Opened::Track((index, play, s));
                }
                Err(e) => {
                    let _ = self.ev.send(Event::TrackFailed { index, error: format!("{e:#}") });
                    failed = true;
                    if self.shared.strict.load(Ordering::SeqCst) {
                        break;
                    }
                    index += 1;
                }
            }
            if self.superseded() {
                return Opened::Superseded;
            }
        }
        Opened::End { failed }
    }

    /// Hands a chunk to the output, waiting while its buffer is full. A queue edit waits its turn;
    /// any other command makes the chunk stale.
    fn send(&mut self, chunk: Chunk) -> Sent {
        let mut chunk = Some(chunk);
        loop {
            crossbeam_channel::select! {
                send(self.out, chunk.take().unwrap()) -> r => return if r.is_ok() { Sent::Yes } else { Sent::Gone },
                recv(self.cmd) -> c => match c {
                    Ok(c) => {
                        let edit = matches!(c, Cmd::Edit { .. });
                        self.held.push_back(c);
                        if !edit {
                            return Sent::Stale;
                        }
                    }
                    Err(_) => return Sent::Gone,
                },
            }
        }
    }

    /// Tells the output the queue ends after what it already has.
    fn end(&mut self, track: usize, format: Format, failed: bool) -> Sent {
        let chunk = Chunk { generation: self.generation, epoch: self.epoch, track, play: 0, first_frame: 0, format, duration: None, data: Vec::new(), last: true, failed, speed: 1.0, loudness: Default::default(), mixed: false };
        self.send(chunk)
    }
}

fn decode_thread(cmd: Receiver<Cmd>, out: Sender<Chunk>, recycle: Receiver<Vec<f32>>, ev: Sender<Event>, shared: Arc<Shared>) {
    let mut d = Decoder { cmd, held: VecDeque::new(), out, ev, shared: shared.clone(), generation: 0, epoch: 0, plays: 0, recent: HashMap::new() };
    let mut queue: Vec<PathBuf> = Vec::new();
    let mut current: Option<Playing> = None;
    // The entry the queue would go on with, once everything in it is decoded.
    let mut tail: Option<usize> = None;
    // The format last decoded.
    let mut format = Format { rate: 44_100, channels: 2 };
    // Crossfade: the next song, opened early, and how far the fade has gone (frames in all,
    // frames done, whether the outgoing song has more, its decoded frames not mixed yet). A song
    // the fade was ruled out for isn't tried again.
    let mut incoming: Option<Playing> = None;
    let mut fading: Option<Crossfade> = None;
    let mut no_fade: Option<u64> = None;
    // Speed: a stretcher for the playthrough being decoded, the source frame it started at, and
    // the frames it has produced. Any jump in the source starts a new one.
    let mut stretch: Option<(u64, Stretcher, u64, u64)> = None;
    let mut stretched: Vec<f32> = Vec::with_capacity(CHUNK_FRAMES * 8);

    loop {
        // Block for a command when there is nothing to decode; otherwise just poll.
        let next = if let Some(c) = d.held.pop_front() {
            Some(c)
        } else if current.is_none() {
            match d.cmd.recv() {
                Ok(c) => Some(c),
                Err(_) => return,
            }
        } else {
            match d.cmd.try_recv() {
                Ok(c) => Some(c),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => return,
            }
        };
        if let Some(c) = next {
            // Opened by this command: None leaves what is being decoded alone.
            let mut opened: Option<(usize, Opened)> = None;
            match c {
                Cmd::Quit => return,
                Cmd::Queue { paths, start, generation } => {
                    queue = paths;
                    d.generation = generation;
                    d.recent.clear();
                    opened = Some((start, d.open(&queue, start, false)));
                }
                Cmd::Edit { paths, from, ended } => {
                    d.epoch += 1;
                    let busy = current.as_ref().map(|c| c.0);
                    // The first entry after the one being heard that is already decoded (in part)
                    // and now is another song: what the output has of it is dropped.
                    let changed = busy.or(tail.filter(|_| !ended).and_then(|t| t.checked_sub(1))).and_then(|b| (from..=b).find(|&i| queue.get(i) != paths.get(i)));
                    let fade_changed = incoming.as_ref().is_some_and(|(i, _, _)| queue.get(*i) != paths.get(*i));
                    queue = paths;
                    let resume = match (busy, tail) {
                        _ if changed.is_some() => changed,
                        // All of it was decoded, but the end is not heard yet: go on with what was added.
                        (None, Some(t)) if !ended && t < queue.len() => Some(t),
                        _ => None,
                    };
                    if let Some(i) = resume {
                        d.shared.cancel(d.epoch, i);
                        opened = Some((i, d.open(&queue, i, false)));
                    } else if fade_changed {
                        // The song fading in is no longer next: let the current one play out.
                        incoming = None;
                        fading = None;
                        no_fade = current.as_ref().map(|c| c.1);
                    }
                    if ended && busy.is_none() {
                        tail = None;
                    }
                }
                Cmd::Jump { index, generation } => {
                    d.generation = generation;
                    opened = Some((index, d.open(&queue, index, false)));
                }
                Cmd::Seek { mut index, mut seconds, generation } => {
                    d.generation = generation;
                    // Several seeks in a row (a dragged slider): only the newest counts.
                    d.held.extend(d.cmd.try_iter());
                    while let Some(&Cmd::Seek { index: i, seconds: s, generation: g }) = d.held.front() {
                        (index, seconds, d.generation) = (i, s, g);
                        d.held.pop_front();
                    }
                    let at = match current.take() {
                        Some(c) if c.0 == index => Opened::Track(c),
                        _ => d.open(&queue, index, true),
                    };
                    opened = Some((index, match at {
                        Opened::Track((i, play, mut src)) => {
                            // Only in the track that was asked for: the next one starts at its start.
                            if i == index
                                && let Err(e) = src.seek(seconds)
                            {
                                log::warn!("seek failed: {e:#}");
                            }
                            Opened::Track((i, play, src))
                        }
                        other => other,
                    }));
                }
            }
            if let Some((index, o)) = opened {
                stretch = None;
                incoming = None;
                fading = None;
                no_fade = None;
                tail = None;
                current = None;
                match o {
                    Opened::Track(t) => current = Some(t),
                    Opened::Superseded => {}
                    Opened::End { failed } => {
                        if !failed {
                            tail = Some(index.min(queue.len()));
                        }
                        if let Sent::Gone = d.end(index, format, failed) {
                            return;
                        }
                    }
                }
            }
            continue;
        }

        let rate = f32::from_bits(shared.speed.load(Ordering::Relaxed)) as f64;
        let repeat = shared.repeat_one.load(Ordering::Relaxed);
        // Near the end of a song, open the next one and start fading.
        let fade_secs = f32::from_bits(shared.fade.secs.load(Ordering::Relaxed)) as f64;
        if fade_secs > 0.0
            && rate == 1.0
            && !repeat
            && incoming.is_none()
            && let Some((index, play, src)) = current.as_ref()
            && no_fade != Some(*play)
            && let Some(total) = src.frames
        {
            let fade_frames = (fade_secs * src.format.rate as f64) as u64;
            let left = total.saturating_sub(src.position);
            if left <= fade_frames {
                let index = *index;
                no_fade = Some(*play);
                let next = queue.get(index + 1);
                let same_folder = next.is_some_and(|n| n.parent() == queue[index].parent());
                if let Some(n) = next
                    && left > CHUNK_FRAMES as u64
                    && !(same_folder && shared.fade.keep_albums.load(Ordering::Relaxed))
                    && let Ok(b) = Source::open(n)
                    && b.format == src.format
                    && b.frames.is_none_or(|t| t > left * 2)
                {
                    d.plays += 1;
                    d.recent.insert(index + 1, d.plays);
                    incoming = Some((index + 1, d.plays, b));
                    fading = Some(Crossfade { total: left, done: 0, more: true, pending: Vec::new() });
                }
            }
        }
        if let (Some((_, _, a)), Some((bi, play, b)), Some(f)) = (current.as_mut(), incoming.as_mut(), fading.as_mut()) {
            // The fade: the incoming song sets the pace, the outgoing one is mixed under it.
            let ch = b.format.channels as usize;
            let mut data = recycle.try_recv().unwrap_or_else(|_| Vec::with_capacity(CHUNK_FRAMES * 8));
            data.clear();
            let first_frame = b.position;
            format = b.format;
            let (duration, loudness, track, play) = (b.duration(), b.loudness, *bi, *play);
            let mut failed = false;
            let more_b = match b.read(&mut data, CHUNK_FRAMES) {
                Ok(m) => m,
                Err(e) => {
                    let _ = d.ev.send(Event::TrackFailed { index: track, error: format!("{e:#}") });
                    failed = true;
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
                (current, incoming, fading) = (None, None, None);
                match d.open(&queue, track + 1, false) {
                    Opened::Track(t) => current = Some(t),
                    Opened::Superseded => continue,
                    Opened::End { failed: f } => {
                        failed |= f;
                        last = true;
                        tail = Some(track + 1);
                    }
                }
            } else if a_done {
                current = incoming.take();
                fading = None;
            }
            if data.is_empty() && !last {
                continue;
            }
            let chunk = Chunk { generation: d.generation, epoch: d.epoch, track, play, first_frame, format, duration, data, last, failed, speed: 1.0, loudness, mixed: true };
            if let Sent::Gone = d.send(chunk) {
                return;
            }
            continue;
        }

        let Some((index, play, src)) = current.as_mut() else { continue };
        let mut data = recycle.try_recv().unwrap_or_else(|_| Vec::with_capacity(CHUNK_FRAMES * 8));
        data.clear();
        let mut first_frame = src.position;
        format = src.format;
        let (duration, loudness, track, play) = (src.duration(), src.loudness, *index, *play);
        let mut failed = false;
        let more = match src.read(&mut data, CHUNK_FRAMES) {
            Ok(m) => m,
            Err(e) => {
                let _ = d.ev.send(Event::TrackFailed { index: track, error: format!("{e:#}") });
                failed = true;
                false
            }
        };
        // A repeated song that gives no sound would spin here.
        let silent = data.is_empty() && first_frame == 0;
        let mut chunk_speed = 1.0;
        if rate != 1.0 {
            if stretch.as_ref().is_none_or(|s| s.0 != play || s.1.speed() != rate) {
                stretch = Some((play, Stretcher::new(format.channels as usize, format.rate, rate), first_frame, 0));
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
            current = None;
            let stop = failed && shared.strict.load(Ordering::SeqCst);
            let after = if repeat && !failed && !silent { track } else { track + 1 };
            match if stop { Opened::End { failed: true } } else { d.open(&queue, after, false) } {
                Opened::Track(t) => current = Some(t),
                Opened::Superseded => continue,
                Opened::End { failed: f } => {
                    failed |= f;
                    last = true;
                    tail = (!stop).then_some(after);
                }
            }
        }
        if data.is_empty() && !last {
            continue;
        }
        let chunk = Chunk { generation: d.generation, epoch: d.epoch, track, play, first_frame, format, duration, data, last, failed, speed: chunk_speed, loudness, mixed: false };
        if let Sent::Gone = d.send(chunk) {
            return;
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
    let mut heard: Option<u64> = None;
    while let Ok(c) = chunks.recv() {
        // Like a device, hold still while paused.
        while shared.paused.load(Ordering::SeqCst) && !shared.quit.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(1));
        }
        if c.generation != shared.generation.load(Ordering::SeqCst) || shared.cancelled(&c) {
            let _ = recycle.try_send(c.data);
            continue;
        }
        let (ends, failed, generation) = (shared.ends(&c), c.failed, c.generation);
        if heard != Some(c.play) && !c.data.is_empty() {
            heard = Some(c.play);
            let _ = ev.send(Event::TrackChanged(c.track));
        }
        if !c.data.is_empty() {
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
        if ends {
            shared.ends.lock().unwrap().push_back(generation);
            shared.status.lock().unwrap().state = State::Stopped;
            let _ = ev.send(Event::QueueEnded { failed });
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
    pub fn cancelled(&self, c: &Chunk) -> bool {
        self.inner.cancelled(c)
    }
    pub fn ends(&self, c: &Chunk) -> bool {
        self.inner.ends(c)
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
    /// The queue of this generation is over. Call before sending `QueueEnded`.
    pub fn finish(&self, generation: u64) {
        self.inner.ends.lock().unwrap().push_back(generation);
        self.update(|st| {
            if self.generation() == generation {
                st.state = State::Stopped;
            }
        });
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
