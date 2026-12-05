//! The design's icon set, rasterised on first use at the exact pixel size and kept as white
//! masks that the painter tints.

use std::collections::HashMap;

use egui::{Color32, Painter, Rect, TextureHandle, TextureOptions, pos2};

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

/// The SVG path of icon `name` (a plain square if there is none).
pub fn path(name: &str) -> &'static str {
    ICONS.iter().find(|i| i.0 == name).map_or("M4 4h16v16H4z", |i| i.2)
}

#[derive(Default)]
pub struct Icons {
    cache: HashMap<(&'static str, u32), TextureHandle>,
}

impl Icons {
    /// Paints the icon rasterised at `size`, drawn `scale` times that (a press or a pop), so a
    /// moving icon never makes new textures.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_scaled(&mut self, ctx: &egui::Context, painter: &Painter, name: &'static str, rect: Rect, size: f32, scale: f32, color: Color32) {
        if (scale - 1.0).abs() < 0.002 {
            return self.paint(ctx, painter, name, rect, size, color);
        }
        let tex = self.texture(ctx, name, size);
        let r = Rect::from_center_size(rect.center(), egui::vec2(size, size) * scale);
        painter.image(tex, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), color);
    }

    /// Paints icon `name` (or `name-filled`, drawn solid) centred in `rect`, `size` points square, in `color`.
    pub fn paint(&mut self, ctx: &egui::Context, painter: &Painter, name: &'static str, rect: Rect, size: f32, color: Color32) {
        let tex = self.texture(ctx, name, size);
        let r = Rect::from_center_size(rect.center(), egui::vec2(size, size));
        // Snap to whole device pixels so strokes stay crisp.
        let ppp = ctx.pixels_per_point();
        let min = pos2((r.min.x * ppp).round() / ppp, (r.min.y * ppp).round() / ppp);
        let r = Rect::from_min_size(min, r.size());
        painter.image(tex, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), color);
    }

    fn texture(&mut self, ctx: &egui::Context, name: &'static str, size: f32) -> egui::TextureId {
        let px = (size * ctx.pixels_per_point()).round().max(1.0) as u32;
        self.cache
            .entry((name, px))
            .or_insert_with(|| {
                // "heart-filled": an outline icon drawn solid (a liked song).
                let (base, solid) = name.strip_suffix("-filled").map_or((name, false), |b| (b, true));
                let (filled, d) = ICONS.iter().find(|i| i.0 == base).map(|i| (i.1, i.2)).unwrap_or((false, "M4 4h16v16H4z"));
                let paint = if filled {
                    r#"fill="white""#
                } else if solid {
                    r#"fill="white" stroke="white" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round""#
                } else {
                    r#"fill="none" stroke="white" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round""#
                };
                let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" {paint}><path d="{d}"/></svg>"#);
                ctx.load_texture(format!("icon-{name}-{px}"), crate::art::render_svg(&svg, px, px), TextureOptions::LINEAR)
            })
            .id()
    }
}
