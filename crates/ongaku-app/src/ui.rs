//! Drawing helpers shared by the views: glass, text, buttons, badges, sliders.
//! Widgets are painted by hand (not egui's stock widgets) so each theme's shapes come through.

use std::sync::Arc;

use egui::accesskit::Role;
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Color32, CornerRadius, FontFamily, FontId, Galley, Mesh, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};

use ongaku_voice as voice;
use ongaku_words::tr;

use crate::icons::Icons;
use crate::motion;
use crate::theme::{Theme, alpha, semibold};

/// Where glass samples the blurred scene from.
#[derive(Clone, Copy)]
pub struct GlassSource {
    pub tex: Option<(egui::TextureId, Vec2)>,
    pub window: Rect,
}

/// The outline of a panel: rounded, square, or with Netrunner's cut corners.
pub fn outline(r: Rect, radius: f32, chamfer: f32) -> Vec<Pos2> {
    if chamfer > 0.0 {
        let c = chamfer.min(r.width() / 2.0).min(r.height() / 2.0);
        return vec![pos2(r.left() + c, r.top()), r.right_top(), pos2(r.right(), r.bottom() - c), pos2(r.right() - c, r.bottom()), r.left_bottom(), pos2(r.left(), r.top() + c)];
    }
    let rad = radius.min(r.width() / 2.0).min(r.height() / 2.0);
    if rad < 0.5 {
        return vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    }
    let mut pts = Vec::new();
    let steps = 6;
    let corners = [
        (pos2(r.right() - rad, r.top() + rad), -90.0f32),
        (pos2(r.right() - rad, r.bottom() - rad), 0.0),
        (pos2(r.left() + rad, r.bottom() - rad), 90.0),
        (pos2(r.left() + rad, r.top() + rad), 180.0),
    ];
    for (c, start) in corners {
        for i in 0..=steps {
            let a = (start + 90.0 * i as f32 / steps as f32).to_radians();
            pts.push(c + vec2(a.cos(), a.sin()) * rad);
        }
    }
    pts
}

fn fan(pts: &[Pos2], color: Color32, uv: Option<(egui::TextureId, Rect, Vec2)>) -> Mesh {
    let mut m = match uv {
        Some((tex, _, _)) => Mesh::with_texture(tex),
        None => Mesh::default(),
    };
    let center = pts.iter().fold(Vec2::ZERO, |a, p| a + p.to_vec2()) / pts.len() as f32;
    let to_uv = |p: Pos2| match uv {
        Some((_, win, size)) => pos2((p.x - win.left()) / size.x, (p.y - win.top()) / size.y),
        None => egui::epaint::WHITE_UV,
    };
    m.vertices.push(egui::epaint::Vertex { pos: center.to_pos2(), uv: to_uv(center.to_pos2()), color });
    for p in pts {
        m.vertices.push(egui::epaint::Vertex { pos: *p, uv: to_uv(*p), color });
    }
    let n = pts.len() as u32;
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    m
}

/// A glass panel: the blurred scene behind it, the surface over that, a hairline edge.
pub fn glass(painter: &Painter, src: GlassSource, r: Rect, t: &Theme, radius: f32, edge: bool) {
    let pts = outline(r, radius, t.c.chamfer);
    if let Some((tex, size)) = src.tex {
        painter.add(Shape::mesh(fan(&pts, Color32::WHITE, Some((tex, src.window, size)))));
    }
    painter.add(Shape::mesh(fan(&pts, t.glass_fill(), None)));
    if src.tex.is_some() {
        crate::scene::paint_through(painter, r, src.window, t);
    }
    if edge {
        let mut closed = pts.clone();
        closed.push(pts[0]);
        painter.add(Shape::line(closed, Stroke::new(1.0, t.p.line)));
    }
}

/// A filled shape in the theme's outline.
pub fn fill(painter: &Painter, r: Rect, t: &Theme, radius: f32, color: Color32) {
    painter.add(fill_shape(r, t, radius, color));
}

/// The shape `fill` paints, to place later (behind things already drawn).
pub fn fill_shape(r: Rect, t: &Theme, radius: f32, color: Color32) -> Shape {
    if t.c.chamfer > 0.0 {
        Shape::mesh(fan(&outline(r, radius, t.c.chamfer.min(r.height() * 0.3)), color, None))
    } else {
        Shape::rect_filled(r, radius, color)
    }
}

/// A line along the shape `fill` paints.
pub fn edge(painter: &Painter, r: Rect, t: &Theme, radius: f32, stroke: Stroke) {
    if t.c.chamfer > 0.0 {
        let inner = r.shrink(stroke.width / 2.0);
        painter.add(Shape::closed_line(outline(inner, radius, t.c.chamfer.min(r.height() * 0.3)), stroke));
    } else {
        painter.rect_stroke(r, radius, stroke, StrokeKind::Inside);
    }
}

/// A rect scaled about its centre (presses).
pub fn scaled(r: Rect, s: f32) -> Rect {
    Rect::from_center_size(r.center(), r.size() * s)
}

// ---------- text ----------

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn font_sb(size: f32) -> FontId {
    FontId::new(size, semibold())
}
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// One line, cut with an ellipsis at `max_w`.
pub fn line(painter: &Painter, text: &str, font: FontId, color: Color32, max_w: f32) -> Arc<Galley> {
    let font = FontId::new(font.size, crate::theme::family_for(font.family, text));
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat::simple(font, color));
    job.wrap = TextWrapping::truncate_at_width(max_w.max(1.0));
    painter.layout_job(job)
}

pub fn spaced(painter: &Painter, text: &str, font: FontId, color: Color32, spacing: f32, max_w: f32) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat { font_id: font, color, extra_letter_spacing: spacing, ..Default::default() });
    job.wrap = TextWrapping::truncate_at_width(max_w.max(1.0));
    painter.layout_job(job)
}

/// Draws a galley with its left edge at x and vertically centred on y.
pub fn put(painter: &Painter, g: Arc<Galley>, x: f32, cy: f32) -> Rect {
    let r = Rect::from_min_size(pos2(x, cy - g.size().y / 2.0), g.size());
    painter.galley(r.min, g, Color32::PLACEHOLDER);
    r
}

pub fn put_right(painter: &Painter, g: Arc<Galley>, right: f32, cy: f32) -> Rect {
    let r = Rect::from_min_size(pos2(right - g.size().x, cy - g.size().y / 2.0), g.size());
    painter.galley(r.min, g, Color32::PLACEHOLDER);
    r
}

/// The overline style: 11 px capitals, spaced.
pub fn overline(painter: &Painter, t: &Theme, text: &str, x: f32, cy: f32) -> Rect {
    let big = text.to_uppercase();
    voice::meant(painter.ctx(), &big, text, true);
    let g = spaced(painter, &big, font_sb(11.0), t.p.ink_faint, 11.0 * 0.08, 400.0);
    put(painter, g, x, cy)
}

/// An overline standing on the scene itself, on a strip of the theme's surface so the art behind
/// never runs through it.
pub fn scene_label(painter: &Painter, t: &Theme, text: &str, x: f32, cy: f32, min_w: f32) -> Rect {
    let big = text.to_uppercase();
    voice::meant(painter.ctx(), &big, text, true);
    let g = spaced(painter, &big, font_sb(11.0), t.p.ink_muted, 11.0 * 0.08, 400.0);
    let band = Rect::from_min_size(pos2(x, cy - 12.0), vec2((g.size().x + 18.0).max(min_w), 24.0));
    fill(painter, band, t, t.c.corner_sm, alpha(t.p.surface, 0.95));
    put(painter, g, x + 9.0, cy)
}

/// Display type in the theme's face, with its tracking, case and glow.
/// Bricolage Grotesque's ascent and ascent + descent, in em: the reference for display text.
const DISPLAY_ASCENT: f32 = 0.93;
const DISPLAY_HEIGHT: f32 = 1.2;

pub fn display(painter: &Painter, t: &Theme, text: &str, size: f32, x: f32, top: f32, max_w: f32, color: Color32) -> Rect {
    let s = t.display_text(text);
    voice::meant(painter.ctx(), &s, text, size >= 20.0 && text.starts_with(|c: char| !c.is_ascii_digit() && c != '–'));
    let font = FontId::new(size, t.display_family_for(painter.ctx(), &s));
    let g = spaced(painter, &s, font.clone(), color, t.c.track * size, max_w);
    // Faces disagree on their ascent (DotGothic16 reports a tall one, Newsreader a short one), so
    // every theme's baseline goes where Bricolage puts it and the box is Bricolage's height:
    // layouts stay the same whichever face is set.
    let baseline = g.rows.first().and_then(|r| r.glyphs.first().map(|gl| r.pos.y + gl.pos.y)).unwrap_or(DISPLAY_ASCENT * size) + t.lowered(painter.ctx(), &s) * size;
    let r = Rect::from_min_size(pos2(x, top + DISPLAY_ASCENT * size - baseline), g.size());
    let boxed = Rect::from_min_size(pos2(x, top), vec2(g.size().x, DISPLAY_HEIGHT * size));
    if let Some(glow) = t.c.glow {
        let halo = spaced(painter, &s, font, glow, t.c.track * size, max_w);
        for (dx, dy, a) in [(0.0, 0.0, 0.5), (-1.5, 0.0, 0.35), (1.5, 0.0, 0.35), (0.0, -1.5, 0.35), (0.0, 1.5, 0.35), (-3.0, 0.0, 0.15), (3.0, 0.0, 0.15)] {
            painter.galley_with_override_text_color(r.min + vec2(dx, dy), halo.clone(), alpha(glow, a));
        }
    }
    painter.galley(r.min, g, Color32::PLACEHOLDER);
    boxed
}

/// `display`, set smaller (down to `least`) when the text doesn't fit.
#[allow(clippy::too_many_arguments)]
pub fn display_fit(painter: &Painter, t: &Theme, text: &str, size: f32, least: f32, x: f32, top: f32, max_w: f32, color: Color32) -> Rect {
    let s = t.display_text(text);
    let g = spaced(painter, &s, FontId::new(size, t.display_family_for(painter.ctx(), &s)), color, t.c.track * size, f32::INFINITY);
    let fit = (size * (max_w / g.size().x.max(1.0))).floor().clamp(least, size);
    // On the same baseline.
    display(painter, t, text, fit, x, top + DISPLAY_ASCENT * (size - fit), max_w, color)
}

// ---------- controls ----------

/// What a reader is told of a button that is only a picture and has no words under the mouse, and whether it's a switch.
fn picture(resp: &Response, id: &str, on: bool) {
    let name = match id {
        "bar-prev" => tr("Previous||song"),
        "bar-next" => tr("Next||song"),
        "bar-like" => tr("Liked||songs you like"),
        "bar-mute" => tr("Mute"),
        "bar-exclusive" => tr("Exclusive mode"),
        "wrapped-close" => tr("Close"),
        "search-clear" | "deck-filter-clear" | "mark-search-clear" => tr("Clear||what was typed"),
        _ if id.starts_with("mark-more") => tr("More"),
        _ => "",
    };
    voice::name(resp, name);
    let switch = ["bar-shuffle", "bar-repeat", "bar-like", "bar-mute", "bar-lyrics", "bar-exclusive", "bar-queue", "bar-chapters", "bar-sleep", "mini-pin"];
    if switch.contains(&id) {
        voice::pressed(resp, on);
    }
}

pub fn hover_cursor(ui: &Ui, r: &Response) {
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

/// `.og-iconbtn`: a square button with an icon; `on` shows the pressed dot.
#[allow(clippy::too_many_arguments)]
pub fn icon_button(ui: &mut Ui, icons: &mut Icons, t: &Theme, id: &str, rect: Rect, icon: &'static str, icon_size: f32, on: bool) -> Response {
    let what = id;
    let id = ui.scope_id().with(id);
    let resp = ui.interact(rect, id, Sense::click());
    picture(&resp, what, on || icon == "mute");
    hover_cursor(ui, &resp);
    let ctx = ui.ctx().clone();
    let h = motion::hover(&ctx, id.with("h"), resp.hovered());
    let s = motion::press_scale(motion::press(&ctx, id.with("p"), resp.is_pointer_button_down_on()));
    // A heart about to be filled throws its dots; any toggle pops.
    if resp.clicked() {
        motion::fire(&ctx, id.with("pop"));
        if !on && icon.starts_with("heart") && motion::full() {
            motion::fire(&ctx, id.with("burst"));
        }
    }
    let pop = motion::moment(&ctx, id.with("pop"), 0.42).map_or(1.0, motion::pop);
    let p = ui.painter();
    let base = if on { t.p.accent_ink } else { t.p.ink_muted };
    let color = if on { base } else { crate::theme::lerp_color(base, t.p.ink, h) };
    if h > 0.0 {
        fill(p, scaled(rect, s), t, t.c.corner_sm, alpha(t.p.surface_raised, h));
    }
    if let Some(k) = motion::moment(&ctx, id.with("burst"), 0.55) {
        motion::burst(p, rect.center(), k, t.p.accent_ink);
    }
    icons.paint_scaled(&ctx, p, icon, rect, icon_size, s * pop, color);
    // The dot marks a switched-on toggle. A filled heart says it already, and with a dot under it
    // looks like an exclamation mark.
    if on && !icon.starts_with("heart") {
        p.circle_filled(pos2(rect.center().x, rect.bottom() - 5.0), 2.0 * pop, color);
    }
    resp
}

/// `.og-iconbtn-play`: the round accent button, with the theme's glow.
pub fn play_button(ui: &mut Ui, icons: &mut Icons, t: &Theme, id: &str, rect: Rect, playing: bool) -> Response {
    play_button_tone(ui, icons, t, id, rect, playing, t.p.accent, t.p.on_accent)
}

/// The play button in another tone (`book`).
#[allow(clippy::too_many_arguments)]
pub fn play_button_tone(ui: &mut Ui, icons: &mut Icons, t: &Theme, id: &str, rect: Rect, playing: bool, tone: Color32, on: Color32) -> Response {
    let id = ui.scope_id().with(id);
    let resp = ui.interact(rect, id, Sense::click());
    voice::name(&resp, if playing { tr("Pause") } else { tr("Play") });
    hover_cursor(ui, &resp);
    let ctx = ui.ctx().clone();
    let h = motion::hover(&ctx, id.with("h"), resp.hovered());
    let s = motion::press_scale(motion::press(&ctx, id.with("p"), resp.is_pointer_button_down_on()));
    // Play and pause swap with a spring and send out one ring.
    if motion::changed(&ctx, id.with("glyph"), &playing) {
        motion::fire(&ctx, id.with("swap"));
    }
    let swap = motion::moment(&ctx, id.with("swap"), 0.5);
    let p = ui.painter();
    let c = rect.center();
    let r = rect.width() / 2.0 * s;
    if let Some(k) = swap.filter(|_| motion::full()) {
        if t.c.chamfer > 0.0 {
            let e = motion::ease_out(k);
            edge(p, scaled(rect, 1.0 + 0.55 * e), t, 0.0, Stroke::new(2.5 * (1.0 - k) + 0.5, alpha(tone, 0.7 * (1.0 - k))));
        } else {
            motion::ring(p, c, rect.width() / 2.0, k, tone);
        }
    }
    if let Some(g) = t.c.glow {
        let lift = 1.0 + 0.25 * h;
        for (k, a) in [(1.45, 0.12), (1.25, 0.2), (1.1, 0.3)] {
            if t.c.chamfer > 0.0 {
                fill(p, scaled(rect, s * (1.0 + (k - 1.0) * 0.7)), t, 0.0, alpha(g, a * lift));
            } else {
                p.circle_filled(c, r * k, alpha(g, a * lift));
            }
        }
    }
    let fillc = crate::theme::lerp_color(tone, Color32::WHITE, 0.08 * h);
    if t.c.chamfer > 0.0 {
        fill(p, scaled(rect, s), t, 0.0, fillc);
    } else {
        p.circle_filled(c, r, fillc);
    }
    let size = (rect.width() * 0.45).round();
    let glyph = swap.map_or(1.0, |k| match motion::feel() {
        motion::Feel::Snap => 1.0,
        motion::Feel::Phosphor | motion::Feel::Glitch => if k < 0.15 { 0.0 } else { 1.0 },
        _ => 0.55 + 0.45 * motion::spring(k),
    });
    if glyph > 0.0 {
        icons.paint_scaled(&ctx, p, if playing { "pause" } else { "play" }, rect, size, s * glyph, on);
    }
    resp
}

/// How wide `button` draws `label`, so a row of buttons can be placed from the right.
pub fn button_width(painter: &Painter, label: &str, icon: bool) -> f32 {
    16.0 * 2.0 + line(painter, label, font_sb(14.0), Color32::WHITE, 400.0).size().x + if icon { 18.0 + 8.0 } else { 0.0 }
}

/// `.og-btn`: text button with an optional icon. Returns its response; `primary` fills it.
pub fn button(ui: &mut Ui, icons: &mut Icons, t: &Theme, id: &str, pos: Pos2, label: &str, icon: Option<&'static str>, primary: bool) -> (Response, Rect) {
    let g = line(ui.painter(), label, font_sb(14.0), if primary { t.p.on_accent } else { t.p.ink }, 400.0);
    let w = 16.0 * 2.0 + g.size().x + if icon.is_some() { 18.0 + 8.0 } else { 0.0 };
    let full = Rect::from_min_size(pos, vec2(w, 36.0));
    let id = ui.scope_id().with(id);
    let resp = ui.interact(full, id, Sense::click());
    voice::name(&resp, label);
    voice::describe(&resp, &voice::named(ui.ctx()));
    hover_cursor(ui, &resp);
    let ctx = ui.ctx().clone();
    let h = motion::hover(&ctx, id.with("h"), resp.hovered());
    let s = motion::press_scale(motion::press(&ctx, id.with("p"), resp.is_pointer_button_down_on()) * 0.6);
    let rect = scaled(full, s);
    let p = ui.painter();
    if primary {
        let c = crate::theme::lerp_color(t.p.accent, Color32::WHITE, 0.08 * h);
        if let Some(gl) = t.c.glow {
            fill(p, rect.expand(3.0), t, t.c.corner_sm + 3.0, alpha(gl, 0.25 + 0.15 * h));
        }
        fill(p, rect, t, t.c.corner_sm, c);
    } else {
        if h > 0.0 {
            fill(p, rect, t, t.c.corner_sm, alpha(t.p.surface_raised, h));
        }
        edge(p, rect, t, t.c.corner_sm, Stroke::new(1.0, t.p.line_strong));
    }
    let mut x = rect.left() + 16.0;
    if let Some(i) = icon {
        icons.paint(ui.ctx(), p, i, Rect::from_center_size(pos2(x + 9.0, rect.center().y), vec2(18.0, 18.0)), 18.0, if primary { t.p.on_accent } else { t.p.ink });
        x += 26.0;
    }
    put(p, g, x, rect.center().y);
    (resp, full)
}

/// `.og-badge`: codec and detail, filled for lossless.
pub fn badge(painter: &Painter, t: &Theme, codec: &str, detail: Option<&str>, x: f32, cy: f32, lossless: bool) -> Rect {
    let color = if lossless { t.p.accent_ink } else { t.p.ink_muted };
    let mut job = LayoutJob::default();
    let fmt = TextFormat { font_id: FontId::new(10.5, FontFamily::Monospace), color, extra_letter_spacing: 0.2, ..Default::default() };
    job.append(codec, 0.0, fmt.clone());
    if let Some(d) = detail {
        job.append(d, 4.0, fmt);
        voice::meant(painter.ctx(), &format!("{codec}{d}"), &format!("{codec} {d}"), false);
    }
    let g = painter.layout_job(job);
    let r = Rect::from_min_size(pos2(x, cy - 10.0), vec2(g.size().x + 12.0, 20.0));
    let radius = crate::theme::RADIUS_XS.min(t.c.corner_sm.max(2.0));
    if lossless {
        painter.rect_filled(r, radius, t.p.accent_soft);
    } else {
        painter.rect_stroke(r.shrink(0.5), radius, Stroke::new(1.0, t.p.line_strong), StrokeKind::Middle);
    }
    put(painter, g, r.left() + 6.0, cy);
    r
}

/// `.og-slider`: a thin track that fills as it goes. Returns the new value while dragged or clicked.
pub fn slider(ui: &mut Ui, t: &Theme, id: &str, rect: Rect, value: f32, accent_always: bool) -> (Response, Option<f32>) {
    let wid = ui.scope_id().with(id);
    let resp = ui.interact(rect, wid, Sense::click_and_drag());
    hover_cursor(ui, &resp);
    let p = ui.painter();
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), 4.0));
    p.rect_filled(track, 2.0, t.p.surface_sunken);
    p.rect_stroke(track, 2.0, Stroke::new(1.0, t.p.line_strong), StrokeKind::Inside);
    let active = resp.hovered() || resp.dragged();
    let a = motion::hover(ui.ctx(), wid.with("h"), active);
    let v = value.clamp(0.0, 1.0);
    let filled = Rect::from_min_max(track.min, pos2(track.left() + track.width() * v, track.bottom()));
    let base = if accent_always { t.p.accent } else { t.p.ink_muted };
    p.rect_filled(filled, 2.0, crate::theme::lerp_color(base, t.p.accent, a));
    if a > 0.0 {
        let grow = if resp.dragged() { 7.0 } else { 6.0 };
        p.circle_filled(pos2(filled.right(), track.center().y), grow * a, t.p.ink);
    }
    let new = if resp.dragged() || resp.clicked() {
        resp.interact_pointer_pos().map(|pp| ((pp.x - track.left()) / track.width()).clamp(0.0, 1.0))
    } else {
        None
    };
    (resp, new)
}

/// The three bouncing bars beside the playing row (`.og-live`).
pub fn live(painter: &Painter, t: &Theme, center: Pos2, time: f64, playing: bool) {
    for i in 0..3 {
        let phase = time * 5.0 + i as f64 * 1.7;
        let h = if playing { 4.0 + 8.0 * (0.5 + 0.5 * (phase.sin() as f32)) } else { 4.0 };
        let x = center.x - 5.0 + i as f32 * 4.0;
        painter.rect_filled(Rect::from_min_max(pos2(x, center.y + 6.0 - h), pos2(x + 2.5, center.y + 6.0)), 1.0, t.p.accent_ink);
    }
}

/// Paints a texture into a rect with the theme's corner (cover art).
pub fn image(painter: &Painter, tex: egui::TextureId, r: Rect, radius: f32) {
    image_zoom(painter, tex, r, radius, 1.0);
}

/// Cover art zoomed `zoom` times inside its own frame (a hovered tile).
pub fn image_zoom(painter: &Painter, tex: egui::TextureId, r: Rect, radius: f32, zoom: f32) {
    let m = (1.0 - 1.0 / zoom.max(1.0)) / 2.0;
    let uv = Rect::from_min_max(pos2(m, m), pos2(1.0 - m, 1.0 - m));
    painter.add(egui::epaint::RectShape::filled(r, CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8), Color32::WHITE).with_texture(tex, uv));
}


/// One of the options of `segmented`.
pub fn segment(ui: &Ui, id: &str, i: usize) -> egui::Id {
    ui.scope_id().with((id, i))
}

/// `.og-seg`: a few mutually exclusive options; returns the one clicked.
pub fn segmented(ui: &mut Ui, t: &Theme, id: &str, r: Rect, options: &[&str], value: usize) -> Option<usize> {
    let p = ui.painter().clone();
    fill(&p, r, t, t.c.corner_sm, t.p.surface_sunken);
    edge(&p, r, t, t.c.corner_sm, Stroke::new(1.0, t.p.line));
    let w = r.width() / options.len().max(1) as f32;
    // All a little smaller rather than one cut off, or against the edges of the chosen cell.
    let widest = options.iter().map(|l| line(&p, l, font_sb(13.0), t.p.ink, f32::INFINITY).size().x).fold(1.0, f32::max);
    let (pad, size) = if widest > w - 12.0 { (6.0, (13.0 * (w - 14.0) / widest).clamp(11.0, 13.0)) } else { (12.0, 13.0) };
    let mut out = None;
    if value < options.len() {
        let x = motion::glide(ui.ctx(), ui.scope_id().with((id, "ind")), r.left() + value as f32 * w, 0.28);
        let cell = Rect::from_min_size(pos2(x, r.top()), vec2(w, r.height()));
        fill(&p, cell.shrink(3.0), t, (t.c.corner_sm - 2.0).max(0.0), t.p.surface_raised);
    }
    let tabs = id.starts_with("prefs-tabs");
    voice::open(&p, if tabs { Role::TabList } else { Role::RadioGroup }, &voice::named(ui.ctx()));
    for (i, label) in options.iter().enumerate() {
        let cell = Rect::from_min_size(pos2(r.left() + i as f32 * w, r.top()), vec2(w, r.height()));
        let cid = segment(ui, id, i);
        let resp = ui.interact(cell, cid, Sense::click());
        if tabs { voice::tab(&resp, i == value) } else { voice::choice(&resp, i == value) }
        hover_cursor(ui, &resp);
        let on = i == value;
        let h = motion::hover(ui.ctx(), cid.with("h"), resp.hovered());
        let c = if on { t.p.ink } else { crate::theme::lerp_color(t.p.ink_muted, t.p.ink, h) };
        let g = line(&p, label, if on { font_sb(size) } else { font(size) }, c, w - pad);
        let gw = g.size().x;
        put(&p, g, cell.center().x - gw / 2.0, cell.center().y);
        if resp.clicked() && !on {
            out = Some(i);
        }
    }
    voice::close(&p);
    out
}

/// `.og-switch`: a 40×22 pill; on, it fills with `tone` and the knob slides right.
pub fn toggle(ui: &mut Ui, t: &Theme, id: &str, r: Rect, on: bool, tone: Color32, on_tone: Color32) -> bool {
    let resp = ui.interact(r, ui.scope_id().with(id), Sense::click());
    voice::switch(&resp, &voice::named(ui.ctx()), on);
    hover_cursor(ui, &resp);
    let p = ui.painter();
    let pill = Rect::from_center_size(pos2(r.left() + 20.0, r.center().y), vec2(40.0, 22.0));
    let anim = ui.ctx().animate_bool_with_time(ui.scope_id().with((id, "k")), on, 0.12);
    if on {
        p.rect_filled(pill, 11.0, tone);
    } else {
        p.rect_filled(pill, 11.0, t.p.surface_sunken);
        p.rect_stroke(pill, 11.0, Stroke::new(1.5, if resp.hovered() { t.p.ink_muted } else { t.p.line_strong }), StrokeKind::Inside);
    }
    let x = pill.left() + 3.0 + 7.0 + 17.0 * anim;
    p.circle_filled(pos2(x, pill.center().y), 7.0, if on { on_tone } else { t.p.ink_muted });
    resp.clicked()
}

/// `.og-vslider`: a vertical slider from `-range` at the bottom to `range` at the top, filled
/// from the zero line. Returns the new value while dragged or clicked.
pub fn vslider(ui: &mut Ui, t: &Theme, id: &str, r: Rect, value: f32, range: f32, enabled: bool) -> Option<f32> {
    let resp = ui.interact(r, ui.scope_id().with(id), Sense::click_and_drag());
    let name = voice::named(ui.ctx());
    let said = voice::Slide { name: &name, say: &|v| if v == 0.0 { "0 dB".into() } else { format!("{v:+} dB") }, value: f64::from(value), range: (f64::from(-range), f64::from(range)), step: 0.5, moving: false };
    let told = voice::slide(&resp, &said);
    hover_cursor(ui, &resp);
    let p = ui.painter();
    let track = Rect::from_center_size(r.center(), vec2(4.0, r.height() - 14.0));
    p.rect_filled(track, 2.0, t.p.line);
    let mid = track.center().y;
    p.line_segment([pos2(track.left() - 4.0, mid), pos2(track.right() + 4.0, mid)], Stroke::new(1.0, t.p.line_strong));
    let y = mid - (value / range).clamp(-1.0, 1.0) * track.height() / 2.0;
    let fill = Rect::from_min_max(pos2(track.left(), y.min(mid)), pos2(track.right(), y.max(mid)));
    p.rect_filled(fill, 2.0, if enabled { t.p.accent } else { t.p.ink_faint });
    p.circle_filled(pos2(track.center().x, y), 7.0 + 3.0, t.p.surface_sunken);
    p.circle_filled(pos2(track.center().x, y), 7.0, if resp.hovered() || resp.dragged() { t.p.ink } else { alpha(t.p.ink, 0.9) });
    if resp.dragged() || resp.clicked() {
        let pp = resp.interact_pointer_pos()?;
        let v = ((mid - pp.y) / (track.height() / 2.0)).clamp(-1.0, 1.0) * range;
        // Half-dB steps, and a little snap to zero.
        let v = (v * 2.0).round() / 2.0;
        return Some(if v.abs() < 0.6 { 0.0 } else { v });
    }
    told.map(|v| (v * 2.0).round() as f32 / 2.0)
}
