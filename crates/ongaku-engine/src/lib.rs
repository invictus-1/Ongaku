//! Ongaku's audio engine.
//!
//! - [`Source`] opens one file and decodes it to interleaved `f32`.
//! - [`Player`] plays a queue: a decoder thread reads ahead across tracks (gapless), and an output
//!   thread drives WASAPI. Seek, jump, pause, volume and status are cheap calls from any thread.

mod dsp;
mod output;
mod player;
mod source;
mod stretch;

pub use dsp::{Dsp, EQ_FREQS, EQ_RANGE, Loudness, ReplayGain};
pub use output::{OutputDevice, output_devices};
pub use player::{Backend, Event, MAX_VOLUME, OutputConfig, OutputInfo, Player, State, Status};
pub use source::{Format, Source};

/// File extensions the engine reads.
pub const EXTENSIONS: &[&str] = &["flac", "mp3", "m4a", "m4b", "mp4", "aac", "alac", "wav", "aif", "aiff", "ogg", "oga", "opus", "caf", "mka", "webm"];

/// True if `path` has an extension the engine reads.
pub fn is_audio(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}
