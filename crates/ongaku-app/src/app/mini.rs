//! The mini player (Ctrl+M): the same window, shrunk to a bar that stays on top of other apps,
//! with the art, the title, the transport and a seek line. Drag it anywhere; near a screen edge it
//! docks to it. Ctrl+M or the expand button brings the full window back where it was.

use egui::{Pos2, Rect, Sense, Ui, Vec2, ViewportCommand, WindowLevel, pos2, vec2};
use ongaku_engine::State;

use super::App;
use crate::ui::{self as w, GlassSource};

pub(crate) const SIZE: Vec2 = Vec2::new(540.0, 96.0);
/// Docks when it ends this close to a screen edge.
const SNAP: f32 = 28.0;
/// Room left for the taskbar when docking to the bottom.
const TASKBAR: f32 = 48.0;

pub(crate) struct Mini {
    /// The full window's place and size, to go back to.
    restore: Option<(Pos2, Vec2)>,
    /// Where the bar was last put, to notice when it has been dragged.
    placed: Option<Pos2>,
    /// Frames to wait before docking checks (the window is still resizing).
    settle: u32,
}

impl Mini {
    pub(crate) fn moving(&self) -> bool {
        self.settle > 0
    }
}

impl App {
    pub(crate) fn toggle_mini(&mut self, ctx: &egui::Context) {
        if let Some(m) = self.mini.take() {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
            ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(960.0, 640.0)));
            if let Some((pos, size)) = m.restore {
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
            }
            return;
        }
        let (outer, inner, monitor) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect, i.viewport().monitor_size));
        let restore = match (outer, inner) {
            (Some(o), Some(i)) => Some((o.min, i.size())),
            _ => None,
        };
        // Bottom right, above the taskbar.
        let at = monitor.map(|m| pos2(m.x - SIZE.x - 24.0, m.y - SIZE.y - TASKBAR - 24.0));
        ctx.send_viewport_cmd(ViewportCommand::Decorations(false));
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(360.0, SIZE.y)));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(SIZE));
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
        if let Some(at) = at {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(at));
        }
        self.mini = Some(Mini { restore, placed: at, settle: 10 });
    }

    /// Docks the bar to the nearest screen edge after it has been dragged near one.
    fn dock(&mut self, ctx: &egui::Context) {
        let Some(m) = self.mini.as_mut() else { return };
        if m.settle > 0 {
            m.settle -= 1;
            return;
        }
        let (outer, monitor, down) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().monitor_size, i.pointer.any_down()));
        let (Some(o), Some(mon)) = (outer, monitor) else { return };
        if down || m.placed.is_some_and(|p| (p - o.min).length() < 1.0) {
            return;
        }
        let mut at = o.min;
        let bottom = mon.y - TASKBAR;
        if at.x.abs() < SNAP {
            at.x = 0.0;
        }
        if (mon.x - o.max.x).abs() < SNAP {
            at.x = mon.x - o.width();
        }
        if at.y.abs() < SNAP {
            at.y = 0.0;
        }
        if (bottom - o.max.y).abs() < SNAP {
            at.y = bottom - o.height();
        }
        m.placed = Some(at);
        if (at - o.min).length() >= 1.0 {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(at));
        }
    }

    /// Draws the mini player over the whole window. Returns where toasts go.
    pub(crate) fn mini_ui(&mut self, ui: &mut Ui, win: Rect, src: GlassSource) -> Pos2 {
        let ctx = ui.ctx().clone();
        self.dock(&ctx);
        let t = self.t;
        let p = ui.painter().clone();
        w::glass(&p, src, win, &t, 0.0, false);
        // Dragging anywhere that isn't a control moves the window.
        let bg = ui.interact(win, ui.scope_id().with("mini-drag"), Sense::click_and_drag());
        if bg.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if bg.double_clicked() {
            self.toggle_mini(&ctx);
            return win.center();
        }
        let pad = 16.0;
        let cy = win.top() + (win.height() - 6.0) / 2.0;
        let art = Rect::from_min_size(pos2(win.left() + pad, cy - 32.0), vec2(64.0, 64.0));
        let radius = crate::theme::RADIUS_XS.min(t.c.corner.max(0.0));
        let (title, sub, pos, dur) = if let Some(b) = self.book_index() {
            self.paint_book_art(&ctx, &p, b, art, radius);
            let pos = self.book_pos();
            let bk = &self.lib.books[b];
            let ch = &bk.chapters[bk.chapter_at(pos)];
            (bk.title.to_string(), ch.title.clone(), pos, bk.duration)
        } else if let Some(cur) = self.current() {
            let (ai, title, artist) = {
                let tr = &self.lib.tracks[cur];
                (tr.album_index, tr.title.to_string(), tr.artist.to_string())
            };
            self.paint_art(&ctx, &p, ai, art, radius);
            (title, artist, self.status.position, self.status.duration.unwrap_or(0.0))
        } else {
            p.rect_filled(art, radius, t.p.surface_raised);
            ("Nothing playing".to_string(), "Ctrl+M for the full window".to_string(), 0.0, 0.0)
        };
        // Transport on the right, then the expand button.
        let expand = Rect::from_center_size(pos2(win.right() - pad - 16.0, cy), vec2(32.0, 32.0));
        if w::icon_button(ui, &mut self.icons, &t, "mini-expand", expand, "expand", 18.0, false).on_hover_text("Full window (Ctrl+M)").clicked() {
            self.toggle_mini(&ctx);
            return win.center();
        }
        let tc = pos2(expand.left() - 8.0 - 104.0, cy);
        let tr = self.transport(ui, tc, false);
        let tx = art.right() + 12.0;
        let tw = (tr.left() - 12.0 - tx).max(40.0);
        w::put(&p, w::line(&p, &title, w::font_sb(14.0), t.p.ink, tw), tx, cy - 10.0);
        w::put(&p, w::line(&p, &sub, w::font(12.0), t.p.ink_muted, tw), tx, cy + 10.0);

        // The seek line along the bottom edge.
        let line = Rect::from_min_max(pos2(win.left(), win.bottom() - 6.0), win.max);
        let resp = ui.interact(line.expand2(vec2(0.0, 4.0)), ui.scope_id().with("mini-seek"), Sense::click_and_drag());
        w::hover_cursor(ui, &resp);
        p.rect_filled(line, 0.0, t.p.surface_sunken);
        let k = if dur > 0.0 { (pos / dur).clamp(0.0, 1.0) as f32 } else { 0.0 };
        let tone = if self.book.is_some() { t.p.book } else { t.p.accent };
        p.rect_filled(Rect::from_min_size(line.min, vec2(line.width() * k, line.height())), 0.0, tone);
        if (resp.clicked() || resp.drag_stopped())
            && dur > 0.0
            && let Some(pp) = resp.interact_pointer_pos()
        {
            let to = ((pp.x - line.left()) / line.width()).clamp(0.0, 1.0) as f64 * dur;
            match self.book_index() {
                Some(b) => self.book_seek(b, to, true),
                None => self.player.seek(to),
            }
        }
        if self.status.state == State::Playing {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        pos2(win.center().x, win.top() + 20.0)
    }
}
