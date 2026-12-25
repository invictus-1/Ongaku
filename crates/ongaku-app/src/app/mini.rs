//! The mini player (Ctrl+M): the same window, shrunk to a bar that stays on top of other apps
//! (the pin turns that off), with the art, the title, the transport and a seek line. Drag it
//! anywhere; near a screen edge it docks to it. It can let what's behind show through while the
//! pointer is elsewhere. Ctrl+M or the expand button brings the full window back where it was,
//! maximized or full screen if it was.

use ongaku_words::tr;
use egui::{Pos2, Rect, Sense, Ui, Vec2, ViewportCommand, WindowLevel, pos2, vec2};
use ongaku_engine::State;

use super::App;
use crate::ui::{self as w, GlassSource};

pub(crate) const SIZE: Vec2 = Vec2::new(540.0, 96.0);
/// Docks when it ends this close to a screen edge.
const SNAP: f32 = 28.0;

pub(crate) struct Mini {
    /// The full window's place and size, to go back to.
    restore: Option<(Pos2, Vec2)>,
    /// Where the bar was last put, to notice when it has been dragged.
    placed: Option<Pos2>,
    /// Frames to wait before docking checks (the window is still resizing).
    settle: u32,
    /// How solid the window is now (0..1), fading toward its target.
    alpha: f32,
    /// The full window was maximized, or full screen, before.
    was: (bool, bool),
}

impl Mini {
    pub(crate) fn moving(&self) -> bool {
        self.settle > 0
    }
}

/// The part of the screen under the window that the taskbar leaves free, in points.
#[cfg(windows)]
fn free_area(hwnd: isize, ctx: &egui::Context) -> Option<Rect> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let ok = unsafe { GetMonitorInfoW(MonitorFromWindow(HWND(hwnd as *mut _), MONITOR_DEFAULTTONEAREST), &mut info) };
    let (r, ppp) = (info.rcWork, ctx.pixels_per_point());
    let p = |x: i32, y: i32| pos2(x as f32 / ppp, y as f32 / ppp);
    (hwnd != 0 && ok.as_bool()).then(|| Rect::from_min_max(p(r.left, r.top), p(r.right, r.bottom)))
}

#[cfg(not(windows))]
fn free_area(_hwnd: isize, _ctx: &egui::Context) -> Option<Rect> {
    None
}

impl App {
    pub(crate) fn toggle_mini(&mut self, ctx: &egui::Context) {
        if let Some(m) = self.mini.take() {
            set_alpha(self.hwnd, None);
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
            ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(960.0, 640.0)));
            if let Some((pos, size)) = m.restore {
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
            }
            if m.was.0 {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
            }
            if m.was.1 {
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
            }
            return;
        }
        let (outer, inner, maxed, full, minimized) = ctx.input(|i| {
            let v = i.viewport();
            (v.outer_rect, v.inner_rect, v.maximized.unwrap_or(false), v.fullscreen.unwrap_or(false), v.minimized.unwrap_or(false))
        });
        if minimized {
            // Asked for with a hotkey from another program.
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        }
        // Maximized or full screen: come back to the normal window, then maximize it again.
        let restore = match (outer, inner, &self.settings.window) {
            (_, _, w) if maxed || full || minimized => {
                let (zoom, px) = (ctx.zoom_factor(), ctx.pixels_per_point() / super::system_scale());
                w.pos.zip(w.size).map(|(p, s)| (pos2(p[0] / px, p[1] / px), vec2(s[0] / zoom, s[1] / zoom)))
            }
            (Some(o), Some(i), _) => Some((o.min, i.size())),
            _ => None,
        };
        if full {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
        if maxed {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
        }
        // Bottom right, above the taskbar.
        let at = free_area(self.hwnd, ctx).map(|a| a.max - SIZE - vec2(24.0, 24.0));
        ctx.send_viewport_cmd(ViewportCommand::Decorations(false));
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(360.0, SIZE.y)));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(SIZE));
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if self.settings.mini.on_top { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal }));
        if let Some(at) = at {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(at));
        }
        self.mini = Some(Mini { restore, placed: at, settle: 10, alpha: 1.0, was: (maxed, full) });
    }

    /// Stay on top, or let other windows cover the bar.
    pub(crate) fn set_mini_on_top(&mut self, ctx: &egui::Context, on: bool) {
        self.settings.mini.on_top = on;
        self.save_settings();
        if self.mini.is_some() {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if on { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal }));
        }
    }

    /// Fades the bar toward solid while the pointer is on it (or a button is held), and toward
    /// the see-through setting while it's elsewhere.
    fn see_through(&mut self, ctx: &egui::Context) {
        let solid = self.settings.mini.opacity.clamp(30, 100) as f32 / 100.0;
        let over = ctx.input(|i| i.pointer.hover_pos().is_some() || i.pointer.any_down());
        let target = if over { 1.0 } else { solid };
        let hwnd = self.hwnd;
        let Some(m) = self.mini.as_mut() else { return };
        if (m.alpha - target).abs() < 0.001 {
            return;
        }
        let step = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05) / 0.2; // a fifth of a second end to end
        m.alpha = if m.alpha < target { (m.alpha + step).min(target) } else { (m.alpha - step).max(target) };
        set_alpha(hwnd, if m.alpha >= 0.999 { None } else { Some((m.alpha * 255.0).round() as u8) });
        ctx.request_repaint();
    }

    /// Docks the bar to the nearest screen edge after it has been dragged near one.
    fn dock(&mut self, ctx: &egui::Context) {
        let hwnd = self.hwnd;
        let Some(m) = self.mini.as_mut() else { return };
        if m.settle > 0 {
            m.settle -= 1;
            return;
        }
        let (outer, down) = ctx.input(|i| (i.viewport().outer_rect, i.pointer.any_down()));
        let Some(o) = outer else { return };
        if down || m.placed.is_some_and(|p| (p - o.min).length() < 1.0) {
            return;
        }
        let Some(free) = free_area(hwnd, ctx) else { return };
        let mut at = o.min;
        if (o.left() - free.left()).abs() < SNAP {
            at.x = free.left();
        }
        if (free.right() - o.right()).abs() < SNAP {
            at.x = free.right() - o.width();
        }
        if (o.top() - free.top()).abs() < SNAP {
            at.y = free.top();
        }
        if (free.bottom() - o.bottom()).abs() < SNAP {
            at.y = free.bottom() - o.height();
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
        self.see_through(&ctx);
        let t = self.t;
        let p = ui.painter().clone();
        let mut flat = t;
        flat.c.chamfer = 0.0;
        w::glass(&p, src, win, &flat, 0.0, false);
        // Dragging anywhere that isn't a control moves the window.
        let bg = ui.interact(win, ui.scope_id().with("mini-drag"), Sense::CLICK | Sense::DRAG);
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
            let _unplaced = ongaku_problems::unplaced();
            self.paint_book_art(&ctx, &p, b, art, radius);
            let pos = self.book_pos();
            let bk = &self.lib.books[b];
            let ch = &bk.chapters[bk.chapter_at(pos)];
            (bk.title.to_string(), ch.title.clone(), pos, bk.duration)
        } else if let Some(cur) = self.current() {
            let (ai, title, artist) = {
                let trk = &self.lib.tracks[cur];
                (trk.album_index, trk.title.to_string(), trk.artist.to_string())
            };
            self.paint_art(&ctx, &p, ai, art, radius);
            (title, artist, self.status.position, self.status.duration.unwrap_or(0.0))
        } else {
            p.rect_filled(art, radius, t.p.surface_raised);
            (tr("Nothing playing").to_string(), tr("Ctrl+M for the full window").to_string(), 0.0, 0.0)
        };
        // Transport on the right, then the expand button.
        let expand = Rect::from_center_size(pos2(win.right() - pad - 16.0, cy), vec2(32.0, 32.0));
        if w::icon_button(ui, &mut self.icons, &t, "mini-expand", expand, "expand", 18.0, false).on_hover_text(tr("Full window (Ctrl+M)")).clicked() {
            self.toggle_mini(&ctx);
            return win.center();
        }
        let pin = Rect::from_center_size(pos2(expand.left() - 4.0 - 16.0, cy), vec2(32.0, 32.0));
        let on = self.settings.mini.on_top;
        let tip = if on { tr("On top of other windows: click to let them cover it") } else { tr("Keep on top of other windows") };
        if w::icon_button(ui, &mut self.icons, &t, "mini-pin", pin, "pin", 16.0, on).on_hover_text(tip).clicked() {
            self.set_mini_on_top(&ctx, !on);
        }
        let tc = pos2(pin.left() - 8.0 - 104.0, cy);
        let trk = self.transport(ui, tc, false);
        let tx = art.right() + 12.0;
        let tw = (trk.left() - 12.0 - tx).max(40.0);
        w::put(&p, w::line(&p, &title, w::font_sb(14.0), t.p.ink, tw), tx, cy - 10.0);
        w::put(&p, w::line(&p, &sub, w::font(12.0), t.p.ink_muted, tw), tx, cy + 10.0);

        // The seek line along the bottom edge.
        let line = Rect::from_min_max(pos2(win.left(), win.bottom() - 6.0), win.max);
        let resp = ui.interact(line.expand2(vec2(0.0, 4.0)), ui.scope_id().with("mini-seek"), Sense::click_and_drag());
        w::hover_cursor(ui, &resp);
        if let Some(to) = super::views::seek_slide(&resp, pos, dur) {
            match self.book_index() {
                Some(b) => self.book_seek(b, to, true),
                None => self.player.seek(to),
            }
        }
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

/// Makes the window `alpha` solid (0..255) as a layered window, or an ordinary one with None.
#[cfg(windows)]
pub(crate) fn set_alpha(hwnd: isize, alpha: Option<u8>) {
    use windows::Win32::Foundation::{COLORREF, HWND};
    use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongPtrW, LWA_ALPHA, SetLayeredWindowAttributes, SetWindowLongPtrW, WS_EX_LAYERED};
    if hwnd == 0 {
        return;
    }
    let h = HWND(hwnd as *mut _);
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let layered = ex & WS_EX_LAYERED.0 as isize != 0;
        match alpha {
            Some(a) => {
                if !layered {
                    SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
                }
                let _ = SetLayeredWindowAttributes(h, COLORREF(0), a, LWA_ALPHA);
            }
            None if layered => {
                SetWindowLongPtrW(h, GWL_EXSTYLE, ex & !(WS_EX_LAYERED.0 as isize));
            }
            None => {}
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn set_alpha(_hwnd: isize, _alpha: Option<u8>) {}

/// How solid the window is now (255 when it isn't layered), for the self-test.
#[cfg(windows)]
pub(crate) fn alpha_now(hwnd: isize) -> u8 {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetLayeredWindowAttributes, GetWindowLongPtrW, WS_EX_LAYERED};
    let h = HWND(hwnd as *mut _);
    unsafe {
        if GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_LAYERED.0 as isize == 0 {
            return 255;
        }
        let mut a = 255u8;
        let _ = GetLayeredWindowAttributes(h, None, Some(&mut a), None);
        a
    }
}

#[cfg(not(windows))]
pub(crate) fn alpha_now(_hwnd: isize) -> u8 {
    255
}
