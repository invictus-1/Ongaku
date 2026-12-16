//! The cozy four: Hearth (a cabin fire on a snowy night), Lo-fi (a late-night room over a rainy
//! city), Yatai (a ramen stall under neon) and Last train (the city passing a train window).
//! Their still layers are SVG like the others'; what moves is painted each frame, and only while
//! music plays: snow, rain on the window, steam and lantern light, the city going by.

use std::fmt::Write;

use egui::{Color32, Painter, Rect, Stroke, pos2, vec2};

use super::{Rnd, Svg, horizon, soft_spot};
use crate::theme::{Theme, alpha, hex, mix_ok, rgb};

/// A number in 0..1 from an integer, for things that must be the same every frame.
fn hash(k: i64, salt: u64) -> f32 {
    let mut x = (k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ salt.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 29;
    (x >> 40) as f32 / (1u64 << 24) as f32
}

fn rect(g: &mut Svg, r: Rect, fill: &str, extra: &str) {
    let _ = write!(g.s, r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{fill}" {extra}/>"#, r.left(), r.top(), r.width(), r.height());
}

/// A soft round light in SVG: `color` at `a` in the middle, gone at radius `r`.
fn halo(g: &mut Svg, cx: f32, cy: f32, r: f32, color: Color32, a: f32) {
    let id = g.new_id("h");
    let c = hex(color);
    let _ = write!(
        g.defs,
        r#"<radialGradient id="{id}" gradientUnits="userSpaceOnUse" cx="{cx}" cy="{cy}" r="{r}"><stop offset="0" stop-color="{c}" stop-opacity="{a}"/><stop offset="0.45" stop-color="{c}" stop-opacity="{}"/><stop offset="1" stop-color="{c}" stop-opacity="0"/></radialGradient>"#,
        a * 0.35
    );
    let _ = write!(g.s, r#"<circle cx="{cx}" cy="{cy}" r="{r}" fill="url(#{id})"/>"#);
}

fn clip_to(g: &mut Svg, rects: &[(Rect, f32)]) -> String {
    let id = g.new_id("c");
    let _ = write!(g.defs, r#"<clipPath id="{id}">"#);
    for (r, rx) in rects {
        let _ = write!(g.defs, r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{rx}"/>"#, r.left(), r.top(), r.width(), r.height());
    }
    g.defs.push_str("</clipPath>");
    id
}

/// How the fire breathes: 0.55 to 1.
fn flicker(t: f64) -> f32 {
    let v = 0.5 + 0.22 * (t * 7.3).sin() + 0.16 * (t * 12.7 + 1.3).sin() + 0.12 * (t * 3.1 + 0.4).sin();
    (0.55 + 0.45 * v as f32).clamp(0.55, 1.0)
}

// ---------- Hearth ----------

/// The window: right of centre, high on the wall, so its top shows above the panels.
fn hearth_window(w: f32, h: f32, hz: f32) -> Rect {
    let ww = (0.2 * w).clamp(180.0, 330.0);
    let wh = (0.5 * hz).clamp(190.0, 400.0);
    Rect::from_min_size(pos2(w * 0.94 - ww, 0.08 * h), vec2(ww, wh))
}

pub(super) fn hearth(g: &mut Svg, t: &Theme, w: f32, h: f32, hz: f32) {
    let p = t.p;
    let wood = mix_ok(rgb(0x6b4329), 55.0, p.bg);
    // The floor, boards running away from the fire.
    let fl = g.vgrad(&[(0.0, mix_ok(p.accent, 30.0, p.bg), 1.0), (0.45, mix_ok(p.accent, 12.0, p.bg), 1.0), (1.0, p.bg, 1.0)]);
    rect(g, Rect::from_min_max(pos2(0.0, hz), pos2(w, h)), &format!("url(#{fl})"), "");
    let (mut y, mut gap) = (hz + 5.0, 5.0);
    while y < h {
        rect(g, Rect::from_min_size(pos2(0.0, y), vec2(w, 1.0)), &hex(p.line), r#"fill-opacity="0.7""#);
        gap *= 1.4;
        y += gap;
    }

    // Outside: a clear night, pines, snow on the ground.
    let r = hearth_window(w, h, hz);
    let clip = clip_to(g, &[(r, 0.0)]);
    let night = g.vgrad(&[(0.0, rgb(0x0b1430), 1.0), (0.7, rgb(0x1b3156), 1.0), (1.0, rgb(0x2d4a74), 1.0)]);
    let _ = write!(g.s, r#"<g clip-path="url(#{clip})">"#);
    rect(g, r, &format!("url(#{night})"), "");
    let (mx, my, mr) = (r.left() + 0.27 * r.width(), r.top() + 0.22 * r.height(), 0.07 * r.width());
    halo(g, mx, my, mr * 5.0, rgb(0xf4ead4), 0.28);
    let _ = write!(g.s, r##"<circle cx="{mx}" cy="{my}" r="{mr}" fill="#f4ead4"/>"##);
    let mut rn = Rnd(7);
    let ground = r.bottom() - 0.16 * r.height();
    for i in 0..8 {
        let x = r.left() + (i as f32 - 0.5 + rn.next() as f32 * 0.6) * r.width() / 6.5;
        let ph = r.height() * (0.24 + 0.22 * rn.next() as f32);
        let pw = ph * 0.42;
        let dark = if i % 2 == 0 { rgb(0x0a1226) } else { rgb(0x0f1a33) };
        let mut d = String::new();
        for k in 0..3 {
            let top = ground - ph + k as f32 * ph * 0.26;
            let half = pw * (0.32 + 0.24 * k as f32);
            let base = top + ph * 0.42;
            let _ = write!(d, "M{x} {top}L{} {base}L{} {base}Z", x + half, x - half);
        }
        let _ = write!(g.s, r#"<path d="{d}" fill="{}"/>"#, hex(dark));
    }
    let _ = write!(
        g.s,
        r##"<path d="M{} {ground}Q{} {} {} {ground}L{} {}L{} {}Z" fill="#d8e2f2" fill-opacity="0.9"/>"##,
        r.left() - 4.0,
        r.center().x,
        ground - 16.0,
        r.right() + 4.0,
        r.right() + 4.0,
        r.bottom(),
        r.left() - 4.0,
        r.bottom()
    );
    for _ in 0..28 {
        let (x, y) = (r.left() + rn.next() as f32 * r.width(), r.top() + rn.next() as f32 * (ground - r.top()));
        let _ = write!(g.s, r##"<circle cx="{x}" cy="{y}" r="{}" fill="#ffffff" fill-opacity="0.55"/>"##, 0.8 + rn.next() as f32);
    }
    g.s.push_str("</g>");
    // The frame, the cross of the mullions, the sill.
    let _ = write!(
        g.s,
        r#"<rect x="{}" y="{}" width="{}" height="{}" rx="3" fill="none" stroke="{}" stroke-width="14"/>"#,
        r.left() - 7.0,
        r.top() - 7.0,
        r.width() + 14.0,
        r.height() + 14.0,
        hex(wood)
    );
    rect(g, Rect::from_center_size(pos2(r.center().x, r.center().y), vec2(8.0, r.height())), &hex(wood), "");
    rect(g, Rect::from_center_size(pos2(r.center().x, r.top() + 0.48 * r.height()), vec2(r.width(), 8.0)), &hex(wood), "");
    rect(g, Rect::from_min_size(pos2(r.left() - 24.0, r.bottom() + 7.0), vec2(r.width() + 48.0, 12.0)), &hex(mix_ok(wood, 80.0, p.viz_mid)), r#"rx="2""#);
    // Warm light from the room on the frame's lower edge.
    rect(g, Rect::from_min_size(pos2(r.left() - 24.0, r.bottom() + 7.0), vec2(r.width() + 48.0, 2.0)), &hex(p.viz_mid), r#"fill-opacity="0.45""#);

    garland(g, t, w, h);
}

/// String lights draped across the top of the room.
fn garland(g: &mut Svg, t: &Theme, w: f32, h: f32) {
    let p = t.p;
    let (x0, y0, x1, y1) = (0.34 * w, -4.0, 1.02 * w, 6.0);
    let (xm, ym) = ((x0 + x1) / 2.0, (0.13 * h).min(150.0));
    let _ = write!(g.s, r#"<path d="M{x0} {y0}Q{xm} {ym} {x1} {y1}" fill="none" stroke="{}" stroke-width="1.4"/>"#, hex(mix_ok(p.bg, 60.0, p.line_strong)));
    let n = ((x1 - x0) / 48.0).floor() as usize;
    let colors = [p.viz_mid, p.viz_peak, p.accent];
    for i in 1..n {
        let k = i as f32 / n as f32;
        let x = (1.0 - k).powi(2) * x0 + 2.0 * (1.0 - k) * k * xm + k * k * x1;
        let y = (1.0 - k).powi(2) * y0 + 2.0 * (1.0 - k) * k * ym + k * k * y1 + 7.0;
        let c = colors[i % 3];
        halo(g, x, y, 22.0, c, 0.32);
        let _ = write!(g.s, r#"<ellipse cx="{x}" cy="{y}" rx="3" ry="4" fill="{}"/>"#, hex(c));
    }
}

pub(super) fn hearth_live(painter: &Painter, rect: Rect, t: &Theme, time: f64, deck: bool) {
    let (w, h) = (rect.width(), rect.height());
    let hz = horizon(h, deck);
    let r = hearth_window(w, h, hz).translate(rect.min.to_vec2());
    let snow = painter.with_clip_rect(r);
    let ground = r.bottom() - 0.16 * r.height();
    let span = ground - r.top() + 16.0;
    for i in 0..44 {
        let (a, b, c, d) = (hash(i, 1), hash(i, 2), hash(i, 3), hash(i, 4));
        let speed = 12.0 + 22.0 * b as f64;
        let y = (c as f64 * span as f64 + time * speed).rem_euclid(span as f64) as f32 - 8.0;
        let x = r.left() + a * r.width() + 5.0 * ((time * 0.7 + d as f64 * 6.3).sin() as f32);
        snow.circle_filled(pos2(x, r.top() + y), 0.9 + 1.4 * d, alpha(Color32::WHITE, 0.7));
    }
    // The fire, breathing in the corner.
    let f = flicker(time);
    soft_spot(painter, pos2(rect.left() + 0.06 * w, rect.bottom() - 0.04 * h), vec2(0.42 * w, 0.48 * h), alpha(t.p.accent, 0.16 * f));
    soft_spot(painter, pos2(rect.left() + 0.03 * w, rect.bottom()), vec2(0.2 * w, 0.24 * h), alpha(t.p.viz_mid, 0.12 * f));
}

// ---------- Lo-fi ----------

/// The big window over the city.
fn lofi_window(w: f32, h: f32, hz: f32) -> Rect {
    let top = 0.06 * h;
    Rect::from_min_max(pos2(0.36 * w, top), pos2(0.965 * w, (hz - 0.2 * h).max(top + 180.0)))
}

pub(super) fn lofi(g: &mut Svg, t: &Theme, w: f32, h: f32, hz: f32) {
    let p = t.p;
    let r = lofi_window(w, h, hz);
    let (rw, rh) = (r.width(), r.height());
    let clip = clip_to(g, &[(r, 0.0)]);
    let _ = write!(g.s, r#"<g clip-path="url(#{clip})">"#);
    let sky = g.vgrad(&[(0.0, mix_ok(p.bg, 84.0, rgb(0x3d4f8f)), 1.0), (0.55, mix_ok(p.bg, 76.0, rgb(0x6a4a8c)), 1.0), (1.0, mix_ok(p.bg, 58.0, p.accent), 1.0)]);
    rect(g, r, &format!("url(#{sky})"), "");
    let (mx, my, mr) = (r.left() + 0.8 * rw, r.top() + 0.2 * rh, (0.035 * rw).clamp(12.0, 30.0));
    halo(g, mx, my, mr * 6.0, p.viz_peak, 0.22);
    let _ = write!(g.s, r#"<circle cx="{mx}" cy="{my}" r="{mr}" fill="{}"/>"#, hex(p.viz_peak));
    // Two rows of buildings with their windows lit, the nearer one darker.
    let mut rn = Rnd(23);
    for (layer, tone, lo, hi, lit) in [(0, rgb(0x3b2f63), 0.22f32, 0.52f32, 0.2f64), (1, rgb(0x211a3e), 0.1, 0.3, 0.13)] {
        let fill = hex(mix_ok(p.bg, if layer == 0 { 72.0 } else { 86.0 }, tone));
        let mut bodies = String::new();
        let mut lights = String::new();
        let mut x = r.left() - 20.0;
        while x < r.right() {
            let bw = if layer == 0 { 34.0 + rn.int(44.0) as f32 } else { 56.0 + rn.int(70.0) as f32 };
            let bh = rh * (lo + (hi - lo) * rn.next() as f32);
            let top = r.bottom() - bh;
            let _ = write!(bodies, r#"<rect x="{x}" y="{top}" width="{bw}" height="{bh}"/>"#);
            let mut wy = top + 8.0;
            while wy < r.bottom() - 6.0 {
                let mut wx = x + 5.0;
                while wx < x + bw - 8.0 {
                    if rn.next() < lit {
                        let c = if rn.next() < 0.78 { p.viz_mid } else { p.book };
                        let _ = write!(lights, r#"<rect x="{wx}" y="{wy}" width="4" height="5" fill="{}" fill-opacity="{}"/>"#, hex(c), 0.45 + 0.3 * layer as f32);
                    }
                    wx += 9.0;
                }
                wy += 11.0;
            }
            x += bw + 2.0 + rn.int(6.0) as f32;
        }
        let _ = write!(g.s, r#"<g fill="{fill}">{bodies}</g>{lights}"#);
    }
    let haze = g.vgrad(&[(0.0, p.accent, 0.0), (1.0, p.accent, 0.2)]);
    rect(g, Rect::from_min_max(pos2(r.left(), r.bottom() - 0.35 * rh), r.max), &format!("url(#{haze})"), "");
    g.s.push_str("</g>");

    // The frame and its mullions, then the sill with a mug and a plant.
    let frame = hex(mix_ok(p.surface_raised, 70.0, p.bg));
    let _ = write!(
        g.s,
        r#"<rect x="{}" y="{}" width="{}" height="{}" rx="4" fill="none" stroke="{frame}" stroke-width="16"/>"#,
        r.left() - 8.0,
        r.top() - 8.0,
        rw + 16.0,
        rh + 16.0
    );
    for k in [1.0 / 3.0, 2.0 / 3.0] {
        rect(g, Rect::from_center_size(pos2(r.left() + k * rw, r.center().y), vec2(9.0, rh)), &frame, "");
    }
    rect(g, Rect::from_center_size(pos2(r.center().x, r.top() + 0.58 * rh), vec2(rw, 9.0)), &frame, "");
    let sill = Rect::from_min_size(pos2(r.left() - 30.0, r.bottom() + 8.0), vec2(rw + 60.0, 14.0));
    rect(g, sill, &hex(mix_ok(p.surface_raised, 84.0, p.ink)), r#"rx="2""#);
    // The mug.
    let (ux, uy) = (r.left() + 26.0, sill.top());
    let mug = hex(mix_ok(p.accent, 60.0, p.bg));
    let _ = write!(
        g.s,
        r#"<rect x="{ux}" y="{}" width="22" height="24" rx="3" fill="{mug}"/><path d="M{} {}a7 7 0 1 1 0 12" fill="none" stroke="{mug}" stroke-width="3"/>"#,
        uy - 24.0,
        ux + 22.0,
        uy - 19.0
    );
    // The plant: a pot and a spray of leaves.
    let (px, py) = (r.right() - 64.0, sill.top());
    let leaf = hex(mix_ok(p.book, 38.0, p.bg));
    for (ang, len) in [(-62.0f32, 46.0f32), (-30.0, 54.0), (-8.0, 60.0), (16.0, 52.0), (42.0, 44.0), (70.0, 34.0), (-84.0, 30.0)] {
        let _ = write!(
            g.s,
            r#"<ellipse cx="{px}" cy="{}" rx="7" ry="{}" fill="{leaf}" transform="rotate({ang} {px} {})"/>"#,
            py - 24.0 - len / 2.0,
            len / 2.0,
            py - 24.0
        );
    }
    let _ = write!(g.s, r#"<path d="M{} {}L{} {}L{} {py}L{} {py}Z" fill="{}"/>"#, px - 17.0, py - 28.0, px + 17.0, py - 28.0, px + 13.0, px - 13.0, hex(mix_ok(p.accent, 40.0, p.bg)));
}

pub(super) fn lofi_live(painter: &Painter, rect: Rect, t: &Theme, time: f64, deck: bool) {
    let (w, h) = (rect.width(), rect.height());
    let r = lofi_window(w, h, horizon(h, deck)).translate(rect.min.to_vec2());
    let glass = painter.with_clip_rect(r);
    let drop = mix_ok(t.p.ink, 55.0, t.p.viz_mid);
    let span = r.height() + 40.0;
    for i in 0..34 {
        let (a, b, c, d) = (hash(i, 11), hash(i, 12), hash(i, 13), hash(i, 14));
        // Drops hold, then run: the run is the first 40% of each cycle.
        let period = 3.0 + 5.0 * b as f64;
        let k = ((time + c as f64 * period) / period).fract() as f32;
        let run = (k / 0.4).min(1.0);
        let y = r.top() - 20.0 + (d * 0.3 + run * 0.9) * span * (0.5 + 0.5 * a);
        let x = r.left() + a * r.width() + 2.0 * (k * 9.0).sin();
        // In at the start of the cycle and out at its end, not gone between two frames.
        let op = (k / 0.06).min(1.0) * ((1.0 - k) / 0.15).min(1.0);
        let len = 6.0 + 26.0 * run * (1.0 - run) * 4.0;
        glass.line_segment([pos2(x, y - len), pos2(x, y)], Stroke::new(1.0, alpha(drop, 0.22 * op)));
        glass.circle_filled(pos2(x, y), 1.4 + 0.8 * d, alpha(drop, 0.5 * op));
    }
}

// ---------- Yatai ----------

/// Where the lanterns hang: the right part of the top edge.
fn lanterns(w: f32, h: f32) -> impl Iterator<Item = (f32, f32, f32)> {
    let s = lantern_size(h);
    [0.6f32, 0.71, 0.82, 0.93].into_iter().map(move |k| (k * w, 30.0 * s + 6.0, s))
}

fn lantern_size(h: f32) -> f32 {
    (h / 900.0).clamp(0.8, 1.25)
}

fn yatai_roof(h: f32) -> f32 {
    (0.03 * h).max(22.0)
}

/// How far down the roof and its lanterns reach: the bottom cap of the lowest one.
pub(super) fn yatai_ceiling(h: f32) -> f32 {
    let s = lantern_size(h);
    yatai_roof(h) + 30.0 * s + 6.0 + 25.0 * s + 2.5 * s
}

pub(super) fn yatai(g: &mut Svg, t: &Theme, w: f32, h: f32, hz: f32) {
    let p = t.p;
    // The street behind: towers fading into violet haze, with neon on them.
    let mut rn = Rnd(41);
    let mut far = String::new();
    let mut neon = String::new();
    let mut x = -20.0;
    while x < w {
        let bw = 34.0 + rn.int(60.0) as f32;
        let bh = hz * (0.22 + 0.4 * rn.next() as f32);
        let top = hz - bh;
        let _ = write!(far, r#"<rect x="{x}" y="{top}" width="{bw}" height="{bh}"/>"#);
        // A few windows still lit, warm against the violet.
        let mut wy = top + 10.0;
        while wy < hz - 8.0 {
            let mut wx = x + 5.0;
            while wx < x + bw - 6.0 {
                if rn.next() < 0.07 {
                    let _ = write!(neon, r#"<rect x="{wx}" y="{wy}" width="3" height="4" fill="{}" fill-opacity="0.45"/>"#, hex(p.viz_mid));
                }
                wx += 8.0;
            }
            wy += 12.0;
        }
        let q = rn.next();
        if q < 0.3 {
            let nx = x + 6.0 + rn.int((bw - 12.0).max(1.0) as f64) as f32;
            let _ = write!(neon, r#"<rect x="{nx}" y="{}" width="3" height="{}" fill="{}" fill-opacity="0.6"/>"#, top + 14.0, bh * 0.5, hex(p.book));
        } else if q < 0.5 {
            let _ = write!(neon, r#"<rect x="{}" y="{}" width="{}" height="3" fill="{}" fill-opacity="0.5"/>"#, x + 6.0, top + 10.0 + rn.int(30.0) as f32, bw - 12.0, hex(p.accent));
        }
        x += bw + 3.0 + rn.int(10.0) as f32;
    }
    let _ = write!(g.s, r#"<g fill="{}">{far}</g>{neon}"#, hex(mix_ok(p.bg, 70.0, rgb(0x34275e))));
    let haze = g.vgrad(&[(0.0, p.book, 0.0), (1.0, p.book, 0.22)]);
    rect(g, Rect::from_min_max(pos2(0.0, hz * 0.55), pos2(w, hz)), &format!("url(#{haze})"), "");
    // Two signs in the street.
    for (sx, word, tone) in [(0.5 * w, "屋台", p.book), (0.73 * w, "麺", p.accent)] {
        let n = word.chars().count() as f32;
        let sy = hz - 150.0 - n * 24.0;
        let c = hex(tone);
        let _ = write!(g.s, r#"<rect x="{}" y="{}" width="40" height="{}" rx="8" fill="{c}" fill-opacity="0.1"/>"#, sx - 7.0, sy - 7.0, n * 24.0 + 28.0);
        let _ = write!(g.s, r#"<rect x="{sx}" y="{sy}" width="26" height="{}" rx="3" fill="{}" stroke="{c}" stroke-width="1.5"/>"#, n * 24.0 + 14.0, hex(mix_ok(p.bg, 82.0, tone)));
        for (i, ch) in word.chars().enumerate() {
            let _ = write!(g.s, r#"<text x="{}" y="{}" text-anchor="middle" font-family="Yu Gothic" font-weight="700" font-size="17" fill="{c}">{ch}</text>"#, sx + 13.0, sy + 26.0 + i as f32 * 24.0);
        }
    }
    // The counter, warm from the lanterns, and a bowl on it.
    let ct = hz - 30.0;
    let counter = g.vgrad(&[(0.0, mix_ok(p.accent, 34.0, rgb(0x2a1608)), 1.0), (0.3, mix_ok(p.accent, 14.0, p.bg), 1.0), (1.0, p.bg, 1.0)]);
    rect(g, Rect::from_min_max(pos2(0.0, ct), pos2(w, h)), &format!("url(#{counter})"), "");
    rect(g, Rect::from_min_size(pos2(0.0, ct), vec2(w, 2.0)), &hex(p.viz_mid), r#"fill-opacity="0.5""#);
    let (bx, by) = (0.88 * w, ct);
    let _ = write!(
        g.s,
        r#"<path d="M{} {by}a38 26 0 0 0 76 0Z" fill="{}"/><rect x="{}" y="{}" width="80" height="4" rx="2" fill="{}"/>"#,
        bx - 38.0,
        hex(mix_ok(rgb(0x7a1e14), 60.0, p.bg)),
        bx - 40.0,
        by - 2.0,
        hex(mix_ok(p.viz_mid, 55.0, p.bg))
    );
    // The stall's roof edge and its lanterns.
    let roof = yatai_roof(h);
    rect(g, Rect::from_min_size(pos2(0.0, 0.0), vec2(w, roof)), &hex(mix_ok(p.bg, 70.0, rgb(0x3a2214))), "");
    rect(g, Rect::from_min_size(pos2(0.0, roof - 2.0), vec2(w, 2.0)), &hex(p.accent), r#"fill-opacity="0.35""#);
    for (lx, ly, s) in lanterns(w, h) {
        let (rx, ry) = (19.0 * s, 25.0 * s);
        let cy = roof + ly;
        halo(g, lx, cy, 80.0 * s, p.accent, 0.4);
        let id = g.new_id("l");
        let _ = write!(
            g.defs,
            r#"<radialGradient id="{id}" cx="0.45" cy="0.4" r="0.7"><stop offset="0" stop-color="{}"/><stop offset="0.6" stop-color="{}"/><stop offset="1" stop-color="{}"/></radialGradient>"#,
            hex(p.viz_peak),
            hex(p.accent),
            hex(mix_ok(p.accent, 60.0, rgb(0xa8201a)))
        );
        let _ = write!(g.s, r#"<line x1="{lx}" y1="{roof}" x2="{lx}" y2="{}" stroke="{}" stroke-width="1.2"/>"#, cy - ry, hex(p.line_strong));
        let _ = write!(g.s, r#"<ellipse cx="{lx}" cy="{cy}" rx="{rx}" ry="{ry}" fill="url(#{id})"/>"#);
        for k in [-0.5f32, 0.0, 0.5] {
            let yy = cy + k * ry;
            let half = rx * (1.0 - k * k).sqrt();
            let _ = write!(g.s, r#"<line x1="{}" y1="{yy}" x2="{}" y2="{yy}" stroke="{}" stroke-opacity="0.35" stroke-width="1"/>"#, lx - half, lx + half, hex(rgb(0x3a0d06)));
        }
        let cap = hex(mix_ok(p.bg, 50.0, rgb(0x1a0d08)));
        rect(g, Rect::from_center_size(pos2(lx, cy - ry), vec2(rx * 0.9, 5.0 * s)), &cap, r#"rx="1.5""#);
        rect(g, Rect::from_center_size(pos2(lx, cy + ry), vec2(rx * 0.9, 5.0 * s)), &cap, r#"rx="1.5""#);
        let _ = write!(g.s, r#"<text x="{lx}" y="{}" text-anchor="middle" font-family="Yu Gothic" font-weight="700" font-size="{}" fill="{}" fill-opacity="0.75">麺</text>"#, cy + 7.0 * s, 18.0 * s, hex(rgb(0x3a0d06)));
    }
}

pub(super) fn yatai_live(painter: &Painter, rect: Rect, t: &Theme, time: f64, deck: bool) {
    let p = t.p;
    let (w, h) = (rect.width(), rect.height());
    let hz = horizon(h, deck);
    super::rain(painter, rect, &p, time);
    let roof = yatai_roof(h);
    for (i, (lx, ly, s)) in lanterns(w, h).enumerate() {
        let f = flicker(time * 0.6 + i as f64 * 1.7);
        soft_spot(painter, rect.min + vec2(lx, roof + ly), vec2(70.0 * s, 70.0 * s), alpha(p.accent, 0.12 * f));
    }
    // Steam from the bowl.
    let (bx, by) = (rect.left() + 0.88 * w, rect.top() + hz - 30.0);
    for i in 0..3 {
        let k = ((time + 2.6 * i as f64) / 7.0).fract() as f32;
        let op = if k < 0.25 { k / 0.25 } else { 1.0 - (k - 0.25) / 0.75 };
        let c = pos2(bx - 14.0 + 14.0 * i as f32 + 18.0 * k, by - 20.0 - 190.0 * k);
        soft_spot(painter, c, vec2(18.0 + 26.0 * k, 46.0 + 30.0 * k), alpha(p.ink, 0.1 * op));
    }
}

// ---------- Last train ----------

/// The hand rail's centre, and how far below it a strap's ring hangs (its centre; radius 10).
const RAIL: f32 = 14.0;
const STRAP: f32 = 36.0;
/// The bottom of the straps' rings, their stroke included.
pub(super) const TRAIN_CEILING: f32 = RAIL + STRAP + 10.0 + 1.5;

/// The window panes along the car, with pillars between them.
fn train_panes(w: f32, h: f32, hz: f32) -> Vec<Rect> {
    // Under the page headings, so the frames don't run through them.
    let top = (0.15 * h).max(120.0);
    let bottom = (hz - 0.2 * h).max(top + 170.0);
    let pane = (0.4 * w).clamp(360.0, 760.0);
    let mut out = Vec::new();
    let mut x = -0.22 * pane;
    while x < w {
        out.push(Rect::from_min_max(pos2(x, top), pos2(x + pane, bottom)));
        x += pane + 30.0;
    }
    out
}

pub(super) fn train(g: &mut Svg, t: &Theme, w: f32, h: f32, hz: f32) {
    let p = t.p;
    let panes = train_panes(w, h, hz);
    let (top, bottom) = (panes[0].top(), panes[0].bottom());
    // The car: wall panels above and below the windows.
    let wall = mix_ok(p.surface_raised, 55.0, p.bg);
    rect(g, Rect::from_min_max(pos2(0.0, 0.0), pos2(w, top)), &hex(wall), "");
    rect(g, Rect::from_min_max(pos2(0.0, bottom), pos2(w, h)), &hex(wall), "");
    // Outside: night over the city, with the far skyline standing still.
    let clip = clip_to(g, &panes.iter().map(|r| (*r, 16.0)).collect::<Vec<_>>());
    let _ = write!(g.s, r#"<g clip-path="url(#{clip})">"#);
    let sky = g.vgrad(&[(0.0, mix_ok(p.bg, 92.0, p.book), 1.0), (0.7, mix_ok(p.bg, 78.0, p.book), 1.0), (1.0, mix_ok(p.bg, 62.0, p.accent), 1.0)]);
    rect(g, Rect::from_min_max(pos2(0.0, top), pos2(w, bottom)), &format!("url(#{sky})"), "");
    let wh = bottom - top;
    let mut rn = Rnd(53);
    let mut far = String::new();
    let mut lights = String::new();
    let mut x = -10.0;
    while x < w {
        let bw = 26.0 + rn.int(40.0) as f32;
        let bh = wh * (0.18 + 0.3 * rn.next() as f32);
        let bt = bottom - bh;
        let _ = write!(far, r#"<rect x="{x}" y="{bt}" width="{bw}" height="{bh}"/>"#);
        for _ in 0..(bh / 30.0) as usize {
            if rn.next() < 0.5 {
                let _ = write!(lights, r#"<rect x="{}" y="{}" width="3" height="3"/>"#, x + 4.0 + rn.int((bw - 8.0) as f64) as f32, bt + 6.0 + rn.int((bh - 12.0) as f64) as f32);
            }
        }
        x += bw + 2.0 + rn.int(8.0) as f32;
    }
    let _ = write!(g.s, r#"<g fill="{}">{far}</g><g fill="{}" fill-opacity="0.45">{lights}</g>"#, hex(mix_ok(p.bg, 80.0, rgb(0x22355e))), hex(p.viz_mid));
    g.s.push_str("</g>");
    // Pane frames, with a faint reflection across the glass.
    let frame = hex(mix_ok(p.line_strong, 55.0, p.bg));
    for r in &panes {
        let _ = write!(g.s, r#"<rect x="{}" y="{}" width="{}" height="{}" rx="16" fill="none" stroke="{frame}" stroke-width="6"/>"#, r.left(), r.top(), r.width(), r.height());
        let _ = write!(
            g.s,
            r#"<path d="M{} {}L{} {}L{} {}L{} {}Z" fill="{}" fill-opacity="0.05"/>"#,
            r.left() + 0.12 * r.width(),
            r.top(),
            r.left() + 0.3 * r.width(),
            r.top(),
            r.left() + 0.12 * r.width(),
            r.bottom(),
            r.left() - 0.06 * r.width(),
            r.bottom(),
            hex(p.ink)
        );
    }
    // The hand rail along the ceiling, and its straps (the page headings start below them).
    let rail = RAIL;
    let metal = hex(mix_ok(p.line_strong, 75.0, p.ink));
    rect(g, Rect::from_min_size(pos2(0.0, rail - 2.0), vec2(w, 4.0)), &metal, r#"fill-opacity="0.8""#);
    let mut sx = 60.0;
    while sx < w {
        if sx < 0.6 * w {
            sx += 150.0;
            continue;
        }
        let _ = write!(
            g.s,
            r#"<line x1="{sx}" y1="{rail}" x2="{sx}" y2="{}" stroke="{}" stroke-width="5"/><circle cx="{sx}" cy="{}" r="10" fill="none" stroke="{metal}" stroke-width="3"/>"#,
            rail + 26.0,
            hex(mix_ok(p.book, 40.0, p.bg)),
            rail + STRAP
        );
        sx += 150.0;
    }
    // The seat backs below the windows: blue moquette.
    let seat_top = bottom + 0.045 * h;
    let seat = g.vgrad(&[(0.0, mix_ok(p.book, 30.0, p.bg), 1.0), (1.0, mix_ok(p.book, 14.0, p.bg), 1.0)]);
    let _ = write!(g.s, r#"<rect x="-20" y="{seat_top}" width="{}" height="{}" rx="18" fill="url(#{seat})"/>"#, w + 40.0, (h - seat_top).max(0.0));
}

pub(super) fn train_live(painter: &Painter, rect: Rect, t: &Theme, time: f64, deck: bool) {
    let p = t.p;
    let (w, h) = (rect.width(), rect.height());
    let panes = train_panes(w, h, horizon(h, deck));
    let (top, bottom) = (panes[0].top(), panes[0].bottom());
    let wh = bottom - top;
    let near = mix_ok(p.bg, 84.0, rgb(0x15223f));
    for pane in &panes {
        let pp = painter.with_clip_rect(pane.translate(rect.min.to_vec2()));
        // Buildings nearer the line, going by.
        let off = time * 70.0;
        let first = ((off - 120.0) / 90.0).floor() as i64;
        let last = ((off + w as f64 + 120.0) / 90.0).ceil() as i64;
        for k in first..=last {
            let x = rect.left() + (k as f64 * 90.0 - off) as f32;
            let bw = 50.0 + 46.0 * hash(k, 21);
            let bh = wh * (0.12 + 0.3 * hash(k, 22));
            let r = Rect::from_min_max(pos2(x, rect.top() + bottom - bh), pos2(x + bw, rect.top() + bottom));
            pp.rect_filled(r, 0.0, near);
            for j in 0..4 {
                if hash(k * 7 + j, 23) < 0.55 {
                    let lx = r.left() + 6.0 + (bw - 14.0) * hash(k * 7 + j, 24);
                    let ly = r.top() + 8.0 + (bh - 16.0).max(0.0) * hash(k * 7 + j, 25);
                    pp.rect_filled(Rect::from_min_size(pos2(lx, ly), vec2(4.0, 4.0)), 0.0, alpha(p.viz_mid, 0.7));
                }
            }
        }
        // Street lights rushing past, stretched by the speed.
        let off = time * 260.0;
        let first = ((off - 200.0) / 520.0).floor() as i64;
        let last = ((off + w as f64 + 200.0) / 520.0).ceil() as i64;
        for k in first..=last {
            let x = rect.left() + (k as f64 * 520.0 - off) as f32 + 80.0 * hash(k, 31);
            let y = rect.top() + bottom - wh * (0.42 + 0.12 * hash(k, 32));
            soft_spot(&pp, pos2(x, y), vec2(110.0, 44.0), alpha(p.accent, 0.3));
            pp.circle_filled(pos2(x, y), 3.0, alpha(p.viz_peak, 0.6));
        }
    }
}
