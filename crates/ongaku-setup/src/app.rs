//! The setup's window: a borderless 760 × 480 scene with the screens on its floor.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use ongaku_voice as voice;
use ongaku_words::{fill, percent, tr};
use egui::accesskit::Role;
use egui::{Color32, Key, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, pos2, vec2};

#[cfg(test)]
#[path = "voice_test.rs"]
mod voice_test;

use crate::install::{self, Installed, Options, Places, Shared};
use crate::look::{self, INK, MUTED, FAINT, SUN, WARM, alpha, clamp01, ease_back, ease_out, mix};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Install,
    Uninstall,
}

#[derive(Clone, PartialEq, Debug)]
enum Screen {
    Welcome,
    Options,
    Working,
    Done,
    Failed(String),
}

/// The fewest seconds the install takes on screen, so its animation can be seen.
const MIN_WORK: f32 = 2.6;

pub struct Setup {
    mode: Mode,
    places: Places,
    opts: Options,
    remove_data: bool,
    /// What the uninstaller couldn't remove.
    left: String,
    existing: Option<Installed>,
    screen: Screen,
    /// When the screen came up, and when the window opened (the intro).
    since: f32,
    t0: Instant,
    intro_at: f32,
    job: Option<Shared>,
    job_at: f32,
    shown: f32,
    finished_at: Option<f32>,
    last: f32,
    icon: Option<TextureHandle>,
    corners: bool,
    test: Option<SelfTest>,
}

struct SelfTest {
    dir: PathBuf,
    step: usize,
    at: f32,
    asked: usize,
    shots: Arc<AtomicUsize>,
    log: String,
    failed: bool,
    payload_len: u64,
}

pub fn window_icon() -> egui::IconData {
    let img = image::load_from_memory(include_bytes!("../../ongaku-app/assets/icon/64.png")).map(|i| i.to_rgba8()).unwrap_or_default();
    egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() }
}

/// How much room a text takes, in letters: Chinese, Japanese and Korean signs are twice as wide.
fn room(text: &str) -> usize {
    text.chars().map(|c| if c >= '\u{1100}' { 2 } else { 1 }).sum()
}

/// `font` in the largest size, `size` or below, that has `text` on one line of `w`.
fn fit(p: &egui::Painter, text: &str, font: fn(f32) -> egui::FontId, size: f32, w: f32) -> egui::FontId {
    let have = p.layout_no_wrap(text.to_string(), font(size), INK).size().x;
    font(if have > w { (size * w / have * 2.0).floor() / 2.0 } else { size })
}

/// A longer text between the title and the buttons: small, from the top down.
fn explain(p: &egui::Painter, text: &str, a: f32, cx: f32, hz: f32) {
    let size = if room(text) > 400 { 11.5 } else { 12.5 };
    let high = look::galley(p, text, look::font(size), MUTED, 690.0).size().y;
    look::text_c(p, text, look::font(size), alpha(MUTED, a), cx, hz + 72.0 + high / 2.0, 690.0);
}

impl Setup {
    pub fn new(cc: &eframe::CreationContext, mode: Mode, places: Places, selftest: Option<PathBuf>) -> Setup {
        cc.egui_ctx.add_plugin(voice::Voice::default());
        look::install_fonts(&cc.egui_ctx);
        let mut v = egui::Visuals::dark();
        v.panel_fill = Color32::TRANSPARENT;
        cc.egui_ctx.set_visuals(v);
        let existing = install::installed(&places.key);
        let test = selftest.map(|dir| {
            let _ = std::fs::create_dir_all(&dir);
            SelfTest { dir, step: 0, at: 0.0, asked: 0, shots: Default::default(), log: String::new(), failed: false, payload_len: 0 }
        });
        let opts = Options::usual(&places);
        Setup {
            mode,
            places,
            opts,
            remove_data: false,
            left: String::new(),
            existing,
            screen: Screen::Welcome,
            since: 0.0,
            t0: Instant::now(),
            intro_at: 0.0,
            job: None,
            job_at: 0.0,
            shown: 0.0,
            finished_at: None,
            last: 0.0,
            icon: None,
            corners: false,
            test,
        }
    }

    fn now(&self) -> f32 {
        self.t0.elapsed().as_secs_f32()
    }

    fn go(&mut self, s: Screen) {
        self.screen = s;
        self.since = self.now();
    }

    fn working(&self) -> bool {
        self.screen == Screen::Working
    }

    /// Starts installing or removing, on a thread of its own.
    fn start(&mut self) {
        let job = Shared::default();
        let (places, opts, data, mode) = (self.places.clone(), self.opts, self.remove_data, self.mode);
        let exe = self.test.as_ref().map(|_| install::payload().unwrap_or_else(|_| b"MZ ongaku-setup self-test".to_vec()));
        if let (Some(t), Some(e)) = (&mut self.test, &exe) {
            t.payload_len = e.len() as u64;
        }
        let j = job.clone();
        // A unit test installs and removes nothing.
        std::thread::spawn(move || {
            if cfg!(test) {
                return;
            }
            let r = match mode {
                Mode::Install => install::install(&places, opts, exe, &j),
                Mode::Uninstall => install::uninstall(&places, data, &j),
            };
            j.lock().unwrap().done = Some(r);
        });
        self.job = Some(job);
        self.job_at = self.now();
        self.shown = 0.0;
        self.finished_at = None;
        self.go(Screen::Working);
    }

    /// Moves the progress on screen toward the real one, never faster than MIN_WORK allows.
    fn tick_job(&mut self, now: f32, dt: f32) {
        let Some(job) = &self.job else { return };
        let (frac, done) = {
            let j = job.lock().unwrap();
            (j.frac, j.done.clone())
        };
        let cap = ((now - self.job_at) / MIN_WORK).min(1.0);
        let target = if matches!(done, Some(Ok(()))) { 1.0 } else { frac.min(0.97) }.min(cap);
        self.shown += (target - self.shown) * (1.0 - (-dt * 7.0).exp());
        match done {
            Some(Err(e)) => {
                self.job = None;
                self.go(Screen::Failed(e));
            }
            Some(Ok(())) if self.shown > 0.995 => {
                self.shown = 1.0;
                self.left = job.lock().unwrap().left.trim().to_string();
                self.job = None;
                self.finished_at = Some(now);
                if self.mode == Mode::Install {
                    self.existing = install::installed(&self.places.key);
                }
                self.go(Screen::Done);
            }
            _ => {}
        }
    }

    /// The step the bar on screen has reached (it runs behind a fast install).
    fn step_text(&self) -> String {
        let Some(j) = &self.job else { return String::new() };
        let j = j.lock().unwrap();
        j.steps.iter().rev().find(|(at, _)| *at <= self.shown + 0.02).or(j.steps.first()).map(|(_, s)| s.clone()).unwrap_or_default()
    }

    /// The folder as shown (the self-test's screenshots show a typical one, not the scratch folder).
    fn shown_dir(&self) -> String {
        if self.test.is_some() {
            return r"C:\Users\you\AppData\Local\Programs\Ongaku".into();
        }
        self.places.dir.display().to_string()
    }
}

/// Enter does the screen's main thing, unless the keyboard is on another control: then it presses that one.
fn enter_here(ui: &Ui) -> bool {
    ui.input(|i| i.key_pressed(Key::Enter)) && ui.memory(|m| m.focused().is_none())
}

/// "0.2.0" as numbers.
fn version(v: &str) -> (u32, u32, u32) {
    let mut p = v.trim().trim_start_matches('v').split('.').map(|x| x.parse().unwrap_or(0));
    (p.next().unwrap_or(0), p.next().unwrap_or(0), p.next().unwrap_or(0))
}

impl eframe::App for Setup {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = self.now();
        let dt = (now - self.last).clamp(0.0, 0.1);
        self.last = now;
        self.round_corners(frame);
        if self.icon.is_none() {
            let img = image::load_from_memory(include_bytes!("../../ongaku-app/assets/icon/32.png")).map(|i| i.to_rgba8()).unwrap_or_default();
            let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
            self.icon = Some(ctx.load_texture("icon", ci, egui::TextureOptions::LINEAR));
        }
        self.tick_job(now, dt);

        let full = ui.max_rect();
        // The whole window drags it (buttons drawn later sit on top).
        let bg = ui.interact(full, ui.scope_id().with("drag"), Sense::CLICK | Sense::DRAG);
        if bg.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        // The scene.
        let t = now - self.intro_at;
        let intro = ease_out(t / 1.2);
        let mut rise = ease_out((t - 0.15) / 1.6);
        let mut fill = 1.0;
        let mut done = None;
        let mut speed = 1.0;
        match (self.mode, &self.screen) {
            (Mode::Install, Screen::Working) => {
                // The headphones drain, then fill back up as the install goes.
                let drain = 1.0 - ease_out((now - self.job_at) / 0.45);
                fill = self.shown.max(drain);
                speed = 1.0 + 1.8 * ease_out((now - self.job_at) / 0.6);
            }
            (Mode::Install, Screen::Done) => {
                done = self.finished_at.map(|f| now - f);
                speed = 1.0 + 1.8 * (1.0 - ease_out((now - self.finished_at.unwrap_or(now)) / 1.5));
            }
            (Mode::Uninstall, Screen::Working) => {
                rise *= 1.0 - 0.7 * self.shown;
                speed = 0.6;
            }
            (Mode::Uninstall, Screen::Done) => {
                let k = look::ease_in_out((now - self.finished_at.unwrap_or(now)) / 2.0);
                rise *= 0.3 * (1.0 - k);
                speed = 0.4;
            }
            _ => {}
        }
        let p = ui.painter().clone();
        look::paint(&p, full, &look::Scene { t: now, rise, fill, done, intro, speed });

        // A darker floor under the words.
        let hz = look::horizon(full);
        look::vgrad(&p, Rect::from_min_max(pos2(full.left(), hz + 8.0), full.max), &[(0.0, Color32::TRANSPARENT), (0.35, alpha(look::FLOOR, 0.55)), (1.0, alpha(look::FLOOR, 0.75))]);

        self.title_bar(ui, full);
        // Words and buttons come in after the intro, then with each new screen.
        let first = self.since <= self.intro_at + 0.01;
        let st = if first { t - 0.9 } else { now - self.since };
        let screen = self.screen.clone();
        // What happens by itself is said once.
        let news = match (&screen, self.mode, &self.existing) {
            (Screen::Working, Mode::Uninstall, _) => tr("Removing Ongaku"),
            (Screen::Working, _, Some(_)) => tr("Updating Ongaku"),
            (Screen::Working, ..) => tr("Installing Ongaku"),
            (Screen::Done, Mode::Uninstall, _) => tr("Ongaku has been removed"),
            (Screen::Done, ..) => tr("Ongaku is ready"),
            _ => "",
        };
        if !news.is_empty() {
            voice::status(&p, "news", Rect::from_min_size(full.left_bottom(), egui::Vec2::ZERO), news);
        }
        match screen {
            Screen::Welcome => self.welcome(ui, full, st),
            Screen::Options => self.options(ui, full, st),
            Screen::Working => self.work(ui, full, st, now),
            Screen::Done => self.done(ui, full, st),
            Screen::Failed(e) => self.failed(ui, full, st, &e),
        }
        if self.test.is_some() {
            self.selftest(&ctx, now);
        }
        ctx.request_repaint();
    }

    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        [0.08, 0.06, 0.16, 1.0]
    }
}

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, WM_NCCALCSIZE};

/// AMD's OpenGL driver can show nothing at all in a window that is all content and no frame, so one row of
/// pixels at the bottom counts as frame.
extern "system" fn leave_a_row(h: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        if message == WM_NCCALCSIZE && w.0 != 0 {
            (*(l.0 as *mut RECT)).bottom -= 1;
            return LRESULT(0);
        }
        DefSubclassProc(h, message, w, l)
    }
}

impl Setup {
    /// Windows 11's rounded corners and shadow, which a borderless window doesn't get by itself.
    fn round_corners(&mut self, frame: &eframe::Frame) {
        if self.corners {
            return;
        }
        self.corners = true;
        if let Ok(h) = raw_window_handle::HasWindowHandle::window_handle(frame)
            && let raw_window_handle::RawWindowHandle::Win32(w) = h.as_raw()
        {
            use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
            let pref = DWMWCP_ROUND;
            let hwnd = HWND(w.hwnd.get() as _);
            unsafe {
                let _ = SetWindowSubclass(hwnd, Some(leave_a_row), 1, 0);
                let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &pref as *const _ as _, std::mem::size_of_val(&pref) as u32);
            }
        }
    }

    fn title_bar(&mut self, ui: &mut Ui, full: Rect) {
        let p = ui.painter().clone();
        if let Some(icon) = &self.icon {
            p.image(icon.id(), Rect::from_min_size(pos2(full.left() + 16.0, full.top() + 12.0), vec2(18.0, 18.0)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        let label = match self.mode {
            Mode::Install => format!("{}  ·  {}", tr("Ongaku Setup"), env!("CARGO_PKG_VERSION")),
            Mode::Uninstall => tr("Uninstall Ongaku").to_string(),
        };
        let g = p.layout_no_wrap(label, look::font(12.5), alpha(MUTED, 0.85));
        p.galley(pos2(full.left() + 42.0, full.top() + 21.0 - g.size().y / 2.0), g, Color32::PLACEHOLDER);
        // Minimize and close.
        let busy = self.working();
        for (i, what) in ["close", "min"].iter().enumerate() {
            let r = Rect::from_min_size(pos2(full.right() - 46.0 * (i as f32 + 1.0), full.top()), vec2(46.0, 34.0));
            let resp = ui.interact(r, ui.scope_id().with(("window", what)), Sense::click());
            voice::name(&resp, if *what == "close" { tr("Close") } else { tr("Minimize") });
            let hov = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() && !(busy && *what == "close"), 0.12);
            let bg = if *what == "close" { Color32::from_rgb(0xC4, 0x2B, 0x1C) } else { INK };
            p.rect_filled(r, 0.0, alpha(bg, if *what == "close" { 0.9 * hov } else { 0.10 * hov }));
            let c = r.center();
            let ink = alpha(INK, if busy && *what == "close" { 0.3 } else { 0.75 + 0.25 * hov });
            if *what == "close" {
                p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], Stroke::new(1.2, ink));
                p.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], Stroke::new(1.2, ink));
            } else {
                p.line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], Stroke::new(1.2, ink));
            }
            if resp.clicked() {
                if *what == "min" {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                } else if !busy {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if !busy && ui.input(|i| i.key_pressed(Key::Escape)) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    // ---------- screens ----------

    fn welcome(&mut self, ui: &mut Ui, full: Rect, st: f32) {
        let p = ui.painter().clone();
        let cx = full.center().x;
        let hz = look::horizon(full);
        let ver = env!("CARGO_PKG_VERSION");
        match self.mode {
            Mode::Install => {
                look::title(&p, &[("Ongaku", look::display(44.0), INK), ("  音楽", look::display(36.0), WARM)], cx, hz + 48.0, st);
                let (sub, action) = match &self.existing {
                    Some(e) if version(&e.version) < version(ver) => (fill("Updates Ongaku {old} to {new}. Your library and settings stay just as they are.", &[("old", &e.version), ("new", &ver)]), tr("Update")),
                    Some(e) if version(&e.version) == version(ver) => (fill("Ongaku {version} is already installed. Setup can put a fresh copy in place.", &[("version", &ver)]), tr("Reinstall")),
                    Some(e) => (fill("A newer Ongaku ({old}) is installed. This puts {new} in its place.", &[("old", &e.version), ("new", &ver)]), tr("Install")),
                    None => (tr("Music and audiobooks, beautifully played. Ready in a few seconds.").to_string(), tr("Install")),
                };
                let a = ease_out((st - 0.45) / 0.5);
                look::text_c(&p, &sub, look::font(15.0), alpha(MUTED, a), cx, hz + 92.0, 560.0);
                let b = (st - 0.6) / 0.55;
                let enter = enter_here(ui);
                if self.button(ui, "go", pos2(cx, hz + 148.0), 188.0, action, true, b) || (enter && b > 1.0) {
                    self.start();
                }
                let la = ease_out((st - 0.8) / 0.5);
                if self.link(ui, "opts", pos2(cx, hz + 196.0), tr("Install options"), la) {
                    self.go(Screen::Options);
                }
            }
            Mode::Uninstall => {
                look::title(&p, &[(tr("Remove Ongaku"), fit(&p, tr("Remove Ongaku"), look::display, 38.0, 700.0), INK)], cx, hz + 46.0, st);
                let v = self.existing.as_ref().map(|e| format!("Ongaku {}", e.version)).unwrap_or_else(|| "Ongaku".into());
                let sub = fill("{ongaku} will be removed. Your music and audiobooks are never touched.", &[("ongaku", &v)]);
                let a = ease_out((st - 0.45) / 0.5);
                look::text_c(&p, &sub, look::font(15.0), alpha(MUTED, a), cx, hz + 88.0, 560.0);
                let mut data = self.remove_data;
                self.toggle(ui, "data", tr("Also remove my library, playlists and settings"), &mut data, Rect::from_center_size(pos2(cx, hz + 130.0), vec2(440.0, 34.0)), a);
                self.remove_data = data;
                let b = (st - 0.6) / 0.55;
                if self.button(ui, "keep", pos2(cx - 100.0, hz + 186.0), 176.0, tr("Keep Ongaku"), false, b) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if self.button(ui, "remove", pos2(cx + 100.0, hz + 186.0), 176.0, tr("Remove"), true, b - 0.1) {
                    self.start();
                }
            }
        }
    }

    fn options(&mut self, ui: &mut Ui, full: Rect, st: f32) {
        let p = ui.painter().clone();
        let cx = full.center().x;
        let hz = look::horizon(full);
        look::title(&p, &[(tr("Install options"), fit(&p, tr("Install options"), look::display, 30.0, 700.0), INK)], cx, hz + 30.0, st * 1.4);
        let a = ease_out((st - 0.15) / 0.45);
        // The folder.
        let row = Rect::from_center_size(pos2(cx, hz + 74.0), vec2(500.0, 44.0));
        p.rect_filled(row, 12.0, alpha(look::FLOOR, 0.7 * a));
        p.rect_stroke(row, 12.0, Stroke::new(1.0, alpha(INK, 0.12 * a)), StrokeKind::Inside);
        let lg = p.layout_no_wrap(tr("Install to").into(), look::font(12.0), alpha(FAINT, a));
        p.galley(pos2(row.left() + 16.0, row.top() + 6.0), lg, Color32::PLACEHOLDER);
        let path = self.shown_dir();
        let chars: Vec<char> = path.chars().collect();
        let shown: String = if chars.len() > 52 { std::iter::once('…').chain(chars[chars.len() - 51..].iter().copied()).collect() } else { path };
        let pg = p.layout_no_wrap(shown, look::mono(12.5), alpha(INK, a));
        p.galley(pos2(row.left() + 16.0, row.top() + 22.0), pg, Color32::PLACEHOLDER);
        if self.small_button(ui, "change", Rect::from_center_size(pos2(row.right() - 52.0, row.center().y), vec2(84.0, 28.0)), tr("Change…"), a)
            && let Some(d) = rfd::FileDialog::new().set_title(tr("Install Ongaku in")).set_directory(self.places.dir.parent().unwrap_or(&self.places.dir)).pick_folder()
        {
            self.places.dir = if d.file_name().is_some_and(|n| n.eq_ignore_ascii_case("ongaku")) { d } else { d.join("Ongaku") };
        }
        let mut sm = self.opts.start_menu;
        let mut dk = self.opts.desktop;
        self.toggle(ui, "sm", tr("Start menu shortcut"), &mut sm, Rect::from_center_size(pos2(cx, hz + 116.0), vec2(500.0, 32.0)), ease_out((st - 0.25) / 0.45));
        self.toggle(ui, "dk", tr("Desktop shortcut"), &mut dk, Rect::from_center_size(pos2(cx, hz + 148.0), vec2(500.0, 32.0)), ease_out((st - 0.32) / 0.45));
        self.opts = Options { start_menu: sm, desktop: dk };
        let b = (st - 0.35) / 0.5;
        if self.button(ui, "back", pos2(cx - 100.0, hz + 192.0), 176.0, tr("Back||to the screen before"), false, b) {
            self.go(Screen::Welcome);
        }
        if self.button(ui, "go2", pos2(cx + 100.0, hz + 192.0), 176.0, if self.existing.is_some() { tr("Update") } else { tr("Install") }, true, b - 0.1) {
            self.start();
        }
    }

    fn work(&mut self, ui: &mut Ui, full: Rect, st: f32, now: f32) {
        let p = ui.painter().clone();
        let cx = full.center().x;
        let hz = look::horizon(full);
        let title = match (self.mode, &self.existing) {
            (Mode::Uninstall, _) => tr("Removing Ongaku"),
            (Mode::Install, Some(_)) => tr("Updating Ongaku"),
            _ => tr("Installing Ongaku"),
        };
        look::title(&p, &[(title, fit(&p, title, look::display, 32.0, 700.0), INK)], cx, hz + 44.0, st * 1.3);
        let a = ease_out((st - 0.2) / 0.4);
        let step = self.step_text();
        if !step.is_empty() {
            look::text_c(&p, &format!("{step}…"), look::font(14.5), alpha(MUTED, a), cx, hz + 80.0, 520.0);
        }
        // The bar, with a glowing head.
        let bar = Rect::from_center_size(pos2(cx, hz + 118.0), vec2(400.0, 6.0));
        voice::progress(&p, bar, title, self.shown);
        voice::silent(&p);
        p.rect_filled(bar, 3.0, alpha(INK, 0.10 * a));
        let w = bar.width() * self.shown;
        if w > 1.0 {
            let fill = Rect::from_min_size(bar.min, vec2(w.max(6.0), bar.height()));
            look::pill_grad(&p, fill, mix(SUN[0], SUN[1], 0.2), mix(SUN[1], SUN[2], self.shown), a);
            look::glow(&p, pos2(fill.right() - 3.0, fill.center().y), 22.0, alpha(SUN[0], 0.55 * a));
            p.circle_filled(pos2(fill.right() - 3.0, fill.center().y), 4.0, alpha(Color32::WHITE, 0.9 * a));
        }
        let pc = p.layout_no_wrap(percent(self.shown as f64 * 100.0), look::mono(12.0), alpha(FAINT, a));
        p.galley(pos2(cx - pc.size().x / 2.0, hz + 132.0), pc, Color32::PLACEHOLDER);
        voice::close(&p);
        // A little visualizer dancing along the bottom.
        let n = 44;
        let base = full.bottom() - 22.0;
        for i in 0..n {
            let x = cx + (i as f32 - (n - 1) as f32 / 2.0) * 7.0;
            let f = i as f32;
            let lvl = 0.5 + 0.5 * ((now * 3.1 + f * 0.55).sin() * 0.6 + (now * 5.3 + f * 1.7).sin() * 0.4);
            let env = 1.0 - ((f - (n - 1) as f32 / 2.0).abs() / (n as f32 / 2.0)).powi(2);
            let h = 3.0 + 26.0 * lvl * env;
            let col = look::sun_at(1.0 - lvl);
            p.rect_filled(Rect::from_min_max(pos2(x - 1.5, base - h), pos2(x + 1.5, base)), 1.5, alpha(col, 0.55 * a));
        }
    }

    fn done(&mut self, ui: &mut Ui, full: Rect, st: f32) {
        let p = ui.painter().clone();
        let cx = full.center().x;
        let hz = look::horizon(full);
        match self.mode {
            Mode::Install => {
                look::title(&p, &[(tr("Ongaku is ready"), fit(&p, tr("Ongaku is ready"), look::display, 38.0, 700.0), INK)], cx, hz + 46.0, st * 1.2);
                let a = ease_out((st - 0.4) / 0.5);
                let sub = if self.opts.start_menu { tr("It's in your Start menu whenever you want it. Enjoy the music.") } else { tr("Enjoy the music.") };
                look::text_c(&p, sub, look::font(15.0), alpha(MUTED, a), cx, hz + 88.0, 560.0);
                let b = (st - 0.55) / 0.55;
                if self.button(ui, "close", pos2(cx - 100.0, hz + 150.0), 176.0, tr("Close"), false, b) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                let enter = enter_here(ui);
                if self.button(ui, "open", pos2(cx + 100.0, hz + 150.0), 176.0, tr("Open Ongaku"), true, b - 0.1) || (enter && b > 1.0 && self.test.is_none()) {
                    match install::launch(&self.places) {
                        Ok(()) => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                        Err(e) => self.go(Screen::Failed(fill("Ongaku didn't start ({error}).", &[("error", &e)]))),
                    }
                }
            }
            Mode::Uninstall => {
                look::title(&p, &[(tr("Ongaku has been removed"), fit(&p, tr("Ongaku has been removed"), look::display, 34.0, 700.0), INK)], cx, hz + 46.0, st * 1.2);
                let a = ease_out((st - 0.4) / 0.5);
                let sub = if self.remove_data { tr("Thanks for listening.") } else { tr("Thanks for listening. Your library and settings are kept, in case you come back.") };
                let more = !self.left.is_empty();
                if more {
                    explain(&p, &self.left, a, cx, hz);
                } else {
                    look::text_c(&p, sub, look::font(15.0), alpha(MUTED, a), cx, hz + 88.0, 560.0);
                }
                if self.button(ui, "close", pos2(cx, hz + if more { 184.0 } else { 150.0 }), 176.0, tr("Close"), true, (st - 0.55) / 0.55) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    fn failed(&mut self, ui: &mut Ui, full: Rect, st: f32, e: &str) {
        let p = ui.painter().clone();
        let cx = full.center().x;
        let hz = look::horizon(full);
        voice::loud(&p, Role::Group, "");
        look::title(&p, &[(tr("That didn't work"), fit(&p, tr("That didn't work"), look::display, 34.0, 700.0), INK)], cx, hz + 44.0, st * 1.2);
        let a = ease_out((st - 0.3) / 0.5);
        let long = room(e) > 200;
        if long {
            explain(&p, e, a, cx, hz);
        } else {
            look::text_c(&p, e, look::font(14.5), alpha(MUTED, a), cx, hz + 92.0, 560.0);
        }
        voice::close(&p);
        let by = hz + if long { 184.0 } else { 160.0 };
        let b = (st - 0.45) / 0.5;
        if self.button(ui, "close", pos2(cx - 100.0, by), 176.0, tr("Close"), false, b) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.button(ui, "again", pos2(cx + 100.0, by), 176.0, tr("Try again"), true, b - 0.1) {
            self.go(if self.mode == Mode::Install && install::elsewhere(e) { Screen::Options } else { Screen::Welcome });
        }
    }

    // ---------- controls ----------

    /// A pill button that springs in as `appear` goes 0 → 1. Primary ones are the sun's colours.
    fn button(&mut self, ui: &mut Ui, id: &str, center: Pos2, w: f32, label: &str, primary: bool, appear: f32) -> bool {
        let k = clamp01(appear);
        if k <= 0.0 {
            return false;
        }
        let rise = ease_back(appear);
        let r = Rect::from_center_size(center + vec2(0.0, (1.0 - rise) * 14.0), vec2(w, 44.0));
        let resp = ui.interact(r, ui.scope_id().with(id), Sense::click());
        // A new screen has a reader start on the button that changes nothing.
        if ["keep", "back", "close"].contains(&id) {
            voice::first(&resp);
        }
        let hov = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.15);
        let down = resp.is_pointer_button_down_on();
        let rr = if down { Rect::from_center_size(r.center(), r.size() * 0.97) } else { r.translate(vec2(0.0, -1.5 * hov)) };
        let p = ui.painter();
        if primary {
            for i in 1..=5 {
                p.rect_filled(rr.expand(i as f32 * 2.5), rr.height() / 2.0 + i as f32 * 2.5, alpha(SUN[2], (0.03 + 0.04 * hov) * k));
            }
            look::pill_grad(p, rr, mix(SUN[0], SUN[1], 0.45 - 0.2 * hov), SUN[2], k);
            look::text_c(p, label, fit(p, label, look::font_sb, 15.0, w - 24.0), alpha(Color32::from_rgb(0x1C, 0x10, 0x33), k), rr.center().x, rr.center().y, w);
        } else {
            p.rect_filled(rr, rr.height() / 2.0, alpha(INK, (0.05 + 0.08 * hov) * k));
            p.rect_stroke(rr, rr.height() / 2.0, Stroke::new(1.0, alpha(INK, (0.25 + 0.25 * hov) * k)), StrokeKind::Inside);
            look::text_c(p, label, fit(p, label, look::font_sb, 15.0, w - 24.0), alpha(INK, k), rr.center().x, rr.center().y, w);
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp.clicked() && k > 0.6
    }

    fn small_button(&mut self, ui: &mut Ui, id: &str, r: Rect, label: &str, a: f32) -> bool {
        let resp = ui.interact(r, ui.scope_id().with(id), Sense::click());
        let hov = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
        let p = ui.painter();
        p.rect_filled(r, r.height() / 2.0, alpha(INK, (0.07 + 0.08 * hov) * a));
        p.rect_stroke(r, r.height() / 2.0, Stroke::new(1.0, alpha(INK, (0.2 + 0.2 * hov) * a)), StrokeKind::Inside);
        look::text_c(p, label, fit(p, label, look::font_sb, 13.0, r.width() - 14.0), alpha(INK, a), r.center().x, r.center().y, r.width());
        resp.clicked() && a > 0.6
    }

    fn link(&mut self, ui: &mut Ui, id: &str, center: Pos2, label: &str, a: f32) -> bool {
        let p = ui.painter();
        let g = p.layout_no_wrap(label.to_string(), look::font(13.5), alpha(MUTED, a));
        let r = Rect::from_center_size(center, g.size() + vec2(16.0, 10.0));
        let resp = ui.interact(r, ui.scope_id().with(id), Sense::click());
        let hov = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
        let col = alpha(mix(MUTED, INK, hov), a);
        p.galley_with_override_text_color(pos2(center.x - g.size().x / 2.0, center.y - g.size().y / 2.0), g.clone(), col);
        let y = center.y + g.size().y / 2.0 + 1.0;
        let half = g.size().x / 2.0 * hov;
        p.line_segment([pos2(center.x - half, y), pos2(center.x + half, y)], Stroke::new(1.0, col));
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp.clicked() && a > 0.6
    }

    /// A row with a label and a switch; the whole row flips it.
    fn toggle(&mut self, ui: &mut Ui, id: &str, label: &str, on: &mut bool, row: Rect, a: f32) {
        if a <= 0.0 {
            return;
        }
        // Wider for a long label, so the switch stays beside it.
        let need = ui.painter().layout_no_wrap(label.to_string(), look::font(14.5), INK).size().x + 88.0;
        let row = Rect::from_center_size(row.center(), vec2(row.width().max(need).min(720.0), row.height()));
        let resp = ui.interact(row, ui.scope_id().with(id), Sense::click());
        if resp.clicked() && a > 0.6 {
            *on = !*on;
        }
        voice::switch(&resp, label, *on);
        let k = ui.ctx().animate_bool_with_time(resp.id, *on, 0.18);
        let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
        let p = ui.painter();
        let g = p.layout_no_wrap(label.to_string(), look::font(14.5), alpha(mix(MUTED, INK, 0.5 + 0.5 * hov), a));
        p.galley(pos2(row.left() + 16.0, row.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
        let track = Rect::from_center_size(pos2(row.right() - 36.0, row.center().y), vec2(40.0, 22.0));
        p.rect_filled(track, 11.0, alpha(INK, 0.14 * a * (1.0 - k)));
        if k > 0.0 {
            look::pill_grad(p, track, mix(SUN[0], SUN[1], 0.45), SUN[2], a * k);
        }
        let x = track.left() + 11.0 + k * 18.0;
        p.circle_filled(pos2(x, track.center().y), 8.0, alpha(if k > 0.5 { Color32::from_rgb(0x1C, 0x10, 0x33) } else { INK }, a));
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }

    // ---------- self-test ----------

    fn shot(&mut self, ctx: &egui::Context, name: &str) {
        let Some(t) = &mut self.test else { return };
        let (dir, name, shots) = (t.dir.clone(), name.to_string(), t.shots.clone());
        t.asked += 1;
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
            let (dir, name, shots) = (dir.clone(), name.clone(), shots.clone());
            std::thread::spawn(move || {
                let [w, h] = img.size;
                let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, rgba) {
                    let _ = buf.save(dir.join(&name));
                }
                shots.fetch_add(1, Ordering::Relaxed);
            });
        })));
    }

    fn check(&mut self, ok: bool, what: &str) {
        if let Some(t) = &mut self.test {
            t.log += &format!("{} {what}\n", if ok { "ok  " } else { "FAIL" });
            t.failed |= !ok;
        }
    }

    /// Walks through installing and removing, taking a picture of each screen.
    fn selftest(&mut self, ctx: &egui::Context, now: f32) {
        let Some(t) = &self.test else { return };
        let (step, waited) = (t.step, now - t.at);
        let next = |s: &mut Setup| {
            if let Some(t) = &mut s.test {
                t.step += 1;
                t.at = s.t0.elapsed().as_secs_f32();
            }
        };
        match step {
            0 if waited > 0.75 => {
                self.shot(ctx, "1-intro.png");
                next(self);
            }
            1 if waited > 2.2 => {
                self.shot(ctx, "2-welcome.png");
                next(self);
            }
            2 if waited > 0.3 => {
                self.go(Screen::Options);
                next(self);
            }
            3 if waited > 1.2 => {
                self.shot(ctx, "3-options.png");
                next(self);
            }
            4 if waited > 0.3 => {
                self.start();
                next(self);
            }
            5 if self.shown > 0.55 || waited > 8.0 => {
                self.shot(ctx, "4-installing.png");
                next(self);
            }
            6 if self.screen != Screen::Working && waited > 0.1 => {
                if let Screen::Failed(e) = &self.screen {
                    let e = e.clone();
                    self.check(false, &format!("install: {e}"));
                }
                next(self);
            }
            7 if waited > 1.6 => {
                self.shot(ctx, "5-done.png");
                next(self);
            }
            8 if waited > 0.3 => {
                self.verify_installed();
                // Now remove it, data and all.
                for d in self.places.data.clone() {
                    let _ = std::fs::create_dir_all(&d);
                    let _ = std::fs::write(d.join("settings.json"), "{}");
                    let _ = std::fs::create_dir_all(d.join("Problems"));
                    let _ = std::fs::write(d.join(r"Problems\problems.txt"), "");
                }
                self.mode = Mode::Uninstall;
                self.remove_data = true;
                self.intro_at = now;
                self.since = now;
                self.screen = Screen::Welcome;
                next(self);
            }
            9 if waited > 2.6 => {
                self.shot(ctx, "6-remove.png");
                next(self);
            }
            10 if waited > 0.3 => {
                self.start();
                next(self);
            }
            11 if self.shown > 0.5 || waited > 8.0 => {
                self.shot(ctx, "7-removing.png");
                next(self);
            }
            12 if self.screen != Screen::Working && waited > 0.1 => {
                if let Screen::Failed(e) = &self.screen {
                    let e = e.clone();
                    self.check(false, &format!("uninstall: {e}"));
                }
                next(self);
            }
            13 if waited > 2.4 => {
                self.shot(ctx, "8-removed.png");
                self.verify_removed();
                next(self);
            }
            14 => {
                let t = self.test.as_ref().unwrap();
                if t.shots.load(Ordering::Relaxed) >= t.asked || waited > 10.0 {
                    install::reg::delete(&self.places.key);
                    install::reg::delete(&self.places.soft);
                    let mut log = t.log.clone();
                    log += &format!("shots {}/{}\n{}\n", t.shots.load(Ordering::Relaxed), t.asked, if t.failed { "FAILED" } else { "PASSED" });
                    let _ = std::fs::write(t.dir.join("selftest.txt"), log);
                    std::process::exit(if t.failed { 1 } else { 0 });
                }
            }
            _ if waited > 30.0 => {
                self.check(false, &format!("step {step} timed out"));
                if let Some(t) = &mut self.test {
                    t.step = 14;
                }
            }
            _ => {}
        }
    }

    fn verify_installed(&mut self) {
        let pl = self.places.clone();
        let len = self.test.as_ref().map_or(0, |t| t.payload_len);
        let exe = pl.exe();
        self.check(exe.metadata().map(|m| m.len()).ok() == Some(len), &format!("Ongaku.exe installed ({len} bytes)"));
        self.check(pl.dir.join(install::UNINSTALLER).is_file(), "uninstaller beside it");
        let lic = std::fs::read_dir(pl.dir.join("licenses")).map(|d| d.count()).unwrap_or(0);
        self.check(lic == crate::licences::LICENCES.len(), &format!("{lic} licences"));
        for (name, folder) in [("Start menu", &pl.start_menu), ("desktop", &pl.desktop)] {
            let target = install::shortcut_target(&folder.join("Ongaku.lnk"));
            let same = target.as_ref().is_some_and(|t| t.eq_ignore_ascii_case_path(&exe));
            self.check(same, &format!("{name} shortcut opens Ongaku"));
        }
        let got = install::installed(&pl.key);
        self.check(got.as_ref().is_some_and(|g| g.version == env!("CARGO_PKG_VERSION") && g.dir == pl.dir), "registered with Windows (version and folder)");
        self.check(install::reg::get(&pl.key, "UninstallString").is_some_and(|s| s.contains(install::UNINSTALLER)), "uninstall command set");
        let s = &pl.soft;
        let open = install::reg::get(&format!(r"{s}\Classes\Ongaku.Audio\shell\open\command"), "").unwrap_or_default();
        self.check(open.contains(&exe.display().to_string()) && open.ends_with("\"%1\""), "opens music it is given");
        let offered = install::TYPES.iter().all(|e| install::reg::get(&format!(r"{s}\Classes\{e}\OpenWithProgids"), "Ongaku.Audio").is_some());
        self.check(offered, "offered under Open with");
        self.check(install::reg::get(&format!(r"{s}\RegisteredApplications"), "Ongaku").is_some_and(|k| k.ends_with(r"\Ongaku\Capabilities")), "listed in Default apps");
    }

    fn verify_removed(&mut self) {
        let pl = self.places.clone();
        self.check(!pl.dir.exists(), "install folder removed");
        self.check(!pl.start_menu.join("Ongaku.lnk").exists() && !pl.desktop.join("Ongaku.lnk").exists(), "shortcuts removed");
        self.check(install::reg::get(&pl.key, "DisplayName").is_none(), "unregistered");
        let s = &pl.soft;
        self.check(install::reg::get(&format!(r"{s}\RegisteredApplications"), "Ongaku").is_none() && install::reg::get(&format!(r"{s}\Classes\.mp3\OpenWithProgids"), "Ongaku.Audio").is_none(), "file types let go");
        self.check(pl.data.iter().all(|d| !d.exists()), "library and settings removed");
    }
}

trait PathEq {
    fn eq_ignore_ascii_case_path(&self, other: &std::path::Path) -> bool;
}
impl PathEq for PathBuf {
    fn eq_ignore_ascii_case_path(&self, other: &std::path::Path) -> bool {
        self.to_string_lossy().eq_ignore_ascii_case(&other.to_string_lossy())
    }
}
