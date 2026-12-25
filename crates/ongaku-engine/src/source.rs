//! One open audio file: demuxer + decoder, producing interleaved f32 at the file's own rate.

use ongaku_words::{fill, tr};
use std::fs::File;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase};

/// Sample format of a decoded stream. Consecutive tracks with the same format play gaplessly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub rate: u32,
    pub channels: u16,
}

pub struct Source {
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    pub format: Format,
    /// Length in frames, when the container knows it.
    pub frames: Option<u64>,
    /// Frame index of the next frame `read` returns.
    pub position: u64,
    /// Frames still to drop after an accurate seek landed early.
    skip: u64,
    /// ReplayGain tags.
    pub loudness: crate::dsp::Loudness,
    scratch: Vec<f32>,
}

/// A crafted or damaged file can make a decoder panic. That fails this one file, not the player.
fn guarded<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    ongaku_problems::caught(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err(anyhow!(tr("the file is damaged"))))
}

/// Symphonia's decoders, and libopus for Opus.
fn codecs() -> &'static CodecRegistry {
    static CODECS: std::sync::OnceLock<CodecRegistry> = std::sync::OnceLock::new();
    CODECS.get_or_init(|| {
        let mut r = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut r);
        r.register_audio_decoder::<symphonia_adapter_libopus::OpusDecoder>();
        r
    })
}

impl Source {
    pub fn open(path: &Path) -> Result<Self> {
        guarded(|| Self::open_file(path))
    }

    /// Appends decoded samples to `out` until at least `min_frames` were added or the track ends.
    /// Returns `false` once the track has no more audio.
    pub fn read(&mut self, out: &mut Vec<f32>, min_frames: usize) -> Result<bool> {
        let start = out.len();
        let more = guarded(|| self.read_frames(out, min_frames));
        // Whole frames only, and nothing a filter could choke on (float files can hold anything).
        out.truncate(start + (out.len() - start) / self.format.channels as usize * self.format.channels as usize);
        for s in &mut out[start..] {
            *s = if s.is_finite() { s.clamp(-16.0, 16.0) } else { 0.0 };
        }
        more
    }

    /// Sample-accurate seek. Returns the frame position reached.
    pub fn seek(&mut self, seconds: f64) -> Result<u64> {
        guarded(|| self.seek_frames(seconds))
    }

    fn open_file(path: &Path) -> Result<Self> {
        let file = File::open(path).with_context(|| fill("can't open {file}", &[("file", &path.display())]))?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let mut reader = symphonia::default::get_probe()
            .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
            .with_context(|| fill("unsupported format: {file}", &[("file", &path.display())]))?;
        let track = reader.default_track(TrackType::Audio).ok_or_else(|| anyhow!(tr("no audio track")))?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or_else(|| anyhow!(tr("no audio codec parameters")))?;
        let rate = params.sample_rate.ok_or_else(|| anyhow!(tr("unknown sample rate")))?;
        let channels = params.channels.as_ref().map(|c| c.count()).unwrap_or(2) as u16;
        // No device opens for a header that says 0 Hz, 4 GHz or no channels: that would stall the output.
        if !(4_000..=768_000).contains(&rate) || !(1..=32).contains(&channels) {
            return Err(anyhow!(fill("the file says it has {rate} Hz and {channels} channels", &[("rate", &rate), ("channels", &channels)])));
        }
        let decoder = codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .context(tr("unsupported codec"))?;
        let (track_id, time_base, frames) = (track.id, track.time_base, track.num_frames);
        let loudness = crate::dsp::Loudness::read(reader.as_mut());
        Ok(Self {
            reader,
            decoder,
            track_id,
            time_base,
            format: Format { rate, channels },
            frames,
            position: 0,
            skip: 0,
            loudness,
            scratch: Vec::new(),
        })
    }

    pub fn duration(&self) -> Option<f64> {
        self.frames.map(|f| f as f64 / self.format.rate as f64)
    }

    fn read_frames(&mut self, out: &mut Vec<f32>, min_frames: usize) -> Result<bool> {
        let ch = self.format.channels as usize;
        let start = out.len();
        while (out.len() - start) / ch < min_frames {
            let packet = match self.reader.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => return Ok(false),
                Err(SymError::ResetRequired) => {
                    // A chained stream changed parameters; rebuild the decoder from the new track.
                    self.decoder.reset();
                    continue;
                }
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(false),
                Err(e) => return Err(e.into()),
            };
            if packet.track_id != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(buf) => {
                    if buf.frames() == 0 {
                        continue;
                    }
                    let bch = buf.spec().channels().count();
                    self.scratch.resize(buf.samples_interleaved(), 0.0);
                    buf.copy_to_slice_interleaved(&mut self.scratch[..]);
                    let mut frames = &self.scratch[..];
                    if self.skip > 0 {
                        let drop = (self.skip as usize).min(frames.len() / bch);
                        frames = &frames[drop * bch..];
                        self.skip -= drop as u64;
                    }
                    if bch == ch {
                        out.extend_from_slice(frames);
                    } else {
                        // Channel count changed mid-stream (rare): fold or spread to the stream's count.
                        for f in frames.chunks_exact(bch) {
                            for c in 0..ch {
                                out.push(f[c.min(bch - 1)]);
                            }
                        }
                    }
                    self.position += (frames.len() / bch) as u64;
                }
                Err(SymError::DecodeError(e)) => log::warn!("skipping a damaged packet: {e}"),
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(false),
                Err(e) => return Err(e.into()),
            }
        }
        Ok(true)
    }

    fn seek_frames(&mut self, seconds: f64) -> Result<u64> {
        let seconds = seconds.max(0.0);
        let time = Time::try_from_secs_f64(seconds).ok_or_else(|| anyhow!(tr("bad seek time")))?;
        let seeked = self.reader.seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(self.track_id) })?;
        self.decoder.reset();
        let to_frames = |ts: symphonia::core::units::Timestamp| -> u64 {
            match self.time_base.and_then(|tb| tb.calc_time(ts)) {
                Some(t) => (t.as_secs_f64() * self.format.rate as f64).round().max(0.0) as u64,
                None => ts.get().max(0) as u64,
            }
        };
        // Our own rounding of the target, so 1.999 s lands on the nearest frame, not the one below.
        let required = (seconds * self.format.rate as f64).round() as u64;
        let required = match self.frames {
            Some(n) => required.min(n),
            None => required.max(to_frames(seeked.required_ts)),
        };
        let actual = to_frames(seeked.actual_ts);
        self.skip = required.saturating_sub(actual);
        self.position = required;
        Ok(required)
    }
}
