//! The scene: one continuous background behind the whole window, different for every theme.
//!
//! Illustrated scenes use embedded artwork and a painter layer. The old vector renderer
//! stays available as a fallback. Neither path decodes a wallpaper on the UI thread.

use std::fmt::Write;
use std::sync::Arc;
use std::time::Instant;

use crossbeam_channel::{Receiver, Sender};
use egui::{Color32, ColorImage, Mesh, Painter, Pos2, Rect, Shape, Stroke, TextureHandle, TextureOptions, Vec2, pos2, vec2};
use resvg::{tiny_skia, usvg};

use crate::theme::{Theme, alpha, hex, mix_ok, rgb};

mod cozy;
mod illustrated;
pub(crate) use illustrated::card as scene_card;

/// The player bar height: the scene's horizon sits on it.
const HORIZON_INSET: f32 = crate::theme::PLAYERBAR_H;
/// `.og-deck { --og-horizon: calc(100% - 156px) }`.
const DECK_HORIZON_INSET: f32 = 156.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spec {
    pub theme: Theme,
    /// Logical size.
    pub w: u32,
    pub h: u32,
    pub scale: f32,
    pub tint: Color32,
    pub deck: bool,
}

struct Rendered {
    spec: Spec,
    sharp: ColorImage,
    blurred: ColorImage,
    ms: f32,
}

pub struct Scene {
    tx: Sender<Spec>,
    rx: Receiver<Rendered>,
    asked: Option<Spec>,
    cur: Option<(Spec, TextureHandle, TextureHandle)>,
    /// The scene being faded out, and whether it is another picture (not just another tint).
    old: Option<(TextureHandle, Instant, bool)>,
    pub last_render_ms: f32,
}

const FADE: f32 = 0.9;

// The first frame after a zoom change can be egui's provisional square,
// almost 15,000 pixels each way on a 150% screen. Wait for real bounds.
fn usable_size(w: u32, h: u32, scale: f32) -> bool {
    let (x, y) = (w as f64 * scale as f64, h as f64 * scale as f64);
    x > 0.0 && y > 0.0 && x <= 16384.0 && y <= 16384.0 && x * y <= 64.0 * 1024.0 * 1024.0
}

#[test]
fn skip_the_provisional_scene() {
    assert!(!usable_size(7692, 7692, 1.95));
    assert!(!usable_size(u32::MAX, u32::MAX, 1.0));
    assert!(usable_size(7680, 4320, 1.0));
    for size in 90..=130 {
        let zoom = size as f32 / 100.;
        assert!(usable_size((960. / zoom) as u32, (640. / zoom) as u32, zoom * 1.5));
    }
}

impl Scene {
    pub fn new(ctx: egui::Context) -> Self {
        let (tx, wrx) = crossbeam_channel::unbounded::<Spec>();
        let (wtx, rx) = crossbeam_channel::unbounded::<Rendered>();
        std::thread::Builder::new()
            .name("ongaku-scene".into())
            .spawn(move || {
                while let Ok(mut spec) = wrx.recv() {
                    // Only the newest request matters (a window being resized asks many times).
                    while let Ok(s) = wrx.try_recv() {
                        spec = s;
                    }
                    let t0 = Instant::now();
                    let (sharp, blurred) = render(&spec);
                    let ms = t0.elapsed().as_secs_f32() * 1000.0;
                    if wtx.send(Rendered { spec, sharp, blurred, ms }).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            })
            .expect("scene thread");
        Self { tx, rx, asked: None, cur: None, old: None, last_render_ms: 0.0 }
    }

    /// Asks for the scene that fits; the current one stays up until the new one is ready.
    pub fn want(&mut self, ctx: &egui::Context, spec: Spec) {
        if !usable_size(spec.w, spec.h, spec.scale) {
            // The first layout needs one more pass even if playback is paused.
            if self.asked.is_none() && ctx.cumulative_frame_nr() < 2 { ctx.request_repaint(); }
            return;
        }
        if self.asked != Some(spec) {
            self.asked = Some(spec);
            let _ = self.tx.send(spec);
        }
        while let Ok(r) = self.rx.try_recv() {
            self.last_render_ms = r.ms;
            let opts = TextureOptions::LINEAR;
            // Never another theme's picture. One of an older size is still better than what is up.
            if self.asked.is_none_or(|a| a.theme != r.spec.theme || a.deck != r.spec.deck) { continue; }
            let sharp = ctx.load_texture("scene", r.sharp, if illustrated::pixel(r.spec.theme.scene) { TextureOptions::NEAREST } else { opts });
            let blurred = ctx.load_texture("scene-blur", r.blurred, opts);
            if let Some((old_spec, old_sharp, _)) = self.cur.take()
                && (old_spec.theme != r.spec.theme || old_spec.tint != r.spec.tint)
                && crate::motion::on()
            {
                self.old = Some((old_sharp, Instant::now(), old_spec.theme.scene != r.spec.theme.scene || old_spec.deck != r.spec.deck));
            }
            self.cur = Some((r.spec, sharp, blurred));
        }
    }

    /// The scene on screen is the one last asked for, and no fade is running.
    pub fn settled(&self) -> bool {
        self.cur.as_ref().map(|c| c.0) == self.asked && !self.fading()
    }

    /// The picture on screen is the wanted one in the wanted shape, so motion drawn over it fits.
    /// Unlike `settled`, a new tint (the next album) doesn't count.
    pub fn shows_wanted(&self) -> bool {
        let same = |a: &Spec, b: &Spec| a.theme.scene == b.theme.scene && (a.w, a.h, a.scale, a.deck) == (b.w, b.h, b.scale, b.deck);
        self.cur.as_ref().zip(self.asked.as_ref()).is_some_and(|((c, ..), a)| same(c, a)) && !(self.fading() && self.old.as_ref().is_some_and(|o| o.2))
    }

    /// True while a cross-fade runs (keep repainting).
    pub fn fading(&self) -> bool {
        self.old.as_ref().is_some_and(|(_, t, _)| t.elapsed().as_secs_f32() < FADE)
    }

    /// Paints the still scene over `rect` (the whole window).
    pub fn paint(&mut self, painter: &Painter, rect: Rect, bg: Color32) {
        painter.rect_filled(rect, 0.0, bg);
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        if let Some((_, sharp, _)) = &self.cur {
            painter.image(sharp.id(), rect, uv, Color32::WHITE);
        }
        if let Some((tex, t, _)) = &self.old {
            let k = (t.elapsed().as_secs_f32() / FADE).min(1.0);
            if k >= 1.0 {
                self.old = None;
            } else {
                let a = 1.0 - ease_in_out(k);
                painter.image(tex.id(), rect, uv, Color32::from_white_alpha((a * 255.0) as u8));
            }
        }
    }

    /// The texture glass shows through, and the window rect it was made for.
    pub fn glass_source(&self) -> Option<(egui::TextureId, Vec2)> {
        // Stretched with the scene until one of the new size is ready.
        let size = self.asked.as_ref()?;
        self.cur.as_ref().map(|(_, _, b)| (b.id(), vec2(size.w as f32, size.h as f32)))
    }
}

fn ease_in_out(t: f32) -> f32 {
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

fn font_db() -> usvg::fontdb::Database {
    let mut db = usvg::fontdb::Database::new();
    let dir = std::path::PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into())).join("Fonts");
    // Only the kanji marks and the signs use text, all bold.
    for f in ["YuGothB.ttc", "yumindb.ttf"] {
        if let Ok(bytes) = std::fs::read(dir.join(f)) {
            db.load_font_data(bytes);
        }
    }
    db
}

// ---------- the still scene, as SVG ----------

/// The design's tiny generator (`rnd` in bundle.src.js), so the city is the same city.
struct Rnd(i64);
impl Rnd {
    fn next(&mut self) -> f64 {
        self.0 = (self.0 * 9301 + 49297) % 233280;
        self.0 as f64 / 233280.0
    }
    fn int(&mut self, n: f64) -> f64 {
        (self.next() * n).floor()
    }
}

struct Svg {
    s: String,
    defs: String,
    id: usize,
}

impl Svg {
    fn new_id(&mut self, prefix: &str) -> String {
        self.id += 1;
        format!("{prefix}{}", self.id)
    }

    /// `radial-gradient(w% h% at x% y%, color pct%, transparent 72%)` over box (bx, by, bw, bh).
    fn glow(&mut self, c: Color32, pct: f32, w: f32, h: f32, x: f32, y: f32, b: (f32, f32, f32, f32)) {
        let id = self.new_id("g");
        let (cx, cy) = (b.0 + x / 100.0 * b.2, b.1 + y / 100.0 * b.3);
        let (rx, ry) = (w / 100.0 * b.2, h / 100.0 * b.3);
        let col = hex(c);
        let _ = write!(
            self.defs,
            r#"<radialGradient id="{id}" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1" gradientTransform="translate({cx} {cy}) scale({rx} {ry})"><stop offset="0" stop-color="{col}" stop-opacity="{}"/><stop offset="0.72" stop-color="{col}" stop-opacity="0"/></radialGradient>"#,
            pct / 100.0
        );
        let _ = write!(self.s, r#"<rect x="{}" y="{}" width="{}" height="{}" fill="url(#{id})"/>"#, b.0, b.1, b.2, b.3);
    }

    /// A vertical linear gradient; stops are (offset 0..1, colour, opacity).
    fn vgrad(&mut self, stops: &[(f32, Color32, f32)]) -> String {
        let id = self.new_id("v");
        let _ = write!(self.defs, r#"<linearGradient id="{id}" x1="0" y1="0" x2="0" y2="1">"#);
        for (o, c, a) in stops {
            let _ = write!(self.defs, r#"<stop offset="{o}" stop-color="{}" stop-opacity="{a}"/>"#, hex(*c));
        }
        self.defs.push_str("</linearGradient>");
        id
    }

    /// A soft band of light along y (what a blurred line looks like), without a filter.
    fn hglow(&mut self, y: f32, half: f32, w: f32, c: Color32, a: f32) {
        let id = self.vgrad(&[(0.0, c, 0.0), (0.5, c, a), (1.0, c, 0.0)]);
        let _ = write!(self.s, r#"<rect y="{}" width="{w}" height="{}" fill="url(#{id})"/>"#, y - half, 2.0 * half);
    }
}

/// How wide the open space under the Deck's playlist tabs is.
const DECK_COLUMN: f32 = 196.0;

/// The lower right of the space the panels leave open: big objects stand here, so the gaps between
/// full panels never show slivers of them.
fn open_corner(w: f32, hz: f32, deck: bool) -> (f32, f32) {
    if deck { (w - 18.0, hz - 28.0) } else { (w - 40.0, hz - 36.0) }
}

/// Where the floor meets the sky: just above the player bar, or above the Deck's strip and transport.
pub fn horizon(h: f32, deck: bool) -> f32 {
    h - if deck { DECK_HORIZON_INSET } else { HORIZON_INSET }
}

pub fn sun_size(w: f32, h: f32) -> f32 {
    (w.min(h) * 0.4).min(380.0)
}

/// The sun's centre across the window: `--og-sun-x`, 84% (87% in Deck, behind the playlist tabs).
pub fn sun_x(deck: bool) -> f32 {
    if deck { 0.87 } else { 0.84 }
}

fn build_svg(spec: &Spec) -> String {
    let t = spec.theme;
    let p = t.p;
    let (w, h) = (spec.w as f32, spec.h as f32);
    let hz = horizon(h, spec.deck);
    let mut g = Svg { s: String::new(), defs: String::new(), id: 0 };
    let _ = write!(g.s, r#"<rect width="{w}" height="{h}" fill="{}"/>"#, hex(p.bg));

    // Sky (behind the glows: the glows tint it).
    let sky = match t.scene {
        "netrunner" => Some(vec![
            (0.0, p.bg, 1.0),
            (0.42, mix_ok(p.bg, 86.0, p.book), 1.0),
            (0.78, mix_ok(p.bg, 66.0, rgb(0x7a2a8c)), 1.0),
            (1.0, mix_ok(p.bg, 52.0, p.accent), 1.0),
        ]),
        "synthwave" => Some(vec![(0.0, p.bg, 1.0), (0.55, mix_ok(p.bg, 74.0, p.accent), 1.0), (1.0, mix_ok(p.bg, 42.0, p.viz_mid), 1.0)]),
        _ => None,
    };

    // Atmosphere: soft light from the corners (the cover's colour in the first glow).
    let b = (-0.08 * w, -0.08 * h, 1.16 * w, 1.16 * h);
    let tint = spec.tint;
    let atmos = |g: &mut Svg| match t.scene {
        "studio" => {
            g.glow(tint, 24.0, 60.0, 55.0, 10.0, 6.0, b);
            g.glow(p.book, 14.0, 50.0, 45.0, 94.0, 98.0, b);
        }
        "liner" => {
            g.glow(tint, 12.0, 70.0, 60.0, 6.0, 0.0, b);
            let id = g.vgrad(&[(0.0, p.ink, 0.0), (0.55, p.ink, 0.0), (1.0, p.ink, 0.05)]);
            let _ = write!(g.s, r#"<rect x="{}" y="{}" width="{}" height="{}" fill="url(#{id})"/>"#, b.0, b.1, b.2, b.3);
        }
        "hifi" => {
            g.glow(p.accent, 18.0, 70.0, 42.0, 50.0, 0.0, b);
            g.glow(p.book, 12.0, 32.0, 32.0, 96.0, 100.0, b);
        }
        "cassette" => {
            g.glow(p.viz_mid, 16.0, 60.0, 50.0, 86.0, 20.0, b);
            g.glow(p.book, 12.0, 50.0, 50.0, 0.0, 100.0, b);
        }
        "club" => {
            g.glow(p.accent, 12.0, 50.0, 40.0, 50.0, 0.0, b);
            g.glow(p.book, 8.0, 40.0, 30.0, 100.0, 100.0, b);
        }
        "kissa" => {
            g.glow(p.viz_mid, 24.0, 55.0, 55.0, 6.0, 2.0, b);
            g.glow(p.book, 10.0, 40.0, 40.0, 100.0, 100.0, b);
        }
        "netrunner" => {
            g.glow(p.accent, 14.0, 50.0, 40.0, 0.0, 0.0, b);
            g.glow(p.book, 10.0, 50.0, 40.0, 100.0, 0.0, b);
        }
        // The fire in the corner, and the cover's colour high on the wall.
        "hearth" => {
            g.glow(p.accent, 30.0, 70.0, 60.0, 4.0, 100.0, b);
            g.glow(p.viz_mid, 14.0, 40.0, 36.0, 2.0, 98.0, b);
            g.glow(tint, 10.0, 50.0, 40.0, 40.0, 0.0, b);
        }
        // The city's light through the window, the desk lamp low on the left.
        "lofi" => {
            g.glow(tint, 16.0, 60.0, 50.0, 70.0, 20.0, b);
            g.glow(p.accent, 22.0, 40.0, 40.0, 6.0, 96.0, b);
        }
        "yatai" => {
            g.glow(p.accent, 22.0, 60.0, 40.0, 80.0, 0.0, b);
            g.glow(p.book, 14.0, 50.0, 50.0, 20.0, 60.0, b);
            g.glow(tint, 8.0, 40.0, 40.0, 0.0, 100.0, b);
        }
        "train" => {
            g.glow(p.book, 12.0, 70.0, 40.0, 50.0, 40.0, b);
            g.glow(tint, 10.0, 50.0, 40.0, 90.0, 100.0, b);
        }
        _ => g.glow(p.accent, 10.0, 60.0, 40.0, 20.0, 0.0, b),
    };
    atmos(&mut g);

    // (The theme's texture and scan lines are drawn per pixel afterwards: see `native_layers`.)

    // The big kanji in the corner.
    if t.c.mark_opacity > 0.0 {
        // Whole, in the open space: above the player bar, or in the Deck's tab column.
        let fs = if spec.deck { DECK_COLUMN - 8.0 } else { (w.min(h) * 0.36).min(360.0) };
        let (right, bottom) = open_corner(w, hz, spec.deck);
        let family = if t.scene == "kissa" { "Yu Mincho" } else { "Yu Gothic" };
        let _ = write!(
            g.s,
            r#"<text x="{}" y="{}" font-family="{family}" font-weight="700" font-size="{fs}" text-anchor="end" fill="{}" fill-opacity="{}">{}</text>"#,
            right,
            bottom - fs * 0.1,
            hex(p.ink),
            t.c.mark_opacity,
            t.c.kanji
        );
    }

    if let Some(stops) = sky {
        let id = g.vgrad(&stops);
        // The sky sits under the glows in the design; lay it with the glows' light kept by
        // drawing it first in a group and the glows again on top at their own strength.
        let clip = g.new_id("c");
        let _ = write!(g.defs, r#"<clipPath id="{clip}"><rect width="{w}" height="{hz}"/></clipPath>"#);
        let _ = write!(g.s, r#"<g clip-path="url(#{clip})"><rect width="{w}" height="{hz}" fill="url(#{id})"/>"#);
        atmos(&mut g);
        if t.scene == "synthwave" {
            sun(&mut g, &t, w, h, hz, spec.deck);
        }
        g.s.push_str("</g>");
    }

    match t.scene {
        "synthwave" => {
            // Stars in the upper sky: a 420×260 tile of six, fading towards the horizon.
            let sh = hz * 0.7;
            let dots = [(12.0, 18.0, 1.2, p.ink), (33.0, 42.0, 1.0, p.ink), (58.0, 12.0, 1.4, p.viz_peak), (71.0, 55.0, 1.0, p.ink), (88.0, 26.0, 1.2, p.ink), (46.0, 70.0, 1.0, p.book)];
            let mut ty = 0.0;
            while ty < sh {
                let mut tx = 0.0;
                while tx < w {
                    for (x, y, r, c) in dots {
                        let (cx, cy) = (tx + x * 4.2, ty + y * 2.6);
                        let f = cy / sh;
                        let fade = if f < 0.4 { 1.0 } else { (1.0 - (f - 0.4) / 0.6).max(0.0) };
                        if cy < sh && fade > 0.0 {
                            let _ = write!(g.s, r#"<circle cx="{cx}" cy="{cy}" r="{}" fill="{}" fill-opacity="{}"/>"#, r * 0.8, hex(c), 0.55 * fade);
                        }
                    }
                    tx += 420.0;
                }
                ty += 260.0;
            }
            // The floor below the horizon (its grid is drawn live).
            let fl = g.vgrad(&[(0.0, mix_ok(p.viz_mid, 55.0, p.bg), 1.0), (0.1, mix_ok(p.accent, 26.0, p.bg), 1.0), (0.8, p.bg, 1.0)]);
            let _ = write!(g.s, r#"<rect y="{hz}" width="{w}" height="{}" fill="url(#{fl})"/>"#, h - hz);
            g.hglow(hz, 18.0, w, p.viz_mid, 0.6);
            let _ = write!(g.s, r#"<rect y="{hz}" width="{w}" height="2" fill="{}"/>"#, hex(p.viz_peak));
        }
        "netrunner" => {
            street(&mut g, &t, w, h, hz);
            city(&mut g, &t, w, hz);
        }
        "hearth" => cozy::hearth(&mut g, &t, w, h, hz),
        "lofi" => cozy::lofi(&mut g, &t, w, h, hz),
        "yatai" => cozy::yatai(&mut g, &t, w, h, hz),
        "train" => cozy::train(&mut g, &t, w, h, hz),
        "cassette" => {
            let _ = write!(
                g.s,
                r#"<rect width="{w}" height="6" fill="{}"/><rect y="6" width="{w}" height="6" fill="{}"/><rect y="12" width="{w}" height="6" fill="{}"/>"#,
                hex(p.accent),
                hex(p.viz_mid),
                hex(p.book)
            );
        }
        _ => {}
    }

    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><defs>{}</defs>{}</svg>"#, g.defs, g.s)
}

/// Synthwave: a striped sun sitting on the horizon, in its own glow.
fn sun(g: &mut Svg, t: &Theme, w: f32, h: f32, hz: f32, deck: bool) {
    let p = t.p;
    let s = sun_size(w, h);
    let cx = w * sun_x(deck);
    let id = g.new_id("r");
    let r = s * 1.1;
    let _ = write!(
        g.defs,
        r#"<radialGradient id="{id}" gradientUnits="userSpaceOnUse" cx="{cx}" cy="{hz}" r="{r}"><stop offset="0" stop-color="{a}" stop-opacity="0.42"/><stop offset="0.55" stop-color="{a}" stop-opacity="0.12"/><stop offset="1" stop-color="{a}" stop-opacity="0"/></radialGradient>"#,
        a = hex(p.accent)
    );
    let _ = write!(g.s, r#"<circle cx="{cx}" cy="{hz}" r="{r}" fill="url(#{id})"/>"#);
    // The disc: top at hz - 0.6 s, bottom at hz + 0.4 s; colour runs over its own box.
    let top = hz - 0.6 * s;
    let grad = g.new_id("v");
    let _ = write!(
        g.defs,
        r#"<linearGradient id="{grad}" gradientUnits="userSpaceOnUse" x1="0" y1="{top}" x2="0" y2="{}"><stop offset="0.06" stop-color="{}"/><stop offset="0.46" stop-color="{}"/><stop offset="0.86" stop-color="{}"/></linearGradient>"#,
        top + s,
        hex(p.viz_peak),
        hex(p.viz_mid),
        hex(p.accent)
    );
    // The stripes cut through the lower half, wider towards the horizon.
    let clip = g.new_id("c");
    let _ = write!(g.defs, r#"<clipPath id="{clip}">"#);
    let bands = [(0.0, 0.48), (0.51, 0.59), (0.63, 0.69), (0.74, 0.79), (0.85, 1.0)];
    for (a, b) in bands {
        let _ = write!(g.defs, r#"<rect x="{}" y="{}" width="{s}" height="{}"/>"#, cx - s / 2.0, top + a * s, (b - a) * s);
    }
    g.defs.push_str("</clipPath>");
    let _ = write!(g.s, r#"<circle cx="{cx}" cy="{}" r="{}" fill="url(#{grad})" clip-path="url(#{clip})"/>"#, top + s / 2.0, s / 2.0);
}

/// Netrunner: the wet street below the horizon, with the city's lights smeared in it.
fn street(g: &mut Svg, t: &Theme, w: f32, h: f32, hz: f32) {
    let p = t.p;
    let sh = h - hz;
    let id = g.vgrad(&[(0.0, mix_ok(p.bg, 55.0, p.accent), 1.0), (0.06, mix_ok(p.bg, 80.0, rgb(0x6a2bd0)), 1.0), (0.7, p.bg, 1.0)]);
    let _ = write!(g.s, r#"<rect y="{hz}" width="{w}" height="{sh}" fill="url(#{id})"/>"#);
    // Reflections: stripes repeating every 31% of the width, fading down.
    let fb = g.vgrad(&[(0.0, p.book, 0.11), (0.6, p.book, 0.0)]);
    let fa = g.vgrad(&[(0.0, p.accent, 0.11), (0.6, p.accent, 0.0)]);
    let period = 0.31 * w;
    let mut x0 = 0.0;
    while x0 < w {
        let _ = write!(g.s, r#"<rect x="{}" y="{hz}" width="{}" height="{sh}" fill="url(#{fb})"/>"#, x0 + 0.09 * w - 1.0, 0.004 * w + 2.0);
        let _ = write!(g.s, r#"<rect x="{}" y="{hz}" width="{}" height="{sh}" fill="url(#{fa})"/>"#, x0 + 0.23 * w - 1.0, 0.005 * w + 2.0);
        x0 += period;
    }
    g.hglow(hz, 12.0, w, p.accent, 0.45);
    let _ = write!(g.s, r#"<rect y="{hz}" width="{w}" height="1" fill="{}" fill-opacity="0.7"/>"#, hex(p.book));
}

/// Netrunner: the city in three depths on the horizon, fading into lit smog, with neon signs.
/// Same generator and seed as the design, so it is the same skyline.
fn city(g: &mut Svg, t: &Theme, w: f32, hz: f32) {
    let p = t.p;
    let ch = (hz * 0.78).min(600.0);
    let mut r = Rnd(11);
    let (mut far, mut spires, mut beacons, mut mid, mut strips, mut near, mut nwin, mut edges, mut signs, mut bars) =
        (String::new(), String::new(), String::new(), String::new(), String::new(), String::new(), String::new(), String::new(), String::new(), String::new());
    let mut x = -20.0;
    while x < 1620.0 {
        let bw = 24.0 + r.int(40.0);
        let bh = if r.next() < 0.25 { 140.0 + r.int(80.0) } else { 220.0 + r.int(250.0) };
        let _ = write!(far, r#"<rect x="{x}" y="{}" width="{bw}" height="{bh}"/>"#, 520.0 - bh);
        if bh > 390.0 && r.next() < 0.7 {
            let _ = write!(spires, r#"<rect x="{}" y="{}" width="2" height="44"/>"#, x + bw / 2.0 - 1.0, 520.0 - bh - 44.0);
            let _ = write!(beacons, r#"<circle cx="{}" cy="{}" r="2.4"/>"#, x + bw / 2.0, 520.0 - bh - 44.0);
            r.next(); // the design draws an animation delay here
        }
        x += bw + 3.0 + r.int(12.0);
    }
    let mut x = -30.0;
    while x < 1620.0 {
        let mw = 60.0 + r.int(70.0);
        let mh = 130.0 + r.int(170.0);
        let top = 520.0 - mh;
        let tone = if r.next() < 0.78 { 1 } else { 3 };
        let _ = write!(mid, r#"<rect x="{x}" y="{top}" width="{mw}" height="{mh}"/>"#);
        let mut fy = top + 12.0;
        while fy < 506.0 {
            if r.next() < 0.26 {
                let sx = x + 6.0 + (r.next() * mw * 0.4).floor();
                let sw = ((x + mw - 6.0 - sx) * (0.35 + r.next() * 0.65)).floor().max(8.0);
                let (fill, op) = if tone == 1 { (p.book, 0.32) } else { (p.accent, 0.3) };
                let _ = write!(strips, r#"<rect x="{sx}" y="{fy}" width="{sw}" height="2" fill="{}" fill-opacity="{op}"/>"#, hex(fill));
            }
            fy += 8.0;
        }
        x += mw + 4.0 + r.int(16.0);
    }
    let words = ["音楽", "電脳", "夜", "光", "酒場", "街"];
    let mut wi = 0;
    let mut x = -40.0;
    while x < 1640.0 {
        let nw = 80.0 + r.int(100.0);
        let nh = 50.0 + r.int(120.0);
        let nt = 520.0 - nh;
        let _ = write!(near, r#"<rect x="{x}" y="{nt}" width="{nw}" height="{nh}"/>"#);
        let _ = write!(edges, r#"<rect x="{x}" y="{nt}" width="{nw}" height="1.5"/>"#);
        let mut ny = nt + 14.0;
        while ny < 510.0 {
            if r.next() < 0.12 {
                let nx = x + 8.0 + (r.next() * nw * 0.5).floor();
                let ww = ((x + nw - 8.0 - nx) * r.next()).floor().max(6.0);
                let _ = write!(nwin, r#"<rect x="{nx}" y="{ny}" width="{ww}" height="2"/>"#);
            }
            ny += 9.0;
        }
        if r.next() < 0.35 {
            let rx = x + 12.0 + (r.next() * (nw - 50.0)).floor();
            let rw = 18.0 + r.int(16.0);
            let _ = write!(near, r#"<rect x="{rx}" y="{}" width="{rw}" height="10"/>"#, nt - 10.0);
        }
        let q = r.next();
        if nh > 80.0 && q < 0.42 {
            let word = words[wi % words.len()];
            wi += 1;
            let n = word.chars().count() as f64;
            let (sx, sy) = (x + nw - 34.0, nt - 26.0 - n * 6.0);
            let tone = if r.next() < 0.5 { p.accent } else { p.book };
            r.next(); // flicker choice (the sign flickers in the design; here it stays lit)
            let c = hex(tone);
            let sh = n * 24.0 + 14.0;
            // Neon halo: two soft layers behind the sign.
            let _ = write!(
                signs,
                r#"<rect x="{}" y="{}" width="42" height="{}" rx="10" fill="{c}" fill-opacity="0.08"/><rect x="{}" y="{}" width="34" height="{}" rx="6" fill="{c}" fill-opacity="0.16"/>"#,
                sx - 8.0,
                sy - 8.0,
                sh + 16.0,
                sx - 4.0,
                sy - 4.0,
                sh + 8.0
            );
            let _ = write!(
                signs,
                r#"<g fill="{c}"><rect x="{sx}" y="{sy}" width="26" height="{}" rx="3" fill="{}" stroke="{c}" stroke-width="1.5"/>"#,
                n * 24.0 + 14.0,
                hex(mix_ok(p.bg, 82.0, tone))
            );
            for (i, ch) in word.chars().enumerate() {
                let _ = write!(signs, r#"<text x="{}" y="{}" text-anchor="middle" font-family="Yu Gothic" font-weight="700" font-size="17">{ch}</text>"#, sx + 13.0, sy + 26.0 + i as f64 * 24.0);
            }
            signs.push_str("</g>");
        } else if q < 0.7 {
            let bw = (nw - 20.0).min(30.0 + r.int(40.0));
            let tone = if r.next() < 0.5 { p.accent } else { p.book };
            let c = hex(tone);
            let _ = write!(
                bars,
                r#"<rect x="{}" y="{}" width="{}" height="11" rx="5.5" fill="{c}" fill-opacity="0.12"/><rect x="{}" y="{}" width="{bw}" height="3" rx="1.5" fill="{c}"/>"#,
                x + 6.0,
                nt + 4.0,
                bw + 8.0,
                x + 10.0,
                nt + 8.0
            );
        }
        x += nw + r.int(8.0);
    }

    let fog = g.new_id("v");
    let _ = write!(
        g.defs,
        r#"<linearGradient id="{fog}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{}" stop-opacity="0"/><stop offset="1" stop-color="{}" stop-opacity="0.42"/></linearGradient>"#,
        hex(p.book),
        hex(mix_ok(p.accent, 55.0, rgb(0x6a2bd0)))
    );
    // viewBox 0 0 1600 520, `xMidYMax slice`, standing on the horizon.
    let _ = write!(g.s, r#"<svg x="0" y="{}" width="{w}" height="{ch}" viewBox="0 0 1600 520" preserveAspectRatio="xMidYMax slice">"#, hz - ch);
    let _ = write!(g.s, r#"<g fill="{}">{far}{spires}</g>"#, hex(mix_ok(p.bg, 70.0, rgb(0x5b3a8a))));
    let _ = write!(g.s, r#"<g fill="{}">{beacons}</g>"#, hex(p.accent));
    let _ = write!(g.s, r#"<rect x="-60" y="160" width="1720" height="360" fill="url(#{fog})"/>"#);
    let _ = write!(g.s, r#"<g fill="{}">{mid}</g>{strips}"#, hex(mix_ok(p.bg, 82.0, rgb(0x3a2560))));
    let _ = write!(g.s, r#"<rect x="-60" y="300" width="1720" height="220" fill="url(#{fog})" opacity="0.6"/>"#);
    let _ = write!(g.s, r#"<g fill="{}">{near}</g>"#, hex(mix_ok(p.bg, 78.0, rgb(0x1c0f30))));
    let _ = write!(g.s, r#"<g fill="{}" fill-opacity="0.16">{nwin}</g>"#, hex(mix_ok(p.book, 60.0, p.viz_mid)));
    let _ = write!(g.s, r#"<g fill="{}" fill-opacity="0.5">{edges}</g>"#, hex(p.book));
    let _ = write!(g.s, "{bars}{signs}");
    g.s.push_str("</svg>");
}

fn render(spec: &Spec) -> (ColorImage, ColorImage) {
    if let Some(images) = illustrated::render(spec) { return images; }
    let fonts = Arc::new(font_db());
    let svg = build_svg(spec);
    let pw = ((spec.w as f32 * spec.scale).round() as u32).max(1);
    let ph = ((spec.h as f32 * spec.scale).round() as u32).max(1);
    let opt = usvg::Options { fontdb: fonts.clone(), font_family: "Yu Gothic".into(), ..Default::default() };
    let mut pix = tiny_skia::Pixmap::new(pw, ph).unwrap();
    match usvg::Tree::from_str(&svg, &opt) {
        Ok(tree) => resvg::render(&tree, tiny_skia::Transform::from_scale(pw as f32 / spec.w as f32, ph as f32 / spec.h as f32), &mut pix.as_mut()),
        Err(e) => log::error!("scene svg: {e}"),
    }
    let t = spec.theme;
    native_layers(&mut pix, &t, spec);
    let blurred = glass_blur(&pix, t.c.blur * spec.scale);
    let sharp = ColorImage::from_rgba_premultiplied([pw as usize, ph as usize], pix.data());
    (sharp, blurred)
}

/// The theme's texture (`--og-motif` under `--og-texture-mask`) and Hi-Fi/Netrunner's scan
/// lines, computed per pixel: SVG patterns under masks cost tens of milliseconds each.
fn native_layers(pix: &mut tiny_skia::Pixmap, t: &Theme, spec: &Spec) {
    let (w, h) = (spec.w as f32, spec.h as f32);
    let s = pix.width() as f32 / w;
    let (pw, ph) = (pix.width() as usize, pix.height() as usize);
    // Distance from x to the nearest stripe centre, stripes `period` apart centred at `c`.
    let stripe = |x: f32, period: f32, c: f32| -> f32 {
        let m = (x - c).rem_euclid(period);
        m.min(period - m)
    };
    // Anti-aliased coverage of a line `width` logical px wide at that distance.
    let cover = |dist: f32, width: f32| ((width / 2.0 - dist) * s + 0.5).clamp(0.0, 1.0);
    let line = t.p.line.to_srgba_unmultiplied();
    let texture: Option<Box<dyn Fn(f32, f32) -> f32>> = match t.scene {
        "liner" => Some(Box::new(|x: f32, y: f32| {
            let _ = x;
            let mask = (1.0 - y / (0.42 * h)).clamp(0.0, 1.0);
            if mask <= 0.0 { 0.0 } else { 0.9 * mask * cover(stripe(y, 8.0, 7.5), 1.0) }
        })),
        "hifi" => Some(Box::new(|x: f32, y: f32| {
            let r = (((x - 0.5 * w) / (0.7 * w)).powi(2) + (y / (0.65 * h)).powi(2)).sqrt();
            let mask = (1.0 - r).clamp(0.0, 1.0);
            if mask <= 0.0 {
                return 0.0;
            }
            let (dx, dy) = (stripe(x, 6.0, 1.0), stripe(y, 6.0, 1.0));
            mask * cover((dx * dx + dy * dy).sqrt(), 2.0)
        })),
        "club" => Some(Box::new(|x: f32, y: f32| {
            let k = std::f32::consts::FRAC_1_SQRT_2;
            let len = k * (w + h);
            let tpos = ((x - w / 2.0) * k + (y - h / 2.0) * k) / len + 0.5;
            let mask = (1.0 - tpos / 0.38).clamp(0.0, 1.0);
            if mask <= 0.0 { 0.0 } else { 0.7 * mask * cover(stripe(k * (x - y), 11.0, 10.5), 1.0) }
        })),
        "kissa" => Some(Box::new(|x: f32, y: f32| {
            let mask = (1.0 - (h - y) / (0.48 * h)).clamp(0.0, 1.0);
            if mask <= 0.0 { 0.0 } else { 0.75 * mask * cover(stripe(x, 23.0, 5.5).min(stripe(x, 23.0, 13.5)), 1.0) }
        })),
        _ => None,
    };
    let scan = matches!(t.scene, "hifi" | "netrunner");
    let sunk = t.p.surface_sunken.to_srgba_unmultiplied();
    let data = pix.data_mut();
    for py in 0..ph {
        let y = (py as f32 + 0.5) / s;
        // Scan lines: the third logical row of every three, surface-sunken at 55% × 0.5.
        let scan_a = if scan { 0.275 * cover(stripe(y, 3.0, 2.5), 1.0) } else { 0.0 };
        if texture.is_none() && scan_a <= 0.0 {
            continue;
        }
        for px in 0..pw {
            let i = (py * pw + px) * 4;
            let mut blend = |c: [u8; 4], a: f32| {
                if a <= 0.0 {
                    return;
                }
                for k in 0..3 {
                    data[i + k] = (data[i + k] as f32 * (1.0 - a) + c[k] as f32 * a).round() as u8;
                }
            };
            if let Some(f) = &texture {
                blend(line, f((px as f32 + 0.5) / s, y));
            }
            blend(sunk, scan_a);
        }
    }
}

/// What glass shows: the scene at a quarter size, blurred (three box passes ≈ a gaussian of
/// `sigma` device pixels) and saturated a little, as `backdrop-filter: blur() saturate(1.25)`.
fn glass_blur(pix: &tiny_skia::Pixmap, sigma: f32) -> ColorImage {
    const DOWN: usize = 4;
    let (w, h) = (pix.width() as usize, pix.height() as usize);
    let (dw, dh) = (w.div_ceil(DOWN), h.div_ceil(DOWN));
    let src = pix.data();
    let mut buf = vec![[0f32; 4]; dw * dh];
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            let o = &mut buf[(y / DOWN) * dw + x / DOWN];
            for c in 0..4 {
                o[c] += src[i + c] as f32;
            }
        }
    }
    for (i, px) in buf.iter_mut().enumerate() {
        let (x, y) = (i % dw, i / dw);
        let n = ((DOWN.min(w - x * DOWN)) * (DOWN.min(h - y * DOWN))) as f32;
        for c in px.iter_mut() {
            *c /= n;
        }
    }
    let s = sigma / DOWN as f32;
    if s > 0.3 {
        let r = ((((4.0 * s * s + 1.0).sqrt() - 1.0) / 2.0).round() as usize).max(1);
        let mut tmp = buf.clone();
        for _ in 0..3 {
            box_pass(&buf, &mut tmp, dw, dh, r, true);
            box_pass(&tmp, &mut buf, dw, dh, r, false);
        }
    }
    let mut out = Vec::with_capacity(dw * dh * 4);
    for px in &buf {
        let a = px[3];
        let (r, g, b) = (px[0], px[1], px[2]);
        let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let sat = |c: f32| (l + (c - l) * 1.25).clamp(0.0, a.max(0.0));
        out.extend_from_slice(&[sat(r) as u8, sat(g) as u8, sat(b) as u8, a as u8]);
    }
    ColorImage::from_rgba_premultiplied([dw, dh], &out)
}

fn box_pass(src: &[[f32; 4]], dst: &mut [[f32; 4]], w: usize, h: usize, r: usize, horizontal: bool) {
    let (len, lines) = if horizontal { (w, h) } else { (h, w) };
    let idx = |line: usize, i: usize| if horizontal { line * w + i } else { i * w + line };
    let k = 1.0 / (2 * r + 1) as f32;
    for line in 0..lines {
        let mut acc = [0f32; 4];
        // Edge pixels repeat outward.
        for j in 0..=2 * r {
            let i = (j as isize - r as isize).clamp(0, len as isize - 1) as usize;
            for c in 0..4 {
                acc[c] += src[idx(line, i)][c];
            }
        }
        for i in 0..len {
            let o = &mut dst[idx(line, i)];
            for c in 0..4 {
                o[c] = acc[c] * k;
            }
            let add = (i + r + 1).min(len - 1);
            let sub = (i as isize - r as isize).max(0) as usize;
            for c in 0..4 {
                acc[c] += src[idx(line, add)][c] - src[idx(line, sub)][c];
            }
        }
    }
}

// ---------- the moving layers ----------

/// Moving parts of the scene. `time` is seconds the scene has run (frozen only when motion is
/// off or the window is minimized), `rect` the window.
pub fn paint_live(painter: &Painter, rect: Rect, t: &Theme, time: f64, playing: bool, deck: bool) {
    if illustrated::known(t.scene) {
        if playing { illustrated::live(painter, rect, t, time, deck); }
        return;
    }
    let p = t.p;
    let (w, h) = (rect.width(), rect.height());
    let hz = rect.top() + horizon(h, deck);
    match t.scene {
        "synthwave" => grid_floor(painter, rect, hz, t, time, sun_x(deck)),
        "netrunner" => rain(painter, rect, &p, time),
        "club" => {
            let base = pos2(rect.left() + 0.5 * w, rect.top() - 0.06 * h);
            let swing = |period: f64, phase: f64| -> f32 {
                // alternate, eased in and out, between 32° and -26°
                let x = ((time / period + phase) % 2.0) as f32;
                let k = if x < 1.0 { x } else { 2.0 - x };
                32.0 + (-26.0 - 32.0) * ease_in_out(k)
            };
            beam(painter, base, 1.7 * h, swing(11.0, 0.35), p.accent, 0.9, 0.75);
            let base2 = pos2(rect.left() + 0.42 * w, rect.top() - 0.06 * h);
            beam(painter, base2, 1.7 * h, -swing(8.0, 1.2) + 6.0, p.book, 0.8, 0.65);
        }
        "cassette" => reels(painter, rect, t, time, playing, deck),
        "hearth" => cozy::hearth_live(painter, rect, t, time, deck),
        "lofi" => cozy::lofi_live(painter, rect, t, time, deck),
        "yatai" => cozy::yatai_live(painter, rect, t, time, deck),
        "train" => cozy::train_live(painter, rect, t, time, deck),
        "kissa" => steam(painter, rect, &p, time),
        "hifi" => {
            // The refresh band rolling down the glass every 7 s.
            let bh = 0.18 * h;
            let k = (time / 7.0).fract() as f32;
            let y = rect.top() - 0.2 * h + k * 7.0 * bh;
            let r = Rect::from_min_size(pos2(rect.left(), y), vec2(w, bh));
            vgradient(painter, r, &[(0.0, Color32::TRANSPARENT), (0.5, alpha(p.accent, 0.05)), (1.0, Color32::TRANSPARENT)]);
        }
        _ => {}
    }
}

thread_local! {
    /// The moving layers as this frame paints them (time, moving, deck), so a glass panel can
    /// show them faintly through its frost. None when they aren't drawn.
    static THROUGH: std::cell::Cell<Option<(f64, bool, bool)>> = const { std::cell::Cell::new(None) };
}

pub fn set_through(v: Option<(f64, bool, bool)>) {
    THROUGH.with(|c| c.set(v));
}

/// How far down the theme's top art reaches, in points from the window's top: Cassette's
/// stripes, the train's rail and straps, the stall's roof and lanterns. Page headings start below
/// it, so the art never runs through text or a button. `h` is the window's height.
pub fn ceiling(t: &Theme, h: f32) -> f32 {
    if illustrated::known(t.scene) { return 0.0; }
    match t.scene {
        "cassette" => 18.0,
        "train" => cozy::TRAIN_CEILING,
        "yatai" => cozy::yatai_ceiling(h),
        _ => 0.0,
    }
}

/// The moving layers inside glass panel `r`, faint, as if seen through the frost. Rain, beams,
/// steam and the grid pass; the tape's reels are an object, so they stay behind.
pub fn paint_through(painter: &Painter, r: Rect, window: Rect, t: &Theme) {
    let Some((time, moving, deck)) = THROUGH.with(|c| c.get()) else { return };
    // Keep illustrated motion out of text surfaces and avoid repainting particles per panel.
    if illustrated::known(t.scene) || t.scene == "cassette" {
        return;
    }
    let mut p = painter.with_clip_rect(r.intersect(painter.clip_rect()));
    // The train's lights rush past behind text, and the grid's lines strike through it: fainter.
    p.multiply_opacity(match t.scene {
        "synthwave" => 0.12,
        "train" => 0.22,
        _ => 0.35,
    });
    paint_live(&p, window, t, time, moving, deck);
}

/// True if the theme has anything that moves.
pub fn has_live(t: &Theme) -> bool {
    illustrated::known(t.scene) || matches!(t.scene, "synthwave" | "netrunner" | "club" | "cassette" | "kissa" | "hifi" | "hearth" | "lofi" | "yatai" | "train")
}

/// True if its motion goes in steps, like the pixel art it is.
pub fn stepped(t: &Theme) -> bool {
    illustrated::pixel(t.scene)
}

pub fn vgradient(painter: &Painter, r: Rect, stops: &[(f32, Color32)]) {
    let mut m = Mesh::default();
    for (i, (o, c)) in stops.iter().enumerate() {
        let y = r.top() + o * r.height();
        m.colored_vertex(pos2(r.left(), y), *c);
        m.colored_vertex(pos2(r.right(), y), *c);
        if i > 0 {
            let b = (i as u32 - 1) * 2;
            m.add_triangle(b, b + 1, b + 2);
            m.add_triangle(b + 1, b + 3, b + 2);
        }
    }
    painter.add(Shape::mesh(m));
}

/// A soft round light: full colour in the middle, gone at the edge.
pub fn soft_spot(painter: &Painter, c: Pos2, r: Vec2, color: Color32) {
    let mut m = Mesh::default();
    let n = 32;
    m.colored_vertex(c, color);
    let rings = [(0.45, 0.55), (0.75, 0.18), (1.0, 0.0)];
    for (ri, (f, a)) in rings.iter().enumerate() {
        for i in 0..n {
            let ang = i as f32 / n as f32 * std::f32::consts::TAU;
            m.colored_vertex(c + vec2(ang.cos() * r.x * f, ang.sin() * r.y * f), alpha(color, *a));
            let cur = 1 + (ri * n + i) as u32;
            let next = 1 + (ri * n + (i + 1) % n) as u32;
            if ri == 0 {
                m.add_triangle(0, cur, next);
            } else {
                let (pc, pn) = (cur - n as u32, next - n as u32);
                m.add_triangle(pc, cur, next);
                m.add_triangle(pc, next, pn);
            }
        }
    }
    painter.add(Shape::mesh(m));
}

/// Synthwave: the grid floor rolling towards you (`rotateX(72deg)`, perspective 420px).
fn grid_floor(painter: &Painter, rect: Rect, hz: f32, t: &Theme, time: f64, sx: f32) {
    let floor = Rect::from_min_max(pos2(rect.left(), hz), rect.max);
    let painter = painter.with_clip_rect(floor);
    let (d, a) = (420.0f32, 72f32.to_radians());
    let ox = rect.left() + rect.width() * sx;
    let project = |x: f32, v: f32| -> Option<Pos2> {
        let z = v * a.sin();
        if z >= d - 1.0 {
            return None;
        }
        let s = d / (d - z);
        Some(pos2(ox + (x - ox) * s, hz + v * a.cos() * s))
    };
    let col = alpha(t.p.accent, 0.75);
    let cell = 56.0;
    // Far enough to reach the bottom edge.
    let mut vmax = 0.0;
    while vmax < 400.0 && project(ox, vmax).is_some_and(|p| p.y < rect.bottom()) {
        vmax += 4.0;
    }
    let fade = |v: f32| (v / 32.0).clamp(0.0, 1.0);
    let off = ((time / 1.1).fract() as f32) * cell;
    let mut v = off;
    while v <= vmax + cell {
        if let Some(p0) = project(rect.left() - 1.5 * rect.width(), v)
            && let Some(p1) = project(rect.right() + 1.5 * rect.width(), v)
        {
            let s = d / (d - v * a.sin());
            painter.line_segment([p0, p1], Stroke::new((2.0 * s * a.cos()).clamp(0.6, 3.0), alpha(col, fade(v))));
        }
        v += cell;
    }
    let start = rect.left() - 1.5 * rect.width();
    let mut x = start;
    while x < rect.right() + 1.5 * rect.width() {
        let steps = 8;
        for i in 0..steps {
            let (v0, v1) = (vmax * i as f32 / steps as f32, vmax * (i + 1) as f32 / steps as f32);
            if let (Some(p0), Some(p1)) = (project(x, v0), project(x, v1)) {
                if p0.x.max(p1.x) < rect.left() - 4.0 || p0.x.min(p1.x) > rect.right() + 4.0 {
                    continue;
                }
                let s = d / (d - v1 * a.sin());
                painter.line_segment([p0, p1], Stroke::new((2.0 * s).clamp(1.0, 4.0), alpha(col, fade(v1))));
            }
        }
        x += cell;
    }
}

/// Netrunner: fine rain, slanted, fading out towards the street.
fn rain(painter: &Painter, rect: Rect, p: &crate::theme::Palette, time: f64) {
    let mut r = Rnd(5);
    let color = mix_ok(p.book, 70.0, p.ink);
    let h = rect.height();
    let skew = (-7f32).to_radians().tan();
    for _ in 0..38 {
        let xf = r.next() as f32;
        let len = 30.0 + r.int(90.0) as f32;
        let dur = 1.6 + r.next() * 2.8;
        let delay = -r.next() * 4.0;
        let k = (((time - delay) / dur).rem_euclid(1.0)) as f32;
        let y0 = -140.0 + k * (1.1 * h + 140.0);
        let (ya, yb) = (y0, y0 + len);
        // Fade towards 75% of the height.
        let fade = |y: f32| (1.0 - (y / (0.75 * h))).clamp(0.0, 1.0);
        let a = 0.22 * fade((ya + yb) / 2.0);
        if a <= 0.005 {
            continue;
        }
        let x = rect.left() + xf * rect.width();
        // skewX(-7deg) about the element's top-left corner: x shifts by y·tan(-7°).
        let pa = pos2(x - ya * skew, rect.top() + ya);
        let pb = pos2(x - yb * skew, rect.top() + yb);
        painter.line_segment([pa, pb], Stroke::new(1.0, alpha(color, a)));
    }
}

/// Club: a laser beam from above, swinging through haze.
fn beam(painter: &Painter, base: Pos2, len: f32, deg: f32, color: Color32, a: f32, reach: f32) {
    let ang = deg.to_radians();
    let dir = vec2(-ang.sin(), ang.cos());
    let n = vec2(dir.y, -dir.x);
    let end = base + dir * len * reach;
    // Haze around the beam, then the beam.
    for (wid, aa) in [(22.0, 0.07), (8.0, 0.14), (1.0, a)] {
        let mut m = Mesh::default();
        let c0 = alpha(color, aa);
        let c1 = Color32::TRANSPARENT;
        m.colored_vertex(base - n * wid / 2.0, c0);
        m.colored_vertex(base + n * wid / 2.0, c0);
        m.colored_vertex(end - n * wid / 2.0, c1);
        m.colored_vertex(end + n * wid / 2.0, c1);
        m.add_triangle(0, 1, 2);
        m.add_triangle(1, 3, 2);
        painter.add(Shape::mesh(m));
    }
}

/// Cassette: the two reels of a tape, turning while music plays.
fn reels(painter: &Painter, rect: Rect, t: &Theme, time: f64, playing: bool, deck: bool) {
    let vmin = rect.width().min(rect.height());
    let w = if deck { DECK_COLUMN } else { (0.46 * vmin).min(440.0) };
    let k = w / 420.0;
    let h = 170.0 * k;
    let (right, bottom) = open_corner(rect.width(), horizon(rect.height(), deck), deck);
    let origin = rect.min + vec2(right - w, bottom - h);
    let at = |x: f32, y: f32| origin + vec2(x * k, y * k);
    let col = alpha(t.p.line_strong, 0.45);
    let stroke = |px: f32| Stroke::new(px * k, col);
    painter.rect_stroke(Rect::from_min_max(at(2.0, 2.0), at(418.0, 158.0)), 22.0 * k, stroke(3.0), egui::StrokeKind::Middle);
    painter.rect_stroke(Rect::from_min_max(at(112.0, 54.0), at(308.0, 106.0)), 26.0 * k, stroke(2.0), egui::StrokeKind::Middle);
    for (cx, period) in [(106.0, 3.2), (314.0, 2.4)] {
        let rot = if playing || time > 0.0 { (time / period).fract() as f32 * std::f32::consts::TAU } else { 0.0 };
        let c = at(cx, 80.0);
        painter.circle_stroke(c, 58.0 * k, stroke(3.0));
        // Dashed ring: 6 on, 8 off around r = 34.
        let r = 34.0 * k;
        let circ = std::f32::consts::TAU * 34.0;
        let dashes = (circ / 14.0).floor() as usize;
        for i in 0..dashes {
            let a0 = rot + i as f32 / dashes as f32 * std::f32::consts::TAU;
            let a1 = a0 + 6.0 / 34.0;
            let pts: Vec<Pos2> = (0..=4).map(|j| c + Vec2::angled(a0 + (a1 - a0) * j as f32 / 4.0) * r).collect();
            painter.add(Shape::line(pts, stroke(10.0)));
        }
        painter.circle_filled(c, 14.0 * k, col);
        for i in 0..3 {
            let a = rot + i as f32 * std::f32::consts::TAU / 3.0 - std::f32::consts::FRAC_PI_2;
            let d = Vec2::angled(a);
            painter.line_segment([c + d * 30.0 * k, c + d * 50.0 * k], Stroke::new(6.0 * k, col));
        }
    }
}

/// Kissa: steam rising from a cup.
fn steam(painter: &Painter, rect: Rect, p: &crate::theme::Palette, time: f64) {
    let area_w = 140.0;
    let left = rect.right() - 0.14 * rect.width() - area_w;
    let bottom = rect.bottom();
    for (i, lx) in [(0, 0.30), (1, 0.46), (2, 0.14)] {
        let k = ((time + 3.0 * i as f64) / 9.0).fract() as f32;
        let e = ease_in_out(k);
        let op = if k < 0.3 { k / 0.3 } else { 1.0 - (k - 0.3) / 0.7 };
        let (dx, dy) = (28.0 * e, 40.0 + (-280.0 - 40.0) * e);
        let sx = 0.6 + 0.9 * e;
        let c = pos2(left + lx * area_w + 28.0 + dx, bottom - 90.0 + dy);
        soft_spot(painter, c, vec2(34.0 * sx, 100.0), alpha(p.ink, 0.09 * op));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_builds_valid_svg() {
        let fonts = Arc::new(usvg::fontdb::Database::new());
        for i in 0..crate::theme::THEME_COUNT {
            let spec = Spec { theme: Theme::get(i), w: 640, h: 420, scale: 1.0, tint: Theme::get(i).p.accent, deck: i % 2 == 1 };
            let svg = build_svg(&spec);
            let opt = usvg::Options { fontdb: fonts.clone(), ..Default::default() };
            usvg::Tree::from_str(&svg, &opt).unwrap_or_else(|e| panic!("{}: {e}", Theme::get(i).id));
        }
    }

    #[test]
    fn blur_keeps_a_flat_colour_flat() {
        let mut pix = tiny_skia::Pixmap::new(64, 48).unwrap();
        pix.fill(tiny_skia::Color::from_rgba8(90, 90, 90, 255));
        let img = glass_blur(&pix, 24.0);
        for px in &img.pixels {
            let [r, g, b, a] = px.to_array();
            assert_eq!(a, 255);
            assert!([r, g, b].iter().all(|&c| (c as i32 - 90).abs() <= 1), "{r} {g} {b}");
        }
    }
}

#[cfg(test)]
mod debug_render {
    #[test]
    #[ignore]
    fn dump_scenes() {
        let dir = std::path::PathBuf::from(std::env::var("ONGAKU_SCENE_DUMP").unwrap());
        let fonts = std::sync::Arc::new(super::font_db());
        for i in 0..crate::theme::THEME_COUNT {
            let t = crate::theme::Theme::get(i);
            let spec = super::Spec { theme: crate::theme::Theme::get(i), w: 1280, h: 820, scale: 1.5, tint: t.p.accent, deck: false };
            let svg = super::build_svg(&spec);
            let opt = super::usvg::Options { fontdb: fonts.clone(), ..Default::default() };
            let t0 = std::time::Instant::now();
            let tree = super::usvg::Tree::from_str(&svg, &opt).unwrap();
            let parse = t0.elapsed();
            let mut pix = super::tiny_skia::Pixmap::new(1920, 1230).unwrap();
            resvg::render(&tree, super::tiny_skia::Transform::from_scale(1.5, 1.5), &mut pix.as_mut());
            let draw = t0.elapsed() - parse;
            let b = super::glass_blur(&pix, 24.0);
            println!("{}: parse {:?} draw {:?} blur {:?} ({} bytes svg, {} px)", t.id, parse, draw, t0.elapsed() - parse - draw, svg.len(), b.pixels.len());
            let t0 = std::time::Instant::now();
            let (img, _) = super::render(&spec);
            println!("{}: whole scene in {:?}", t.id, t0.elapsed());
            let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            image::RgbaImage::from_raw(1920, 1230, rgba).unwrap().save(dir.join(format!("scene-{}.png", t.id))).unwrap();
        }
    }
}
