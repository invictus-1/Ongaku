//! Speed without a pitch change: WSOLA (waveform-similarity overlap-add).
//!
//! Output is built from 25 ms Hann-windowed slices of the input, laid down every 12.5 ms. To play
//! at speed `s` the slices are taken `s` times further apart in the input. Each slice may shift up
//! to 10 ms from where it ideally sits, to the place whose waveform best continues the previous
//! slice, so the overlaps add up in phase and voices don't warble. Good for speech, which is
//! what audiobooks are; music at 1× never comes here.

/// Streams interleaved audio through at `speed`.
pub struct Stretcher {
    ch: usize,
    speed: f64,
    /// Slice length and output hop, in frames.
    n: usize,
    hop: usize,
    /// How far a slice may move from its ideal place.
    delta: usize,
    window: Vec<f32>,
    /// Input not yet consumed (interleaved); `base` is the stream frame of its first frame.
    input: Vec<f32>,
    base: u64,
    /// Input frames received since the start, and where the next slice ideally starts.
    received: u64,
    ideal: f64,
    /// Where the previous slice started, if there was one.
    prev: Option<u64>,
    /// Output frames handed out so far.
    produced: u64,
    /// Overlap-add accumulator, `n` frames.
    acc: Vec<f32>,
    /// Mono copies for the similarity search, reused.
    a: Vec<f32>,
    b: Vec<f32>,
}

impl Stretcher {
    pub fn new(channels: usize, rate: u32, speed: f64) -> Self {
        let ch = channels.max(1);
        let n = ((rate as f64 * 0.025) as usize).max(64) & !1;
        let hop = n / 2;
        let delta = (rate as f64 * 0.010) as usize;
        // Periodic Hann: windows half a length apart add up to exactly one.
        let window = (0..n).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()).collect();
        Self {
            ch,
            speed: speed.clamp(0.25, 4.0),
            n,
            hop,
            delta,
            window,
            input: Vec::new(),
            base: 0,
            received: 0,
            ideal: 0.0,
            prev: None,
            produced: 0,
            acc: vec![0.0; n * ch],
            a: Vec::new(),
            b: Vec::new(),
        }
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// Feeds input and appends whatever output is ready.
    pub fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        self.input.extend_from_slice(input);
        self.received += (input.len() / self.ch) as u64;
        while self.step(out) {}
    }

    /// The input has ended: plays out everything still held.
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        let end = self.received;
        // Silence after the end lets the last slices be taken whole.
        let pad = (2 * self.n + 2 * self.delta) * self.ch;
        self.input.extend(std::iter::repeat_n(0.0, pad));
        while self.ideal < end as f64 {
            if !self.step(out) {
                break;
            }
        }
        // The tail of the last slice, then exactly as much as the input lasts at this speed, so
        // the next track starts where the book says it does.
        out.extend_from_slice(&self.acc[..(self.n - self.hop) * self.ch]);
        self.produced += (self.n - self.hop) as u64;
        self.acc.iter_mut().for_each(|s| *s = 0.0);
        let target = (end as f64 / self.speed).round() as u64;
        if self.produced > target {
            let cut = ((self.produced - target) as usize * self.ch).min(out.len());
            out.truncate(out.len() - cut);
            self.produced = target;
        }
    }

    /// Lays down one slice if enough input is here. Returns false when it needs more.
    fn step(&mut self, out: &mut Vec<f32>) -> bool {
        let (n, ch, delta) = (self.n, self.ch, self.delta as i64);
        let have_end = self.base + (self.input.len() / ch) as u64;
        let ideal = self.ideal.round() as i64;
        // The search may look `delta` past the ideal place, and compares against what naturally
        // follows the previous slice: both need a whole slice of input.
        let reach = (ideal + delta).max(self.prev.map_or(0, |p| (p + self.hop as u64) as i64));
        if reach as u64 + n as u64 > have_end {
            return false;
        }
        let start = match self.prev {
            None => ideal.max(0) as u64,
            Some(prev) => {
                // The input that would naturally follow the previous slice, compared against each
                // candidate on a mono, every-other-sample copy.
                let natural = prev + self.hop as u64;
                let lo = (ideal - delta).max(self.base as i64) as u64;
                let hi = (ideal + delta) as u64;
                self.mono(natural, n, true);
                self.mono(lo, (hi - lo) as usize + n, false);
                let mut best = (f32::MIN, ideal.max(lo as i64) as u64);
                let mut cand = lo;
                while cand <= hi {
                    let off = (cand - lo) as usize;
                    let mut dot = 0.0f32;
                    let mut i = 0;
                    while i < n {
                        dot += self.a[i] * self.b[off + i];
                        i += 2;
                    }
                    if dot > best.0 {
                        best = (dot, cand);
                    }
                    cand += 2;
                }
                best.1
            }
        };
        // Window the slice into the accumulator, hand out one hop, slide.
        let at = ((start - self.base) as usize) * ch;
        for i in 0..n {
            let w = self.window[i];
            for c in 0..ch {
                self.acc[i * ch + c] += w * self.input[at + i * ch + c];
            }
        }
        out.extend_from_slice(&self.acc[..self.hop * ch]);
        self.produced += self.hop as u64;
        self.acc.copy_within(self.hop * ch.., 0);
        let tail = self.acc.len() - self.hop * ch;
        self.acc[tail..].iter_mut().for_each(|s| *s = 0.0);
        self.prev = Some(start);
        self.ideal += self.hop as f64 * self.speed;
        // Drop input nothing will look at again.
        let keep_from = ((self.ideal as i64 - delta).max(0) as u64).min(start + self.hop as u64);
        if keep_from > self.base {
            let drop = ((keep_from - self.base) as usize).min(self.input.len() / ch);
            self.input.drain(..drop * ch);
            self.base += drop as u64;
        }
        true
    }

    /// Mono copy of `frames` frames from stream frame `from` into `a` (or `b`).
    fn mono(&mut self, from: u64, frames: usize, into_a: bool) {
        let ch = self.ch;
        let at = (from - self.base) as usize;
        let buf = if into_a { &mut self.a } else { &mut self.b };
        buf.clear();
        let k = 1.0 / ch as f32;
        for f in 0..frames {
            let i = (at + f) * ch;
            buf.push(self.input[i..i + ch].iter().sum::<f32>() * k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, secs: f32, rate: u32) -> Vec<f32> {
        let n = (secs * rate as f32) as usize;
        (0..n).flat_map(|i| {
            let s = (std::f32::consts::TAU * freq * i as f32 / rate as f32).sin() * 0.5;
            [s, s]
        }).collect()
    }

    /// Crossings of zero going up, per second: the pitch of a sine.
    fn pitch(x: &[f32], rate: u32) -> f32 {
        let mono: Vec<f32> = x.chunks_exact(2).map(|f| f[0]).collect();
        let ups = mono.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        ups as f32 / (mono.len() as f32 / rate as f32)
    }

    fn run(speed: f64, input: &[f32], rate: u32) -> Vec<f32> {
        let mut s = Stretcher::new(2, rate, speed);
        let mut out = Vec::new();
        for part in input.chunks(2048 * 2) {
            s.push(part, &mut out);
        }
        s.finish(&mut out);
        out
    }

    #[test]
    fn faster_is_shorter_at_the_same_pitch() {
        let rate = 44_100;
        let input = sine(440.0, 4.0, rate);
        for speed in [0.8, 1.25, 1.5, 2.0] {
            let out = run(speed, &input, rate);
            let secs = out.len() as f64 / 2.0 / rate as f64;
            assert!((secs - 4.0 / speed).abs() < 0.06, "{speed}×: {secs:.3} s");
            // The middle, away from the fade in and out.
            let mid = &out[out.len() / 4 & !1..out.len() * 3 / 4 & !1];
            let p = pitch(mid, rate);
            assert!((p - 440.0).abs() < 4.0, "{speed}×: {p:.1} Hz");
        }
    }

    #[test]
    fn a_steady_tone_stays_steady() {
        // In phase overlaps: the level in the middle neither dips nor swells.
        let rate = 48_000;
        let out = run(1.5, &sine(220.0, 3.0, rate), rate);
        let mono: Vec<f32> = out.chunks_exact(2).map(|f| f[0]).collect();
        let win = rate as usize / 20;
        let levels: Vec<f32> = mono[rate as usize / 4..mono.len() - rate as usize / 4]
            .chunks(win)
            .filter(|c| c.len() == win)
            .map(|c| (c.iter().map(|s| s * s).sum::<f32>() / win as f32).sqrt())
            .collect();
        let (lo, hi) = levels.iter().fold((f32::MAX, 0.0f32), |(a, b), &l| (a.min(l), b.max(l)));
        assert!(hi / lo < 1.08, "level from {lo:.3} to {hi:.3}");
    }
}
