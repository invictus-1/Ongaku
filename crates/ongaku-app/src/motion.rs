//! The motion system (design/project/motion.md): one clock, and each theme's way of moving.
//!
//! Input always lands on the new state at once; motion only changes how the way there is
//! drawn. Everything here reads egui's clock and asks for frames only while something moves,
//! so a still window still costs nothing.

use std::cell::Cell;
use std::f32::consts::PI;

use egui::{Color32, Context, Id, Painter, Pos2, Rect, Stroke, Vec2, pos2, vec2};

use crate::settings::Motion;
use crate::theme::alpha;

/// How a theme moves: one of the eight shapes in motion.md, shared by the themes that feel alike.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Feel {
    /// Studio, Lo-fi, Last train: soft landings, springy selections.
    Smooth,
    /// Liner notes: unhurried, like paper.
    Ink,
    /// Hi-Fi: a fluorescent display, in steps and flickers.
    Phosphor,
    /// Cassette: toy-like, with overshoot.
    Bouncy,
    /// Club: hard cuts.
    Snap,
    /// Kissa, Hearth: slow and warm.
    Slow,
    /// Netrunner: glitches and colour splits.
    Glitch,
    /// Synthwave, Yatai: neon that flickers on and scans in.
    Neon,
}

impl Feel {
    pub fn of(scene: &str) -> Feel {
        match scene {
            "liner" | "tide" => Feel::Ink,
            "hifi" | "orbit" => Feel::Phosphor,
            "cassette" => Feel::Bouncy,
            "club" => Feel::Snap,
            "kissa" | "hearth" | "canal" | "garden" => Feel::Slow,
            "netrunner" => Feel::Glitch,
            "synthwave" | "yatai" | "metro" => Feel::Neon,
            _ => Feel::Smooth,
        }
    }

    /// Durations are motion.md's, stretched or cut by the feel.
    fn pace(self) -> f32 {
        match self {
            Feel::Slow => 1.35,
            Feel::Ink => 1.15,
            Feel::Snap => 0.6,
            _ => 1.0,
        }
    }
}

thread_local! {
    static NOW: Cell<(Feel, Motion)> = const { Cell::new((Feel::Smooth, Motion::Full)) };
}

/// Set once a frame from the theme and Settings (Off also when Windows' animations are off).
pub fn set(feel: Feel, level: Motion) {
    NOW.with(|c| c.set((feel, level)));
}

pub fn feel() -> Feel {
    NOW.with(|c| c.get().0)
}

/// Anything moves at all.
pub fn on() -> bool {
    NOW.with(|c| c.get().1) != Motion::Off
}

/// The bigger moments too: entrances, bursts, glitches, theme reveals.
pub fn full() -> bool {
    NOW.with(|c| c.get().1) == Motion::Full
}

fn now(ctx: &Context) -> f64 {
    ctx.input(|i| i.time)
}

// ---------- curves ----------

/// Fast start, soft landing (`--og-ease-out`).
pub fn ease_out(k: f32) -> f32 {
    1.0 - (1.0 - k.clamp(0.0, 1.0)).powi(3)
}

/// A small overshoot (`--og-ease-spring`).
pub fn spring(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    let c1 = 1.5;
    let c3 = c1 + 1.0;
    1.0 + c3 * (k - 1.0).powi(3) + c1 * (k - 1.0).powi(2)
}

pub fn in_out(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    if k < 0.5 { 4.0 * k * k * k } else { 1.0 - (-2.0 * k + 2.0).powi(3) / 2.0 }
}

fn steps(k: f32, n: f32) -> f32 {
    ((k * n).floor() / n).min(1.0)
}

/// The feel's curve for something you touched (selections, presses).
fn touched(k: f32) -> f32 {
    match feel() {
        Feel::Smooth | Feel::Bouncy => spring(k),
        Feel::Slow => in_out(k),
        Feel::Snap => 1.0,
        Feel::Phosphor => steps(k, 4.0),
        Feel::Glitch => steps(k, 3.0),
        Feel::Ink | Feel::Neon => ease_out(k),
    }
}

// ---------- building blocks ----------

/// 0 to 1 following `hot`: hover highlights fade in (160 ms) rather than snap.
pub fn hover(ctx: &Context, id: Id, hot: bool) -> f32 {
    if !on() || feel() == Feel::Snap {
        return f32::from(u8::from(hot));
    }
    let k = ctx.animate_bool_with_time_and_easing(id, hot, 0.16 * feel().pace(), ease_out);
    match feel() {
        // A tube warming up: a dip on the way.
        Feel::Phosphor | Feel::Neon if hot && k < 1.0 => {
            if (0.35..0.5).contains(&k) { k * 0.4 } else { k }
        }
        _ => k,
    }
}

/// How far a button is held in, 0 to 1 (90 ms).
pub fn press(ctx: &Context, id: Id, down: bool) -> f32 {
    if !on() {
        return 0.0;
    }
    ctx.animate_bool_with_time(id, down, 0.09)
}

/// The size a pressed thing is drawn at.
pub fn press_scale(k: f32) -> f32 {
    let depth = match feel() {
        Feel::Bouncy => 0.12,
        Feel::Snap => 0.0,
        Feel::Ink => 0.03,
        Feel::Slow => 0.04,
        _ => 0.07,
    };
    1.0 - depth * k
}

/// A value gliding to `target` over `secs` in the feel's curve: selection indicators.
pub fn glide(ctx: &Context, id: Id, target: f32, secs: f32) -> f32 {
    if !on() {
        return target;
    }
    let t = now(ctx);
    let secs = secs * feel().pace();
    let eval = |(from, to, start): (f32, f32, f64)| {
        let k = ((t - start) as f32 / secs).clamp(0.0, 1.0);
        (from + (to - from) * touched(k), k)
    };
    let st = ctx.data_mut(|d| {
        let e = d.get_temp_mut_or_insert_with(id, || (target, target, t - 10.0));
        if e.1 != target {
            let (cur, _) = eval(*e);
            *e = (cur, target, t);
        }
        *e
    });
    let (v, k) = eval(st);
    if k < 1.0 {
        ctx.request_repaint();
    }
    v
}

/// Starts a moment (a pop, a ring, a swap) now.
pub fn fire(ctx: &Context, id: Id) {
    if on() {
        let t = now(ctx);
        ctx.data_mut(|d| d.insert_temp(id, t));
    }
}

/// The progress (0 to 1) of a moment that is running.
pub fn moment(ctx: &Context, id: Id, secs: f32) -> Option<f32> {
    let start: f64 = ctx.data(|d| d.get_temp(id))?;
    let k = (now(ctx) - start) as f32 / (secs * feel().pace());
    if !(0.0..1.0).contains(&k) {
        ctx.data_mut(|d| d.remove::<f64>(id));
        return None;
    }
    ctx.request_repaint();
    Some(k)
}

/// True on the frame `value` stops being what it was (and not on the first sight of it).
pub fn changed<T: Clone + PartialEq + Send + Sync + 'static>(ctx: &Context, id: Id, value: &T) -> bool {
    ctx.data_mut(|d| {
        let prev: Option<T> = d.get_temp(id);
        d.insert_temp(id, value.clone());
        prev.is_some_and(|p| p != *value)
    })
}

// ---------- moments ----------

/// A pop: up past full size and back (likes, toggles).
pub fn pop(k: f32) -> f32 {
    match feel() {
        Feel::Snap => 1.0 + 0.25 * f32::from(u8::from(k < 0.25)),
        Feel::Phosphor | Feel::Glitch => 1.0 + 0.2 * f32::from(u8::from(((k * 6.0) as u32).is_multiple_of(2) && k < 0.7)),
        _ => 1.0 + 0.32 * (k * PI).sin() * (1.0 - k),
    }
}

/// Dots (square bits in Netrunner and Hi-Fi) flying out of `c`.
pub fn burst(p: &Painter, c: Pos2, k: f32, color: Color32) {
    let e = ease_out(k);
    let square = matches!(feel(), Feel::Glitch | Feel::Phosphor);
    for i in 0..8 {
        let a = i as f32 / 8.0 * 2.0 * PI + 0.3;
        let d = 9.0 + 13.0 * e;
        let at = c + vec2(a.cos(), a.sin()) * d;
        let size = 2.2 * (1.0 - k) + 0.4;
        let col = alpha(color, 1.0 - k);
        if square {
            p.rect_filled(Rect::from_center_size(at, Vec2::splat(size * 1.6)), 0.0, col);
        } else {
            p.circle_filled(at, size, col);
        }
    }
}

/// One ring going out from a button (play / pause).
pub fn ring(p: &Painter, c: Pos2, r: f32, k: f32, color: Color32) {
    let e = ease_out(k);
    p.circle_stroke(c, r * (1.0 + 0.55 * e), Stroke::new(2.5 * (1.0 - k) + 0.5, alpha(color, 0.7 * (1.0 - k))));
}

const KATAKANA: &[char] = &['ア', 'カ', 'サ', 'タ', 'ナ', 'ハ', 'マ', 'ヤ', 'ラ', 'ワ', 'キ', 'シ', 'チ', 'ニ', 'ヒ', 'ミ', 'リ', 'ン', 'ヲ', 'ネ'];

/// A title arriving the theme's way: decrypting from katakana in Netrunner, typed with a
/// block cursor on Hi-Fi, as it is everywhere else. `k` is 0 to 1; the real text by 1.
pub fn fx_text(text: &str, k: f32, seed: u32) -> String {
    if !full() || k >= 1.0 {
        return text.to_string();
    }
    let n = text.chars().count();
    let shown = (n as f32 * k).ceil() as usize;
    match feel() {
        Feel::Glitch => text
            .chars()
            .enumerate()
            .map(|(i, ch)| {
                if i < shown || ch == ' ' {
                    ch
                } else {
                    let h = (i as u32).wrapping_mul(2_654_435_761) ^ seed.wrapping_mul(40_503);
                    KATAKANA[(h >> 7) as usize % KATAKANA.len()]
                }
            })
            .collect(),
        Feel::Phosphor => {
            let mut s: String = text.chars().take(shown).collect();
            s.push('▌');
            s
        }
        _ => text.to_string(),
    }
}

// ---------- pages ----------

/// How a page is drawn while it arrives.
#[derive(Clone, Copy)]
pub struct Entrance {
    pub offset: Vec2,
    pub opacity: f32,
    /// Synthwave and Yatai scan in from the top: how much is drawn so far.
    pub reveal: f32,
}

impl Entrance {
    pub const STILL: Entrance = Entrance { offset: Vec2::ZERO, opacity: 1.0, reveal: 1.0 };
}

/// A view's entrance, from the frame `key` changes: the theme's from the table in motion.md.
pub fn entrance(ctx: &Context, key: &str) -> Entrance {
    let id = Id::unique("og-entrance");
    if changed(ctx, id.with("key"), &key.to_string()) {
        fire(ctx, id);
        fire(ctx, id.with("rows"));
    }
    if !full() {
        return Entrance::STILL;
    }
    let secs = match feel() {
        Feel::Snap => 0.26 / 0.6,
        Feel::Phosphor => 0.42,
        Feel::Bouncy => 0.46,
        Feel::Glitch => 0.38,
        Feel::Neon => 0.52,
        Feel::Ink => 0.44 / 1.15,
        Feel::Slow => 0.56 / 1.35,
        Feel::Smooth => 0.38,
    };
    let Some(k) = moment(ctx, id, secs) else { return Entrance::STILL };
    let e = ease_out(k);
    match feel() {
        Feel::Snap => Entrance { offset: vec2(-20.0 * (1.0 - e), 0.0), opacity: 1.0, reveal: 1.0 },
        Feel::Phosphor => Entrance { offset: Vec2::ZERO, opacity: if ((k * 12.0) as u32).is_multiple_of(3) && k < 0.7 { 0.25 } else { steps(k, 12.0).max(0.2) }, reveal: 1.0 },
        Feel::Bouncy => Entrance { offset: vec2(0.0, 14.0 * (1.0 - spring(k))), opacity: e, reveal: 1.0 },
        Feel::Glitch => {
            let jitter = if k < 0.45 { [6.0, -9.0, 4.0, -3.0, 8.0, -5.0][((k * 40.0) as usize) % 6] * (1.0 - k / 0.45) } else { 0.0 };
            Entrance { offset: vec2(jitter, 0.0), opacity: if k < 0.12 { 0.4 } else { 1.0 }, reveal: 1.0 }
        }
        Feel::Neon => Entrance { offset: Vec2::ZERO, opacity: 0.6 + 0.4 * e, reveal: e },
        Feel::Slow | Feel::Ink | Feel::Smooth => Entrance { offset: vec2(0.0, 12.0 * (1.0 - e)), opacity: e, reveal: 1.0 },
    }
}

/// Rows and tiles arriving one after another: the stagger stops at 14 so long lists don't wait.
pub fn stagger(ctx: &Context, i: usize) -> f32 {
    if !full() {
        return 1.0;
    }
    let Some(k) = moment_peek(ctx, Id::unique("og-entrance").with("rows")) else { return 1.0 };
    let delay = 0.03 * i.min(14) as f32;
    ease_out(((k - delay) / 0.25).clamp(0.0, 1.0))
}

/// Seconds since the page's entrance started, if it is still in its first second.
fn moment_peek(ctx: &Context, id: Id) -> Option<f32> {
    let start: f64 = ctx.data(|d| d.get_temp(id))?;
    let s = (now(ctx) - start) as f32;
    (s < 1.0).then(|| {
        ctx.request_repaint();
        s
    })
}

// ---------- theme switch ----------

/// The old theme's colour going away from where the new one was picked.
#[derive(Clone, Copy)]
pub struct Switch {
    pub old: Color32,
    pub glow: Color32,
    pub at: Pos2,
    pub start: f64,
}

/// Paints the switch over everything; false once it's done.
pub fn paint_switch(ctx: &Context, s: &Switch, screen: Rect) -> bool {
    let secs = 0.52 * feel().pace();
    let k = ((now(ctx) - s.start) as f32 / secs).clamp(0.0, 1.0);
    if k >= 1.0 || !full() {
        return false;
    }
    ctx.request_repaint();
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::unique("og-switch")));
    let e = ease_out(k);
    match feel() {
        // A page wipe, or a hard one with a flash on its edge.
        Feel::Ink | Feel::Snap => {
            let x = screen.left() + screen.width() * if feel() == Feel::Snap { steps(k, 6.0) } else { e };
            p.rect_filled(Rect::from_min_max(pos2(x, screen.top()), screen.max), 0.0, s.old);
            let edge = if feel() == Feel::Snap { Color32::WHITE } else { alpha(s.glow, 0.6) };
            p.rect_filled(Rect::from_min_max(pos2(x - 2.0, screen.top()), pos2(x + 2.0, screen.bottom())), 0.0, edge);
        }
        // A scan line from the top.
        Feel::Neon => {
            let y = screen.top() + screen.height() * e;
            p.rect_filled(Rect::from_min_max(pos2(screen.left(), y), screen.max), 0.0, s.old);
            p.rect_filled(Rect::from_min_max(pos2(screen.left(), y - 2.0), pos2(screen.right(), y + 1.0)), 0.0, s.glow);
            p.rect_filled(Rect::from_min_max(pos2(screen.left(), y - 14.0), pos2(screen.right(), y - 2.0)), 0.0, alpha(s.glow, 0.18));
        }
        // The display warms up, in steps. Once: a flickering window is hard on the eyes.
        Feel::Phosphor => {
            p.rect_filled(screen, 0.0, alpha(s.old, 1.0 - steps(k, 8.0)));
        }
        // Sliced: bands drop out at their own times, shifted sideways first.
        Feel::Glitch => {
            let bands = 18;
            let h = screen.height() / bands as f32;
            for i in 0..bands {
                let due = ((i * 7) % bands) as f32 / bands as f32 * 0.7;
                if k < due + 0.2 {
                    let shift = if k > due { 24.0 * (if i % 2 == 0 { 1.0 } else { -1.0 }) } else { 0.0 };
                    let r = Rect::from_min_size(pos2(screen.left() + shift, screen.top() + i as f32 * h), vec2(screen.width(), h + 0.5));
                    p.rect_filled(r, 0.0, s.old);
                    if k > due {
                        p.rect_filled(r.translate(vec2(-3.0, 0.0)).intersect(Rect::from_min_size(r.min, vec2(3.0, h))), 0.0, alpha(s.glow, 0.8));
                    }
                }
            }
        }
        // A slow crossfade.
        Feel::Slow => {
            p.rect_filled(screen, 0.0, alpha(s.old, 1.0 - in_out(k)));
        }
        // A circle from the click (with a spring on Cassette).
        Feel::Smooth | Feel::Bouncy => {
            let far = [screen.left_top(), screen.right_top(), screen.left_bottom(), screen.right_bottom()].iter().map(|c| c.distance(s.at)).fold(0.0, f32::max);
            let r = far * if feel() == Feel::Bouncy { spring(k) } else { e };
            // Everything outside the circle: one very wide ring.
            let wide = far * 2.2;
            p.circle_stroke(s.at, r + wide / 2.0, Stroke::new(wide, s.old));
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_start_and_land() {
        for f in [ease_out, spring, in_out] {
            assert!(f(0.0).abs() < 1e-5);
            assert!((f(1.0) - 1.0).abs() < 1e-5);
        }
        // The spring overshoots, then lands.
        assert!((0..100).map(|i| spring(i as f32 / 100.0)).fold(0.0, f32::max) > 1.02);
    }

    #[test]
    fn titles_arrive_whole() {
        set(Feel::Glitch, Motion::Full);
        assert_eq!(fx_text("夜の音", 1.0, 3), "夜の音");
        let mid = fx_text("Night Drive", 0.5, 3);
        assert_eq!(mid.chars().count(), 11);
        assert!(mid.starts_with("Night"));
        set(Feel::Phosphor, Motion::Full);
        assert_eq!(fx_text("Tide", 0.5, 0), "Ti▌");
        set(Feel::Smooth, Motion::Off);
        assert_eq!(fx_text("Tide", 0.1, 0), "Tide");
    }
}
