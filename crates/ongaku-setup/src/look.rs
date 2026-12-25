//! The setup's look: the app icon's night sky and sunset, alive. A striped sun rises over a
//! neon grid that rolls toward you; while installing it fills with colour from the bottom up,
//! when it's done it glows and music notes drift up, and an uninstall watches it set.

use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use egui::epaint::text::VariationCoords;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Galley, Mesh, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

// ---------- colours (the icon's) ----------

pub const SKY_TOP: Color32 = Color32::from_rgb(0x33, 0x20, 0x5F);
pub const SKY_LOW: Color32 = Color32::from_rgb(0x1E, 0x14, 0x40);
pub const FLOOR: Color32 = Color32::from_rgb(0x14, 0x0F, 0x28);
pub const SUN: [Color32; 3] = [Color32::from_rgb(0xFF, 0xD6, 0x6E), Color32::from_rgb(0xFF, 0x70, 0x61), Color32::from_rgb(0xE8, 0x46, 0x7F)];
pub const GRID: Color32 = Color32::from_rgb(0xC0, 0x4C, 0xE8);
pub const INK: Color32 = Color32::from_rgb(0xF6, 0xF0, 0xFF);
pub const MUTED: Color32 = Color32::from_rgb(0xBF, 0xB3, 0xDD);
pub const FAINT: Color32 = Color32::from_rgb(0x8C, 0x80, 0xB0);
pub const WARM: Color32 = Color32::from_rgb(0xFF, 0x9E, 0x7A);

pub fn alpha(c: Color32, a: f32) -> Color32 {
    let [r, g, b, _] = c.to_array();
    Color32::from_rgba_unmultiplied(r, g, b, (a.clamp(0.0, 1.0) * 255.0) as u8)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// The sun's gradient, 0 at the top to 1 at the bottom.
pub fn sun_at(t: f32) -> Color32 {
    if t < 0.5 { mix(SUN[0], SUN[1], t * 2.0) } else { mix(SUN[1], SUN[2], t * 2.0 - 1.0) }
}

// ---------- easing ----------

pub fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}
pub fn ease_out(x: f32) -> f32 {
    1.0 - (1.0 - clamp01(x)).powi(3)
}
pub fn ease_in_out(x: f32) -> f32 {
    let x = clamp01(x);
    if x < 0.5 { 4.0 * x * x * x } else { 1.0 - (-2.0 * x + 2.0).powi(3) / 2.0 }
}
/// Overshoots a little, then settles (buttons arriving).
pub fn ease_back(x: f32) -> f32 {
    let x = clamp01(x);
    let c = 1.70158;
    1.0 + (c + 1.0) * (x - 1.0).powi(3) + c * (x - 1.0).powi(2)
}

/// A steady pseudo-random number in 0..1 for `i`.
pub fn hash(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}

// ---------- fonts ----------

static GEIST: &[u8] = include_bytes!("../../ongaku-app/assets/fonts/Geist[wght].ttf");
static GEIST_MONO: &[u8] = include_bytes!("../../ongaku-app/assets/fonts/GeistMono[wght].ttf");
static BRICOLAGE: &[u8] = include_bytes!("../../ongaku-app/assets/fonts/BricolageGrotesque[opsz,wdth,wght].ttf");

const FACES: [(&str, &[u8], &[(&[u8; 4], f32)]); 5] = [
    ("sans", GEIST, &[(b"wght", 400.0)]),
    ("sans-semibold", GEIST, &[(b"wght", 600.0)]),
    ("mono", GEIST_MONO, &[(b"wght", 500.0)]),
    ("display", BRICOLAGE, &[(b"wght", 700.0), (b"wdth", 100.0), (b"opsz", 36.0)]),
    ("display-light", BRICOLAGE, &[(b"wght", 500.0), (b"wdth", 100.0), (b"opsz", 24.0)]),
];

pub fn install_fonts(ctx: &egui::Context) {
    let mut defs = FontDefinitions::empty();
    for (key, bytes, axes) in FACES {
        let mut fd = FontData::from_static(bytes);
        fd.tweak.coords = VariationCoords::new(axes.iter().copied());
        defs.font_data.insert(key.to_string(), fd.into());
    }
    // 音楽 and the music notes come from Windows' own fonts.
    let dir = std::path::PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into())).join("Fonts");
    let mut scripts = vec![("cjk", "YuGothB.ttc"), ("cjk-m", "YuGothM.ttc"), ("symbols", "seguisym.ttf")];
    // The language's own signs first; the drawn 音楽 is the same in both.
    match ongaku_words::lang() {
        ongaku_words::Lang::Zh => scripts.splice(0..0, [("chinese-b", "msyhbd.ttc"), ("chinese", "msyh.ttc")]).for_each(drop),
        ongaku_words::Lang::Ko => scripts.splice(0..0, [("korean-b", "malgunbd.ttf"), ("korean", "malgun.ttf")]).for_each(drop),
        _ => {}
    }
    let fallbacks: Vec<String> = scripts
        .into_iter()
        .filter_map(|(k, f)| {
            let bytes = std::fs::read(dir.join(f)).ok()?;
            let mut fd = FontData::from_owned(bytes);
            if k.starts_with("cjk") {
                fd.tweak.y_offset_factor = 0.3;
            }
            defs.font_data.insert(k.to_string(), fd.into());
            Some(k.to_string())
        })
        .collect();
    // Running text takes the medium cuts, titles and buttons the bold ones. Bricolage has no
    // Cyrillic, so Geist stands behind it.
    let chain = |first: &str| -> Vec<String> {
        let bold = first != "sans";
        let behind = if first.starts_with("display") { vec!["sans-semibold".to_string()] } else { Vec::new() };
        let cuts = |b: bool| fallbacks.iter().filter(move |k| (k.as_str() == "cjk" || k.ends_with("-b")) == b && k.as_str() != "symbols").cloned();
        let last = fallbacks.iter().filter(|k| k.as_str() == "symbols").cloned();
        std::iter::once(first.to_string()).chain(behind).chain(cuts(bold)).chain(cuts(!bold)).chain(last).collect()
    };
    defs.families.insert(FontFamily::Proportional, chain("sans"));
    defs.families.insert(FontFamily::Monospace, chain("mono"));
    for (key, _, _) in FACES {
        defs.families.insert(FontFamily::Name(key.into()), chain(key));
    }
    ctx.set_fonts(defs);
}

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn font_sb(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("sans-semibold".into()))
}
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn galley(p: &Painter, text: &str, font: FontId, color: Color32, max_w: f32) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat::simple(font, color));
    job.wrap.max_width = max_w;
    job.halign = egui::Align::Center;
    p.layout_job(job)
}

/// Text centred on `(cx, cy)`, wrapped at `max_w`.
pub fn text_c(p: &Painter, text: &str, font: FontId, color: Color32, cx: f32, cy: f32, max_w: f32) -> Rect {
    let g = galley(p, text, font, color, max_w);
    let r = Rect::from_center_size(pos2(cx, cy), g.size());
    p.galley(pos2(cx, r.top()), g, Color32::PLACEHOLDER);
    r
}

/// A title whose letters rise into place one after another; `t` runs from 0 as it starts.
pub fn title(p: &Painter, parts: &[(&str, FontId, Color32)], cx: f32, cy: f32, t: f32) {
    let chars: Vec<(char, FontId, Color32)> = parts.iter().flat_map(|(s, f, c)| s.chars().map(move |ch| (ch, f.clone(), *c))).collect();
    let gs: Vec<Arc<Galley>> = chars.iter().map(|(ch, f, c)| p.layout_no_wrap(ch.to_string(), f.clone(), *c)).collect();
    let width: f32 = gs.iter().map(|g| g.size().x).sum();
    let mut x = cx - width / 2.0;
    // Painted letter by letter, said as one.
    let whole: String = parts.iter().map(|part| part.0).collect();
    ongaku_voice::say(p, Rect::from_center_size(pos2(cx, cy), vec2(width, gs.iter().map(|g| g.size().y).fold(0.0, f32::max))), &whole, true);
    ongaku_voice::silent(p);
    for (i, g) in gs.into_iter().enumerate() {
        let k = ease_out((t - i as f32 * 0.045) / 0.5);
        let w = g.size().x;
        if k > 0.0 {
            let y = cy - g.size().y / 2.0 + (1.0 - k) * 16.0;
            p.galley_with_override_text_color(pos2(x, y), g.clone(), alpha(chars[i].2, k));
        }
        x += w;
    }
    ongaku_voice::close(p);
}

// ---------- shapes ----------

/// A vertical gradient over `r`, through `stops` (position 0..1, colour).
pub fn vgrad(p: &Painter, r: Rect, stops: &[(f32, Color32)]) {
    let mut m = Mesh::default();
    for (i, (at, c)) in stops.iter().enumerate() {
        let y = r.top() + r.height() * at;
        m.colored_vertex(pos2(r.left(), y), *c);
        m.colored_vertex(pos2(r.right(), y), *c);
        if i > 0 {
            let b = (i as u32) * 2;
            m.add_triangle(b - 2, b - 1, b);
            m.add_triangle(b - 1, b + 1, b);
        }
    }
    p.add(Shape::mesh(m));
}

/// A soft round glow: `color` at the centre fading to nothing at `radius`.
pub fn glow(p: &Painter, c: Pos2, radius: f32, color: Color32) {
    let mut m = Mesh::default();
    let n = 64;
    let rings = [(0.0, 1.0), (0.25, 0.72), (0.5, 0.36), (0.75, 0.12), (1.0, 0.0)];
    m.colored_vertex(c, color);
    for (ri, (r, a)) in rings.iter().enumerate().skip(1) {
        for i in 0..n {
            let ang = i as f32 / n as f32 * TAU;
            m.colored_vertex(c + vec2(ang.cos(), ang.sin()) * radius * *r, color.gamma_multiply(*a));
        }
        let base = 1 + (ri as u32 - 1) * n;
        for i in 0..n {
            let j = (i + 1) % n;
            if ri == 1 {
                m.add_triangle(0, base + i, base + j);
            } else {
                let prev = base - n;
                m.add_triangle(prev + i, base + i, base + j);
                m.add_triangle(prev + i, base + j, prev + j);
            }
        }
    }
    p.add(Shape::mesh(m));
}

/// A rounded pill filled with a left-to-right gradient.
pub fn pill_grad(p: &Painter, r: Rect, left: Color32, right: Color32, a: f32) {
    let rad = r.height() / 2.0;
    let mut m = Mesh::default();
    let n = 16;
    let mut outline = Vec::new();
    for i in 0..=n {
        let a = PI / 2.0 + PI * i as f32 / n as f32;
        outline.push(pos2(r.left() + rad + a.cos() * rad, r.center().y - a.sin() * rad));
    }
    for i in 0..=n {
        let a = -PI / 2.0 + PI * i as f32 / n as f32;
        outline.push(pos2(r.right() - rad + a.cos() * rad, r.center().y - a.sin() * rad));
    }
    let col = |x: f32| mix(left, right, (x - r.left()) / r.width()).gamma_multiply(a);
    m.colored_vertex(r.center(), col(r.center().x));
    for q in &outline {
        m.colored_vertex(*q, col(q.x));
    }
    let k = outline.len() as u32;
    for i in 0..k {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % k);
    }
    p.add(Shape::mesh(m));
}

// ---------- the scene ----------

/// What the scene shows this frame.
pub struct Scene {
    /// Seconds since the window opened.
    pub t: f32,
    /// 0 = the sun hidden below the horizon, 1 = up.
    pub rise: f32,
    /// How much of the sun is lit, from the bottom (installing); 1 = all of it.
    pub fill: f32,
    /// Seconds since the job finished (the glow and the notes), if it has.
    pub done: Option<f32>,
    /// How far the intro has come in, 0..1 (fades the sky and the grid in).
    pub intro: f32,
    /// How fast the grid rolls (1 = calm).
    pub speed: f32,
}

pub const SUN_R: f32 = 92.0;

pub fn horizon(r: Rect) -> f32 {
    r.top() + r.height() * 0.53
}

pub fn paint(p: &Painter, r: Rect, s: &Scene) {
    let hz = horizon(r);
    let cx = r.center().x;
    // Sky and floor.
    vgrad(p, Rect::from_min_max(r.min, pos2(r.right(), hz)), &[(0.0, SKY_TOP), (0.7, SKY_LOW), (1.0, mix(SKY_LOW, SUN[2], 0.22))]);
    vgrad(p, Rect::from_min_max(pos2(r.left(), hz), r.max), &[(0.0, mix(FLOOR, SUN[2], 0.12)), (0.25, FLOOR), (1.0, Color32::from_rgb(0x0C, 0x09, 0x18))]);

    stars(p, r, hz, s);

    // The sun and its glow.
    let sy = hz + SUN_R * 1.15 - s.rise * (SUN_R * 1.15 + SUN_R * 0.42);
    let center = pos2(cx, sy);
    let pulse = s.done.map_or(0.0, |d| ease_out(d / 0.6) * (0.85 + 0.15 * (d * 2.2).sin()));
    let lit = s.rise.min(1.0);
    let sky = p.with_clip_rect(Rect::from_min_max(r.min, pos2(r.right(), hz + 0.5)));
    glow(&sky, center, SUN_R * (2.3 + 0.5 * pulse), alpha(SUN[1], 0.30 * lit + 0.18 * pulse));
    glow(&sky, center, SUN_R * 1.35, alpha(SUN[0], 0.16 * lit + 0.1 * pulse));
    sun(&sky, center, hz, s);

    // A glow along the horizon, and the sun's reflection on the floor.
    let band = Rect::from_min_max(pos2(r.left(), hz - 26.0), pos2(r.right(), hz + 26.0));
    let hg = alpha(SUN[2], (0.22 + 0.2 * pulse) * s.intro * (0.4 + 0.6 * lit));
    vgrad(p, band, &[(0.0, Color32::TRANSPARENT), (0.5, hg), (1.0, Color32::TRANSPARENT)]);
    let refl = Rect::from_center_size(pos2(cx, hz + 60.0), vec2(SUN_R * 1.6, 120.0));
    let ra = alpha(SUN[1], 0.10 * lit * s.intro + 0.06 * pulse);
    let mut m = Mesh::default();
    for (x, y, c) in [(refl.left(), hz, Color32::TRANSPARENT), (cx, hz, ra), (refl.right(), hz, Color32::TRANSPARENT), (cx, refl.bottom(), Color32::TRANSPARENT)] {
        m.colored_vertex(pos2(x, y), c);
    }
    m.add_triangle(0, 1, 3);
    m.add_triangle(1, 2, 3);
    p.add(Shape::mesh(m));

    grid(p, r, hz, s);

    // The horizon line, brightest under the sun.
    let mut m = Mesh::default();
    let a = s.intro;
    for (x, c) in [(r.left(), alpha(GRID, 0.0)), (cx - 220.0, alpha(GRID, 0.5 * a)), (cx, alpha(SUN[1], 0.95 * a)), (cx + 220.0, alpha(GRID, 0.5 * a)), (r.right(), alpha(GRID, 0.0))] {
        m.colored_vertex(pos2(x, hz - 0.75), c);
        m.colored_vertex(pos2(x, hz + 0.75), c);
    }
    for i in 0..4u32 {
        let b = i * 2;
        m.add_triangle(b, b + 1, b + 2);
        m.add_triangle(b + 1, b + 3, b + 2);
    }
    p.add(Shape::mesh(m));

    if let Some(d) = s.done {
        burst(p, center, d);
        notes(p, center, hz, d);
    }
}

fn stars(p: &Painter, r: Rect, hz: f32, s: &Scene) {
    for i in 0..90u32 {
        let x = r.left() + hash(i * 3 + 1) * r.width();
        let y = r.top() + hash(i * 3 + 2).powf(1.4) * (hz - r.top() - 30.0);
        let size = 0.5 + hash(i * 7 + 5) * 1.1;
        let tw = 0.5 + 0.5 * (s.t * (0.6 + hash(i * 11) * 1.8) + hash(i * 13) * TAU).sin();
        // Stars near the sun fade into its light; they come out as the sun sets.
        let near = ((pos2(x, y) - pos2(r.center().x, hz - SUN_R * 0.4)).length() / 260.0).min(1.0);
        let a = (0.25 + 0.65 * tw) * (0.35 + 0.65 * near) * clamp01(s.intro * 1.6 - hash(i * 17) * 0.6) * (1.25 - 0.45 * s.rise);
        p.circle_filled(pos2(x, y), size, alpha(INK, a));
        if size > 1.35 && tw > 0.85 {
            glow(p, pos2(x, y), 7.0, alpha(INK, 0.25 * a));
        }
    }
}

/// The headphones of Ongaku's icon, risen like a sun: the icon's colours from top to bottom, and
/// the sound between the cups moving. Bands above the fill line are only a faint outline of colour.
fn sun(p: &Painter, c: Pos2, hz: f32, s: &Scene) {
    // The icon's drawing is 64 units across; the headphones fill units 5 to 59 by 8 to 53.
    let k = SUN_R * 2.0 / 54.0;
    let at = |x: f32, y: f32| pos2(c.x + (x - 32.0) * k, c.y + (y - 30.5) * k);
    let (top, bottom) = (at(0.0, 8.0 - 3.0).y, at(0.0, 53.0).y);
    let fill_y = bottom - (bottom - top) * s.fill;
    // The headband: down the left side, over the top, down the right.
    let mut band = vec![at(9.0, 40.0)];
    for i in 0..=48 {
        let a = PI + PI * i as f32 / 48.0;
        band.push(at(32.0 + 23.0 * a.cos(), 31.0 + 23.0 * a.sin()));
    }
    band.push(at(55.0, 40.0));
    // The sound between the cups: three bars, each breathing at its own pace.
    let bars: Vec<(f32, f32)> = [(26.0, 4.0, 0.0), (32.0, 11.0, 2.1), (38.0, 6.0, 4.2)]
        .iter()
        .map(|&(x, half, ph)| (x, half * (0.8 + 0.2 * (s.t * 2.4 * s.speed.max(1.0) + ph).sin())))
        .collect();
    let row = 2.0;
    let mut y = top;
    while y < bottom && y < hz {
        let y1 = (y + row).min(hz);
        let yc = (y + y1) / 2.0;
        let base = sun_at((yc - top) / (bottom - top));
        let on = yc >= fill_y;
        // Opaque, so the parts that overlap (the band over the cups) don't show darker.
        let col = if on { base } else { mix(base, SKY_LOW, 0.8) };
        let col = if on && (yc - fill_y) < 3.0 && s.fill < 0.999 { mix(col, Color32::WHITE, 0.6) } else { col };
        let q = p.with_clip_rect(Rect::from_min_max(pos2(c.x - SUN_R * 1.2, y), pos2(c.x + SUN_R * 1.2, y1)).intersect(p.clip_rect()));
        let w = 6.0 * k;
        q.add(Shape::line(band.clone(), Stroke::new(w, col)));
        for end in [band[0], band[band.len() - 1]] {
            q.circle_filled(end, w / 2.0, col);
        }
        for x0 in [5.0, 44.0] {
            q.rect_filled(Rect::from_min_max(at(x0, 31.0), at(x0 + 15.0, 53.0)), 6.0 * k, col);
        }
        let bw = 3.4 * k;
        for &(x, half) in &bars {
            let (a, b) = (at(x, 36.0 - half), at(x, 36.0 + half));
            q.line_segment([a, b], Stroke::new(bw, col));
            q.circle_filled(a, bw / 2.0, col);
            q.circle_filled(b, bw / 2.0, col);
        }
        y = y1;
    }
}

/// The floor: lines running to the horizon, and cross lines rolling toward you.
fn grid(p: &Painter, r: Rect, hz: f32, s: &Scene) {
    let cx = r.center().x;
    let depth = r.bottom() - hz;
    let reveal = ease_out(s.intro);
    // Lines toward the vanishing point.
    for k in -14..=14 {
        let kf = k as f32;
        let top = pos2(cx + kf * 22.0, hz);
        let bottom = pos2(cx + kf * 150.0, r.bottom());
        let end = top + (bottom - top) * reveal;
        let a = 0.42 * (1.0 - (kf.abs() / 15.0).powi(2)) * reveal;
        // Brighter toward the viewer: drawn in two halves.
        let mid = top + (end - top) * 0.35;
        p.line_segment([top, mid], Stroke::new(1.0, alpha(GRID, a * 0.35)));
        p.line_segment([mid, end], Stroke::new(1.0, alpha(GRID, a)));
    }
    // Cross lines: evenly spaced in depth, so they bunch up near the horizon.
    let n = 12;
    let phase = (s.t * 0.35 * s.speed).fract();
    for i in 0..n {
        let z = (i as f32 + phase) / n as f32;
        let y = hz + depth * z.powf(2.1);
        if y > hz + depth * reveal {
            continue;
        }
        let a = (0.12 + 0.5 * z) * reveal;
        p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], Stroke::new(1.0 + z * 0.6, alpha(GRID, a)));
    }
}

/// A ring rushing out from the sun the moment it's done.
fn burst(p: &Painter, c: Pos2, d: f32) {
    for (delay, color) in [(0.0, SUN[0]), (0.18, SUN[2])] {
        let k = clamp01((d - delay) / 1.1);
        if k > 0.0 && k < 1.0 {
            let rad = SUN_R * (1.0 + 2.6 * ease_out(k));
            p.circle_stroke(c, rad, Stroke::new(3.0 * (1.0 - k) + 0.5, alpha(color, 0.75 * (1.0 - k))));
        }
    }
}

/// Music notes drifting up from the sun, swaying as they go.
fn notes(p: &Painter, c: Pos2, hz: f32, d: f32) {
    const NOTE: [&str; 4] = ["♪", "♫", "♩", "♬"];
    for i in 0..16u32 {
        let start = 0.15 + i as f32 * 0.21;
        let period = 3.6 + hash(i * 5) * 1.6;
        if d < start {
            continue;
        }
        let life = ((d - start) / period).fract();
        let x = c.x + (hash(i * 7 + 1) - 0.5) * 300.0 + (life * 5.0 + i as f32).sin() * 14.0;
        let y = hz - 10.0 - life * (hz - 40.0) * (0.6 + 0.4 * hash(i * 9));
        let a = (life * PI).sin().powf(0.8) * 0.85;
        let size = 15.0 + hash(i * 3) * 10.0;
        let col = sun_at(hash(i * 19));
        let g = p.layout_no_wrap(NOTE[(i % 4) as usize].to_string(), font(size), alpha(col, a));
        p.galley(pos2(x - g.size().x / 2.0, y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
    }
}
