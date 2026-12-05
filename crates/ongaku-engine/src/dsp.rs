//! The equalizer and ReplayGain. Both are applied in the output thread as samples are written, so
//! a change is heard at once, and both step aside completely when they would change nothing:
//! with the equalizer off, no ReplayGain and the volume at 100%, the output stays bit-perfect.

use symphonia::core::formats::FormatReader;
use symphonia::core::meta::{RawValue, StandardTag, Tag};

/// The equalizer's ten bands, in Hz.
pub const EQ_FREQS: [f32; 10] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
/// The most a band can cut or boost, in dB.
pub const EQ_RANGE: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ReplayGain {
    #[default]
    Off,
    /// Every track at the same loudness.
    Track,
    /// Albums keep their own dynamics: quiet songs stay quiet.
    Album,
}

/// What the output does to the sound besides the volume.
#[derive(Clone, Debug, PartialEq)]
pub struct Dsp {
    pub eq: bool,
    /// Gain per band of [`EQ_FREQS`], in dB.
    pub bands: [f32; 10],
    pub replay_gain: ReplayGain,
    /// Added to the ReplayGain of tagged tracks, in dB.
    pub preamp: f32,
}

impl Default for Dsp {
    fn default() -> Self {
        Self { eq: false, bands: [0.0; 10], replay_gain: ReplayGain::Off, preamp: 0.0 }
    }
}

impl Dsp {
    /// True when the equalizer would change the sound.
    pub fn eq_active(&self) -> bool {
        self.eq && self.bands.iter().any(|b| b.abs() > 0.01)
    }
}

/// A track's ReplayGain tags.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Loudness {
    pub track_gain: Option<f32>,
    pub track_peak: Option<f32>,
    pub album_gain: Option<f32>,
    pub album_peak: Option<f32>,
}

fn db(v: f32) -> f32 {
    10f32.powf(v / 20.0)
}

impl Loudness {
    /// The gain to apply in `mode`: 1 for an untagged track, and never so much that the tagged
    /// peak clips.
    pub fn factor(&self, mode: ReplayGain, preamp: f32) -> f32 {
        let (gain, peak) = match mode {
            ReplayGain::Off => return 1.0,
            ReplayGain::Track => (self.track_gain.or(self.album_gain), self.track_peak.or(self.album_peak)),
            ReplayGain::Album => (self.album_gain.or(self.track_gain), self.album_peak.or(self.track_peak)),
        };
        let Some(gain) = gain else { return 1.0 };
        // A tag can say anything ("800 dB", NaN): kept to what a real album could need.
        let k = db((gain + preamp).clamp(-60.0, 30.0));
        let k = match peak.filter(|p| p.is_finite() && *p > 0.0) {
            Some(p) => k.min(1.0 / p),
            None => k,
        };
        if k.is_finite() { k } else { 1.0 }
    }

    /// Reads the tags from every metadata revision the reader has (ID3, Vorbis comments, MP4,
    /// APE), container-wide and per track.
    pub(crate) fn read(reader: &mut dyn FormatReader) -> Self {
        let mut l = Loudness::default();
        let mut meta = reader.metadata();
        loop {
            if let Some(rev) = meta.current() {
                for tag in rev.media.tags.iter().chain(rev.per_track.iter().flat_map(|t| t.metadata.tags.iter())) {
                    l.take(tag);
                }
            }
            if meta.pop().is_none() {
                break;
            }
        }
        l
    }

    fn take(&mut self, tag: &Tag) {
        let number = |v: &RawValue| -> Option<f32> {
            let s = match v {
                RawValue::Float(f) => return Some(*f as f32).filter(|f| f.is_finite()),
                RawValue::String(s) => s.to_string(),
                RawValue::StringList(l) => l.first()?.clone(),
                _ => return None,
            };
            parse_number(&s)
        };
        let slot = match &tag.std {
            Some(StandardTag::ReplayGainTrackGain(_)) => &mut self.track_gain,
            Some(StandardTag::ReplayGainTrackPeak(_)) => &mut self.track_peak,
            Some(StandardTag::ReplayGainAlbumGain(_)) => &mut self.album_gain,
            Some(StandardTag::ReplayGainAlbumPeak(_)) => &mut self.album_peak,
            _ => {
                // Some formats leave them as raw keys (ID3 TXXX, MP4 freeform atoms).
                let key = tag.raw.key.to_ascii_lowercase();
                let key = key.rsplit([':', '/']).next().unwrap_or(&key).to_string();
                match key.as_str() {
                    "replaygain_track_gain" => &mut self.track_gain,
                    "replaygain_track_peak" => &mut self.track_peak,
                    "replaygain_album_gain" => &mut self.album_gain,
                    "replaygain_album_peak" => &mut self.album_peak,
                    _ => return,
                }
            }
        };
        if slot.is_none() {
            *slot = number(&tag.raw.value);
        }
    }
}

/// "-6.54 dB" → -6.54.
fn parse_number(s: &str) -> Option<f32> {
    let s = s.trim();
    let end = s.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+')).unwrap_or(s.len());
    s[..end].parse().ok().filter(|v: &f32| v.is_finite())
}

/// One second-order section (RBJ cookbook), run in transposed direct form II in f64 so the low
/// bands stay quiet at high sample rates.
#[derive(Clone, Copy, Debug)]
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

enum Shape {
    LowShelf,
    Peak,
    HighShelf,
}

impl Biquad {
    fn new(shape: Shape, freq: f32, gain_db: f32, rate: u32) -> Self {
        let rate = rate as f64;
        let f = (freq as f64).min(rate * 0.45);
        let a = 10f64.powf(gain_db as f64 / 40.0);
        let w = std::f64::consts::TAU * f / rate;
        let (sin, cos) = w.sin_cos();
        let (b0, b1, b2, a0, a1, a2) = match shape {
            Shape::Peak => {
                // About an octave wide: neighbouring bands overlap smoothly.
                let alpha = sin / (2.0 * 1.41);
                (1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a)
            }
            Shape::LowShelf | Shape::HighShelf => {
                // Shelf slope 1.
                let alpha = sin / 2.0 * 2f64.sqrt();
                let k = 2.0 * a.sqrt() * alpha;
                let sign = if matches!(shape, Shape::LowShelf) { -1.0 } else { 1.0 };
                // Low shelf and high shelf differ by the sign of the cosine terms.
                let (p, m) = (a + 1.0, a - 1.0);
                (
                    a * (p + sign * m * cos + k),
                    -2.0 * sign * a * (m + sign * p * cos),
                    a * (p + sign * m * cos - k),
                    p - sign * m * cos + k,
                    2.0 * sign * (m - sign * p * cos),
                    p - sign * m * cos - k,
                )
            }
        };
        Self { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0 }
    }

    #[inline]
    fn run(&self, x: f64, z: &mut [f64; 2]) -> f64 {
        let y = self.b0 * x + z[0];
        z[0] = self.b1 * x - self.a1 * y + z[1];
        z[1] = self.b2 * x - self.a2 * y;
        y
    }
}

/// The ten-band equalizer for one stream format.
pub(crate) struct Equalizer {
    filters: Vec<Biquad>,
    /// Filter state, band-major: `state[band * channels + channel]`.
    state: Vec<[f64; 2]>,
    channels: usize,
    /// Headroom so a boost doesn't clip: minus the largest boost.
    pre: f64,
}

impl Equalizer {
    pub(crate) fn new(bands: &[f32; 10], rate: u32, channels: usize) -> Self {
        let mut filters = Vec::new();
        for (i, (&f, &g)) in EQ_FREQS.iter().zip(bands).enumerate() {
            let g = g.clamp(-EQ_RANGE, EQ_RANGE);
            if g.abs() < 0.01 {
                continue;
            }
            let shape = match i {
                0 => Shape::LowShelf,
                9 => Shape::HighShelf,
                _ => Shape::Peak,
            };
            filters.push(Biquad::new(shape, f, g, rate));
        }
        let boost = bands.iter().fold(0f32, |m, &g| m.max(g.min(EQ_RANGE)));
        let state = vec![[0.0; 2]; filters.len() * channels];
        Self { filters, state, channels, pre: 10f64.powf(-boost as f64 / 20.0) }
    }

    pub(crate) fn reset(&mut self) {
        self.state.iter_mut().for_each(|z| *z = [0.0; 2]);
    }

    /// Filters one interleaved frame in place.
    #[inline]
    pub(crate) fn frame(&mut self, frame: &mut [f32]) {
        for (c, s) in frame.iter_mut().enumerate().take(self.channels) {
            let mut x = *s as f64 * self.pre;
            for (b, f) in self.filters.iter().enumerate() {
                x = f.run(x, &mut self.state[b * self.channels + c]);
            }
            *s = x as f32;
        }
    }
}

/// A peak limiter for when the sound is turned up past full scale (volume boost, ReplayGain,
/// the equalizer, two songs crossfading): any frame that would go over the ceiling is turned
/// down to it at once, and the gain recovers over about 150 ms. Below the ceiling it does nothing.
pub(crate) struct Limiter {
    env: f32,
    release: f32,
}

/// The limiter's ceiling, a little under full scale.
pub(crate) const CEILING: f32 = 0.97;

impl Limiter {
    pub(crate) fn new(rate: u32) -> Self {
        Self { env: 0.0, release: (-1.0 / (0.15 * rate as f32)).exp() }
    }

    /// Limits one interleaved frame in place.
    pub(crate) fn frame(&mut self, frame: &mut [f32]) {
        let peak = frame.iter().fold(0f32, |m, s| m.max(s.abs()));
        self.env = peak.max(self.env * self.release);
        if self.env > CEILING {
            let k = CEILING / self.env;
            for s in frame {
                *s *= k;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limiter_keeps_peaks_under_the_ceiling_and_leaves_quiet_sound_alone() {
        let rate = 48_000;
        let mut l = Limiter::new(rate);
        let mut quiet = [0.5f32, -0.4];
        l.frame(&mut quiet);
        assert_eq!(quiet, [0.5, -0.4]);
        // A sine boosted well past full scale.
        let mut max = 0f32;
        for i in 0..rate as usize {
            let s = (std::f32::consts::TAU * 440.0 * i as f32 / rate as f32).sin() * 1.8;
            let mut f = [s, -s];
            l.frame(&mut f);
            max = max.max(f[0].abs()).max(f[1].abs());
        }
        assert!(max <= CEILING + 1e-6, "peak {max}");
        assert!(max > 0.9, "turned down too far: {max}");
        // After a second of quiet, it lets go again.
        for _ in 0..rate {
            l.frame(&mut [0.0, 0.0]);
        }
        let mut f = [0.6f32, 0.6];
        l.frame(&mut f);
        assert_eq!(f, [0.6, 0.6]);
    }

    /// The level of a sine at `freq` after the equalizer, in dB.
    fn response(bands: &[f32; 10], freq: f32) -> f32 {
        let rate = 48_000;
        let mut eq = Equalizer::new(bands, rate, 1);
        let mut peak = 0f32;
        for i in 0..rate as usize {
            let mut s = [(std::f32::consts::TAU * freq * i as f32 / rate as f32).sin() * 0.25];
            eq.frame(&mut s);
            if i > rate as usize / 2 {
                peak = peak.max(s[0].abs());
            }
        }
        20.0 * (peak / 0.25).log10()
    }

    #[test]
    fn bands_cut_and_boost_where_they_should() {
        let mut bands = [0.0; 10];
        bands[5] = -12.0; // 1 kHz
        let at = response(&bands, 1000.0);
        assert!((at + 12.0).abs() < 0.6, "1 kHz cut by {at:.2} dB");
        let far = response(&bands, 100.0);
        assert!(far.abs() < 0.6, "100 Hz moved {far:.2} dB");

        let mut bands = [0.0; 10];
        bands[0] = 6.0; // the low shelf
        // Boosts come with headroom: the boosted band lands at 0 dB, the rest 6 dB down.
        assert!(response(&bands, 10.0).abs() < 1.0);
        assert!((response(&bands, 4000.0) + 6.0).abs() < 0.6);
    }

    #[test]
    fn replaygain_respects_the_peak() {
        let l = Loudness { track_gain: Some(-6.0), track_peak: Some(0.5), album_gain: Some(3.0), album_peak: Some(0.9) };
        assert!((l.factor(ReplayGain::Track, 0.0) - db(-6.0)).abs() < 1e-4);
        // +3 dB would push a 0.9 peak past full scale.
        assert!((l.factor(ReplayGain::Album, 0.0) - 1.0 / 0.9).abs() < 1e-4);
        assert_eq!(l.factor(ReplayGain::Off, 0.0), 1.0);
        assert_eq!(Loudness::default().factor(ReplayGain::Track, 0.0), 1.0);
        assert_eq!(parse_number("-6.54 dB"), Some(-6.54));
        assert_eq!(parse_number(" +1.20dB"), Some(1.2));
        assert_eq!(parse_number("0.988525"), Some(0.988525));
    }
}
