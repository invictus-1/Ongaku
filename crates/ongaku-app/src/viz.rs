//! The spectrum visualizer and the waveform behind the seek bar.
//!
//! The spectrum reads what is audible now from the engine's tap, runs a 2048-point FFT and
//! groups it into log-spaced bands; each theme draws them its own way (Spectrum in bundle.src.js).
//! The waveform is the whole track's peaks, decoded once on a worker thread when a track starts.

use std::path::PathBuf;

use crossbeam_channel::{Receiver, Sender};
use egui::{Color32, CornerRadius, Mesh, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

use crate::theme::{Theme, Viz, alpha};

const N: usize = 2048;

/// A small radix-2 FFT, enough for one 2048-point transform per frame.
struct Fft {
    cos: Vec<f32>,
    sin: Vec<f32>,
    rev: Vec<usize>,
    window: Vec<f32>,
}

impl Fft {
    fn new(n: usize) -> Self {
        let bits = n.trailing_zeros();
        let rev = (0..n).map(|i| i.reverse_bits() >> (usize::BITS - bits)).collect();
        let cos = (0..n / 2).map(|i| (std::f32::consts::TAU * i as f32 / n as f32).cos()).collect();
        let sin = (0..n / 2).map(|i| -(std::f32::consts::TAU * i as f32 / n as f32).sin()).collect();
        let window = (0..n).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (n - 1) as f32).cos()).collect();
        Self { cos, sin, rev, window }
    }

    /// Magnitudes of the first n/2 bins of the windowed signal.
    fn magnitudes(&self, input: &[f32], out: &mut Vec<f32>) {
        let n = input.len();
        let mut re: Vec<f32> = (0..n).map(|i| input[self.rev[i]] * self.window[self.rev[i]]).collect();
        let mut im = vec![0f32; n];
        let mut len = 2;
        while len <= n {
            let step = n / len;
            for start in (0..n).step_by(len) {
                for k in 0..len / 2 {
                    let (wr, wi) = (self.cos[k * step], self.sin[k * step]);
                    let (a, b) = (start + k, start + k + len / 2);
                    let (tr, ti) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            len *= 2;
        }
        out.clear();
        out.extend((0..n / 2).map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt()));
    }
}

pub struct Spectrum {
    fft: Fft,
    samples: Vec<f32>,
    mags: Vec<f32>,
    pub levels: Vec<f32>,
    pub peaks: Vec<f32>,
}

impl Spectrum {
    pub fn new(bands: usize) -> Self {
        Self { fft: Fft::new(N), samples: Vec::new(), mags: Vec::new(), levels: vec![0.0; bands], peaks: vec![0.0; bands] }
    }

    /// Reads the audible audio and moves the bars towards it. `dt` is seconds since last frame.
    pub fn update(&mut self, player: &ongaku_engine::Player, playing: bool, dt: f32) {
        let n = self.levels.len();
        let mut targets = vec![0.03f32; n];
        if playing {
            let rate = player.recent_audio(&mut self.samples, N) as f32;
            self.fft.magnitudes(&self.samples, &mut self.mags);
            // Bands from 40 Hz to 16 kHz, log spaced.
            let (lo, hi) = (40f32, 16_000f32.min(rate / 2.0));
            let bin_hz = rate / N as f32;
            for (i, t) in targets.iter_mut().enumerate() {
                let f0 = lo * (hi / lo).powf(i as f32 / n as f32);
                let f1 = lo * (hi / lo).powf((i + 1) as f32 / n as f32);
                let (b0, b1) = (((f0 / bin_hz) as usize).max(1), ((f1 / bin_hz).ceil() as usize).max(2));
                let b1 = b1.min(self.mags.len()).max(b0 + 1);
                let m = self.mags[b0.min(self.mags.len() - 1)..b1].iter().fold(0f32, |a, &b| a.max(b));
                // Full scale sine in the Hann window peaks at N/4; tilt up the highs a little.
                let db = 20.0 * (m / (N as f32 / 4.0)).max(1e-6).log10() + 3.0 * (i as f32 / n as f32) * 4.0;
                *t = ((db + 62.0) / 58.0).clamp(0.02, 1.0);
            }
        }
        // Rise fast, fall slower, framerate independent (the design's 0.45 / 0.12 per 60 Hz frame).
        let rise = 1.0 - (1.0f32 - 0.45).powf(dt * 60.0);
        let fall = 1.0 - (1.0f32 - 0.12).powf(dt * 60.0);
        for i in 0..n {
            let g = targets[i];
            let l = &mut self.levels[i];
            *l += (g - *l) * if g > *l { rise } else { fall };
            self.peaks[i] = (self.peaks[i] - 0.012 * dt * 60.0).max(*l);
        }
    }

    /// True while bars are still settling after the music stopped.
    pub fn settling(&self) -> bool {
        self.levels.iter().any(|&l| l > 0.035) || self.peaks.iter().zip(&self.levels).any(|(p, l)| p - l > 0.01)
    }

    pub fn paint(&self, painter: &Painter, rect: Rect, t: &Theme) {
        let p = t.p;
        let n = self.levels.len();
        let (w, h) = (rect.width(), rect.height());
        let lv = &self.levels;
        let grad = |f: f32| -> Color32 {
            if f < 0.62 {
                p.viz_low
            } else if f < 0.82 {
                crate::theme::lerp_color(p.viz_low, p.viz_mid, (f - 0.62) / 0.2)
            } else {
                crate::theme::lerp_color(p.viz_mid, p.viz_peak, (f - 0.82) / 0.18)
            }
        };
        match t.c.viz {
            Viz::Off => {}
            Viz::Line => {
                let pts: Vec<Pos2> = (0..n).map(|i| pos2(rect.left() + i as f32 * w / (n - 1) as f32, rect.bottom() - lv[i] * (h - 4.0) - 2.0)).collect();
                let smooth = smooth_line(&pts);
                let mut fill = Mesh::default();
                for (i, q) in smooth.iter().enumerate() {
                    fill.colored_vertex(*q, alpha(p.viz_low, 0.14));
                    fill.colored_vertex(pos2(q.x, rect.bottom()), alpha(p.viz_low, 0.14));
                    if i > 0 {
                        let b = (i as u32 - 1) * 2;
                        fill.add_triangle(b, b + 1, b + 2);
                        fill.add_triangle(b + 1, b + 3, b + 2);
                    }
                }
                painter.add(Shape::mesh(fill));
                painter.add(Shape::line(smooth, Stroke::new(2.0, p.viz_low)));
            }
            Viz::Rain => {
                let bw = ((w - (n - 1) as f32) / n as f32).max(1.0);
                for i in 0..n {
                    let x = rect.left() + i as f32 * (bw + 1.0);
                    let f = i as f32 / (n - 1) as f32;
                    let c = if f < 0.5 { crate::theme::lerp_color(p.accent, p.viz_mid, f * 2.0) } else { crate::theme::lerp_color(p.viz_mid, p.book, f * 2.0 - 1.0) };
                    let bh = (lv[i] * (h - 4.0)).max(1.0);
                    if t.c.glow.is_some() {
                        painter.rect_filled(Rect::from_min_size(pos2(x - 2.0, rect.bottom() - bh - 2.0), vec2(bw + 4.0, bh + 2.0)), 0.0, alpha(c, 0.12));
                    }
                    painter.rect_filled(Rect::from_min_size(pos2(x, rect.bottom() - bh), vec2(bw, bh)), 0.0, c);
                    let py = rect.bottom() - self.peaks[i] * (h - 4.0) - 3.0;
                    painter.rect_filled(Rect::from_min_size(pos2(x, py), vec2(bw, 1.5)), 0.0, alpha(c, 0.85));
                }
            }
            Viz::Mirror => {
                let gap = 2.0;
                let bw = (w - gap * (n - 1) as f32) / n as f32;
                let mid = rect.center().y;
                for i in 0..n {
                    let x = rect.left() + i as f32 * (bw + gap);
                    let bh = (lv[i] * (h / 2.0 - 2.0)).max(1.0);
                    let r = Rect::from_min_max(pos2(x, mid - bh), pos2(x + bw, mid + bh));
                    if t.c.glow.is_some() {
                        painter.rect_filled(r.expand(3.0), 2.0, alpha(p.viz_low, 0.1));
                    }
                    // Peak colour at the tips, low in the middle.
                    let mut m = Mesh::default();
                    let tip = grad(0.62 + 0.38 * lv[i]);
                    for (y, c) in [(r.top(), tip), (mid, p.viz_low), (r.bottom(), tip)] {
                        m.colored_vertex(pos2(r.left(), y), c);
                        m.colored_vertex(pos2(r.right(), y), c);
                    }
                    for b in [0u32, 2] {
                        m.add_triangle(b, b + 1, b + 2);
                        m.add_triangle(b + 1, b + 3, b + 2);
                    }
                    painter.add(Shape::mesh(m));
                }
            }
            Viz::Segments => {
                let gap = 3.0;
                let bw = (w - gap * (n - 1) as f32) / n as f32;
                let (seg, sg) = (4.0, 2.0);
                let count = ((h + sg) / (seg + sg)).floor() as usize;
                for i in 0..n {
                    let x = rect.left() + i as f32 * (bw + gap);
                    let lit = (lv[i] * count as f32).round() as usize;
                    for k in 0..count {
                        let f = k as f32 / count as f32;
                        let c = if f > 0.85 { p.viz_peak } else if f > 0.62 { p.viz_mid } else { p.viz_low };
                        let y = rect.bottom() - (k + 1) as f32 * (seg + sg) + sg;
                        painter.rect_filled(Rect::from_min_size(pos2(x, y), vec2(bw, seg)), 0.0, if k < lit { c } else { alpha(c, 0.1) });
                    }
                }
            }
            Viz::Bars | Viz::Peaks => {
                let gap = 2.0;
                let bw = (w - gap * (n - 1) as f32) / n as f32;
                for i in 0..n {
                    let x = rect.left() + i as f32 * (bw + gap);
                    let bh = lv[i] * h;
                    let r = Rect::from_min_max(pos2(x, rect.bottom() - bh), pos2(x + bw, rect.bottom()));
                    // Gradient bar: low up to 62% of the full height, then mid, then peak.
                    let mut m = Mesh::default();
                    let stops = [0.0, 0.62, 0.82, 1.0];
                    let mut verts = 0u32;
                    for (si, &f) in stops.iter().enumerate() {
                        let y = rect.bottom() - (f * h).min(bh);
                        let c = grad(f.min(lv[i]));
                        m.colored_vertex(pos2(r.left(), y), c);
                        m.colored_vertex(pos2(r.right(), y), c);
                        if si > 0 {
                            let b = verts - 2;
                            m.add_triangle(b, b + 1, b + 2);
                            m.add_triangle(b + 1, b + 3, b + 2);
                        }
                        verts += 2;
                        if f * h >= bh {
                            break;
                        }
                    }
                    painter.add(Shape::mesh(m));
                    if t.c.viz == Viz::Bars {
                        // Rounded top.
                        let rr = (bw / 2.0).min(3.0);
                        if bh > rr {
                            painter.rect_filled(Rect::from_min_size(r.min, vec2(bw, rr * 2.0)), CornerRadius { nw: rr as u8, ne: rr as u8, sw: 0, se: 0 }, grad(lv[i]));
                        }
                    } else {
                        let py = rect.bottom() - self.peaks[i] * h - 3.0;
                        painter.rect_filled(Rect::from_min_size(pos2(x, py), vec2(bw, 2.0)), 0.0, p.viz_peak);
                    }
                }
            }
        }
    }
}

/// Quadratic smoothing through midpoints, like the design's canvas line.
fn smooth_line(pts: &[Pos2]) -> Vec<Pos2> {
    let mut out = vec![pts[0]];
    for i in 1..pts.len() {
        let (a, b) = (pts[i - 1], pts[i]);
        let m = pos2((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        let start = *out.last().unwrap();
        for s in 1..=4 {
            let t = s as f32 / 4.0;
            let q = start.to_vec2() * (1.0 - t) * (1.0 - t) + a.to_vec2() * 2.0 * (1.0 - t) * t + m.to_vec2() * t * t;
            out.push(q.to_pos2());
        }
    }
    out.push(*pts.last().unwrap());
    out
}

// ---------- waveform ----------

/// Peak buckets across a whole track.
pub const WAVE_BUCKETS: usize = 600;

pub struct Waveform {
    tx: Sender<(u64, PathBuf)>,
    rx: Receiver<(u64, Vec<f32>)>,
    asked: Option<PathBuf>,
    generation: u64,
    pub peaks: Option<Vec<f32>>,
}

impl Waveform {
    pub fn new(ctx: &egui::Context) -> Self {
        let (tx, jobs) = crossbeam_channel::unbounded::<(u64, PathBuf)>();
        let (dtx, rx) = crossbeam_channel::unbounded();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("ongaku-wave".into())
            .spawn(move || {
                // Peaks come from the store; a track the background pass hasn't reached yet is
                // measured now and stored.
                let store = crate::store::Store::open().ok();
                while let Ok(mut job) = jobs.recv() {
                    while let Ok(j) = jobs.try_recv() {
                        job = j;
                    }
                    let stored = store.as_ref().and_then(|s| s.peaks(&job.1)).filter(|p| !p.is_empty());
                    let p = match stored {
                        Some(q) => Some(dequantize(&q)),
                        None => {
                            let p = peaks(&job.1); // a decoder that panics is caught in the engine
                            if let (Some(p), Some(s)) = (&p, &store) {
                                let _ = s.set_peaks(&job.1, &quantize(p));
                            }
                            p
                        }
                    };
                    if let Some(p) = p {
                        let _ = dtx.send((job.0, p));
                        ctx.request_repaint();
                    }
                }
            })
            .expect("wave thread");
        Self { tx, rx, asked: None, generation: 0, peaks: None }
    }

    pub fn want(&mut self, path: Option<&std::path::Path>) {
        if self.asked.as_deref() != path {
            self.asked = path.map(|p| p.to_path_buf());
            self.generation += 1;
            self.peaks = None;
            if let Some(p) = path {
                let _ = self.tx.send((self.generation, p.to_path_buf()));
            }
        }
        while let Ok((g, p)) = self.rx.try_recv() {
            if g == self.generation {
                self.peaks = Some(p);
            }
        }
    }
}

/// Peaks as stored: one byte per bucket.
pub fn quantize(p: &[f32]) -> Vec<u8> {
    p.iter().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8).collect()
}

pub fn dequantize(q: &[u8]) -> Vec<f32> {
    q.iter().map(|&b| b as f32 / 255.0).collect()
}

/// Decodes the whole file and keeps the loudest sample of each bucket (scaled so the track's
/// loudest bucket fills the height).
pub fn peaks(path: &std::path::Path) -> Option<Vec<f32>> {
    let mut src = ongaku_engine::Source::open(path).ok()?;
    let ch = src.format.channels as usize;
    let total = src.frames.unwrap_or(0) as usize;
    let mut all: Vec<f32> = Vec::new();
    let mut buf = Vec::new();
    let mut frames = 0usize;
    // Without a known length, collect per-1024-frame peaks and fold them at the end.
    let per = if total > 0 { total.div_ceil(WAVE_BUCKETS).max(1) } else { 1024 };
    let mut cur = 0f32;
    let mut in_bucket = 0usize;
    loop {
        buf.clear();
        let more = src.read(&mut buf, 4096).ok()?;
        for f in buf.chunks_exact(ch) {
            let m = f.iter().fold(0f32, |a, &s| a.max(s.abs()));
            cur = cur.max(m);
            in_bucket += 1;
            if in_bucket == per {
                all.push(cur);
                cur = 0.0;
                in_bucket = 0;
            }
        }
        frames += buf.len() / ch;
        if !more {
            break;
        }
    }
    if in_bucket > 0 {
        all.push(cur);
    }
    let _ = frames;
    if all.is_empty() {
        return None;
    }
    let mut out: Vec<f32> = if all.len() > WAVE_BUCKETS {
        let k = all.len() as f32 / WAVE_BUCKETS as f32;
        (0..WAVE_BUCKETS).map(|i| all[(i as f32 * k) as usize..(((i + 1) as f32 * k) as usize).min(all.len()).max((i as f32 * k) as usize + 1)].iter().fold(0f32, |a, &b| a.max(b))).collect()
    } else {
        all
    };
    let max = out.iter().fold(0f32, |a, &b| a.max(b)).max(1e-4);
    for v in &mut out {
        // A gentle curve so quiet passages still show.
        *v = (*v / max).powf(0.7);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_finds_a_sine() {
        let fft = Fft::new(N);
        let bin = 100;
        let input: Vec<f32> = (0..N).map(|i| (std::f32::consts::TAU * bin as f32 * i as f32 / N as f32).sin()).collect();
        let mut mags = Vec::new();
        fft.magnitudes(&input, &mut mags);
        let best = mags.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        assert_eq!(best, bin);
        assert!((mags[bin] - N as f32 / 4.0).abs() < N as f32 * 0.01, "{}", mags[bin]);
    }
}
