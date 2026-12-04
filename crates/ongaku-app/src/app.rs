//! The window: the Modern layout (sidebar, view, player bar) over the theme's scene.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
use egui::{Color32, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use ongaku_engine::{Event, OutputConfig, OutputInfo, Player, State, Status};
use ongaku_media::{Command, MediaControls, Playback, Track as MediaTrack};

use crate::art::ArtCache;
use crate::icons::Icons;
use crate::library::{Library, ScanMsg, clock, minutes};
use crate::scene::{self, Scene, Spec};
use crate::settings::Settings;
use crate::theme::{self, PLAYERBAR_H, ROW_H, SIDEBAR_W, Theme, alpha};
use crate::ui::{self as w, GlassSource};
use crate::viz::{Spectrum, Waveform};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum View {
    Songs,
    Albums,
    Album(usize),
    Themes,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Repeat {
    Off,
    All,
    One,
}

struct SelfTest {
    dir: PathBuf,
    step: usize,
    frames: usize,
    shots: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    asked: usize,
    log: String,
    started_play: bool,
    /// After the shots: (phase start, frames at start), phase 0 playing, 1 paused.
    soak: Option<(usize, Instant, u64)>,
}

#[derive(Default)]
struct Perf {
    frames: u64,
    total: f64,
    worst: f64,
}

pub struct App {
    t: Theme,
    settings: Settings,
    scene: Scene,
    icons: Icons,
    art: ArtCache,
    player: Player,
    media: Option<MediaControls>,
    media_rx: Receiver<Command>,
    lib: Library,
    scan: Option<Receiver<ScanMsg>>,
    scan_progress: (usize, usize),
    view: View,
    queue: Vec<usize>,
    current: Option<usize>,
    selected: Option<usize>,
    status: Status,
    spectrum: Spectrum,
    wave: Waveform,
    /// Seconds of animation time: runs while music plays, stands still otherwise.
    time: f64,
    last_frame: Instant,
    search: String,
    filtered: Vec<usize>,
    filter_key: Option<String>,
    liked: HashSet<PathBuf>,
    shuffle: bool,
    repeat: Repeat,
    seek_drag: Option<f32>,
    output: Option<OutputInfo>,
    toast: Option<(String, Instant)>,
    last_timeline: Instant,
    selftest: Option<SelfTest>,
    perf: Perf,
    t0: Instant,
    first_frame: Option<f64>,
}

pub fn window_icon() -> egui::IconData {
    let img = crate::art::render_svg(&logo_svg(&theme::Theme::get(0)), 64, 64);
    let rgba = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    egui::IconData { rgba, width: 64, height: 64 }
}

/// The Ongaku mark: the sun's bars in a circle, the first one cut by a play arrow.
fn logo_svg(t: &Theme) -> String {
    let bars = [(6, 16), (25, 8), (36, 6), (46, 4), (54, 4)];
    let mut paths = String::new();
    for (i, (y, h)) in bars.iter().enumerate() {
        let extra = if i == 0 { "M27 9v10l9-5z" } else { "" };
        paths += &format!(r#"<path fill-rule="evenodd" d="M0 {y}h64v{h}H0z{extra}"/>"#);
    }
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><defs><clipPath id="c"><circle cx="32" cy="32" r="26"/></clipPath></defs><g clip-path="url(#c)" fill="{}">{paths}</g></svg>"#,
        theme::hex(t.p.accent)
    )
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, folders: Vec<PathBuf>, selftest: Option<PathBuf>, t0: Instant) -> Self {
        let ctx = cc.egui_ctx.clone();
        theme::install_fonts(&ctx);
        let mut settings = Settings::load();
        if let Some(id) = std::env::var("ONGAKU_THEME").ok().filter(|_| selftest.is_none()) {
            settings.theme = id;
        }
        let t = Theme::by_id(&settings.theme).unwrap_or_else(|| Theme::get(0));
        theme::apply_visuals(&ctx, &t);

        let player = Player::new().expect("audio engine");
        player.set_output(OutputConfig { device: None, exclusive: settings.exclusive });
        player.set_volume(if selftest.is_some() { 0.0 } else { settings.volume });

        let (mtx, media_rx) = crossbeam_channel::unbounded();
        let mctx = ctx.clone();
        let media = MediaControls::new(move |c| {
            let _ = mtx.send(c);
            mctx.request_repaint();
        })
        .ok();

        let roots = if folders.is_empty() { settings.roots.clone() } else { folders };
        let scan = (!roots.is_empty()).then(|| crate::library::scan(roots.clone(), ctx.clone()));
        if selftest.is_none() && !roots.is_empty() {
            settings.roots = roots;
        }

        Self {
            t,
            scene: Scene::new(ctx.clone()),
            icons: Icons::default(),
            art: ArtCache::new(&ctx),
            player,
            media,
            media_rx,
            lib: Library::default(),
            scan,
            scan_progress: (0, 0),
            view: View::Songs,
            queue: Vec::new(),
            current: None,
            selected: None,
            status: Status::default(),
            spectrum: Spectrum::new(32),
            wave: Waveform::new(&ctx),
            time: 0.0,
            last_frame: Instant::now(),
            search: String::new(),
            filtered: Vec::new(),
            filter_key: None,
            liked: HashSet::new(),
            shuffle: false,
            repeat: Repeat::Off,
            seek_drag: None,
            output: None,
            toast: None,
            last_timeline: Instant::now(),
            selftest: selftest.map(|dir| {
                let _ = std::fs::create_dir_all(&dir);
                SelfTest { dir, step: 0, frames: 0, shots: Default::default(), asked: 0, log: String::new(), started_play: false, soak: None }
            }),
            perf: Perf::default(),
            t0,
            first_frame: None,
            settings,
        }
    }

    fn set_theme(&mut self, ctx: &egui::Context, index: usize) {
        self.t = Theme::get(index);
        theme::apply_visuals(ctx, &self.t);
        self.settings.theme = self.t.id.to_string();
        if self.selftest.is_none() {
            self.settings.save();
        }
    }

    // ---------- playback ----------

    fn play_list(&mut self, list: Vec<usize>, start: usize) {
        if list.is_empty() {
            return;
        }
        let mut list = list;
        let mut start = start.min(list.len() - 1);
        if self.shuffle {
            let first = list.remove(start);
            shuffle(&mut list);
            list.insert(0, first);
            start = 0;
        }
        let paths = list.iter().map(|&i| self.lib.tracks[i].path.clone()).collect();
        self.queue = list;
        self.player.set_queue(paths, start);
        self.player.play();
    }

    fn on_track(&mut self, i: usize) {
        self.current = self.queue.get(i).copied();
        let Some(cur) = self.current else { return };
        let tr = &self.lib.tracks[cur];
        if let Some(m) = &self.media {
            let art = crate::library::cover_bytes(&tr.path);
            let _ = m.set_track(&MediaTrack { title: &tr.title, artist: &tr.artist, album: &tr.album, art: art.as_deref() });
            let _ = m.set_playback(Playback::Playing);
        }
        self.last_timeline = Instant::now() - Duration::from_secs(60);
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.scan {
            while let Ok(m) = rx.try_recv() {
                match m {
                    ScanMsg::Progress { done, total } => self.scan_progress = (done, total),
                    ScanMsg::Done(lib) => {
                        self.lib = lib;
                        self.art.reset();
                        self.filter_key = None;
                        self.queue.clear();
                        self.current = None;
                        self.scan = None;
                        if self.selftest.is_none() {
                            self.settings.roots = self.lib.roots.clone();
                            self.settings.save();
                        }
                        break;
                    }
                }
            }
        }
        while let Ok(e) = self.player.events().try_recv() {
            match e {
                Event::TrackChanged(i) => self.on_track(i),
                Event::QueueEnded => match self.repeat {
                    Repeat::All if !self.queue.is_empty() => {
                        let q = self.queue.clone();
                        let paths = q.iter().map(|&i| self.lib.tracks[i].path.clone()).collect();
                        self.player.set_queue(paths, 0);
                    }
                    Repeat::One if self.current.is_some() => {
                        let c = self.current.unwrap();
                        self.queue = vec![c];
                        self.player.set_queue(vec![self.lib.tracks[c].path.clone()], 0);
                    }
                    _ => {
                        if let Some(m) = &self.media {
                            let _ = m.set_playback(Playback::Stopped);
                        }
                    }
                },
                Event::TrackFailed { index, error } => {
                    let name = self.queue.get(index).map(|&i| self.lib.tracks[i].title.clone()).unwrap_or_default();
                    self.toast = Some((format!("Couldn't play {name}: {error}"), Instant::now()));
                }
                Event::OutputError(e) => self.toast = Some((format!("Audio output: {e}"), Instant::now())),
                Event::OutputChanged(o) => {
                    if let Some(n) = &o.note {
                        self.toast = Some((n.clone(), Instant::now()));
                    }
                    self.output = Some(o);
                }
            }
        }
        while let Ok(c) = self.media_rx.try_recv() {
            match c {
                Command::Play => self.player.play(),
                Command::Pause | Command::Stop => self.player.pause(),
                Command::Toggle => self.player.toggle(),
                Command::Next => self.player.next(),
                Command::Previous => self.player.prev(),
                Command::Seek(s) => self.player.seek(s),
            }
        }
        let prev_state = self.status.state;
        self.status = self.player.status();
        if let Some(m) = &self.media {
            if prev_state != self.status.state {
                let _ = m.set_playback(match self.status.state {
                    State::Playing => Playback::Playing,
                    State::Paused => Playback::Paused,
                    State::Stopped => Playback::Stopped,
                });
            }
            if self.current.is_some() && self.last_timeline.elapsed() > Duration::from_secs(5) {
                self.last_timeline = Instant::now();
                let _ = m.set_timeline(self.status.position, self.status.duration.unwrap_or(0.0));
            }
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !dropped.is_empty() {
            self.add_folders(ctx, dropped);
        }
    }

    fn add_folders(&mut self, ctx: &egui::Context, add: Vec<PathBuf>) {
        let mut roots = self.lib.roots.clone();
        for a in add {
            if !roots.contains(&a) {
                roots.push(a);
            }
        }
        self.scan = Some(crate::library::scan(roots, ctx.clone()));
        self.scan_progress = (0, 0);
    }

    fn keys(&mut self, ctx: &egui::Context) {
        if ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        let (space, next, prev) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Space),
                i.modifiers.ctrl && i.key_pressed(egui::Key::ArrowRight),
                i.modifiers.ctrl && i.key_pressed(egui::Key::ArrowLeft),
            )
        });
        if space {
            self.toggle();
        }
        if next {
            self.player.next();
        }
        if prev {
            self.player.prev();
        }
    }

    fn toggle(&mut self) {
        if self.status.state == State::Stopped && self.current.is_none() {
            let list = self.songs_list();
            self.play_list(list, 0);
        } else {
            self.player.toggle();
        }
    }

    fn songs_list(&mut self) -> Vec<usize> {
        let key = self.search.trim().to_lowercase();
        if self.filter_key.as_deref() != Some(key.as_str()) {
            self.filtered = if key.is_empty() {
                (0..self.lib.tracks.len()).collect()
            } else {
                self.lib
                    .tracks
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| t.title.to_lowercase().contains(&key) || t.artist.to_lowercase().contains(&key) || t.album.to_lowercase().contains(&key))
                    .map(|(i, _)| i)
                    .collect()
            };
            self.filter_key = Some(key);
        }
        self.filtered.clone()
    }

    // ---------- sidebar ----------

    fn sidebar(&mut self, ui: &mut Ui, r: Rect) {
        let t = self.t;
        let p = ui.painter().clone();
        let x = r.left() + 12.0;
        let wdt = r.width() - 24.0;
        let mut y = r.top() + 16.0;

        // Brand: the mark, the wordmark in the theme's face, the kanji.
        let logo = self.art.logo(ui.ctx(), &t, &logo_svg(&t));
        w::image(&p, logo, Rect::from_min_size(pos2(x + 8.0, y + 1.0), vec2(26.0, 26.0)), 0.0);
        let word = w::display(&p, &t, "Ongaku", 22.0, x + 8.0 + 26.0 + 8.0, y - 1.0, 140.0, t.p.ink);
        let kanji = w::line(&p, "音楽", w::font(12.0), t.p.ink_muted, 60.0);
        w::put(&p, kanji, word.right() + 8.0, word.center().y + 3.0);
        y += 28.0 + 24.0;

        // Search.
        let sr = Rect::from_min_size(pos2(x, y), vec2(wdt, 36.0));
        p.rect_filled(sr, t.c.corner_sm, t.p.surface_sunken);
        p.rect_stroke(sr.shrink(0.5), t.c.corner_sm, egui::Stroke::new(1.0, t.p.line_strong), egui::StrokeKind::Middle);
        self.icons.paint(ui.ctx(), &p, "search", Rect::from_center_size(pos2(sr.left() + 20.0, sr.center().y), vec2(16.0, 16.0)), 16.0, t.p.ink_faint);
        let edit = egui::TextEdit::singleline(&mut self.search).hint_text(egui::RichText::new("Search").color(t.p.ink_faint)).frame(egui::Frame::NONE).font(w::font(14.0)).text_color(t.p.ink);
        let er = Rect::from_min_max(pos2(sr.left() + 34.0, sr.top() + 8.0), pos2(sr.right() - 8.0, sr.bottom() - 8.0));
        let resp = ui.put(er, edit);
        if resp.changed() && !matches!(self.view, View::Songs) {
            self.view = View::Songs;
        }
        y += 36.0 + 24.0;

        // Library.
        w::overline(&p, &t, "Library", x + 8.0, y + 7.0);
        y += 18.0;
        let counts = [self.lib.tracks.len(), self.lib.albums.len()];
        for (i, (label, icon, view)) in [("Songs", "note", View::Songs), ("Albums", "disc", View::Albums)].into_iter().enumerate() {
            let current = self.view == view || (view == View::Albums && matches!(self.view, View::Album(_)));
            if self.nav_item(ui, r, y, label, icon, Some(counts[i]), current) {
                self.view = view;
            }
            y += 36.0;
        }

        // Bottom: themes and adding music.
        let mut by = r.bottom() - 16.0 - 34.0;
        if self.nav_item(ui, r, by, "Add folder", "plus", None, false)
            && let Some(dir) = rfd::FileDialog::new().set_title("Add a music folder").pick_folder()
        {
            self.add_folders(ui.ctx(), vec![dir]);
        }
        by -= 36.0;
        if self.nav_item(ui, r, by, "Themes", "palette", None, self.view == View::Themes) {
            self.view = View::Themes;
        }
    }

    fn nav_item(&mut self, ui: &mut Ui, side: Rect, y: f32, label: &str, icon: &'static str, count: Option<usize>, current: bool) -> bool {
        let t = self.t;
        let r = Rect::from_min_size(pos2(side.left() + 12.0, y), vec2(side.width() - 24.0, 34.0));
        let resp = ui.interact(r, ui.scope_id().with(("nav", label)), Sense::click());
        w::hover_cursor(ui, &resp);
        let p = ui.painter();
        if current {
            w::fill(p, r, &t, t.c.corner_sm, t.p.accent_soft);
            if t.c.chamfer > 0.0 || t.c.glow.is_some() {
                p.rect_filled(Rect::from_min_size(r.min, vec2(2.0, r.height())), 0.0, t.p.accent);
            }
        } else if resp.hovered() {
            w::fill(p, r, &t, t.c.corner_sm, alpha(t.p.ink, 0.05));
        }
        let ic = if current { t.p.accent_ink } else if resp.hovered() { t.p.ink } else { t.p.ink_muted };
        self.icons.paint(ui.ctx(), p, icon, Rect::from_center_size(pos2(r.left() + 8.0 + 9.0, r.center().y), vec2(18.0, 18.0)), 18.0, ic);
        let font = if current { w::font_sb(14.0) } else { w::font(14.0) };
        let g = w::line(p, label, font, if current || resp.hovered() { t.p.ink } else { t.p.ink_muted }, r.width() - 80.0);
        w::put(p, g, r.left() + 8.0 + 18.0 + 12.0, r.center().y);
        if let Some(n) = count {
            let g = w::line(p, &n.to_string(), w::mono(12.0), t.p.ink_faint, 60.0);
            w::put_right(p, g, r.right() - 8.0, r.center().y);
        }
        resp.clicked()
    }

    // ---------- main view ----------

    fn main_view(&mut self, ui: &mut Ui, r: Rect, src: GlassSource) {
        let inner = r.shrink(crate::theme::SPACE_5);
        if self.lib.tracks.is_empty() && !matches!(self.view, View::Themes) {
            self.empty_state(ui, inner, src);
            return;
        }
        match self.view {
            View::Songs => {
                let header = Rect::from_min_size(inner.min, vec2(inner.width(), 84.0));
                let t = self.t;
                let p = ui.painter().clone();
                w::overline(&p, &t, if self.search.trim().is_empty() { "Library" } else { "Search" }, header.left(), header.top() + 7.0);
                let title = w::display(&p, &t, "Songs", 30.0, header.left(), header.top() + 18.0, header.width() * 0.5, t.p.ink);
                let list = self.songs_list();
                let total: f64 = list.iter().map(|&i| self.lib.tracks[i].duration).sum();
                let sub = w::line(&p, &format!("{} songs · {}", list.len(), minutes(total)), w::font(12.0), t.p.ink_muted, 400.0);
                w::put(&p, sub, header.left(), title.bottom() + 12.0);
                let viz = Rect::from_min_max(pos2((header.right() - 360.0).max(title.right() + 24.0), header.top() + 4.0), pos2(header.right(), header.bottom() - 4.0));
                self.spectrum.paint(&p, viz, &t);
                let panel = Rect::from_min_max(pos2(inner.left(), header.bottom() + crate::theme::SPACE_5), inner.max);
                self.track_panel(ui, panel, src, list, true);
            }
            View::Album(a) if a < self.lib.albums.len() => {
                let hero = Rect::from_min_size(inner.min, vec2(inner.width(), 168.0 + 48.0));
                self.hero(ui, hero, src, a);
                let list = self.lib.albums[a].tracks.clone();
                let panel = Rect::from_min_max(pos2(inner.left(), hero.bottom() + crate::theme::SPACE_5), inner.max);
                self.track_panel(ui, panel, src, list, false);
            }
            View::Album(_) | View::Albums => self.albums(ui, inner),
            View::Themes => self.themes(ui, inner, src),
        }
    }

    fn empty_state(&mut self, ui: &mut Ui, inner: Rect, src: GlassSource) {
        let t = self.t;
        let card = Rect::from_center_size(inner.center(), vec2(460.0, 236.0));
        w::glass(ui.painter(), src, card, &t, t.c.corner, true);
        let p = ui.painter().clone();
        let x = card.left() + 32.0;
        w::overline(&p, &t, "Welcome", x, card.top() + 40.0);
        if let Some((done, total)) = self.scan.as_ref().map(|_| self.scan_progress) {
            w::display(&p, &t, "Reading your music", 30.0, x, card.top() + 52.0, card.width() - 64.0, t.p.ink);
            let msg = if total > 0 { format!("{done} of {total} files") } else { "Looking for files…".into() };
            w::put(&p, w::line(&p, &msg, w::font(14.0), t.p.ink_muted, 380.0), x, card.top() + 120.0);
            let bar = Rect::from_min_size(pos2(x, card.top() + 150.0), vec2(card.width() - 64.0, 4.0));
            p.rect_filled(bar, 2.0, t.p.surface_sunken);
            let k = if total > 0 { done as f32 / total as f32 } else { 0.05 };
            p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * k, 4.0)), 2.0, t.p.accent);
            return;
        }
        w::display(&p, &t, "Add your music", 30.0, x, card.top() + 52.0, card.width() - 64.0, t.p.ink);
        w::put(&p, w::line(&p, "Choose a folder, or drop one on this window.", w::font(14.0), t.p.ink_muted, 400.0), x, card.top() + 118.0);
        let (resp, _) = w::button(ui, &mut self.icons, &t, "empty-add", pos2(x, card.top() + 152.0), "Choose folder", Some("folder"), true);
        if resp.clicked()
            && let Some(dir) = rfd::FileDialog::new().set_title("Add a music folder").pick_folder()
        {
            self.add_folders(ui.ctx(), vec![dir]);
        }
    }

    /// `.og-hero`: the album's cover, title and actions, with the visualizer beside them.
    fn hero(&mut self, ui: &mut Ui, r: Rect, src: GlassSource, a: usize) {
        let t = self.t;
        glass_fade(ui.painter(), src, r, &t);
        let al = self.lib.albums[a].clone();
        let p = ui.painter().clone();
        let art = Rect::from_min_size(r.min + vec2(24.0, 24.0), vec2(168.0, 168.0));
        self.paint_art(&p, a, &al.title, art, t.c.corner);
        let x = art.right() + 24.0;
        let text_w = (r.width() * 0.5).max(260.0);
        let year = al.year.map(|y| format!(" · {y}")).unwrap_or_default();
        let sub = format!("{}{year} · {} songs · {}", if al.artist.is_empty() { "Unknown artist" } else { &al.artist }, al.tracks.len(), minutes(al.duration));
        // Bottom-aligned stack: overline, title, sub, actions.
        let actions_y = art.bottom() - 36.0;
        let sub_y = actions_y - 8.0 - 10.0;
        let title_top = sub_y - 10.0 - 8.0 - 48.0;
        w::overline(&p, &t, "Album", x, title_top - 8.0 - 7.0);
        let title_rect = w::display(&p, &t, &al.title, 44.0, x, title_top, text_w, t.p.ink);
        w::put(&p, w::line(&p, &sub, w::font(12.0), t.p.ink_muted, text_w), x, sub_y);
        let (play, pr) = w::button(ui, &mut self.icons, &t, "hero-play", pos2(x, actions_y), "Play", Some("play"), true);
        let (shuf, sr) = w::button(ui, &mut self.icons, &t, "hero-shuffle", pos2(pr.right() + 8.0, actions_y), "Shuffle", Some("shuffle"), false);
        if let Some(&first) = al.tracks.first() {
            let tr = &self.lib.tracks[first];
            w::badge(&p, &t, tr.codec, tr.detail().as_deref(), sr.right() + 12.0, actions_y + 18.0, tr.lossless());
        }
        if play.clicked() {
            self.play_list(al.tracks.clone(), 0);
        }
        if shuf.clicked() {
            let was = self.shuffle;
            self.shuffle = true;
            let n = al.tracks.len();
            self.play_list(al.tracks.clone(), (self.time as usize * 7919) % n.max(1));
            self.shuffle = was;
        }
        let vx = (title_rect.right().max(sr.right() + 120.0) + 24.0).max(x + text_w * 0.6);
        let viz = Rect::from_min_max(pos2(vx, r.bottom() - 24.0 - 120.0), pos2(r.right() - 24.0, r.bottom() - 24.0));
        if viz.width() > 120.0 {
            self.spectrum.paint(&p, viz, &t);
        }
    }

    fn paint_art(&mut self, p: &egui::Painter, album: usize, title: &str, r: Rect, radius: f32) {
        let t = self.t;
        let file = self.lib.albums.get(album).map(|a| a.cover_from.clone()).unwrap_or_default();
        match self.art.get(album, &file, title, &t) {
            Some((tex, _)) => w::image(p, tex, r, radius),
            None => {
                p.rect_filled(r, radius, t.p.surface_raised);
            }
        }
    }

    /// `.og-panel` with the track list inside.
    fn track_panel(&mut self, ui: &mut Ui, r: Rect, src: GlassSource, list: Vec<usize>, show_album: bool) {
        let t = self.t;
        w::glass(ui.painter(), src, r, &t, t.c.corner, false);
        let inner = r.shrink(crate::theme::SPACE_3);
        // Columns: # | title 3fr | artist 2fr | album 2fr | format 72 | time 56 | like 32.
        let gap = 12.0;
        let pad = 12.0;
        let fixed = 40.0 + 72.0 + 56.0 + 32.0 + 6.0 * gap + 2.0 * pad;
        let unit = ((inner.width() - fixed) / if show_album { 7.0 } else { 5.0 }).max(10.0);
        let mut cols = vec![40.0, 3.0 * unit, 2.0 * unit];
        cols.push(if show_album { 2.0 * unit } else { 0.0 });
        cols.extend([72.0, 56.0, 32.0]);
        let xs: Vec<f32> = {
            let mut x = inner.left() + pad;
            cols.iter()
                .map(|wd| {
                    let at = x;
                    if *wd > 0.0 {
                        x += wd + gap;
                    }
                    at
                })
                .collect()
        };
        // Header.
        let p = ui.painter().clone();
        let head = Rect::from_min_size(inner.min, vec2(inner.width(), 32.0));
        for (i, label) in ["#", "Title", "Artist", "Album", "Format", "Time", ""].iter().enumerate() {
            if cols[i] <= 0.0 || label.is_empty() {
                continue;
            }
            let g = w::spaced(&p, &label.to_uppercase(), w::font_sb(11.0), t.p.ink_faint, 0.88, cols[i]);
            if i == 5 {
                w::put_right(&p, g, xs[i] + cols[i], head.center().y);
            } else if i == 0 {
                w::put(&p, g, xs[i] + 8.0, head.center().y);
            } else {
                w::put(&p, g, xs[i], head.center().y);
            }
        }
        p.line_segment([pos2(head.left(), head.bottom() - 0.5), pos2(head.right(), head.bottom() - 0.5)], egui::Stroke::new(1.0, t.p.line));

        let body = Rect::from_min_max(pos2(inner.left(), head.bottom() + 4.0), inner.max);
        let playing = self.status.state == State::Playing;
        let mut play: Option<usize> = None;
        let mut select: Option<usize> = None;
        let mut like: Option<PathBuf> = None;
        let time = self.time;
        let (current, selected) = (self.current, self.selected);
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical().id_salt(("tracks", show_album)).auto_shrink(false).show_rows(ui, ROW_H, list.len(), |ui, range| {
                for row in range {
                    let ti = list[row];
                    let (rr, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
                    let tr = &self.lib.tracks[ti];
                    let is_cur = current == Some(ti);
                    let p = ui.painter();
                    let hovered = resp.hovered();
                    if is_cur || selected == Some(ti) {
                        w::fill(p, rr, &t, t.c.corner_sm, t.p.accent_soft);
                    } else if hovered {
                        w::fill(p, rr, &t, t.c.corner_sm, alpha(t.p.surface_raised, 0.9));
                    }
                    let cy = rr.center().y;
                    let dx = rr.left() - inner.left();
                    let x = |i: usize| xs[i] + dx;
                    // Number, or the live bars, or a play button on hover.
                    let num = Rect::from_min_size(pos2(x(0), rr.top()), vec2(40.0, ROW_H));
                    if hovered {
                        let r = ui.interact(Rect::from_center_size(num.center(), vec2(32.0, 32.0)), ui.scope_id().with(("rowplay", ti)), Sense::click());
                        self.icons.paint(ui.ctx(), ui.painter(), if is_cur && playing { "pause" } else { "play" }, r.rect, 16.0, if r.hovered() { t.p.ink } else { t.p.ink_muted });
                        if r.clicked() {
                            play = Some(row);
                        }
                    } else if is_cur {
                        w::live(ui.painter(), &t, num.center(), time, playing);
                    } else {
                        let g = w::line(ui.painter(), &(row + 1).to_string(), w::mono(12.0), t.p.ink_faint, 40.0);
                        w::put(ui.painter(), g, num.left() + 8.0, cy);
                    }
                    let p = ui.painter();
                    let title_c = if is_cur { t.p.accent_ink } else { t.p.ink };
                    w::put(p, w::line(p, &tr.title, w::font_sb(14.0), title_c, cols[1]), x(1), cy);
                    w::put(p, w::line(p, &tr.artist, w::font(14.0), t.p.ink_muted, cols[2]), x(2), cy);
                    if show_album {
                        w::put(p, w::line(p, &tr.album, w::font(14.0), t.p.ink_muted, cols[3]), x(3), cy);
                    }
                    w::badge(p, &t, tr.codec, tr.detail().as_deref(), x(4), cy, tr.lossless());
                    w::put_right(p, w::line(p, &clock(tr.duration), w::mono(12.0), t.p.ink_faint, 56.0), x(5) + 56.0, cy);
                    let liked = self.liked.contains(&tr.path);
                    if hovered || liked {
                        let lr = Rect::from_center_size(pos2(x(6) + 16.0, cy), vec2(32.0, 32.0));
                        let r = ui.interact(lr, ui.scope_id().with(("like", ti)), Sense::click());
                        let c = if liked { t.p.accent_ink } else if r.hovered() { t.p.ink } else { t.p.ink_muted };
                        self.icons.paint(ui.ctx(), ui.painter(), "heart", lr, 16.0, c);
                        if liked {
                            // Filled heart: draw the outline again thicker.
                            self.icons.paint(ui.ctx(), ui.painter(), "heart", lr.shrink(1.0), 14.0, c);
                        }
                        if r.clicked() {
                            like = Some(tr.path.clone());
                        }
                    }
                    if resp.double_clicked() {
                        play = Some(row);
                    } else if resp.clicked() {
                        select = Some(ti);
                    }
                }
            });
        });
        if let Some(path) = like {
            if !self.liked.remove(&path) {
                self.liked.insert(path);
            }
        } else if let Some(row) = play {
            let ti = list[row];
            if self.current == Some(ti) {
                self.player.toggle();
            } else {
                self.play_list(list, row);
            }
        } else if let Some(s) = select {
            self.selected = Some(s);
        }
    }

    fn albums(&mut self, ui: &mut Ui, inner: Rect) {
        let t = self.t;
        let p = ui.painter().clone();
        w::overline(&p, &t, "Library", inner.left(), inner.top() + 7.0);
        let title = w::display(&p, &t, "Albums", 30.0, inner.left(), inner.top() + 18.0, inner.width(), t.p.ink);
        let body = Rect::from_min_max(pos2(inner.left(), title.bottom() + 24.0), inner.max);
        let tile = crate::theme::ART_MD;
        let gap = crate::theme::SPACE_5;
        let per_row = (((body.width() + gap) / (tile + gap)).floor() as usize).max(1);
        let n = self.lib.albums.len();
        let rows = n.div_ceil(per_row);
        let row_h = tile + 8.0 + 20.0 + 16.0 + gap;
        let mut open: Option<usize> = None;
        let mut play: Option<usize> = None;
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical().id_salt("albums").auto_shrink(false).show_rows(ui, row_h, rows, |ui, range| {
                for row in range {
                    let (rr, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
                    for col in 0..per_row {
                        let a = row * per_row + col;
                        if a >= n {
                            break;
                        }
                        let x = rr.left() + col as f32 * (tile + gap);
                        let art = Rect::from_min_size(pos2(x, rr.top()), vec2(tile, tile));
                        let whole = Rect::from_min_size(art.min, vec2(tile, row_h - gap));
                        let resp = ui.interact(whole, ui.scope_id().with(("tile", a)), Sense::click());
                        w::hover_cursor(ui, &resp);
                        let al = &self.lib.albums[a];
                        let (title, artist, year) = (al.title.clone(), al.artist.clone(), al.year);
                        let p = ui.painter().clone();
                        self.paint_art(&p, a, &title, art, t.c.corner);
                        if resp.hovered() {
                            let br = Rect::from_min_size(art.max - vec2(48.0, 48.0), vec2(40.0, 40.0));
                            let pr = w::play_button(ui, &mut self.icons, &t, &format!("tile-play-{a}"), br, false);
                            if pr.clicked() {
                                play = Some(a);
                            }
                        }
                        w::put(&p, w::line(&p, &title, w::font_sb(14.0), t.p.ink, tile), x, art.bottom() + 8.0 + 10.0);
                        let sub = match year {
                            Some(y) => format!("{artist} · {y}"),
                            None => artist,
                        };
                        w::put(&p, w::line(&p, &sub, w::font(12.0), t.p.ink_muted, tile), x, art.bottom() + 8.0 + 20.0 + 8.0);
                        if resp.clicked() && play.is_none() {
                            open = Some(a);
                        }
                    }
                }
            });
        });
        if let Some(a) = play {
            let list = self.lib.albums[a].tracks.clone();
            self.play_list(list, 0);
        } else if let Some(a) = open {
            self.view = View::Album(a);
        }
    }

    /// Theme picker: each card in its own theme's colours and face.
    fn themes(&mut self, ui: &mut Ui, inner: Rect, src: GlassSource) {
        let t = self.t;
        let p = ui.painter().clone();
        w::overline(&p, &t, "Appearance", inner.left(), inner.top() + 7.0);
        let title = w::display(&p, &t, "Themes", 30.0, inner.left(), inner.top() + 18.0, inner.width(), t.p.ink);
        let top = title.bottom() + 24.0;
        let gap = crate::theme::SPACE_3;
        let per_row = 4usize;
        let cw = (inner.width() - gap * (per_row - 1) as f32) / per_row as f32;
        let ch = 132.0;
        let mut pick = None;
        for (i, th) in Theme::all().enumerate() {
            let (row, col) = (i / per_row, i % per_row);
            let r = Rect::from_min_size(pos2(inner.left() + col as f32 * (cw + gap), top + row as f32 * (ch + gap)), vec2(cw, ch));
            let resp = ui.interact(r, ui.scope_id().with(("theme", i)), Sense::click());
            w::hover_cursor(ui, &resp);
            let p = ui.painter();
            let _ = src;
            w::fill(p, r, &th, th.c.corner, th.p.bg);
            // A strip of the theme's scene colours.
            let band = Rect::from_min_size(r.min, vec2(r.width(), 6.0));
            let sw = r.width() / 4.0;
            for (k, c) in [th.p.accent, th.p.viz_mid, th.p.book, th.p.viz_peak].into_iter().enumerate() {
                p.rect_filled(Rect::from_min_size(band.min + vec2(k as f32 * sw, 0.0), vec2(sw, 6.0)), 0.0, c);
            }
            let card = Rect::from_min_max(pos2(r.left() + 12.0, r.top() + 18.0), r.max - vec2(12.0, 12.0));
            w::fill(p, card, &th, th.c.corner_sm, th.p.surface);
            w::display(p, &th, th.name, 17.0, card.left() + 12.0, card.top() + 10.0, card.width() - 24.0, th.p.ink);
            let sub = w::line(p, THEME_NOTES[i], w::font(12.0), th.p.ink_muted, card.width() - 24.0);
            w::put(p, sub, card.left() + 12.0, card.top() + 46.0);
            // Mini player: play dot and a seek line.
            let cy = card.bottom() - 22.0;
            p.circle_filled(pos2(card.left() + 24.0, cy), 12.0, th.p.accent);
            self.icons.paint(ui.ctx(), p, "play", Rect::from_center_size(pos2(card.left() + 25.0, cy), vec2(12.0, 12.0)), 12.0, th.p.on_accent);
            let track = Rect::from_min_max(pos2(card.left() + 46.0, cy - 2.0), pos2(card.right() - 12.0, cy + 2.0));
            p.rect_filled(track, 2.0, th.p.surface_sunken);
            p.rect_filled(Rect::from_min_size(track.min, vec2(track.width() * 0.42, 4.0)), 2.0, th.p.accent);
            let edge = if th.index == t.index { egui::Stroke::new(2.0, t.p.focus) } else if resp.hovered() { egui::Stroke::new(1.0, t.p.line_strong) } else { egui::Stroke::new(1.0, t.p.line) };
            let pts = w::outline(r, th.c.corner, th.c.chamfer);
            let mut closed = pts.clone();
            closed.push(pts[0]);
            p.add(egui::Shape::line(closed, edge));
            if resp.clicked() {
                pick = Some(i);
            }
        }
        if let Some(i) = pick {
            self.set_theme(ui.ctx(), i);
        }
    }

    // ---------- player bar ----------

    fn player_bar(&mut self, ui: &mut Ui, r: Rect) {
        let t = self.t;
        let p = ui.painter().clone();
        let inner = Rect::from_min_max(pos2(r.left() + 16.0, r.top()), pos2(r.right() - 16.0, r.bottom()));
        let gap = 24.0;
        let unit = (inner.width() - 2.0 * gap) / 4.0;
        let (lw, cw) = (unit.max(220.0), (2.0 * unit).max(320.0));
        let left = Rect::from_min_size(inner.min, vec2(lw, r.height()));
        let center = Rect::from_min_size(pos2(left.right() + gap, r.top()), vec2(cw, r.height()));
        let right = Rect::from_min_max(pos2(center.right() + gap, r.top()), inner.max);
        let cy = r.center().y;
        let playing = self.status.state == State::Playing;

        // Now playing.
        if let Some(cur) = self.current {
            let tr = self.lib.tracks[cur].clone();
            let art = Rect::from_min_size(pos2(left.left(), cy - 20.0), vec2(40.0, 40.0));
            let title = self.lib.albums.get(tr.album_index).map(|a| a.title.clone()).unwrap_or_default();
            self.paint_art(&p, tr.album_index, &title, art, crate::theme::RADIUS_XS.min(t.c.corner.max(0.0)));
            let tx = art.right() + 12.0;
            let tw = left.right() - tx - 40.0;
            w::put(&p, w::line(&p, &tr.title, w::font_sb(14.0), t.p.ink, tw), tx, cy - 9.0);
            let sub = if tr.artist.is_empty() { tr.album.clone() } else { format!("{} · {}", tr.artist, tr.album) };
            w::put(&p, w::line(&p, &sub, w::font(12.0), t.p.ink_muted, tw), tx, cy + 10.0);
            let liked = self.liked.contains(&tr.path);
            let lr = Rect::from_center_size(pos2(left.right() - 16.0, cy), vec2(32.0, 32.0));
            if w::icon_button(ui, &mut self.icons, &t, "bar-like", lr, "heart", 18.0, liked).clicked() && !self.liked.remove(&tr.path) {
                self.liked.insert(tr.path.clone());
            }
        }

        // Transport.
        let ty = r.top() + 8.0 + 20.0;
        let cx = center.center().x;
        let play_r = Rect::from_center_size(pos2(cx, ty), vec2(40.0, 40.0));
        if w::play_button(ui, &mut self.icons, &t, "bar-play", play_r, playing).clicked() {
            self.toggle();
        }
        let prev = Rect::from_center_size(pos2(play_r.left() - 8.0 - 18.0, ty), vec2(36.0, 36.0));
        let next = Rect::from_center_size(pos2(play_r.right() + 8.0 + 18.0, ty), vec2(36.0, 36.0));
        if w::icon_button(ui, &mut self.icons, &t, "bar-prev", prev, "prev", 20.0, false).clicked() {
            self.player.prev();
        }
        if w::icon_button(ui, &mut self.icons, &t, "bar-next", next, "next", 20.0, false).clicked() {
            self.player.next();
        }
        let shuf = Rect::from_center_size(pos2(prev.left() - 8.0 - 16.0, ty), vec2(32.0, 32.0));
        let rep = Rect::from_center_size(pos2(next.right() + 8.0 + 16.0, ty), vec2(32.0, 32.0));
        if w::icon_button(ui, &mut self.icons, &t, "bar-shuffle", shuf, "shuffle", 18.0, self.shuffle).clicked() {
            self.shuffle = !self.shuffle;
        }
        let rep_icon = if self.repeat == Repeat::One { "repeat-one" } else { "repeat" };
        if w::icon_button(ui, &mut self.icons, &t, "bar-repeat", rep, rep_icon, 18.0, self.repeat != Repeat::Off).clicked() {
            self.repeat = match self.repeat {
                Repeat::Off => Repeat::All,
                Repeat::All => Repeat::One,
                Repeat::One => Repeat::Off,
            };
        }

        // Seek: times either side of the waveform.
        let sy = r.bottom() - 8.0 - 10.0;
        let dur = self.status.duration.unwrap_or(0.0);
        let pos = self.seek_drag.map(|f| f as f64 * dur).unwrap_or(self.status.position);
        let tl = w::line(&p, &clock(pos), w::mono(12.0), t.p.ink_faint, 60.0);
        let tlw = tl.size().x.max(34.0);
        w::put_right(&p, tl, center.left() + tlw, sy);
        let tr_ = w::line(&p, &clock(dur), w::mono(12.0), t.p.ink_faint, 60.0);
        w::put(&p, tr_, center.right() - tlw, sy);
        let seek = Rect::from_min_max(pos2(center.left() + tlw + 12.0, sy - 10.0), pos2(center.right() - tlw - 12.0, sy + 10.0));
        self.seek_bar(ui, seek, pos, dur);

        // Right: format, output mode, volume.
        let vol_w = 150.0;
        let vol = Rect::from_min_max(pos2(right.right() - vol_w, cy - 16.0), pos2(right.right(), cy + 16.0));
        let v = self.settings.volume;
        let vicon = if v == 0.0 { "mute" } else if v < 0.5 { "volume-low" } else { "volume" };
        let vb = Rect::from_min_size(vol.min, vec2(32.0, 32.0));
        if w::icon_button(ui, &mut self.icons, &t, "bar-mute", vb, vicon, 18.0, false).clicked() {
            self.set_volume(if v > 0.0 { 0.0 } else { 0.8 });
        }
        let sr = Rect::from_min_max(pos2(vb.right() + 4.0, vol.top()), vol.max);
        let (_, nv) = w::slider(ui, &t, "bar-volume", sr, v, false);
        if let Some(nv) = nv {
            self.set_volume(nv);
        }
        let ex = Rect::from_min_size(pos2(vol.left() - 4.0 - 32.0, cy - 16.0), vec2(32.0, 32.0));
        let exclusive = self.settings.exclusive;
        let er = w::icon_button(ui, &mut self.icons, &t, "bar-exclusive", ex, "headphones", 18.0, exclusive);
        let tip = match &self.output {
            Some(o) => format!(
                "{} · {} · {} Hz · {}-bit{}\nClick for {} mode",
                o.device,
                if o.exclusive { "exclusive (bit-perfect)" } else { "shared" },
                o.rate,
                o.bits,
                if o.float { " float" } else { "" },
                if exclusive { "shared" } else { "exclusive" }
            ),
            None => format!("Click for {} mode", if exclusive { "shared" } else { "exclusive" }),
        };
        if er.on_hover_text(tip).clicked() {
            self.settings.exclusive = !exclusive;
            self.player.set_output(OutputConfig { device: self.player.output().device, exclusive: self.settings.exclusive });
            self.settings.save();
        }
        if let Some(cur) = self.current {
            let tr = &self.lib.tracks[cur];
            let detail = tr.detail();
            let g = w::badge(&p, &t, tr.codec, detail.as_deref(), -1000.0, -1000.0, tr.lossless());
            let bx = ex.left() - 8.0 - g.width();
            if bx > right.left() {
                w::badge(&p, &t, tr.codec, detail.as_deref(), bx, cy, tr.lossless());
            }
        }
    }

    fn set_volume(&mut self, v: f32) {
        self.settings.volume = v.clamp(0.0, 1.0);
        self.player.set_volume(self.settings.volume);
    }

    /// The seek bar: the track's waveform, played part in the accent. Drag or click to seek.
    fn seek_bar(&mut self, ui: &mut Ui, r: Rect, pos: f64, dur: f64) {
        let t = self.t;
        let resp = ui.interact(r, ui.scope_id().with("seek"), Sense::click_and_drag());
        w::hover_cursor(ui, &resp);
        let p = ui.painter();
        let k = if dur > 0.0 { (pos / dur).clamp(0.0, 1.0) as f32 } else { 0.0 };
        let split = r.left() + r.width() * k;
        let active = resp.hovered() || resp.dragged();
        match &self.wave.peaks {
            Some(peaks) if dur > 0.0 => {
                let step = 3.0;
                let n = (r.width() / step).floor() as usize;
                for i in 0..n {
                    let x = r.left() + i as f32 * step;
                    let a = (i * peaks.len()) / n.max(1);
                    let b = (((i + 1) * peaks.len()) / n.max(1)).max(a + 1).min(peaks.len());
                    let v = peaks[a..b].iter().fold(0f32, |m, &x| m.max(x));
                    let h = (v * r.height()).max(2.0);
                    let c = if x + 1.0 < split { t.p.accent } else if active { t.p.line_strong } else { alpha(t.p.line_strong, 0.8) };
                    p.rect_filled(Rect::from_center_size(pos2(x + 1.0, r.center().y), vec2(2.0, h)), 1.0, c);
                }
            }
            _ => {
                let track = Rect::from_center_size(r.center(), vec2(r.width(), 4.0));
                p.rect_filled(track, 2.0, t.p.surface_sunken);
                p.rect_stroke(track, 2.0, egui::Stroke::new(1.0, t.p.line), egui::StrokeKind::Inside);
                p.rect_filled(Rect::from_min_max(track.min, pos2(split, track.bottom())), 2.0, t.p.accent);
            }
        }
        if active && dur > 0.0 {
            p.line_segment([pos2(split, r.top() - 2.0), pos2(split, r.bottom() + 2.0)], egui::Stroke::new(2.0, t.p.ink));
            if let Some(hp) = resp.hover_pos() {
                let f = ((hp.x - r.left()) / r.width()).clamp(0.0, 1.0);
                let tip = w::line(p, &clock(f as f64 * dur), w::mono(11.0), t.p.ink, 80.0);
                let tr = Rect::from_center_size(pos2(hp.x, r.top() - 14.0), tip.size() + vec2(12.0, 4.0));
                p.rect_filled(tr, crate::theme::RADIUS_XS, t.p.surface_raised);
                w::put(p, tip, tr.left() + 6.0, tr.center().y);
            }
        }
        if dur > 0.0 {
            let at = resp.interact_pointer_pos().map(|pp| ((pp.x - r.left()) / r.width()).clamp(0.0, 1.0));
            if resp.dragged() {
                self.seek_drag = at;
            }
            if resp.drag_stopped() || resp.clicked() {
                if let Some(f) = at.or(self.seek_drag) {
                    self.player.seek(f as f64 * dur);
                    self.last_timeline = Instant::now() - Duration::from_secs(60);
                }
                self.seek_drag = None;
            }
        }
    }

    // ---------- self-test ----------

    fn selftest(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.selftest.take() else { return };
        st.frames += 1;
        let n = theme::THEME_COUNT;
        let ready = self.scan.is_none() && self.scene.settled();
        if !st.started_play && self.scan.is_none() && !self.lib.albums.is_empty() {
            st.started_play = true;
            self.view = View::Album(0);
            let list = self.lib.albums[0].tracks.clone();
            self.play_list(list, 0);
            st.log += &format!("library: {} tracks, {} albums, read in {} ms\n", self.lib.tracks.len(), self.lib.albums.len(), self.lib.scan_ms);
        }
        // Steps: one shot per theme on the album page, then the songs, albums and themes views.
        let total = n + 3;
        let shots_done = st.shots.load(std::sync::atomic::Ordering::Relaxed);
        if st.step < total && ready && st.frames > 45 && shots_done == st.asked {
            if st.step < n && self.t.index != st.step {
                self.set_theme(ctx, st.step);
                st.frames = 0;
            } else {
                let name = if st.step < n {
                    format!("theme-{}.png", self.t.id)
                } else {
                    let v = [View::Songs, View::Albums, View::Themes][st.step - n];
                    if self.view != v {
                        self.view = v;
                        st.frames = 30;
                        self.selftest = Some(st);
                        return;
                    }
                    format!("view-{}.png", ["songs", "albums", "themes"][st.step - n])
                };
                st.log += &format!("{name}: scene rendered in {:.1} ms\n", self.scene.last_render_ms);
                let (dir, shots) = (st.dir.clone(), st.shots.clone());
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                    let [wd, ht] = img.size;
                    let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                    if let Some(buf) = image::RgbaImage::from_raw(wd as u32, ht as u32, rgba) {
                        let _ = buf.save(dir.join(&name));
                    }
                    shots.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                })));
                st.asked += 1;
                st.step += 1;
                st.frames = 0;
            }
        }
        // Soak: ONGAKU_SELFTEST_SOAK=<seconds> plays that long, then pauses that long, and logs
        // how often the window repainted in each (CPU is measured from outside).
        let soak_secs: f64 = std::env::var("ONGAKU_SELFTEST_SOAK").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        if st.step >= total && shots_done == st.asked && soak_secs > 0.0 {
            match st.soak {
                None => {
                    self.view = View::Album(0);
                    self.set_theme(ctx, 6);
                    self.player.play();
                    st.log += &format!("soak: playing from {:.1} s
", self.t0.elapsed().as_secs_f64());
                    st.soak = Some((0, Instant::now(), self.perf.frames));
                }
                Some((0, at, f0)) if at.elapsed().as_secs_f64() > soak_secs => {
                    let fps = (self.perf.frames - f0) as f64 / at.elapsed().as_secs_f64();
                    st.log += &format!("soak: {fps:.1} frames/s while playing
soak: paused from {:.1} s
", self.t0.elapsed().as_secs_f64());
                    self.player.pause();
                    st.soak = Some((1, Instant::now(), self.perf.frames));
                }
                Some((1, at, f0)) if at.elapsed().as_secs_f64() > soak_secs => {
                    let fps = (self.perf.frames - f0) as f64 / at.elapsed().as_secs_f64();
                    st.log += &format!("soak: {fps:.2} frames/s while paused
");
                    st.soak = Some((2, Instant::now(), self.perf.frames));
                }
                _ => {}
            }
            if st.soak.is_some_and(|s| s.0 < 2) {
                self.selftest = Some(st);
                if self.status.state != State::Playing {
                    // Wake now and then to move the soak along without repainting every frame.
                    ctx.request_repaint_after(Duration::from_millis(500));
                }
                return;
            }
        }
        if st.step >= total && shots_done == st.asked {
            let avg = self.perf.total / self.perf.frames.max(1) as f64;
            st.log += &format!(
                "first frame {:.0} ms after launch\nframes {}: average {:.2} ms, worst {:.2} ms of UI work\n",
                self.first_frame.unwrap_or(0.0),
                self.perf.frames,
                avg,
                self.perf.worst
            );
            let _ = std::fs::write(st.dir.join("selftest.txt"), &st.log);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.selftest = Some(st);
        ctx.request_repaint();
    }
}

/// Frame interval while music plays (visualizer, live scene). 60 fps keeps a playing window
/// near a tenth of a core; display-rate animation is a later setting.
const LIVE_FRAME: Duration = Duration::from_micros(16_600);

const THEME_NOTES: [&str; theme::THEME_COUNT] = [
    "Dark and quiet, for long sessions",
    "Paper, ink and ruled lines",
    "A hi-fi front panel, phosphor green",
    "Warm tape, cream and orange",
    "Black, white and a laser",
    "Coffee house, lamplight, wood",
    "A city at night in the rain",
    "Sunset grid, neon and chrome",
];

/// `.og-hero` glass: solid on the left, fading out over the right half.
fn glass_fade(painter: &egui::Painter, src: GlassSource, r: Rect, t: &Theme) {
    let stops = [(0.0, 1.0), (0.55, 1.0), (1.0, 0.0)];
    let strip = |tex: Option<(egui::TextureId, egui::Vec2)>, color: Color32| {
        let mut m = match tex {
            Some((id, _)) => egui::Mesh::with_texture(id),
            None => egui::Mesh::default(),
        };
        for (i, (f, a)) in stops.iter().enumerate() {
            let x = r.left() + r.width() * f;
            let c = color.gamma_multiply(*a);
            for y in [r.top(), r.bottom()] {
                let uv = match tex {
                    Some((_, size)) => pos2((x - src.window.left()) / size.x, (y - src.window.top()) / size.y),
                    None => egui::epaint::WHITE_UV,
                };
                m.vertices.push(egui::epaint::Vertex { pos: pos2(x, y), uv, color: c });
            }
            if i > 0 {
                let b = (i as u32 - 1) * 2;
                m.add_triangle(b, b + 1, b + 2);
                m.add_triangle(b + 1, b + 3, b + 2);
            }
        }
        painter.add(egui::Shape::mesh(m));
    };
    if src.tex.is_some() {
        strip(src.tex, Color32::WHITE);
    }
    strip(None, t.glass_fill());
}

/// Fisher–Yates with a small xorshift seeded from the clock.
fn shuffle(v: &mut [usize]) {
    let mut x = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1;
    for i in (1..v.len()).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        v.swap(i, (x % (i as u64 + 1)) as usize);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let started = Instant::now();
        let ctx = ui.ctx().clone();
        if self.first_frame.is_none() {
            self.first_frame = Some(self.t0.elapsed().as_secs_f64() * 1000.0);
        }
        let dt = self.last_frame.elapsed().as_secs_f32().min(0.1);
        self.last_frame = Instant::now();
        self.poll(&ctx);
        self.keys(&ctx);
        self.art.poll(&ctx);
        let playing = self.status.state == State::Playing;
        if playing {
            self.time += dt as f64;
        }
        let t = self.t;
        let win = ui.max_rect();

        // Scene, tinted by the cover that's playing.
        let tint = match self.current {
            Some(c) => {
                let a = self.lib.tracks[c].album_index;
                let title = self.lib.albums.get(a).map(|x| x.title.clone()).unwrap_or_default();
                self.art.tint(a, &title, &t)
            }
            None => t.p.accent,
        };
        let spec = Spec { theme: t.index, w: win.width().round() as u32, h: win.height().round() as u32, scale: ctx.pixels_per_point(), tint };
        self.scene.want(&ctx, spec);
        let painter = ui.painter().clone();
        self.scene.paint(&painter, win, t.p.bg);
        if scene::has_live(&t) {
            scene::paint_live(&painter, win, &t, self.time, playing);
        }
        let src = GlassSource { tex: self.scene.glass_source(), window: win };

        self.spectrum.update(&self.player, playing, dt);
        self.wave.want(self.current.map(|c| self.lib.tracks[c].path.as_path()));

        let side = Rect::from_min_size(win.min, vec2(SIDEBAR_W, win.height() - PLAYERBAR_H));
        let bar = Rect::from_min_max(pos2(win.left(), win.bottom() - PLAYERBAR_H), win.max);
        let main = Rect::from_min_max(pos2(side.right(), win.top()), pos2(win.right(), bar.top()));
        w::glass(&painter, src, side, &t, 0.0, false);
        painter.line_segment([pos2(side.right() - 0.5, side.top()), pos2(side.right() - 0.5, side.bottom())], egui::Stroke::new(1.0, t.p.line));
        w::glass(&painter, src, bar, &t, 0.0, false);
        painter.line_segment([pos2(bar.left(), bar.top() + 0.5), pos2(bar.right(), bar.top() + 0.5)], egui::Stroke::new(1.0, t.p.line));

        self.sidebar(ui, side);
        self.main_view(ui, main, src);
        self.player_bar(ui, bar);

        if let Some((msg, at)) = &self.toast {
            if at.elapsed() > Duration::from_secs(6) {
                self.toast = None;
            } else {
                let g = w::line(&painter, msg, w::font(13.0), t.p.ink, 560.0);
                let r = Rect::from_center_size(pos2(main.center().x, bar.top() - 32.0), g.size() + vec2(24.0, 14.0));
                w::fill(&painter, r, &t, t.c.corner_sm, t.p.surface_raised);
                painter.rect_stroke(r, t.c.corner_sm, egui::Stroke::new(1.0, t.p.line_strong), egui::StrokeKind::Inside);
                w::put(&painter, g, r.left() + 12.0, r.center().y);
                ctx.request_repaint_after(Duration::from_millis(500));
            }
        }

        self.selftest(&ctx);

        // Repaint only while something moves: music playing (visualizer, scene, time), bars
        // settling after a pause, the scene cross-fading, or the library loading. Minimized,
        // nothing is drawn: one tick a second keeps the media overlay's track up to date.
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        if minimized {
            if playing || self.scan.is_some() {
                ctx.request_repaint_after(Duration::from_secs(1));
            }
        } else if playing {
            ctx.request_repaint_after(LIVE_FRAME);
        } else if self.spectrum.settling() || self.scene.fading() {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if self.scan.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        self.perf.frames += 1;
        self.perf.total += ms;
        self.perf.worst = self.perf.worst.max(ms);
    }

    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        let [r, g, b, _] = self.t.p.bg.to_srgba_unmultiplied();
        [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.selftest.is_none() {
            self.settings.save();
        }
    }
}
