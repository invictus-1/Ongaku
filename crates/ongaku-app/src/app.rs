//! The window: the Modern layout (sidebar, view, player bar) or the Deck, over the theme's scene.

mod backups;
mod books;
mod deck;
mod importer;
mod lists;
mod mini;
mod lyrics;
mod prefs;
mod problem_page;
mod smart;
mod stats;
mod updates;
mod views;
#[cfg(test)]
mod voice_test;
mod wrapped;

use ongaku_words::{count, fill, tr};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
use egui::{Rect, Ui, pos2, vec2};
use ongaku_engine::{Event, OutputConfig, OutputInfo, Player, State, Status};
use ongaku_media::{Command, MediaControls, Playback, Track as MediaTrack};
use ongaku_problems::{Detail, Problem, note};

use crate::art::{ArtCache, CoverRef, Size};
use crate::icons::Icons;
use crate::library::{Hits, LibMsg, Library, Loader};
use crate::scene::{self, Scene, Spec};
use crate::settings::Settings;
use crate::store::{BookState, Bookmark, Playlist, Store, Unread};
use crate::theme::{self, Theme};
use crate::ui::{self as w, GlassSource};
use crate::viz::{Spectrum, Waveform};
use lists::{Lists, Row};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum View {
    Songs,
    Albums,
    Album(usize),
    Artists,
    Artist(usize),
    /// A folder, or the roots.
    Folders(Option<usize>),
    Playlists,
    Playlist(i64),
    Liked,
    Queue,
    Search,
    Themes,
    /// The Audiobooks page, showing the book playing or last heard.
    Shelf,
    /// The Audiobooks page showing this book.
    Book(usize),
    Bookmarks,
    Stats,
    /// A year of listening (0: this year).
    Wrapped(i32),
    Settings,
    /// The playing song's lyrics, big enough to sing along to.
    Lyrics,
}

impl View {
    fn name(self) -> String {
        match self {
            View::Songs => "songs".into(),
            View::Albums | View::Album(_) => "albums".into(),
            View::Artists | View::Artist(_) => "artists".into(),
            View::Folders(_) => "folders".into(),
            View::Playlists => "playlists".into(),
            View::Playlist(id) => format!("playlist:{id}"),
            View::Liked => "liked".into(),
            View::Queue => "queue".into(),
            View::Shelf | View::Book(_) => "shelf".into(),
            View::Bookmarks => "bookmarks".into(),
            View::Settings => "settings".into(),
            View::Stats | View::Wrapped(_) => "stats".into(),
            View::Search | View::Themes => "songs".into(),
            View::Lyrics => "lyrics".into(),
        }
    }

    fn parse(s: &str) -> View {
        match s {
            "albums" => View::Albums,
            "artists" => View::Artists,
            "folders" => View::Folders(None),
            "playlists" => View::Playlists,
            "liked" => View::Liked,
            "queue" => View::Queue,
            "shelf" => View::Shelf,
            "bookmarks" => View::Bookmarks,
            "settings" => View::Settings,
            "stats" => View::Stats,
            "lyrics" => View::Lyrics,
            _ => s.strip_prefix("playlist:").and_then(|i| i.parse().ok()).map_or(View::Songs, View::Playlist),
        }
    }
}

/// The Deck's playlist tabs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tab {
    Queue,
    Songs,
    Liked,
    Playlist(i64),
    /// The song's lyrics in place of a list.
    Lyrics,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Repeat {
    Off,
    All,
    One,
}

/// What "Undo" in a toast puts back.
enum Undo {
    Playlist(Playlist, usize),
    Items(i64, Vec<PathBuf>),
    /// A song taken out of the queue, and where it was.
    Queue(PathBuf, usize),
    /// Playlists an import changed, as they were.
    Lists(Vec<(i64, Vec<PathBuf>)>),
    Liked(PathBuf),
    Bookmark(Bookmark),
    /// "Back to …" after a long jump in a book.
    Seek(f64),
    /// Not an undo: shows the library a repair set aside in Explorer.
    ShowOld(PathBuf),
    /// Nor this: opens the backups page.
    Backups,
}

struct Toast {
    msg: String,
    at: Instant,
    undo: Option<Undo>,
}

struct SelfTest {
    dir: PathBuf,
    step: usize,
    frames: usize,
    shots: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    asked: usize,
    log: String,
    started: bool,
    finished: bool,
    soak: Option<(usize, Instant, u64)>,
    /// CPU seconds used when the soak phase began.
    soak_cpu: f64,
    /// The window, for bringing it back after the minimized soak (no frames are drawn while
    /// minimized, so the app can't do it itself).
    hwnd: isize,
    /// The book checks: step, when it began, a place noted along the way.
    check: Option<(usize, Instant, f64)>,
    /// The folder-watching check: step and when it began.
    watch: Option<(usize, Instant)>,
    /// The mini player's see-through check: step and when it began.
    mini_check: Option<(usize, Instant)>,
}

use crate::perf::{Perf, mb};

/// Each smart playlist's songs, with the key they were picked under.
type SmartCache = std::collections::HashMap<i64, (u64, std::sync::Arc<Vec<usize>>)>;

pub struct App {
    ctx: egui::Context,
    /// What later Ongakus were asked to open, and what waits for the library to load.
    inbox: Receiver<PathBuf>,
    arrived: crate::single::Arrived,
    to_open: Vec<PathBuf>,
    /// Opened songs that are being read into the library, to play once they are in it.
    play_when_loaded: Vec<PathBuf>,
    /// Settings changed and not yet written, since when.
    unsaved: std::cell::Cell<Option<Instant>>,
    /// The settings couldn't be written the last time, and whether the listener knows.
    settings_stuck: std::cell::Cell<bool>,
    settings_told: bool,
    /// The window was moved or sized, and that isn't saved yet.
    placed: Option<Instant>,
    going_noted: Option<Instant>,
    /// When it was last seen whether a backup is due.
    backup_looked: Instant,
    /// When what the library couldn't take was last tried again.
    tried: Option<Instant>,
    /// The queue as last saved, and when the place in the song was.
    saved_queue: Option<Vec<usize>>,
    place_saved: Instant,
    /// The order before shuffling, to go back to.
    unshuffled: Vec<PathBuf>,
    /// Songs found again elsewhere, until the library with them in it arrives: from, to.
    moved: std::collections::HashMap<PathBuf, PathBuf>,
    /// Something has been heard since the queue was last started over.
    heard: bool,
    /// The volume to unmute to.
    unmute: f32,
    /// The cover Windows' media overlay is waiting for, and the last one read for it.
    cover_job: Option<(PathBuf, Receiver<Option<Vec<u8>>>)>,
    cover_got: Option<(PathBuf, Option<Vec<u8>>)>,
    /// Rescans in a row that found nothing new, and when the last one ended.
    idle_scans: u32,
    last_scan: Option<Instant>,
    /// A text field or a menu was open at the end of the last frame (Esc only closes that).
    was_busy: bool,
    /// The pointer or a key moved since the sleep timer last looked.
    stirred: bool,
    /// The theme as drawn: `base` with the listener's look (visualizer, glow, glass, accent).
    t: Theme,
    /// The theme chosen, built in or custom.
    base: Theme,
    /// The built-in themes, then the custom ones.
    themes: Vec<Theme>,
    customs: Vec<theme::Custom>,
    /// Theme files that didn't load, and why.
    theme_errors: Vec<String>,
    /// When the themes folder was last looked at, and what it held then.
    themes_seen: (Instant, Vec<(PathBuf, Option<std::time::SystemTime>)>),
    prefs: prefs::Prefs,
    global_keys: Option<crate::keys::Global>,
    /// The mini player: where the full window was.
    mini: Option<mini::Mini>,
    settings: Settings,
    scene: Scene,
    icons: Icons,
    art: ArtCache,
    player: Player,
    media: Option<MediaControls>,
    media_rx: Receiver<Command>,
    /// The media controls, once their thread has made them.
    media_ready: Receiver<MediaControls>,
    store: Option<Store>,
    /// What of a damaged library couldn't be read, until it is told.
    unread: Unread,
    lib: Library,
    loader: Option<Loader>,
    /// Watching the library folders, a rescan it asked for, and whether the running load is one.
    watcher: Option<crate::watch::Watcher>,
    /// The window's handle (0 until the first frame), and the buttons under its taskbar thumbnail.
    hwnd: isize,
    thumbs: Option<crate::taskbar::Thumbs>,
    thumbs_tried: bool,
    watch_due: bool,
    watch_scan: bool,
    /// A library (possibly empty) has arrived from the store or a scan.
    loaded: bool,
    scanning: Option<(usize, usize)>,
    view: View,
    history: Vec<View>,
    /// Library indices; the engine's queue is the same list of paths.
    queue: Vec<usize>,
    qpos: Option<usize>,
    /// What is being heard, for listening time and play counts; `play_serial` moves on with
    /// every new play.
    listen: Option<stats::Listen>,
    play_serial: u64,
    stats_view: Option<stats::StatsView>,
    /// Figures being added up on a worker thread.
    stats_job: Option<Receiver<Option<crate::store::Stats>>>,
    /// Smart playlists: bumped when plays or rules change (likes and the library bump `rev`),
    /// each one's songs as last picked, and the one whose rules are open for editing.
    smart_gen: u64,
    smart_cache: std::cell::RefCell<SmartCache>,
    smart_edit: Option<i64>,
    /// The playing song's lyrics (see lyrics.rs) and the search for them.
    lyrics: lyrics::LyricsView,
    /// The update check, and a new version downloading (see updates.rs).
    updates: updates::Updates,
    /// Wrapped: the year's figures, the one being added up, the slide shown, a slide to go to
    /// once they arrive (the self-test), a picture being saved and where its card was drawn.
    wrapped: Option<wrapped::WrappedView>,
    wrapped_job: Option<wrapped::WrappedJob>,
    wrapped_failed: bool,
    wrapped_slide: usize,
    wrapped_goto: Option<&'static str>,
    wrapped_saved: Option<Receiver<Result<String, &'static str>>>,
    wrapped_card: Rect,
    /// When the self-test's slide was shown, so its shot waits for the slide's entrance.
    wrapped_shown: Option<Instant>,
    /// A scroll to make on the Stats page next frame (the self-test's second shot).
    stats_scroll: Option<f32>,
    /// Where the last page header put its subtitle, for the sort control beside it.
    pub(crate) header_sub: egui::Rect,
    /// The sidebar item for the view on screen (and whether it's an audiobook one), for the
    /// selection that glides between items.
    nav_mark: Option<(egui::Rect, bool)>,
    lists: Lists,
    status: Status,
    spectrum: Spectrum,
    strip: Spectrum,
    wave: Waveform,
    /// Seconds of animation time: runs while music plays, stands still otherwise.
    time: f64,
    last_frame: Instant,
    search: String,
    search_id: egui::Id,
    hits: Hits,
    hits_for: Option<String>,
    liked: HashSet<PathBuf>,
    liked_order: Vec<PathBuf>,
    playlists: Vec<Playlist>,
    rename: Option<(i64, String)>,
    tab: Tab,
    deck_filter: String,
    deck_menu: bool,
    shuffle: bool,
    repeat: Repeat,
    seek_drag: Option<f32>,
    output: Option<OutputInfo>,
    toast: Option<Toast>,
    last_timeline: Option<Instant>,
    restored: bool,
    /// A self-test run: nothing it does is saved (`selftest` is taken out while a step runs, so it
    /// can't be the check).
    testing: bool,
    /// The last run ended without closing, and nobody was told yet.
    ended_badly: bool,
    /// Windows' animation effects are on (read at launch).
    pub(crate) os_motion: bool,
    /// The theme switch being revealed.
    switch: Option<crate::motion::Switch>,
    /// Bumped whenever the library, likes, playlists, queue or query change: cached rows rebuild.
    rev: u64,
    rows_cache: std::collections::HashMap<String, (u64, std::sync::Arc<Vec<Row>>)>,
    selftest: Option<SelfTest>,
    perf: Perf,
    t0: Instant,
    first_frame: Option<f64>,
    // Audiobooks (see books.rs).
    book_states: std::collections::HashMap<String, BookState>,
    bookmarks: Vec<Bookmark>,
    book: Option<books::BookNow>,
    book_saved: Instant,
    sleep: Option<books::Sleep>,
    /// The book player's seek bar follows the whole book, not the chapter.
    book_scope: bool,
    /// The bookmark whose note is being written, the text, and whether to take focus.
    mark_edit: Option<(i64, String, bool)>,
    mark_search: String,
    finished_open: bool,
    book_drag: Option<(&'static str, f32)>,
    /// The chapter list was last scrolled to this book and chapter.
    chapters_shown: Option<(String, usize)>,
}

pub fn window_icon() -> egui::IconData {
    // The app icon (assets/icon), as the title bar and taskbar show it.
    match image::load_from_memory(include_bytes!("../assets/icon/64.png")) {
        Ok(img) => {
            let img = img.to_rgba8();
            egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() }
        }
        Err(_) => {
            let img = crate::art::render_svg(&logo_svg(&theme::Theme::get(0)), 64, 64);
            egui::IconData { rgba: img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect(), width: 64, height: 64 }
        }
    }
}

/// The Ongaku mark: headphones with a little sound between them (the app icon's small drawing,
/// which reads at 26 px), in the theme's accent.
fn logo_svg(t: &Theme) -> String {
    let c = theme::hex(t.p.accent);
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><g transform="translate(0 1.5)" fill="{c}" stroke="{c}" stroke-linecap="round"><path d="M9 40V31A23 23 0 0 1 55 31V40" fill="none" stroke-width="6"/><rect x="5" y="31" width="15" height="22" rx="6" stroke="none"/><rect x="44" y="31" width="15" height="22" rx="6" stroke="none"/><path d="M26 32V40M32 25V47M38 30V42" fill="none" stroke-width="3.4"/></g></svg>"#
    )
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, open: Vec<PathBuf>, selftest: Option<PathBuf>, t0: Instant, ended_badly: bool) -> Self {
        let ctx = cc.egui_ctx.clone();
        crate::perf::mark("App::new begins (window and GL ready)");
        ctx.add_plugin(ongaku_voice::Voice::default());
        theme::install_fonts(&ctx);
        crate::perf::mark("fonts installed");
        let mut settings = if selftest.is_some() { Settings { volume: 0.0, ..Settings::default() } } else { Settings::load() };
        // A self-test reads audiobooks from ONGAKU_BOOKS (never saved).
        if selftest.is_some()
            && let Some(b) = std::env::var_os("ONGAKU_BOOKS")
        {
            settings.book_roots = std::env::split_paths(&b).collect();
        }
        // ONGAKU_LOOK: the Look settings as JSON, like {"scene":"still","glass":"clear"}.
        if selftest.is_some()
            && let Some(look) = std::env::var("ONGAKU_LOOK").ok().and_then(|s| serde_json::from_str(&s).ok())
        {
            settings.look = look;
        }
        // And takes its pictures at ONGAKU_LOOK_SIZE percent (90 to 130).
        if selftest.is_some()
            && let Some(size) = std::env::var("ONGAKU_LOOK_SIZE").ok().and_then(|s| s.parse::<u32>().ok())
        {
            settings.look.size = size.clamp(90, 130);
        }
        if let Some(id) = std::env::var("ONGAKU_THEME").ok().filter(|_| selftest.is_none()) {
            settings.theme = id;
        }
        // Custom themes (never in a self-test, which must look the same everywhere).
        let (customs, theme_errors) = match theme::themes_dir().filter(|_| selftest.is_none()) {
            Some(d) => theme::load_custom(&d),
            None => (Vec::new(), Vec::new()),
        };
        settings.keep_custom_themes(&customs);
        let themes: Vec<Theme> = Theme::all().chain(customs.iter().map(|c| c.theme)).collect();
        let base = themes.iter().find(|t| t.id == settings.theme).copied().unwrap_or_else(|| Theme::get(0));
        let t = base.with_look(&settings.look);
        theme::apply_visuals(&ctx, &t);
        // Ctrl+0 is a theme, and the size has its own setting.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        // The title bar follows the theme (titlebar.rs), not Windows.
        ctx.options_mut(|o| o.sync_window_theme = false);
        ctx.set_zoom_factor(settings.look.size as f32 / 100.0);
        lists::set_compact(settings.look.compact);

        crate::perf::mark("settings and themes read");
        // A unit test makes no sound.
        let backend = if cfg!(test) { ongaku_engine::Backend::Capture(crossbeam_channel::unbounded().0) } else { ongaku_engine::Backend::Wasapi };
        let player = Player::with_backend(backend).expect("audio engine");
        crate::perf::mark("audio engine started");
        player.set_output(OutputConfig { device: settings.playback.device.clone(), exclusive: settings.playback.exclusive });
        player.set_volume(if selftest.is_some() { 0.0 } else { settings.volume });
        player.set_dsp(settings.dsp());
        let global_keys = if settings.keys.global_on && selftest.is_none() { crate::keys::Global::start(ctx.clone()) } else { None };

        // Registering with Windows' media overlay takes tens of milliseconds: it happens on its
        // own thread, and the controls arrive a few frames in.
        let (mtx, media_rx) = crossbeam_channel::unbounded();
        let (ready_tx, media_ready) = crossbeam_channel::bounded(1);
        let mctx = ctx.clone();
        // A unit test stays out of Windows' overlay.
        let _ = std::thread::Builder::new().name("ongaku-media".into()).spawn(move || {
            if cfg!(test) {
                return;
            }
            let rctx = mctx.clone();
            if let Ok(m) = MediaControls::new(move |c| {
                let _ = mtx.send(c);
                mctx.request_repaint();
            }) {
                let _ = ready_tx.send(m);
                rctx.request_repaint();
            }
        });
        let media = None;

        crate::perf::mark("hotkeys set up");
        // Before any other thread opens it: a damaged library is repaired here.
        let (store, trouble) = Store::open_or_repair(&crate::store::data_dir());
        if let Some(library) = &store {
            library.allow_workers();
        }
        if let Some(msg) = trouble {
            crate::settings::note(msg);
        }
        crate::store::damage_before_now();
        crate::perf::mark("library store opened");
        // What a damaged part of the library holds is left out, and said.
        let mut unread = Unread::default();
        let (liked_order, playlists) = match &store {
            Some(s) => (unread.take("like", "likes", s.liked_left()), unread.take("playlist", "playlists", s.playlists_left())),
            None => (Vec::new(), Vec::new()),
        };
        let (book_states, bookmarks) = match &store {
            Some(s) => (unread.take("book's place", "book places", s.book_states_left()).into_iter().collect(), unread.take("bookmark", "bookmarks", s.bookmarks_left())),
            None => Default::default(),
        };
        if let Some(s) = store.as_ref().filter(|_| unread.any()) {
            unread.kept = s.keep_copy(&crate::store::data_dir());
            if unread.kept.is_none() {
                s.hold();
            }
        }
        // The self-test reads the folders it is given; otherwise they are opened once the library is in.
        let (roots, to_open) = if selftest.is_some() { (open, Vec::new()) } else { (settings.roots.clone(), open) };
        let (inbox_tx, inbox) = crossbeam_channel::unbounded();
        if selftest.is_none() {
            crate::single::listen(inbox_tx, ctx.clone());
        }
        let spec = crate::library::BookSpec { roots: settings.book_roots.clone(), albums: store.as_ref().and_then(|s| s.book_albums().ok()).unwrap_or_default() };
        let loader = Some(crate::library::load(roots, spec, ctx.clone()));
        let view = match settings.startup.view.as_str() {
            "last" => store.as_ref().and_then(|s| s.get("view")).map_or(View::Songs, |v| View::parse(&v)),
            v => View::parse(v),
        };
        let tab = match store.as_ref().and_then(|s| s.get("tab")).as_deref() {
            Some("songs") => Tab::Songs,
            Some("liked") => Tab::Liked,
            Some("lyrics") => Tab::Lyrics,
            Some(p) => p.strip_prefix("playlist:").and_then(|i| i.parse().ok()).map_or(Tab::Queue, Tab::Playlist),
            None => Tab::Queue,
        };

        let modes = store.as_ref().filter(|_| selftest.is_none()).and_then(|s| s.get("modes")).unwrap_or_default();
        let mut app = Self {
            ctx: ctx.clone(),
            inbox,
            arrived: Default::default(),
            to_open,
            play_when_loaded: Vec::new(),
            unsaved: Default::default(),
            settings_stuck: Default::default(),
            settings_told: false,
            placed: None,
            going_noted: None,
            backup_looked: Instant::now(),
            tried: None,
            saved_queue: None,
            place_saved: Instant::now(),
            unshuffled: Vec::new(),
            moved: Default::default(),
            heard: false,
            unmute: 0.8,
            cover_job: None,
            cover_got: None,
            idle_scans: 0,
            last_scan: None,
            was_busy: false,
            stirred: false,
            t,
            base,
            themes,
            customs,
            theme_errors,
            themes_seen: (Instant::now(), Vec::new()),
            prefs: prefs::Prefs::default(),
            global_keys,
            mini: None,
            scene: Scene::new(ctx.clone()),
            icons: Icons::default(),
            art: ArtCache::new(&ctx),
            player,
            media,
            media_rx,
            media_ready,
            store,
            unread,
            lib: Library::default(),
            loader,
            watcher: None,
            hwnd: 0,
            thumbs: None,
            thumbs_tried: false,
            watch_due: false,
            watch_scan: false,
            loaded: false,
            scanning: None,
            view,
            history: Vec::new(),
            queue: Vec::new(),
            qpos: None,
            listen: None,
            play_serial: 0,
            stats_view: None,
            stats_job: None,
            smart_gen: 0,
            smart_cache: Default::default(),
            smart_edit: None,
            lyrics: Default::default(),
            updates: Default::default(),
            wrapped: None,
            wrapped_job: None,
            wrapped_failed: false,
            wrapped_slide: 0,
            wrapped_goto: None,
            wrapped_saved: None,
            wrapped_card: Rect::NOTHING,
            wrapped_shown: None,
            stats_scroll: None,
            header_sub: egui::Rect::NOTHING,
            nav_mark: None,
            lists: Lists::default(),
            status: Status::default(),
            spectrum: Spectrum::new(32),
            strip: Spectrum::new(96),
            wave: Waveform::new(&ctx),
            time: 0.0,
            last_frame: Instant::now(),
            search: String::new(),
            search_id: egui::Id::unique("search-field"),
            hits: Hits::default(),
            hits_for: None,
            liked: liked_order.iter().cloned().collect(),
            liked_order,
            playlists,
            rename: None,
            tab,
            deck_filter: String::new(),
            deck_menu: false,
            shuffle: modes.contains("shuffle"),
            repeat: if modes.contains("all") { Repeat::All } else if modes.contains("one") { Repeat::One } else { Repeat::Off },
            seek_drag: None,
            output: None,
            toast: None,
            last_timeline: None,
            restored: false,
            ended_badly,
            testing: {
                if selftest.is_some() {
                    crate::sampler::start();
                }
                selftest.is_some()
            },
            os_motion: os_animations(),
            switch: None,
            rev: 0,
            rows_cache: Default::default(),
            selftest: selftest.map(|dir| {
                let _ = std::fs::create_dir_all(&dir);
                SelfTest { dir, step: 0, frames: 0, shots: Default::default(), asked: 0, log: String::new(), started: false, finished: false, soak: None, soak_cpu: 0.0, hwnd: 0, check: None, watch: None, mini_check: None }
            }),
            perf: Perf::default(),
            t0,
            first_frame: None,
            book_states,
            bookmarks,
            book: None,
            book_saved: Instant::now(),
            sleep: None,
            book_scope: false,
            mark_edit: None,
            mark_search: String::new(),
            finished_open: false,
            book_drag: None,
            chapters_shown: None,
            settings,
        };
        app.themes_seen.1 = app.theme_files();
        app.update_global_keys(&ctx);
        crate::perf::mark("App::new done");
        app
    }

    fn set_theme(&mut self, ctx: &egui::Context, index: usize) {
        // The old theme's colour goes away from where the new one was picked.
        if !self.testing && crate::motion::full() && self.base.index != index {
            let at = ctx.input(|i| i.pointer.latest_pos()).unwrap_or_else(|| ctx.content_rect().center());
            let start = ctx.input(|i| i.time);
            self.switch = Some(crate::motion::Switch { old: self.t.p.bg, glow: self.t.c.glow.unwrap_or(self.t.p.accent), at, start });
        }
        self.base = self.themes.get(index).copied().unwrap_or_else(|| Theme::get(index));
        self.settings.theme = self.base.id.to_string();
        self.restyle(ctx);
        self.save_settings();
    }

    /// Draws the chosen theme with the listener's look, at their size and density.
    pub(crate) fn restyle(&mut self, ctx: &egui::Context) {
        self.t = self.base.with_look(&self.settings.look);
        theme::apply_visuals(ctx, &self.t);
        crate::titlebar::paint(self.hwnd, self.t.p.bg);
        let zoom = self.settings.look.size as f32 / 100.0;
        if (ctx.zoom_factor() - zoom).abs() > 0.001 {
            ctx.set_zoom_factor(zoom);
        }
        lists::set_compact(self.settings.look.compact);
        self.rev += 1;
    }

    /// The theme files and when each last changed.
    fn theme_files(&self) -> Vec<(PathBuf, Option<std::time::SystemTime>)> {
        let Some(dir) = theme::themes_dir().filter(|_| !self.testing) else { return Vec::new() };
        let mut v: Vec<_> = std::fs::read_dir(dir)
            .map(|rd| rd.filter_map(|e| e.ok()).filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("json"))).map(|e| (e.path(), e.metadata().and_then(|m| m.modified()).ok())).collect())
            .unwrap_or_default();
        v.sort();
        v
    }

    /// Reloads the custom themes when a file in the folder is added, removed or saved (checked
    /// once a second), or at once with `force`.
    pub(crate) fn reload_themes(&mut self, ctx: &egui::Context, force: bool) {
        if !force && self.themes_seen.0.elapsed() < Duration::from_secs(1) {
            return;
        }
        let files = self.theme_files();
        self.themes_seen.0 = Instant::now();
        if !force && files == self.themes_seen.1 {
            return;
        }
        self.themes_seen.1 = files;
        let Some(dir) = theme::themes_dir() else { return };
        let (customs, errors) = theme::load_custom(&dir);
        self.customs = customs;
        self.theme_errors = errors;
        self.themes = Theme::all().chain(self.customs.iter().map(|c| c.theme)).collect();
        // The theme in use may be one that just changed.
        if let Some(t) = self.themes.iter().find(|t| t.id == self.settings.theme) {
            self.base = *t;
        } else if self.base.index >= theme::THEME_COUNT {
            // The custom theme in use doesn't read right now (a typo mid-edit): show the default
            // meanwhile, but keep it chosen, so fixing the file brings it back.
            self.base = Theme::get(0);
        }
        self.restyle(ctx);
    }

    /// Registers the everywhere hotkeys with Windows, or releases them.
    pub(crate) fn update_global_keys(&mut self, ctx: &egui::Context) {
        if self.testing {
            return;
        }
        if !self.settings.keys.global_on {
            if let Some(g) = &self.global_keys {
                g.set(Vec::new());
            }
            return;
        }
        if self.global_keys.is_none() {
            self.global_keys = crate::keys::Global::start(ctx.clone());
        }
        if let Some(g) = &self.global_keys {
            let list = crate::keys::bindings(&self.settings.keys.global, true).into_iter().filter_map(|(id, c)| c.map(|c| (id, c))).collect();
            g.set(list);
        }
    }

    /// Follows Windows' light or dark mode, when asked to.
    fn match_windows(&mut self, ctx: &egui::Context) {
        if !self.settings.match_windows || self.testing {
            return;
        }
        let want = match ctx.system_theme() {
            Some(egui::Theme::Light) => self.settings.light_theme.clone(),
            Some(egui::Theme::Dark) => self.settings.dark_theme.clone(),
            None => return,
        };
        if want != self.base.id
            && let Some(i) = self.themes.iter().position(|t| t.id == want)
        {
            self.set_theme(ctx, i);
        }
    }

    /// Does what a hotkey asks.
    pub(crate) fn action(&mut self, ctx: &egui::Context, id: &str) {
        let book = self.book_index();
        match id {
            "toggle" => self.toggle(),
            "next" if book.is_some() => self.book_chapter_step(1),
            "next" => self.next_song(),
            "previous" if book.is_some() => self.book_chapter_step(-1),
            "previous" => self.previous_song(),
            "forward" if book.is_some() => self.book_skip(5.0),
            "forward" => self.player.seek(self.status.position + 5.0),
            "back" if book.is_some() => self.book_skip(-5.0),
            "back" => self.player.seek((self.status.position - 5.0).max(0.0)),
            "volume_up" | "volume_down" => {
                let step = if id == "volume_up" { 0.05 } else { -0.05 };
                self.set_volume(self.settings.volume + step);
                self.save_settings();
            }
            "bookmark" if book.is_some() => self.add_bookmark(),
            "search" => {
                if self.mini.is_some() {
                    self.toggle_mini(ctx);
                }
                ctx.memory_mut(|m| m.request_focus(self.search_id));
                if self.settings.deck {
                    self.settings.deck = false;
                    self.save_settings();
                }
            }
            "mini" => self.toggle_mini(ctx),
            "lyrics" if self.mini.is_none() => self.toggle_lyrics(),
            "fullscreen" if self.mini.is_none() => {
                let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
                if !full {
                    let key = crate::keys::bindings(&self.settings.keys.app, false).into_iter().find(|b| b.0 == "fullscreen").and_then(|b| b.1).map_or_else(|| "F11".to_string(), |c| ongaku_words::keys(&c.label()));
                    self.toast(&fill("Full screen: {key} to leave", &[("key", &key)]), None);
                }
            }
            "layout" => {
                self.settings.deck = !self.settings.deck;
                self.save_settings();
            }
            "settings" => {
                if self.mini.is_some() {
                    self.toggle_mini(ctx);
                }
                self.open_settings();
                self.prefs.arrived = true;
            }
            _ => {}
        }
    }

    /// Notes that the settings changed; they are written a moment later, so dragging a slider
    /// doesn't write the file on every frame.
    pub(crate) fn save_settings(&self) {
        if !self.testing && self.unsaved.get().is_none() {
            self.unsaved.set(Some(Instant::now()));
        }
    }

    /// Writes changed settings, once they have rested or at once with `now`.
    fn write_settings(&self, now: bool) {
        let rest = if self.settings_stuck.get() { AGAIN } else { Duration::from_millis(700) };
        let Some(at) = self.unsaved.get() else { return };
        if now || at.elapsed() >= rest {
            // Not written (a full disk): again in a while.
            self.settings_stuck.set(!self.settings.save());
            self.unsaved.set(self.settings_stuck.get().then(Instant::now));
        } else {
            self.ctx.request_repaint_after(rest - at.elapsed().min(rest));
        }
    }

    /// Keeps ready what is to be saved if Windows shuts down (see `store::Going`).
    fn note_going(&mut self) {
        if self.testing || !self.restored || self.going_noted.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
            return;
        }
        self.going_noted = Some(Instant::now());
        let book = self.book_index().filter(|_| self.status.state == State::Playing).map(|b| {
            let st = BookState { position: self.book_pos(), last: books::now_secs(), ..self.book_state(b) };
            (self.lib.books[b].id.clone(), st)
        });
        let going = crate::store::Going {
            listen: self.listen.as_ref().map(|l| l.unsaved()),
            position: self.current().is_some().then_some(self.status.position),
            book,
            settings: Some(self.settings.clone()),
        };
        if let Ok(mut g) = crate::store::GOING.lock() {
            *g = Some(going);
        }
    }

    /// Ongaku can stay open for weeks without a folder changing: every hour, on a thread of its own,
    /// the library is backed up if the last backup is a day old.
    fn backup_when_due(&mut self) {
        const LOOK: Duration = Duration::from_secs(3600);
        if self.testing || self.store.is_none() {
            return;
        }
        let since = self.backup_looked.elapsed();
        if since < LOOK {
            self.ctx.request_repaint_after(LOOK - since);
            return;
        }
        self.backup_looked = Instant::now();
        let _ = std::thread::Builder::new().name("ongaku-backup".into()).spawn(|| {
            if let Ok(s) = Store::open() {
                s.daily_backup(&crate::store::data_dir());
            }
        });
    }

    /// Tries what couldn't be saved again by itself, and says so once, where the listener is.
    fn save_waiting(&mut self) {
        if self.testing {
            return;
        }
        if let Some(s) = self.store.as_ref().filter(|s| s.waiting()) {
            let at = *self.tried.get_or_insert_with(Instant::now);
            if at.elapsed() >= AGAIN {
                s.try_again(&crate::store::data_dir());
                self.tried = s.waiting().then(Instant::now);
            }
            self.ctx.request_repaint_after(AGAIN);
        } else {
            self.tried = None;
        }
        let stuck = self.settings_stuck.get();
        let settings = (stuck != self.settings_told).then_some(if stuck { tr("Ongaku can't save your settings just now. It tries again by itself.") } else { tr("Your settings are saved again.") });
        self.settings_told = stuck;
        if let Some(news) = self.store.as_ref().and_then(|s| s.saving_news()).or(settings) {
            self.toast(news, None);
        }
    }

    /// Everything to keep, before closing or restarting.
    pub(crate) fn save_all(&mut self) {
        if let Some(s) = self.store.as_ref().filter(|s| s.waiting()) {
            s.try_again(&crate::store::data_dir());
        }
        // Fresh: minimized, the last look at the player may be a second old.
        self.status = self.player.status();
        self.listen_write();
        self.save_book();
        self.save_session();
        self.write_settings(true);
    }

    pub(crate) fn current(&self) -> Option<usize> {
        self.qpos.and_then(|q| self.queue.get(q)).copied()
    }

    pub(crate) fn go(&mut self, v: View) {
        if v != self.view {
            self.history.push(self.view);
            if self.history.len() > 50 {
                self.history.remove(0);
            }
            self.view = v;
            // A smart playlist's rules close when its page is left, and so does recording keys.
            self.smart_edit = None;
            self.prefs.capture = None;
        }
    }

    fn back(&mut self) {
        if let Some(v) = self.history.pop() {
            self.view = v;
            self.prefs.capture = None;
        }
    }

    pub(crate) fn cover(&self, album: usize) -> Option<CoverRef<'_>> {
        let al = self.lib.albums.get(album)?;
        let first = &self.lib.tracks[*al.tracks.first()?];
        Some(CoverRef { key: al.key, file: &first.path, stamp: first.mtime, title: &al.title })
    }

    pub(crate) fn paint_art(&mut self, ctx: &egui::Context, p: &egui::Painter, album: usize, r: Rect, radius: f32) {
        self.paint_art_zoom(ctx, p, album, r, radius, 1.0);
    }

    /// How far along a new track's swap-in is at `place` (1 when settled), and a seed for the
    /// title effect.
    pub(crate) fn swap_in(&self, ctx: &egui::Context, place: &str, track: usize) -> (f32, u32) {
        let id = egui::Id::unique(("swap", place));
        if crate::motion::changed(ctx, id.with("track"), &track) && crate::motion::full() {
            crate::motion::fire(ctx, id);
        }
        let k = crate::motion::moment(ctx, id, 0.6).unwrap_or(1.0);
        (k, (ctx.input(|i| i.time) * 24.0) as u32)
    }

    pub(crate) fn paint_art_zoom(&mut self, ctx: &egui::Context, p: &egui::Painter, album: usize, r: Rect, radius: f32, zoom: f32) {
        let t = self.t;
        let size = Size::for_points(r.width(), ctx.pixels_per_point());
        let hit = match self.lib.albums.get(album) {
            Some(al) => {
                let first = &self.lib.tracks[al.tracks[0]];
                let c = CoverRef { key: al.key, file: &first.path, stamp: first.mtime, title: &al.title };
                self.art.get(c, size, &t)
            }
            None => None,
        };
        match hit {
            Some((tex, _)) => w::image_zoom(p, tex, r, radius, zoom),
            None => { p.rect_filled(r, radius, t.p.surface_raised); }
        }
    }

    // ---------- playback ----------

    pub(crate) fn play_list(&mut self, list: Vec<usize>, start: usize) {
        self.rev += 1;
        if list.is_empty() {
            return;
        }
        self.leave_book();
        let mut list = list;
        let mut start = start.min(list.len() - 1);
        self.unshuffled.clear();
        if self.shuffle {
            self.unshuffled = list.iter().map(|&i| self.lib.tracks[i].path.clone()).collect();
            let first = list.remove(start);
            shuffle(&mut list);
            list.insert(0, first);
            start = 0;
        }
        let paths = list.iter().map(|&i| self.lib.tracks[i].path.clone()).collect();
        self.queue = list;
        self.qpos = Some(start);
        self.player.set_strict(false);
        self.player.set_queue(paths, start);
        self.player.play();
    }

    /// The queue changed after the song playing: tells the player, and saves it.
    fn queue_edited(&mut self) {
        self.rev += 1;
        self.player.edit_queue(self.queue_paths());
        self.save_session();
    }

    /// The next song; after the last, the first again when repeating all.
    pub(crate) fn next_song(&mut self) {
        if self.repeat == Repeat::All && self.qpos.is_some_and(|q| q + 1 >= self.queue.len()) {
            self.player.jump(0);
        } else {
            self.player.next();
        }
        self.jumped();
    }

    pub(crate) fn previous_song(&mut self) {
        self.player.prev();
        self.jumped();
    }

    /// Shows the song jumped to now: while paused, the player only reports it once it is heard.
    fn jumped(&mut self) {
        self.status = self.player.status();
        if self.book.is_none() && self.status.track.is_some() && self.status.track != self.qpos {
            self.qpos = self.status.track;
            self.media_now_playing(false);
        }
    }

    /// Shuffle on mixes what is coming up; off puts it back in its order.
    pub(crate) fn set_shuffle(&mut self, on: bool) {
        self.shuffle = on;
        self.save_modes();
        let Some(at) = self.qpos.map(|q| q + 1).filter(|&a| a < self.queue.len()) else { return };
        if on {
            self.unshuffled = self.queue_paths();
            shuffle(&mut self.queue[at..]);
        } else {
            let was: std::collections::HashMap<&std::path::Path, usize> = self.unshuffled.iter().enumerate().map(|(i, p)| (p.as_path(), i)).collect();
            let tracks = &self.lib.tracks;
            self.queue[at..].sort_by_key(|&i| was.get(tracks[i].path.as_path()).copied().unwrap_or(usize::MAX));
        }
        self.queue_edited();
    }

    pub(crate) fn save_modes(&self) {
        if let Some(s) = self.store.as_ref().filter(|_| !self.testing) {
            let repeat = match self.repeat {
                Repeat::Off => "",
                Repeat::All => "all",
                Repeat::One => "one",
            };
            s.set("modes", &format!("{} {repeat}", if self.shuffle { "shuffle" } else { "" }));
        }
    }

    /// Queueing songs while a book plays would end the book: says so instead. True if it did.
    fn book_in_the_way(&mut self) -> bool {
        let _unplaced = ongaku_problems::unplaced();
        let busy = self.book_index().is_some() && self.status.state != State::Stopped;
        if busy {
            self.toast(tr("A book is playing. Double-click a song to switch to music."), None);
        }
        busy
    }

    fn queue_paths(&self) -> Vec<PathBuf> {
        self.queue.iter().map(|&i| self.lib.tracks[i].path.clone()).collect()
    }

    /// Puts `tracks` right after the one playing.
    pub(crate) fn play_next(&mut self, tracks: Vec<usize>) {
        if self.book_in_the_way() {
            return;
        }
        if self.queue.is_empty() || self.qpos.is_none() {
            return self.play_list(tracks, 0);
        }
        let at = self.qpos.unwrap_or(0) + 1;
        let n = tracks.len();
        let at = at.min(self.queue.len());
        self.queue.splice(at..at, tracks);
        self.queue_edited();
        self.toast(&count("{n} songs will play next", n as u64, &[]), None);
    }

    pub(crate) fn add_to_queue(&mut self, tracks: Vec<usize>) {
        if self.book_in_the_way() {
            return;
        }
        if self.queue.is_empty() || self.qpos.is_none() {
            return self.play_list(tracks, 0);
        }
        let n = tracks.len();
        self.queue.extend(tracks);
        self.queue_edited();
        self.toast(&count("Added {n} songs to the queue", n as u64, &[]), None);
    }

    pub(crate) fn remove_from_queue(&mut self, pos: usize) {
        let Some(q) = self.qpos else { return };
        if pos <= q || pos >= self.queue.len() {
            // What has played and what is playing stay; only upcoming songs can go.
            return;
        }
        let gone = self.queue.remove(pos);
        self.queue_edited();
        self.toast(tr("Removed from queue"), Some(Undo::Queue(self.lib.tracks[gone].path.clone(), pos)));
    }

    fn on_track(&mut self, i: usize) {
        self.play_serial += 1;
        self.heard = true;
        // A jump made since the player said so counts for more.
        let i = self.player.status().track.unwrap_or(i);
        if let Some(now) = &mut self.book {
            now.file = i;
            self.book_media();
            return;
        }
        self.qpos = Some(i);
        if self.current().is_none() {
            return;
        }
        self.media_now_playing(true);
        self.last_timeline = None;
        self.save_session();
    }

    /// A cover for the media overlay read from the song itself. Big files on slow drives take a
    /// while, so it is read on a worker, and the overlay is filled in when it arrives.
    pub(crate) fn overlay_cover(&mut self, path: &std::path::Path) -> Option<Vec<u8>> {
        if let Some((p, art)) = &self.cover_got
            && p == path
        {
            return art.clone();
        }
        if self.cover_job.as_ref().is_none_or(|j| j.0 != path) {
            let (tx, rx) = crossbeam_channel::bounded(1);
            let (file, ctx) = (path.to_path_buf(), self.ctx.clone());
            let _ = std::thread::Builder::new().name("ongaku-cover".into()).spawn(move || {
                let art = ongaku_problems::caught(|| crate::library::cover_bytes(&file)).unwrap_or_default();
                let _ = tx.send(art);
                ctx.request_repaint();
            });
            self.cover_job = Some((path.to_path_buf(), rx));
        }
        None
    }

    /// Tells Windows' media overlay what is playing (`starting`: a track has just begun).
    fn media_now_playing(&mut self, starting: bool) {
        if self.book.is_some() {
            self.book_media();
            return;
        }
        let (true, Some(cur)) = (self.media.is_some(), self.current()) else { return };
        let (album, path) = (self.lib.tracks[cur].album_index, self.lib.tracks[cur].path.clone());
        let art = self.cover(album).and_then(crate::art::cached_large).or_else(|| self.overlay_cover(&path));
        let Some(m) = &self.media else { return };
        let trk = &self.lib.tracks[cur];
        let _ = m.set_track(&MediaTrack { title: &trk.title, artist: &trk.artist, album: &trk.album, art: art.as_deref() });
        let _ = m.set_playback(match self.status.state {
            _ if starting => Playback::Playing,
            State::Playing => Playback::Playing,
            State::Paused => Playback::Paused,
            State::Stopped => Playback::Stopped,
        });
    }

    pub(crate) fn toggle(&mut self) {
        if let Some(b) = self.book_index() {
            if self.status.state == State::Stopped {
                self.play_book(b, None, true);
            } else {
                self.player.toggle();
            }
            return;
        }
        if self.status.state == State::Stopped && self.current().is_none() {
            let list: Vec<usize> = (0..self.lib.tracks.len()).collect();
            self.play_all(list);
        } else if self.status.state == State::Stopped {
            // The queue ended: start it again from the track shown.
            let q = self.queue.clone();
            self.play_list_keep(q, self.qpos.unwrap_or(0));
        } else {
            self.player.toggle();
        }
    }

    /// Play for a whole list: from the top, or anywhere in it while shuffle is on.
    pub(crate) fn play_all(&mut self, list: Vec<usize>) {
        let start = if self.shuffle { random(list.len()) } else { 0 };
        self.play_list(list, start);
    }

    /// Like `play_list` but never shuffles (restarting a queue that ended, songs opened from a folder).
    fn play_list_keep(&mut self, list: Vec<usize>, start: usize) {
        let was = self.shuffle;
        self.shuffle = false;
        self.play_list(list, start);
        self.shuffle = was;
    }

    /// The top of the volume range: 100%, or 125% with the boost on.
    pub(crate) fn max_volume(&self) -> f32 {
        if self.settings.playback.boost { ongaku_engine::MAX_VOLUME } else { 1.0 }
    }

    pub(crate) fn set_volume(&mut self, v: f32) {
        self.settings.volume = v.clamp(0.0, self.max_volume());
        self.player.set_volume(self.settings.volume);
    }

    // ---------- likes and playlists ----------

    pub(crate) fn toggle_like(&mut self, path: &std::path::Path) {
        let _unplaced = ongaku_problems::unplaced();
        self.rev += 1;
        let now = !self.liked.contains(path);
        if now {
            self.liked.insert(path.to_path_buf());
            self.liked_order.push(path.to_path_buf());
        } else {
            self.liked.remove(path);
            self.liked_order.retain(|p| p != path);
            if self.view == View::Liked {
                self.toast(tr("Removed from liked songs"), Some(Undo::Liked(path.to_path_buf())));
            }
        }
        if let Some(s) = &self.store {
            s.set_liked(path, now);
        }
    }

    fn save_playlist(&mut self, id: i64) {
        let _unplaced = ongaku_problems::unplaced();
        self.rev += 1;
        if let (Some(s), Some(pos)) = (&self.store, self.playlists.iter().position(|p| p.id == id)) {
            let _ = s.save_playlist(&self.playlists[pos], pos);
        }
    }

    pub(crate) fn new_playlist(&mut self, tracks: &[usize]) -> i64 {
        let _unplaced = ongaku_problems::unplaced();
        let n = (1..).find(|n| !self.playlists.iter().any(|p| p.name == fill("Playlist {n}", &[("n", &n)]))).unwrap_or(1);
        let p = Playlist { name: fill("Playlist {n}", &[("n", &n)]), items: tracks.iter().map(|&i| self.lib.tracks[i].path.clone()).collect(), ..Default::default() };
        self.push_playlist(p)
    }

    /// Saves a playlist at place `pos`. A new one gets a number, from the library or, while that can't
    /// be written, the next one free.
    fn number_playlist(&self, p: &mut Playlist, pos: usize) -> i64 {
        let _unplaced = ongaku_problems::unplaced();
        let save = |p: &Playlist| self.store.as_ref().and_then(|s| s.save_playlist(p, pos).ok());
        p.id = save(p).unwrap_or_else(|| {
            if p.id == 0 {
                p.id = self.playlists.iter().map(|p| p.id).max().unwrap_or(0) + 1;
                save(p);
            }
            p.id
        });
        p.id
    }

    /// Saves a new playlist and adds it to the list; returns its id.
    pub(crate) fn push_playlist(&mut self, mut p: Playlist) -> i64 {
        let _unplaced = ongaku_problems::unplaced();
        p.id = 0;
        let id = self.number_playlist(&mut p, self.playlists.len());
        self.playlists.push(p);
        self.rev += 1;
        id
    }

    pub(crate) fn add_to_playlist(&mut self, id: i64, tracks: &[usize]) {
        let _unplaced = ongaku_problems::unplaced();
        let paths: Vec<PathBuf> = tracks.iter().map(|&i| self.lib.tracks[i].path.clone()).collect();
        let Some(p) = self.playlists.iter_mut().find(|p| p.id == id) else { return };
        p.items.extend(paths);
        let name = p.name.clone();
        self.save_playlist(id);
        self.toast(&fill("Added to {name}", &[("name", &name)]), None);
    }

    /// The place in the playlist's items of its `row`th song on screen: songs the library can't
    /// find are kept in the list but not shown.
    pub(crate) fn playlist_item(&self, id: i64, row: usize) -> Option<usize> {
        let _unplaced = ongaku_problems::unplaced();
        let p = self.playlists.iter().find(|p| p.id == id)?;
        p.items.iter().enumerate().filter(|(_, f)| self.lib.find(f).is_some()).nth(row).map(|(i, _)| i)
    }

    pub(crate) fn remove_from_playlist(&mut self, id: i64, row: usize) {
        let _unplaced = ongaku_problems::unplaced();
        let Some(p) = self.playlists.iter_mut().find(|p| p.id == id) else { return };
        if row >= p.items.len() {
            return;
        }
        let before = p.items.clone();
        p.items.remove(row);
        self.save_playlist(id);
        self.toast(tr("Removed from playlist"), Some(Undo::Items(id, before)));
    }

    pub(crate) fn move_in_playlist(&mut self, id: i64, from: usize, to: usize) {
        let _unplaced = ongaku_problems::unplaced();
        let Some(p) = self.playlists.iter_mut().find(|p| p.id == id) else { return };
        if from >= p.items.len() {
            return;
        }
        let item = p.items.remove(from);
        let at = if to > from { to - 1 } else { to }.min(p.items.len());
        p.items.insert(at, item);
        self.save_playlist(id);
    }

    pub(crate) fn delete_playlist(&mut self, id: i64) {
        let _unplaced = ongaku_problems::unplaced();
        self.rev += 1;
        let Some(pos) = self.playlists.iter().position(|p| p.id == id) else { return };
        let p = self.playlists.remove(pos);
        if let Some(s) = &self.store {
            s.delete_playlist(id);
        }
        self.forget_imported(id);
        if self.view == View::Playlist(id) {
            self.view = View::Playlists;
        }
        if self.tab == Tab::Playlist(id) {
            self.tab = Tab::Queue;
        }
        self.toast(&fill("Deleted {name}", &[("name", &p.name)]), Some(Undo::Playlist(p, pos)));
    }

    pub(crate) fn start_rename(&mut self, id: i64) {
        let _unplaced = ongaku_problems::unplaced();
        if let Some(p) = self.playlists.iter().find(|p| p.id == id) {
            self.rename = Some((id, p.name.clone()));
        }
    }

    pub(crate) fn finish_rename(&mut self) {
        let _unplaced = ongaku_problems::unplaced();
        let Some((id, name)) = self.rename.take() else { return };
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if let Some(p) = self.playlists.iter_mut().find(|p| p.id == id) {
            p.name = name.to_string();
        }
        self.save_playlist(id);
    }

    /// Library indices of a playlist's items that are in the library now; a smart playlist's
    /// songs as its rules pick them.
    pub(crate) fn playlist_tracks(&self, id: i64) -> Vec<usize> {
        let _unplaced = ongaku_problems::unplaced();
        match self.playlists.iter().find(|p| p.id == id) {
            Some(p) if p.rules.is_some() => self.smart_tracks(id).to_vec(),
            Some(p) => p.items.iter().filter_map(|path| self.lib.find(path)).collect(),
            None => Vec::new(),
        }
    }

    pub(crate) fn is_smart(&self, id: i64) -> bool {
        let _unplaced = ongaku_problems::unplaced();
        self.playlists.iter().any(|p| p.id == id && p.rules.is_some())
    }

    /// A smart playlist's songs, picked again when the library, likes, plays or its rules
    /// change, and every hour (for "in the last 30 days").
    pub(crate) fn smart_tracks(&self, id: i64) -> std::sync::Arc<Vec<usize>> {
        let _unplaced = ongaku_problems::unplaced();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let key = self.rev.wrapping_mul(1_000_003) ^ self.smart_gen.wrapping_mul(7919) ^ (now / 3600) as u64;
        if let Some((k, v)) = self.smart_cache.borrow().get(&id)
            && *k == key
        {
            return v.clone();
        }
        let Some(rules) = self.playlists.iter().find(|p| p.id == id).and_then(|p| p.rules.as_ref()) else { return Default::default() };
        let v = std::sync::Arc::new(rules.pick(&self.lib, &crate::smart::Context { liked: &self.liked, now }));
        self.smart_cache.borrow_mut().insert(id, (key, v.clone()));
        v
    }

    pub(crate) fn liked_tracks(&self) -> Vec<usize> {
        let _unplaced = ongaku_problems::unplaced();
        self.liked_order.iter().rev().filter_map(|p| self.lib.find(p)).collect()
    }

    fn undo(&mut self, u: Undo) {
        if let Undo::Backups = &u {
            return self.show_backups();
        }
        if let Undo::ShowOld(old) = &u {
            crate::shell::open(format!("/select,{}", old.display()));
            return;
        }
        let _unplaced = ongaku_problems::unplaced();
        self.rev += 1;
        match u {
            Undo::ShowOld(_) | Undo::Backups => {}
            Undo::Playlist(mut p, pos) => {
                // Its number may have gone to a playlist made since.
                if self.playlists.iter().any(|o| o.id == p.id) {
                    p.id = 0;
                }
                let pos = pos.min(self.playlists.len());
                self.number_playlist(&mut p, pos);
                self.playlists.insert(pos, p);
            }
            Undo::Lists(lists) => {
                for (id, items) in lists {
                    if let Some(p) = self.playlists.iter_mut().find(|p| p.id == id) {
                        p.items = items;
                    }
                    self.save_playlist(id);
                }
            }
            Undo::Items(id, items) => {
                if let Some(p) = self.playlists.iter_mut().find(|p| p.id == id) {
                    p.items = items;
                }
                self.save_playlist(id);
            }
            Undo::Queue(path, pos) => {
                if let (Some(i), Some(q), None) = (self.lib.find(&path), self.qpos, &self.book) {
                    let at = pos.max(q + 1).min(self.queue.len());
                    self.queue.insert(at, i);
                    self.queue_edited();
                }
            }
            Undo::Liked(path) => self.toggle_like(&path),
            Undo::Bookmark(m) => self.restore_bookmark(m),
            Undo::Seek(to) => {
                if let Some(b) = self.book_index() {
                    self.book_seek(b, to, false);
                }
            }
        }
    }

    fn toast(&mut self, msg: &str, undo: Option<Undo>) {
        self.toast = Some(Toast { msg: msg.to_string(), at: Instant::now(), undo });
    }

    // ---------- the library arriving ----------

    fn poll(&mut self, ctx: &egui::Context) {
        // Before a new library arrives: these speak of the queue as it was.
        self.player_events();
        let mut msgs = Vec::new();
        if let Some(l) = &self.loader {
            while let Ok(m) = l.rx.try_recv() {
                msgs.push(m);
            }
        }
        for m in msgs {
            match m {
                LibMsg::Progress { done, total } => self.scanning = Some((done, total)),
                LibMsg::Moved(moved) => {
                    let to: std::collections::HashMap<&PathBuf, &PathBuf> = moved.iter().map(|(a, b)| (a, b)).collect();
                    let mut order: Vec<PathBuf> = self.liked_order.iter().map(|p| to.get(p).map_or(p, |n| *n).clone()).collect();
                    let mut seen = HashSet::new();
                    order.retain(|p| seen.insert(p.clone()));
                    self.liked = order.iter().cloned().collect();
                    self.liked_order = order;
                    for p in &mut self.playlists {
                        crate::store::follow_items(&mut p.items, &moved);
                    }
                    crate::store::follow_items(&mut self.unshuffled, &moved);
                    self.moved.extend(moved);
                }
                LibMsg::Unread(u) => {
                    if let Some(s) = self.store.as_ref().filter(|_| u.kept.is_none()) {
                        s.hold();
                    }
                    self.unread.add(u);
                }
                LibMsg::Loaded(lib) => self.apply_library(*lib),
                LibMsg::Scanned { changed, added, removed, ms } => {
                    self.scanning = None;
                    log::info!("rescan: {changed} changed in {ms} ms");
                    if let Some(st) = &mut self.selftest {
                        st.log += &format!("rescan: {changed} changed ({added} new, {removed} gone) in {ms} ms\n");
                    }
                    self.last_scan = Some(Instant::now());
                    if std::mem::take(&mut self.watch_scan) && changed > 0 {
                        self.toast(&watch_note(added, removed, changed - added - removed), None);
                        self.idle_scans = 0;
                    } else {
                        self.idle_scans += 1;
                    }
                    self.play_opened(true);
                }
            }
        }
        self.watch(ctx);
        self.media_events();
        let prev_state = self.status.state;
        self.status = self.player.status();
        // Crossfade, but never between a book's parts.
        let fade = if self.book.is_some() { 0.0 } else { self.settings.playback.crossfade };
        self.player.set_crossfade(fade, self.settings.playback.crossfade_albums);
        self.player.set_repeat_one(self.repeat == Repeat::One && self.book.is_none());
        // The place in the song, now and then: Windows shutting down gives no last chance.
        if self.status.state == State::Playing && self.book.is_none() && self.place_saved.elapsed() > Duration::from_secs(15) {
            self.save_session();
        }
        // A book's place: every few seconds while playing, and at once on pause.
        if self.book.is_some() {
            let playing = self.status.state == State::Playing;
            if (prev_state == State::Playing && !playing) || (playing && self.book_saved.elapsed() > books::SAVE_EVERY) {
                self.save_book();
            }
            self.sleep_tick();
        }
        if let Some(m) = &self.media {
            if prev_state != self.status.state {
                let _ = m.set_playback(match self.status.state {
                    State::Playing => Playback::Playing,
                    State::Paused => Playback::Paused,
                    State::Stopped => Playback::Stopped,
                });
            }
            if self.last_timeline.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
                if let Some(b) = self.book_index() {
                    self.last_timeline = Some(Instant::now());
                    let _unplaced = ongaku_problems::unplaced();
                    let _ = m.set_timeline(self.book_pos(), self.lib.books[b].duration);
                } else if self.current().is_some() {
                    self.last_timeline = Some(Instant::now());
                    let _ = m.set_timeline(self.status.position, self.status.duration.unwrap_or(0.0));
                }
            }
        }
        // Closing: no more starts are taken in, and what came is left for on_exit to pass on.
        if ctx.input(|i| i.viewport().close_requested()) {
            crate::single::close();
            return;
        }
        self.to_open.extend(self.arrived.turn(&self.inbox));
        if self.arrived.waiting() {
            ctx.request_repaint();
        }
        if self.loaded && !self.to_open.is_empty() {
            let open = std::mem::take(&mut self.to_open);
            self.open_paths(ctx, open);
        }
    }

    fn player_events(&mut self) {
        while let Ok(e) = self.player.events().try_recv() {
            match e {
                Event::TrackChanged(i) => self.on_track(i),
                // Another song or book was chosen since.
                Event::QueueEnded { .. } if !self.player.end_is_current() => {}
                Event::QueueEnded { failed } if self.book.is_some() => self.book_ended(failed),
                Event::QueueEnded { .. } => {
                    let next = self.qpos.map(|q| q + 1).filter(|&n| n < self.queue.len());
                    // Starting over when nothing could be played would go round forever.
                    let heard = std::mem::take(&mut self.heard);
                    match (next, self.repeat) {
                        _ if !heard => {}
                        // Songs were added after the queue had finished reading ahead.
                        (Some(n), _) => {
                            let paths = self.queue_paths();
                            self.player.set_queue(paths, n);
                        }
                        (None, Repeat::All) if !self.queue.is_empty() => {
                            let paths = self.queue_paths();
                            self.player.set_queue(paths, 0);
                        }
                        _ => {
                            if let Some(m) = &self.media {
                                let _ = m.set_playback(Playback::Stopped);
                            }
                        }
                    }
                }
                Event::TrackFailed { index, error } => {
                    let _unplaced = ongaku_problems::unplaced();
                    let name = if let Some(b) = self.book_index() { self.lib.books[b].title.to_string() } else { String::new() };
                    let name = if !name.is_empty() { name } else { self.queue.get(index).map(|&i| self.lib.tracks[i].title.to_string()).unwrap_or_default() };
                    self.toast(&fill("Couldn't play {name}: {error}", &[("name", &name), ("error", &error)]), None);
                }
                Event::OutputError { error, code } => {
                    note(Problem::Sound, code.map_or(Detail::None, Detail::System));
                    self.toast(&fill("Audio output: {error}", &[("error", &error)]), None);
                }
                Event::OutputChanged(o) => {
                    if let Some(n) = &o.note {
                        self.toast(&n.clone(), None);
                    }
                    self.output = Some(o);
                }
            }
        }
    }

    /// The media overlay: covers read for it, and the keys pressed in it.
    fn media_events(&mut self) {
        if let Some((path, rx)) = &self.cover_job
            && let Ok(art) = rx.try_recv()
        {
            self.cover_got = Some((path.clone(), art));
            self.cover_job = None;
            self.media_now_playing(false);
        }
        if self.media.is_none()
            && let Ok(m) = self.media_ready.try_recv()
        {
            self.media = Some(m);
            self.media_now_playing(false);
        }
        while let Ok(c) = self.media_rx.try_recv() {
            if let Some(b) = self.book_index() {
                match c {
                    Command::Play if self.status.state == State::Stopped => self.toggle(),
                    Command::Play => self.player.play(),
                    Command::Pause | Command::Stop => self.player.pause(),
                    Command::Toggle => self.toggle(),
                    Command::Next => self.book_skip(self.skip_secs(true)),
                    Command::Previous => self.book_skip(-self.skip_secs(false)),
                    Command::Seek(s) => self.book_seek(b, s, false),
                }
                continue;
            }
            match c {
                Command::Play if self.status.state == State::Stopped => self.toggle(),
                Command::Play => self.player.play(),
                Command::Pause | Command::Stop => self.player.pause(),
                Command::Toggle => self.toggle(),
                Command::Next => self.next_song(),
                Command::Previous => self.previous_song(),
                Command::Seek(s) => self.player.seek(s),
            }
        }
    }


    /// Takes a newly built library, keeping the queue, the view and selections pointing at the
    /// same songs, albums and folders.
    fn apply_library(&mut self, new: Library) {
        self.rev += 1;
        self.saved_queue = None;
        self.lists.active = None;
        // These hold places in the old library.
        self.stats_view = None;
        self.wrapped = None;
        self.status = self.player.status();
        let (reading, playing) = (self.book_index().map(|b| (b, self.place(b))), self.status.state);
        let old = std::mem::replace(&mut self.lib, new);
        self.carry_books(&old, reading, playing);
        let moved = std::mem::take(&mut self.moved);
        if !old.tracks.is_empty() {
            let c = carry_queue(&self.queue, self.qpos, &old, &self.lib, &moved);
            let lost = c.queue.len() < self.queue.len();
            self.queue = c.queue;
            self.qpos = c.pos;
            if lost && c.shifted && self.book.is_none() {
                // The song playing is gone too: on with the one after it.
                let (at, secs) = if c.pos.is_some() { (c.kept, self.status.position) } else { (c.kept.min(self.queue.len().saturating_sub(1)), 0.0) };
                self.qpos = (!self.queue.is_empty()).then_some(at);
                let paths = self.queue_paths();
                if self.status.state == State::Playing && !self.queue.is_empty() {
                    self.player.set_queue(paths, at);
                    if secs > 0.0 {
                        self.player.seek_to(at, secs);
                    }
                } else {
                    self.player.set_queue_paused(paths, at, secs);
                }
            } else if let (true, true, None, Some(at), None) = (c.followed, self.status.state != State::Playing, self.status.duration, self.qpos, &self.book) {
                // Waiting since the start and not heard yet: it was looked for where it no longer is.
                self.player.set_queue_paused(self.queue_paths(), at, self.status.position);
            } else if (lost || c.followed) && self.book.is_none() {
                // The one being heard goes on from the file it has open.
                self.player.edit_queue(self.queue_paths());
            }
            let fix = |v: View| -> View {
                match v {
                    View::Album(a) => old.albums.get(a).and_then(|al| self.lib.album_by_key(al.key)).map_or(View::Albums, View::Album),
                    View::Artist(a) => old.artists.get(a).and_then(|ar| self.lib.artist_by_name(&ar.name)).map_or(View::Artists, View::Artist),
                    View::Folders(Some(f)) => View::Folders(old.folders.get(f).and_then(|fo| self.lib.folder_by_path(&fo.path))),
                    View::Book(b) => old.books.get(b).and_then(|ob| self.lib.books.iter().position(|nb| nb.id == ob.id)).map_or(View::Shelf, View::Book),
                    v => v,
                }
            };
            self.view = fix(self.view);
            self.history = self.history.iter().map(|&v| fix(v)).collect();
            self.lists.states.clear();
        }
        self.hits_for = None;
        self.loaded = true;
        if !self.testing {
            self.settings.roots = self.lib.roots.clone();
            self.save_settings();
        }
        if !self.restored {
            self.restore_session();
            self.restored = true;
        } else if !moved.is_empty() {
            self.save_session();
        }
        self.play_opened(false);
    }

    /// Opens what Explorer, a drop on the window or another Ongaku asked for: songs play, folders
    /// join the library, playlist files become playlists.
    fn open_paths(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        let (mut folders, mut songs, mut lists, mut unknown) = (Vec::new(), Vec::new(), Vec::new(), None);
        for p in paths {
            let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if p.as_os_str() == crate::single::SETTINGS {
                if self.mini.is_some() {
                    self.toggle_mini(ctx);
                }
                self.open_settings();
            } else if p.to_string_lossy().starts_with("--") {
                continue;
            } else if p.is_dir() {
                folders.push(p);
            } else if matches!(ext.as_str(), "m3u" | "m3u8" | "aimppl4") {
                lists.push(p);
            } else if ongaku_engine::is_audio(&p) {
                songs.push(p);
            } else {
                unknown = Some(p);
            }
        }
        if let Some(p) = unknown {
            self.toast(&fill("Ongaku doesn't play {file}", &[("file", &p.file_name().unwrap_or(p.as_os_str()).to_string_lossy())]), None);
        }
        if !lists.is_empty() {
            let found: Vec<_> = lists.iter().filter_map(|f| crate::import::read_file(f)).filter(|f| !f.items.is_empty()).collect();
            if found.is_empty() {
                self.toast(tr("No songs in that playlist"), None);
            } else {
                let report = self.import_playlists(found, "imported");
                self.prefs.import = Some(report);
                self.open_settings();
                self.prefs.section = prefs::LIBRARY;
            }
        }
        // A song already here plays; a new one is added by itself first, or with its whole folder
        // when every song in that folder was opened.
        let new: Vec<&PathBuf> = songs.iter().filter(|p| self.lib.find(p).is_none() && !self.lib.books.iter().any(|b| b.files.iter().any(|f| &f.path == *p))).collect();
        let mut dirs: Vec<PathBuf> = new.iter().filter_map(|p| p.parent().map(PathBuf::from)).collect();
        dirs.sort();
        dirs.dedup();
        let mut add = folders;
        for d in dirs {
            let here: Vec<PathBuf> = new.iter().filter(|p| p.parent() == Some(&d)).map(|p| p.to_path_buf()).collect();
            let all = std::fs::read_dir(&d).map_or(0, |rd| rd.flatten().filter(|e| ongaku_engine::is_audio(&e.path())).count());
            if here.len() >= 2 && here.len() == all { add.push(d) } else { add.extend(here) }
        }
        if !songs.is_empty() {
            self.play_when_loaded = songs;
        }
        if add.is_empty() {
            self.play_opened(true);
        } else {
            self.add_folders(ctx, add);
        }
    }

    /// Plays the songs opened once they are all in the library, or those that are with `now`.
    fn play_opened(&mut self, now: bool) {
        if self.play_when_loaded.is_empty() {
            return;
        }
        let first = &self.play_when_loaded[0];
        if let Some(b) = self.lib.books.iter().position(|b| b.files.iter().any(|f| &f.path == first)) {
            self.play_when_loaded.clear();
            self.play_book(b, None, true);
            return;
        }
        let list: Vec<usize> = self.play_when_loaded.iter().filter_map(|p| self.lib.find(p)).collect();
        if list.len() < self.play_when_loaded.len() && !now {
            return;
        }
        self.play_when_loaded.clear();
        if list.is_empty() {
            self.toast(tr("Ongaku couldn't read that song"), None);
        } else {
            self.play_list_keep(list, 0);
        }
    }

    /// Adds folders (or single songs) to the library.
    fn add_folders(&mut self, ctx: &egui::Context, add: Vec<PathBuf>) {
        // The settings' list: the library's own is behind while folders just added are being read.
        let mut roots = if self.settings.roots.is_empty() { self.lib.roots.clone() } else { self.settings.roots.clone() };
        for a in add {
            if !roots.iter().any(|r| crate::library::within(&a, r)) {
                roots.retain(|r| !crate::library::within(r, &a));
                roots.push(a);
            }
        }
        self.settings.roots = roots.clone();
        self.save_settings();
        self.loader = Some(crate::library::load(roots, self.book_spec(), ctx.clone()));
        self.scanning = Some((0, 0));
    }

    /// Keeps a watch on the library folders (when that's on) and rescans once they change,
    /// never while another scan is running.
    fn watch(&mut self, ctx: &egui::Context) {
        let mut want: Vec<PathBuf> = Vec::new();
        if self.settings.watch_folders && self.loaded {
            let music = if self.lib.roots.is_empty() { &self.settings.roots } else { &self.lib.roots };
            for r in music.iter().chain(&self.settings.book_roots) {
                if r.as_os_str() != crate::library::FAKE_ROOT && !ongaku_engine::is_audio(r) && !want.iter().any(|w| r.starts_with(w)) {
                    want.retain(|w| !w.starts_with(r));
                    want.push(r.clone());
                }
            }
        }
        if self.watcher.as_ref().map_or(&[][..], |w| &w.roots[..]) != &want[..] {
            let ctx2 = ctx.clone();
            self.watcher = if want.is_empty() { None } else { crate::watch::Watcher::start(want, Duration::from_secs(2), move || ctx2.request_repaint()) };
        }
        if let Some(w) = &self.watcher {
            while w.rx.try_recv().is_ok() {
                self.watch_due = true;
            }
        }
        // Something keeps touching the folders without changing the music (a sync program, say):
        // look less and less often, down to every five minutes.
        let rest = if self.idle_scans < 2 { Duration::ZERO } else { Duration::from_secs((20u64 << (self.idle_scans - 2).min(4)).min(300)) };
        let rest = self.last_scan.map_or(Duration::ZERO, |t| rest.saturating_sub(t.elapsed()));
        if self.watch_due && !rest.is_zero() {
            ctx.request_repaint_after(rest);
        } else if self.watch_due && self.scanning.is_none() && self.loader.as_ref().is_none_or(|l| l.scanned()) {
            self.watch_due = false;
            self.watch_scan = true;
            let roots = if self.lib.roots.is_empty() { self.settings.roots.clone() } else { self.lib.roots.clone() };
            let roots = roots.into_iter().filter(|r| r.as_os_str() != crate::library::FAKE_ROOT).collect();
            self.loader = Some(crate::library::rescan(roots, self.book_spec(), ctx.clone()));
        }
    }

    /// The taskbar thumbnail's buttons, and hotkeys pressed outside Ongaku.
    fn outside_keys(&mut self, ctx: &egui::Context) {
        if self.hwnd != 0 && !self.thumbs_tried {
            self.thumbs_tried = true;
            self.thumbs = crate::taskbar::Thumbs::new(self.hwnd, ctx.clone());
        }
        let mut clicks = Vec::new();
        if let Some(t) = &mut self.thumbs {
            t.refresh();
            t.set_playing(self.status.state == State::Playing);
            clicks.extend(t.rx.try_iter());
        }
        // While Settings › Keys is recording in front, the hotkeys are being chosen, not used.
        let recording = self.prefs.capture.is_some() && ctx.input(|i| i.focused);
        if let Some(g) = &self.global_keys {
            clicks.extend(g.rx.try_iter().filter(|_| !recording));
        }
        for a in clicks {
            self.action(ctx, a);
        }
    }

    /// Keeps note of the window's size and state.
    fn window_state(&mut self, ctx: &egui::Context) {
        // The window's normal place and size, and whether it's maximized or full screen, for
        // the next start. The mini player's bar doesn't count.
        if self.mini.is_some() || self.testing {
            return;
        }
        let (inner, outer, maxed, full, minimized) = ctx.input(|i| {
            let v = i.viewport();
            (v.inner_rect, v.outer_rect, v.maximized.unwrap_or(false), v.fullscreen.unwrap_or(false), v.minimized.unwrap_or(false))
        });
        if minimized || self.settings.window.minimized {
            return;
        }
        let w = &mut self.settings.window;
        let before = (w.size, w.pos);
        if !maxed
            && !full
            && let (Some(i), Some(o)) = (inner, outer)
        {
            // As Windows counts at the main screen's scale, whatever the interface size is set to.
            let (zoom, px) = (ctx.zoom_factor(), ctx.pixels_per_point() / system_scale());
            w.size = Some([i.width() * zoom, i.height() * zoom]);
            w.pos = Some([o.min.x * px, o.min.y * px]);
        }
        // Saved once it has come to rest, as Windows shutting down asks nobody.
        const REST: Duration = Duration::from_secs(1);
        if before != (w.size, w.pos) {
            self.placed = Some(Instant::now());
        }
        match self.placed.map(|p| p.elapsed()) {
            Some(d) if d >= REST => {
                self.placed = None;
                self.save_settings();
            }
            Some(d) => ctx.request_repaint_after(REST - d),
            None => {}
        }
        let w = &mut self.settings.window;
        if (maxed, full) != (w.maximized, w.fullscreen) {
            (w.maximized, w.fullscreen) = (maxed, full);
            self.save_settings();
        }
    }

    // ---------- the session ----------

    /// The queue, where it was, the view and the Deck tab: written on every track change and on
    /// quit, read back after the library first loads (paused, at the same second).
    fn save_session(&mut self) {
        let Some(s) = &self.store else { return };
        // Before the last session is back there is nothing to save but an empty queue.
        if self.testing || !self.restored {
            return;
        }
        self.place_saved = Instant::now();
        if self.saved_queue.as_ref() != Some(&self.queue) {
            let queue: String = self.queue.iter().map(|&i| self.lib.tracks[i].path.to_string_lossy().into_owned() + "\n").collect();
            s.set("queue", &queue);
            self.saved_queue = Some(self.queue.clone());
        }
        s.set("qpos", &self.qpos.map_or(String::new(), |q| q.to_string()));
        s.set("position", &format!("{:.2}", self.status.position));
        s.set("view", &self.view.name());
        let tab = match self.tab {
            Tab::Queue => "queue".to_string(),
            Tab::Songs => "songs".into(),
            Tab::Liked => "liked".into(),
            Tab::Playlist(id) => format!("playlist:{id}"),
            Tab::Lyrics => "lyrics".into(),
        };
        s.set("tab", &tab);
        let book = self.book.as_ref().map_or(String::new(), |b| b.id.clone());
        s.set("book", &book);
    }

    fn restore_session(&mut self) {
        self.rev += 1;
        if self.testing || !self.settings.startup.resume {
            return;
        }
        let Some(s) = &self.store else { return };
        // A book that was playing comes back paused at its place.
        if let Some(id) = s.get("book").filter(|id| !id.is_empty())
            && let Some(b) = self.lib.books.iter().position(|bk| bk.id == id)
            && !self.book_state(b).finished
        {
            let at = self.book_state(b).position;
            self.play_book(b, Some(at), false);
            return;
        }
        let Some(s) = &self.store else { return };
        let (Some(queue), Some(qpos)) = (s.get("queue"), s.get("qpos").and_then(|q| q.parse::<usize>().ok())) else { return };
        let position: f64 = s.get("position").and_then(|p| p.parse().ok()).unwrap_or(0.0);
        let mut q = Vec::new();
        let mut pos = None;
        for (k, line) in queue.lines().enumerate() {
            if let Some(i) = self.lib.find(std::path::Path::new(line)) {
                // The song it was at, or the first one after it that is still there.
                if k >= qpos && pos.is_none() {
                    pos = Some((q.len(), if k == qpos { position } else { 0.0 }));
                }
                q.push(i);
            }
        }
        let Some((pos, position)) = pos.or(q.len().checked_sub(1).map(|l| (l, 0.0))) else { return };
        self.queue = q;
        self.qpos = Some(pos);
        self.player.set_queue_paused(self.queue_paths(), pos, position);
        self.play_serial += 1;
    }

    // ---------- keys ----------

    fn keys(&mut self, ctx: &egui::Context) {
        use egui::Key;
        // Settings › Keys is recording: the keys go there.
        if self.prefs.capture.is_some() {
            return;
        }
        let typing = ctx.text_edit_focused();
        // A button reached with Tab takes Space, Enter and the arrows itself.
        let on_button = !typing && ctx.memory(|m| m.focused().is_some());
        let (ctrl, alt) = ctx.input(|i| (i.modifiers.command, i.modifiers.alt));
        let pressed = |k: Key| ctx.input(|i| i.key_pressed(k));
        let bound = crate::keys::bindings(&self.settings.keys.app, false);
        let hit = |id: &str| bound.iter().find(|b| b.0 == id).and_then(|b| b.1).is_some_and(|c| ctx.input(|i| c.pressed(i)));
        if hit("search") || (ctrl && pressed(Key::F)) {
            self.action(ctx, "search");
        }
        if pressed(Key::Escape) {
            // egui has already let go of the field or closed the menu: that is all Esc was for.
            if typing || self.was_busy {
                ctx.memory_mut(|m| m.surrender_focus(self.search_id));
                if self.rename.is_some() {
                    self.rename = None;
                }
            } else if !self.search.is_empty() {
                self.search.clear();
                self.back();
            } else if self.deck_menu {
                self.deck_menu = false;
            } else {
                self.back();
            }
        }
        let mouse_back = ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Extra1));
        if (alt && pressed(Key::ArrowLeft)) || mouse_back {
            self.back();
        }
        if typing {
            // Arrows and Enter in the search box drive the results.
            if ctx.memory(|m| m.has_focus(self.search_id)) {
                if pressed(Key::ArrowDown) {
                    self.lists.step(1);
                }
                if pressed(Key::ArrowUp) {
                    self.lists.step(-1);
                }
                if pressed(Key::Enter)
                    && let Some((row, r, source)) = self.lists.selected()
                {
                    let rows = self.lists.active.as_ref().map(|a| a.1.clone()).unwrap_or_default();
                    let _ = r;
                    self.play_row(&rows, row, source);
                }
            }
            return;
        }
        if on_button && [Key::Space, Key::Enter, Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight].into_iter().any(pressed) && !ctrl {
            return;
        }
        // In a book, next and previous move by chapter and forward and back by 5 s.
        let slides = matches!(self.view, View::Wrapped(_)) && self.mini.is_none();
        for id in ["toggle", "next", "previous", "forward", "back", "volume_up", "volume_down", "bookmark", "mini", "lyrics", "layout", "settings", "fullscreen"] {
            if slides && (id == "forward" || id == "back") {
                if hit(id) {
                    self.wrapped_step(if id == "forward" { 1 } else { -1 });
                }
                continue;
            }
            if hit(id) {
                self.action(ctx, id);
            }
        }
        if self.mini.is_some() {
            return;
        }
        if ctrl {
            for (k, i) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9, Key::Num0].into_iter().zip(0..) {
                if pressed(k) {
                    self.settings.match_windows = false;
                    self.set_theme(ctx, i);
                }
            }
        }
        let page = self.lists.active.as_ref().and_then(|a| self.lists.states.get(&a.0)).map_or(10, |s| s.page());
        for (k, d) in [(Key::ArrowDown, 1), (Key::ArrowUp, -1), (Key::PageDown, page), (Key::PageUp, -page), (Key::Home, -1_000_000), (Key::End, 1_000_000)] {
            if pressed(k) && !ctrl && !alt {
                self.lists.step(d);
            }
        }
        if pressed(Key::Enter)
            && let Some((row, _, source)) = self.lists.selected()
        {
            let rows = self.lists.active.as_ref().map(|a| a.1.clone()).unwrap_or_default();
            self.play_row(&rows, row, source);
        }
        if pressed(Key::Delete)
            && let Some((row, _, source)) = self.lists.selected()
        {
            let rows = self.lists.active.as_ref().map(|a| a.1.clone()).unwrap_or_default();
            self.act(lists::Act::Remove(row), &rows, source, "");
        }
    }

    // ---------- the frame ----------

    /// Says what plays once when it changes, wherever the reader is.
    fn tell_playing(&self, ui: &Ui, win: Rect) {
        if !ongaku_voice::listening(ui.ctx()) {
            return;
        }
        let text = if let Some(b) = self.book_index() {
            format!("{}: {}", tr("Now reading"), self.lib.books[b].title)
        } else if let Some(trk) = self.current().and_then(|c| self.lib.tracks.get(c)) {
            let by = if trk.artist.is_empty() { String::new() } else { format!(", {}", trk.artist) };
            format!("{}: {}{by}", tr("Now playing"), trk.title)
        } else {
            return;
        };
        ongaku_voice::status(ui.painter(), "playing", Rect::from_min_size(win.left_bottom(), egui::Vec2::ZERO), &text);
    }

    fn toast_ui(&mut self, ui: &mut Ui, anchor: egui::Pos2) {
        let t = self.t;
        let Some(toast) = &self.toast else { return };
        let life = match toast.undo {
            Some(Undo::Seek(_)) => 10,
            // Long enough to read the repair and choose to look.
            Some(Undo::ShowOld(_) | Undo::Backups) => 20,
            Some(_) => 8,
            // Longer messages stay long enough to read.
            None => 4 + toast.msg.chars().count() as u64 / 20,
        };
        if toast.at.elapsed() > Duration::from_secs(life) {
            self.toast = None;
            return;
        }
        let p = ui.painter().clone();
        let label = match &toast.undo {
            Some(Undo::Seek(to)) => fill("Back to {time}", &[("time", &crate::library::clock(*to))]),
            Some(Undo::Backups) => tr("Show backups").to_string(),
            Some(Undo::ShowOld(_)) => tr("Show the old library").to_string(),
            Some(_) => tr("Undo").to_string(),
            None => String::new(),
        };
        let lg = w::line(&p, &label, w::font_sb(13.0), t.p.accent_ink, 200.0);
        let undo_w = if toast.undo.is_some() { lg.size().x + 24.0 } else { 0.0 };
        // Narrower in a small window (or at a large size), and never past its edges.
        let room = ui.ctx().content_rect().shrink(12.0);
        let g = p.layout(toast.msg.clone(), w::font(13.0), t.p.ink, (room.width() - 24.0 - undo_w).clamp(160.0, 520.0));
        let mut r = Rect::from_center_size(anchor, g.size() + vec2(24.0 + undo_w, 16.0));
        r = r.translate(vec2((room.left() - r.left()).max(0.0) + (room.right() - r.right()).min(0.0), 0.0));
        ongaku_voice::loud(&p, egui::accesskit::Role::Group, "");
        w::fill(&p, r, &t, t.c.corner_sm, t.p.surface_raised);
        w::edge(&p, r, &t, t.c.corner_sm, egui::Stroke::new(1.0, t.p.line_strong));
        w::put(&p, g, r.left() + 12.0, r.center().y);
        if toast.undo.is_some() {
            let ur = Rect::from_min_max(pos2(r.right() - undo_w, r.top()), r.max);
            let resp = ui.interact(ur, egui::Id::unique("toast-undo"), egui::Sense::click());
            w::hover_cursor(ui, &resp);
            let g = w::line(&p, &label, w::font_sb(13.0), if resp.hovered() { t.p.ink } else { t.p.accent_ink }, 200.0);
            w::put(&p, g, ur.left() + 8.0, ur.center().y);
            if resp.clicked()
                && let Some(Toast { undo: Some(u), .. }) = self.toast.take()
            {
                self.undo(u);
            }
        }
        ongaku_voice::close(&p);
        ui.ctx().request_repaint_after(Duration::from_millis(500));
    }
}

/// How long after a failed save it is tried again.
const AGAIN: Duration = Duration::from_secs(10);

/// Frame interval while music plays (visualizer, live scene). 60 fps keeps a playing window
/// near a tenth of a core; display-rate animation is a later setting.
const LIVE_FRAME: Duration = Duration::from_micros(16_600);

/// A number below `n` from the clock.
/// The queue by a new library (see `carry_queue`).
struct Carried {
    queue: Vec<usize>,
    /// Where the song that was playing is now.
    pos: Option<usize>,
    /// How many before it are still there.
    kept: usize,
    /// The player's numbers no longer fit.
    shifted: bool,
    /// Songs in it were moved, and stay by their new paths.
    followed: bool,
}

/// The same songs in the new library, each at its place; those no longer there drop out.
fn carry_queue(queue: &[usize], qpos: Option<usize>, old: &Library, new: &Library, moved: &std::collections::HashMap<PathBuf, PathBuf>) -> Carried {
    let mut c = Carried { queue: Vec::with_capacity(queue.len()), pos: None, kept: 0, shifted: false, followed: false };
    let before = qpos.unwrap_or(0);
    for (k, t) in queue.iter().enumerate().filter_map(|(k, &i)| Some((k, old.tracks.get(i)?))) {
        let to = moved.get(&t.path);
        let Some(n) = to.and_then(|p| new.find(p)).or_else(|| new.find(&t.path)) else { continue };
        c.followed |= to.is_some();
        if qpos == Some(k) {
            c.pos = Some(c.queue.len());
        }
        c.kept += (k < before) as usize;
        c.queue.push(n);
    }
    // Songs gone from before the one playing: the player's numbers would no longer be these.
    c.shifted = qpos.is_some() && (c.pos != qpos || c.kept != before);
    c
}

pub(crate) fn random(n: usize) -> usize {
    let x = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as u64 ^ d.as_secs()).unwrap_or(7);
    (x.wrapping_mul(0x9E3779B97F4A7C15) >> 33) as usize % n.max(1)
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
    /// Runs before every frame, and by itself while the window is minimized: music, books, the
    /// sleep timer, hotkeys and saving go on. Input read here may be an old frame's.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
        self.outside_keys(ctx);
        self.updates_poll(ctx);
        self.ended_badly_notice();
        self.listen_tick();
        // There may be no UI frames between minimizing and closing. Kept so the size and place
        // from before stay, never to reopen minimized: Ongaku is only ever started by hand, and
        // then it opens restored (or maximized, if it was before it was minimized).
        #[cfg(windows)]
        if !self.testing && self.mini.is_none() && self.hwnd != 0 {
            use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::IsIconic};
            let down = unsafe { IsIconic(HWND(self.hwnd as _)) }.as_bool();
            if down != self.settings.window.minimized {
                self.settings.window.minimized = down;
                self.save_settings();
            }
        }
        self.write_settings(false);
        self.save_waiting();
        self.backup_when_due();
        self.note_going();
        if self.status.state == State::Playing || self.scanning.is_some() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let started = Instant::now();
        let ctx = ui.ctx().clone();
        const FRAME_MARKS: [&str; 4] = ["frame 1: App::ui begins", "frame 2: App::ui begins", "frame 3: App::ui begins", "frame 4: App::ui begins"];
        if let Some(m) = FRAME_MARKS.get(self.perf.frames as usize) {
            crate::perf::mark(m);
        }
        if self.testing {
            crate::sampler::phase(crate::sampler::IN_UI);
        }
        if self.first_frame.is_none() {
            self.first_frame = Some(self.t0.elapsed().as_secs_f64() * 1000.0);
        }
        let dt = self.last_frame.elapsed().as_secs_f32().min(0.1);
        self.last_frame = Instant::now();
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(true)))) {
            self.os_motion = os_animations();
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        self.to_open.extend(dropped);
        self.stirred |= ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO || i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. })));
        self.keys(&ctx);
        self.lists.active = None;
        self.art.poll(&ctx);
        self.reload_themes(&ctx, false);
        self.match_windows(&ctx);
        let playing = self.status.state == State::Playing;
        let t = self.t;
        crate::motion::set(crate::motion::Feel::of(t.scene), if self.os_motion { self.settings.look.motion } else { crate::settings::Motion::Off });
        let mode = self.settings.look.scene_for(&t);
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let live = mode == crate::settings::SceneMode::Full && self.mini.is_none() && scene::has_live(&t) && crate::motion::full() && !minimized;
        // The scene keeps moving with the music paused, on every page, unless motion is turned
        // off (in Ongaku or in Windows). Minimized, nothing is drawn, so it rests.
        let ambient = live && !playing && !minimized;
        let moving = !minimized && (playing || ambient) && crate::motion::on();
        if moving {
            self.time += dt as f64;
        }
        let win = ui.max_rect();
        let deck = self.settings.deck;

        // Scene, tinted by the cover that's playing.
        let book_tint = self.book_index().map(|b| {
            let _unplaced = ongaku_problems::unplaced();
            let bk = &self.lib.books[b];
            self.art.tint(bk.key, &bk.title, &t)
        });
        let follow = self.settings.look.follow_album;
        let tint = if !follow { t.p.accent } else if let Some(c) = book_tint { c } else { match self.current() {
            Some(c) => {
                let a = self.lib.tracks[c].album_index;
                match self.lib.albums.get(a) {
                    Some(al) => self.art.tint(al.key, &al.title, &t),
                    None => t.p.accent,
                }
            }
            None => t.p.accent,
        } };
        let painter = ui.painter().clone();
        let through = live && self.settings.look.glass != crate::settings::Glass::Solid;
        scene::set_through(through.then_some((self.time, moving, deck)));
        let src = if mode == crate::settings::SceneMode::Plain {
            painter.rect_filled(win, 0.0, t.p.bg);
            GlassSource { tex: None, window: win }
        } else {
            let spec = Spec { theme: t, w: win.width().round() as u32, h: win.height().round() as u32, scale: ctx.pixels_per_point(), tint, deck: deck && self.mini.is_none() };
            self.scene.want(&ctx, spec);
            self.scene.paint(&painter, win, t.p.bg);
            if live && self.scene.shows_wanted() {
                scene::paint_live(&painter, win, &t, self.time, moving, deck);
            }
            GlassSource { tex: self.scene.glass_source(), window: win }
        };

        // With motion off the visualizer rests at its floor.
        let lively = playing && crate::motion::on();
        self.spectrum.update(&self.player, lively, dt);
        if deck && self.settings.look.strip {
            self.strip.update(&self.player, lively, dt);
        }
        self.wave.want(self.current().map(|c| self.lib.tracks[c].path.as_path()));

        let toast_at = if self.mini.is_some() { self.mini_ui(ui, win, src) } else if deck { self.deck(ui, win, src) } else { self.modern(ui, win, src) };
        self.toast_ui(ui, toast_at);
        if self.mini.is_none() {
            self.update_card(ui, win, toast_at);
        }
        self.tell_playing(ui, win);
        if let Some(s) = self.switch
            && !crate::motion::paint_switch(&ctx, &s, win)
        {
            self.switch = None;
        }

        self.selftest(&ctx);

        // Repaint only while something moves: music playing (visualizer, scene, time), bars
        // settling after a pause, the scene cross-fading, or the library loading. Minimized,
        // nothing is drawn, and `logic` ticks by itself.
        let shown = t.c.viz != crate::theme::Viz::Off && self.mini.is_none() && (!deck || self.settings.look.strip);
        if minimized {
        } else if (moving && live) || (lively && shown) {
            // With the music paused only the scene moves, so it gets by on fewer frames
            // (the pixel scenes step twelve times a second anyway).
            ctx.request_repaint_after(if playing { LIVE_FRAME } else { Duration::from_millis(if scene::stepped(&t) { 83 } else { 33 }) });
        } else if self.spectrum.settling() || (deck && self.settings.look.strip && self.strip.settling()) || self.scene.fading() || self.mini.as_ref().is_some_and(|m| m.moving()) {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if self.scanning.is_some() || !self.loaded {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else if playing && self.mini.is_none() {
            // Only the clock, the seek bar and the playing row's bars.
            ctx.request_repaint_after(Duration::from_millis(if moving { 66 } else { 250 }));
        }
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        const END_MARKS: [&str; 4] = ["frame 1: App::ui ends", "frame 2: App::ui ends", "frame 3: App::ui ends", "frame 4: App::ui ends"];
        if let Some(m) = END_MARKS.get(self.perf.frames as usize) {
            crate::perf::mark(m);
        }
        if self.testing {
            crate::sampler::phase(crate::sampler::AFTER_UI);
        }
        self.perf.frames += 1;
        self.perf.total += ms;
        self.perf.worst = self.perf.worst.max(ms);
        #[cfg(windows)]
        if self.hwnd == 0
            && let Ok(h) = raw_window_handle::HasWindowHandle::window_handle(frame)
            && let raw_window_handle::RawWindowHandle::Win32(w) = h.as_raw()
        {
            self.hwnd = w.hwnd.get();
            crate::single::set_window(self.hwnd);
            ongaku_problems::at_sign_out(self.hwnd, crate::store::last_words);
            // The window is still hidden: it shows once this first frame is drawn.
            crate::titlebar::paint(self.hwnd, self.t.p.bg);
        }
        self.window_state(&ctx);
        self.was_busy = ctx.text_edit_focused() || egui::Popup::is_any_open(&ctx);
        focus_ring(&ctx, &t);
        // The self-test keeps every frame's whole cost (it is the last frame's, as eframe reports it).
        #[cfg(windows)]
        if let Some(st) = &mut self.selftest
            && st.hwnd == 0
            && let Ok(h) = raw_window_handle::HasWindowHandle::window_handle(frame)
            && let raw_window_handle::RawWindowHandle::Win32(w) = h.as_raw()
        {
            st.hwnd = w.hwnd.get();
        }
        if self.testing
            && let Some(cpu) = frame.info().cpu_usage
        {
            let atlas = ctx.fonts(|f| f.font_image_size());
            let (textures, uploads) = {
                let tm = ctx.tex_manager();
                let tm = tm.read();
                let mut new = String::new();
                let mut seen = std::collections::HashSet::new();
                for (id, meta) in tm.allocated() {
                    seen.insert(*id);
                    if !self.perf.seen.contains(id) {
                        new += &format!(" {} {}×{};", meta.name, meta.size[0], meta.size[1]);
                    }
                }
                self.perf.seen = seen;
                (tm.num_allocated(), if new.is_empty() { new } else { format!(", new textures:{new}") })
            };
            let shot = if self.perf.shot_frames > 0 {
                self.perf.shot_frames -= 1;
                " [screenshot]"
            } else {
                ""
            };
            let pre = self.perf.hook.map_or(0.0, |h| started.saturating_duration_since(h).as_secs_f64() * 1000.0);
            let label = format!("{:?} in {}{}, font atlas {}×{}, {textures} textures{shot}, {pre:.1} ms before App::ui{uploads}", self.view, self.t.id, if self.settings.deck { ", Deck" } else { "" }, atlas[0], atlas[1]);
            self.perf.record(cpu * 1000.0, (label, ms));
            if self.perf.causes_on {
                for c in ctx.repaint_causes() {
                    *self.perf.causes.entry(c.to_string()).or_default() += 1;
                }
            }
            if self.perf.frames.is_multiple_of(30) {
                self.perf.sample_memory();
            }
        }
    }

    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        let [r, g, b, _] = self.t.p.bg.to_srgba_unmultiplied();
        [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, _raw: &mut egui::RawInput) {
        if self.testing {
            self.perf.hook = Some(Instant::now());
            crate::sampler::phase(crate::sampler::BEFORE_UI);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // The window's last size and place are in the settings, changed or not.
        self.save_settings();
        crate::single::close();
        let arrived = self.arrived.left(&self.inbox);
        self.save_all();
        if !self.testing {
            crate::single::pass_on(arrived);
        }
    }
}

/// A ring around the button reached with Tab.
fn focus_ring(ctx: &egui::Context, t: &Theme) {
    let Some(id) = ctx.memory(|m| m.focused()).filter(|_| !ctx.text_edit_focused()) else { return };
    let Some(r) = ctx.read_response(id) else { return };
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("focus-ring"))).with_clip_rect(r.interact_rect.expand(4.0));
    p.rect_stroke(r.rect, t.c.corner_sm, egui::Stroke::new(2.0, t.p.focus), egui::StrokeKind::Outside);
}

/// Pixels per point of the main screen, which is how winit reads a starting place.
pub(crate) fn system_scale() -> f32 {
    unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() as f32 / 96.0 }.max(0.5)
}

fn fit_reopened(p: [f32; 2], size: [f32; 2], area: [f32; 4], dpi: f32, primary: f32) -> ([f32; 2], [f32; 2]) {
    let (mut pos, mut inner) = (p, size);
    for axis in 0..2 {
        let frame = [20.0, 52.0][axis];
        let room = (area[axis + 2] - area[axis]) / dpi;
        inner[axis] = inner[axis].max([960., 640.][axis]).min((room - frame).floor().max(1.));
        let last = (area[axis + 2] - (inner[axis] + frame) * dpi).max(area[axis]);
        pos[axis] = (p[axis] * primary).clamp(area[axis], last) / primary;
    }
    (pos, inner)
}

#[test]
fn fit_reopened_after_display_change() {
    let old: crate::settings::WindowState = serde_json::from_str(r#"{"maximized":true}"#).unwrap();
    assert!(!old.minimized && old.maximized && old.remember);
    assert_eq!(fit_reopened([6000., -1400.], [4000., 2500.], [0., 0., 1920., 1080.], 1.5, 1.5),
        ([0., 0.], [1260., 668.]));
    assert_eq!(fit_reopened([-1200., 10.], [1., 1.], [-1920., 0., 0., 1080.], 1., 1.5),
        ([-1200., 10.], [960., 640.]));
}

pub fn reopen(pos: Option<[f32; 2]>, size: [f32; 2]) -> (Option<[f32; 2]>, [f32; 2]) {
    use windows::Win32::{Foundation::POINT, Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint, MONITORINFO, GetMonitorInfoW},
        UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI}};
    let s = system_scale();
    let p = pos.unwrap_or_default();
    let pt = POINT { x: (p[0] * s) as i32 + 80, y: (p[1] * s) as i32 + 12 };
    let monitor = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY) };
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return (None, [960., 640.]);
    }
    let r = info.rcWork;
    let (mut x, mut y) = (0, 0);
    let dpi = if unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) }.is_ok() && x > 0 { x as f32 / 96. } else { s };
    let (p, size) = fit_reopened(p, size, [r.left as f32, r.top as f32, r.right as f32, r.bottom as f32], dpi, s);
    (pos.map(|_| p), size)
}

/// Windows' "Animation effects" (Settings › Accessibility › Visual effects).
#[cfg(windows)]
fn os_animations() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
    let mut on = windows::core::BOOL(1);
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut std::ffi::c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }.map_or(true, |_| on.as_bool())
}

#[cfg(not(windows))]
fn os_animations() -> bool {
    true
}

// ---------- self-test ----------

/// ONGAKU_FIT: which texts on this page are cut short, run over their place or lie over one another.
fn fit_report(ctx: &egui::Context, page: &str) -> String {
    fn texts(shape: &egui::Shape, clip: egui::Rect, out: &mut Vec<(egui::Rect, egui::Rect, String, bool)>) {
        match shape {
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, clip, out)),
            egui::Shape::Text(t) if t.opacity_factor > 0.05 && !t.galley.text().trim().is_empty() => {
                let r = t.galley.rect.translate(t.pos.to_vec2());
                if clip.intersects(r) {
                    out.push((r, clip, t.galley.text().replace('\n', " / "), t.galley.elided));
                }
            }
            _ => {}
        }
    }
    let mut log = String::new();
    for layer in ctx.memory(|m| m.layer_ids().collect::<Vec<_>>()) {
        let mut found = Vec::new();
        ctx.graphics(|g| {
            for s in g.get(layer).into_iter().flat_map(|l| l.all_entries()) {
                texts(&s.shape, s.clip_rect, &mut found);
            }
        });
        for (i, (r, clip, text, cut)) in found.iter().enumerate() {
            if *cut {
                log += &format!("fit {page} cut: {text}\n");
            }
            if r.right() > clip.right() + 1.0 || r.left() < clip.left() - 1.0 {
                log += &format!("fit {page} out: {text}\n");
            }
            for (other, _, more, _) in &found[i + 1..] {
                let both = r.shrink(2.0).intersect(other.shrink(2.0));
                if both.width() > 1.0 && both.height() > 1.0 && text != more {
                    log += &format!("fit {page} over: {text} | {more}\n");
                }
            }
        }
    }
    log
}

/// Brings the window back from minimized after `wait`, from another thread.
#[cfg(windows)]
fn restore_after(hwnd: isize, wait: Duration) {
    std::thread::spawn(move || {
        std::thread::sleep(wait);
        use windows::Win32::UI::WindowsAndMessaging::{SW_RESTORE, ShowWindow};
        let _ = unsafe { ShowWindow(windows::Win32::Foundation::HWND(hwnd as *mut std::ffi::c_void), SW_RESTORE) };
    });
}

#[cfg(not(windows))]
fn restore_after(_hwnd: isize, _wait: Duration) {}

/// "Library: 3 songs added and 1 song removed": what a watched folder's change did.
fn watch_note(added: usize, removed: usize, updated: usize) -> String {
    let mut parts: Vec<String> = Vec::new();
    if added > 0 {
        parts.push(count("{n} songs added", added as u64, &[]));
    }
    if removed > 0 {
        parts.push(count("{n} songs removed", removed as u64, &[]));
    }
    if updated > 0 {
        parts.push(count("{n} songs updated", updated as u64, &[]));
    }
    fill("Library: {what}", &[("what", &ongaku_words::list(&parts))])
}

impl App {
    /// Plays the demo books through the real engine: a jump across files, 2× speed, a bookmark,
    /// the sleep timer's fade, and a book running to its end. True when done.
    fn book_checks(&mut self, st: &mut SelfTest) -> bool {
        let find = |s: &App, prefix: &str| s.lib.books.iter().position(|b| b.title.starts_with(prefix));
        let (Some(rain), Some(lan)) = (find(self, "A Short"), find(self, "Lanterns")) else { return true };
        let (k, at, noted) = st.check.unwrap_or((0, Instant::now(), 0.0));
        let waited = at.elapsed().as_secs_f64();
        let now = Instant::now();
        let target = self.lib.books[rain].files.get(5).map_or(0.0, |f| f.start) + 2.0;
        match k {
            0 => {
                self.play_book(rain, Some(0.0), true);
                st.check = Some((1, now, 0.0));
            }
            1 if waited > 1.0 => {
                self.book_seek(rain, target, true);
                let back = matches!(self.toast, Some(Toast { undo: Some(Undo::Seek(_)), .. }));
                st.log += &format!("book check: far jump offers the way back: {back}\n");
                st.check = Some((2, now, 0.0));
            }
            2 if waited > 1.0 => {
                let pos = self.book_pos();
                st.log += &format!("book check: jump across files: file {:?}, at {pos:.2} s (wanted {:.2} to {:.2})\n", self.status.track, target, target + 1.2);
                self.set_book_speed(rain, 2.0);
                st.check = Some((3, now, pos));
            }
            3 if waited > 3.0 => {
                let moved = self.book_pos() - noted;
                st.log += &format!("book check: 2x speed: {moved:.2} s of book in {waited:.2} s ({:.2}x)\n", moved / waited);
                let before = self.bookmarks.len();
                self.add_bookmark();
                st.log += &format!("book check: B adds a bookmark: {}\n", self.bookmarks.len() == before + 1);
                self.set_book_speed(rain, 1.0);
                // A volume too low to hear, so the fade has something to fade.
                self.settings.volume = 0.01;
                self.sleep_in(3.0);
                st.check = Some((4, now, 0.0));
            }
            4 if waited > 2.5 && noted == 0.0 => {
                let faded = self.player.volume() < self.settings.volume;
                st.check = Some((4, at, if faded { 1.0 } else { -1.0 }));
            }
            4 if waited > 4.0 => {
                st.log += &format!(
                    "book check: sleep timer fades ({}) and pauses: {:?}, volume back to {:.2}\n",
                    noted > 0.0,
                    self.status.state,
                    self.player.volume()
                );
                self.settings.volume = 0.0;
                self.player.set_volume(0.0);
                let end = self.lib.books[lan].duration - 1.5;
                self.play_book(lan, Some(end), true);
                st.check = Some((5, now, 0.0));
            }
            5 if self.book_state(lan).finished || waited > 8.0 => {
                st.log += &format!("book check: a book that ends is finished: {} after {waited:.1} s\n", self.book_state(lan).finished);
                st.check = Some((6, now, 0.0));
                return true;
            }
            6.. => return true,
            _ => {}
        }
        false
    }

    /// Copies a song into the demo library while the app runs, then removes it: each should
    /// show up in the library by itself. True when done.
    fn watch_checks(&mut self, st: &mut SelfTest) -> bool {
        let Some(root) = self.lib.roots.iter().find(|r| r.as_os_str() != crate::library::FAKE_ROOT && r.is_dir()).cloned() else { return true };
        let Some(src) = self.lib.tracks.iter().find(|t| t.path.starts_with(&root)).map(|t| t.path.clone()) else { return true };
        let copy = root.join(format!("Watch check.{}", src.extension().and_then(|e| e.to_str()).unwrap_or("flac")));
        let (k, at) = st.watch.unwrap_or((0, Instant::now()));
        let waited = at.elapsed().as_secs_f64();
        match k {
            0 => {
                if std::fs::copy(&src, &copy).is_err() {
                    st.log += "watch check: couldn't copy a song in
";
                    st.watch = Some((3, Instant::now()));
                    return true;
                }
                st.watch = Some((1, Instant::now()));
            }
            1 if self.lib.find(&copy).is_some() || waited > 12.0 => {
                st.log += &format!("watch check: a new file shows up: {} after {waited:.1} s
", self.lib.find(&copy).is_some());
                let _ = std::fs::remove_file(&copy);
                st.watch = Some((2, Instant::now()));
            }
            2 if self.lib.find(&copy).is_none() || waited > 12.0 => {
                st.log += &format!("watch check: a removed file goes: {} after {waited:.1} s
", self.lib.find(&copy).is_none());
                st.watch = Some((3, Instant::now()));
                return true;
            }
            3.. => return true,
            _ => {}
        }
        false
    }

    /// In the mini player: the taskbar buttons are there, and see-through makes the window
    /// itself see-through (read back from Windows), then solid again. True when done.
    fn mini_checks(&mut self, st: &mut SelfTest) -> bool {
        let (k, at) = st.mini_check.unwrap_or((0, Instant::now()));
        let waited = at.elapsed().as_secs_f64();
        match k {
            0 => {
                st.log += &format!("mini check: taskbar buttons added: {}
", self.thumbs.is_some());
                if self.mini.is_none() {
                    st.log += "mini check: not in the mini player
";
                    return true;
                }
                self.settings.mini.opacity = 55;
                st.mini_check = Some((1, Instant::now()));
            }
            1 if waited > 1.5 => {
                let a = mini::alpha_now(self.hwnd);
                st.log += &format!("mini check: see-through at 45%: window alpha {a} of 255 (140 unless the pointer is on it)
");
                self.settings.mini.opacity = 100;
                st.mini_check = Some((2, Instant::now()));
            }
            2 if waited > 1.0 => {
                st.log += &format!("mini check: see-through off: window alpha {}
", mini::alpha_now(self.hwnd));
                st.mini_check = Some((3, Instant::now()));
                return true;
            }
            3.. => return true,
            _ => {}
        }
        false
    }

    /// An invented AIMP playlist: three demo songs, one copied outside the library and one that
    /// is gone. Imported twice; the second time changes nothing. True when done.
    fn import_checks(&mut self, st: &mut SelfTest) -> bool {
        if st.log.contains("import check:") {
            return true;
        }
        let songs: Vec<PathBuf> = self.lib.tracks.iter().filter(|t| t.path.as_os_str() != crate::library::FAKE_ROOT).take(3).map(|t| t.path.clone()).collect();
        let pls = st.dir.join("aimp").join("PLS");
        let elsewhere = st.dir.join("elsewhere").join("Night Freight");
        let _ = std::fs::create_dir_all(&pls);
        let _ = std::fs::create_dir_all(&elsewhere);
        let Some(first) = songs.first() else { return true };
        let outside = elsewhere.join(first.file_name().unwrap_or_default());
        let _ = std::fs::copy(first, &outside);
        let mut text = String::from("#-----SUMMARY-----#
Name=Rainy evening

#-----CONTENT-----#
-Group
");
        for p in songs.iter().chain([&outside, &st.dir.join("gone.flac")]) {
            text += &format!("{}|Title|Artist|||||||||320|2|44100|200000|1000|0|1|0||||0||FLAC||
", p.display());
        }
        let mut bytes = vec![0xFF, 0xFE];
        for u in text.encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        let _ = std::fs::write(pls.join("Rainy evening.aimppl4"), bytes);
        let found = crate::import::aimp_playlists(&pls);
        let mut a = self.import_playlists(found.clone(), "AIMP");
        a.look(true);
        let b = self.import_playlists(found, "AIMP");
        let n = self.playlists.iter().filter(|p| p.name == "Rainy evening").count();
        st.log += &format!(
            "import check: first {} added, {} songs, {} outside in {} folder(s), {} gone; again {} added, {} same; playlists named so: {n}
",
            a.added, a.songs, a.outside, a.folders.len(), a.gone, b.added, b.same
        );
        true
    }

    /// Places, speeds and bookmarks for the demo books (in the self-test's own store), and a
    /// check of each book's chapters.
    fn selftest_books(&mut self) -> String {
        let mut log = String::new();
        let now = books::now_secs();
        for b in 0..self.lib.books.len() {
            let (title, files, chapters, dur) = {
                let bk = &self.lib.books[b];
                (bk.title.to_string(), bk.files.len(), bk.chapters.len(), bk.duration)
            };
            log += &format!("book: {title}: {files} files, {chapters} chapters, {}\n", crate::library::clock(dur));
            let starts: Vec<f64> = self.lib.books[b].chapters.iter().map(|c| c.start).collect();
            let ch = |k: usize| starts.get(k).copied().unwrap_or(0.0);
            if title.starts_with("The Cart") {
                let at = ch(6) + 9.0;
                self.put_state(b, |s| {
                    s.position = at;
                    s.speed = 1.25;
                    s.last = now;
                });
                let id = self.lib.books[b].id.clone();
                for (time, note, ago) in [(ch(6) + 4.0, "The map is read aloud before the river takes it.", 86_400), (ch(3) + 2.0, "", 3 * 86_400), (ch(1) + 7.0, "Ink, tide and the second survey: come back to this.", 9 * 86_400)] {
                    self.restore_bookmark(Bookmark { id: 0, book: id.clone(), time, note: note.into(), at: now - ago });
                }
            } else if title.starts_with("Salt") {
                let at = ch(4) + 3.0;
                self.put_state(b, |s| {
                    s.position = at;
                    s.last = now - 86_400;
                });
                let id = self.lib.books[b].id.clone();
                self.restore_bookmark(Bookmark { id: 0, book: id, time: ch(2) + 5.0, note: "Night shift, the first message.".into(), at: now - 2 * 86_400 });
            } else if title.starts_with("Lanterns") {
                self.put_state(b, |s| {
                    s.finished = true;
                    s.last = now - 20 * 86_400;
                });
            }
        }
        // Bookmarks restored with id 0 were stored as new: read them back with their ids.
        if let Some(s) = &self.store {
            self.bookmarks = s.bookmarks().unwrap_or_default();
        }
        log
    }

    /// `ONGAKU_SELFTEST=<dir>`: screenshots every theme on an album page, then every view and the
    /// Deck in three themes, with timings; `ONGAKU_SELFTEST_SOAK=<s>` adds a playing and a paused
    /// phase; `ONGAKU_SELFTEST_THEMES=1` takes the main pages in every theme instead, and
    /// `ONGAKU_LOOK=<json>` sets the look they're taken in. The library store lives in `<dir>/data` so a run never touches yours.
    fn selftest(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.selftest.take() else { return };
        st.frames += 1;
        // When the last step changed things, for the shots timed by the clock.
        let clock = egui::Id::unique("selftest-changed");
        let now = ctx.input(|i| i.time);
        if st.frames == 1 {
            ctx.data_mut(|d| d.insert_temp(clock, now));
        }
        let since = now - ctx.data(|d| d.get_temp::<f64>(clock)).unwrap_or(now);
        let n = theme::THEME_COUNT;
        let ready = self.loaded && self.scanning.is_none() && self.scene.settled();
        if !st.started && ready && !self.lib.albums.is_empty() {
            st.started = true;
            crate::perf::mark("library and scene ready");
            // A liked song or two and a playlist, so those views have something in them.
            let some: Vec<usize> = (0..self.lib.tracks.len()).step_by(3).take(6).collect();
            for &i in &some[..2] {
                let p = self.lib.tracks[i].path.clone();
                self.toggle_like(&p);
            }
            let id = self.new_playlist(&some);
            if let Some(p) = self.playlists.iter_mut().find(|p| p.id == id) {
                p.name = "Late drive".into();
            }
            // And a smart one, which fills up once the stats shot invents some plays.
            let (name, rules) = crate::smart::presets().remove(0);
            let mut rules = rules;
            rules.rules.push(crate::smart::Rule { field: crate::smart::Field::Added, op: crate::smart::Op::InLast, value: "365".into() });
            self.push_playlist(Playlist { name: name.into(), rules: Some(rules), ..Default::default() });
            // A real album (ONGAKU_FAKE adds invented ones that can't play).
            // ONGAKU_TEST_ALBUM picks it by its title.
            let want = std::env::var("ONGAKU_TEST_ALBUM").unwrap_or_default();
            let real = self.lib.albums.iter().position(|a| a.title.starts_with(&want) && self.lib.tracks[a.tracks[0]].path.exists()).unwrap_or(0);
            self.view = View::Album(real);
            let list = self.lib.albums[real].tracks.clone();
            self.play_list(list, 0);
            let q = self.lib.index.search("la");
            st.log += &format!(
                "library: {} tracks, {} albums, {} artists, {} folders, built in {:.1} ms\nsearch \"la\": {} songs, {} albums, {} artists in {:.2} ms\n",
                self.lib.tracks.len(),
                self.lib.albums.len(),
                self.lib.artists.len(),
                self.lib.folders.len(),
                self.lib.build_ms,
                q.songs.len(),
                q.albums.len(),
                q.artists.len(),
                q.ms
            );
            for query in ["a", "night", "hana kurose", "zzzz"] {
                let h = self.lib.index.search(query);
                st.log += &format!("search \"{query}\": {} songs in {:.2} ms\n", h.songs.len(), h.ms);
            }
            st.log += &self.selftest_books();
            let (ws, private) = crate::perf::memory();
            st.log += &format!("memory with the library loaded: {:.0} MB working set, {:.0} MB private\n", mb(ws), mb(private));
        }
        // Steps: one shot per theme on the album page, then views, then the Deck.
        let find = |s: &App, prefix: &str| s.lib.books.iter().position(|b| b.title.starts_with(prefix));
        let salt = find(self, "Salt").unwrap_or(0);
        let smart = self.playlists.iter().find(|p| p.rules.is_some()).map_or(0, |p| p.id);
        // ONGAKU_SELFTEST_THEMES: the main pages, both layouts and the mini player in every theme.
        let every = std::env::var_os("ONGAKU_SELFTEST_THEMES").is_some();
        let pages = [("all-albums", View::Albums, false), ("all-shelf", View::Shelf, false), ("all-themes", View::Themes, false), ("all-settings", View::Settings, false), ("all-deck", View::Songs, true), ("all-mini", View::Songs, false)];
        let each = || pages.iter().flat_map(|&(name, v, deck)| (0..n).map(move |i| (name, v, deck, Some(i)))).collect::<Vec<_>>();
        let views: Vec<(&str, View, bool, Option<usize>)> = if every { each() } else { vec![
            ("songs", View::Songs, false, None),
            ("albums", View::Albums, false, None),
            ("artists", View::Artists, false, Some(11)),
            ("artist", View::Artist(0), false, None),
            ("folders", View::Folders(None), false, None),
            ("playlists", View::Playlists, false, Some(3)),
            ("playlist", View::Playlist(self.playlists.first().map_or(0, |p| p.id)), false, None),
            ("search", View::Search, false, None),
            ("themes", View::Themes, false, Some(0)),
            ("deck-synthwave", View::Songs, true, Some(7)),
            ("deck-netrunner", View::Songs, true, Some(6)),
            ("deck-studio", View::Songs, true, Some(0)),
            // The Lyrics tab, following invented timed lyrics written beside the album's songs.
            ("deck-lyrics", View::Songs, true, Some(7)),
            // The Lyrics page, from the .lrc files the Deck's shot wrote.
            ("lyrics", View::Lyrics, false, Some(1)),
            ("shelf", View::Shelf, false, Some(0)),
            ("book-liner", View::Book(salt), false, Some(1)),
            ("bookmarks", View::Bookmarks, false, Some(6)),
            ("deck-book", View::Shelf, true, Some(5)),
            // Motion, caught a few frames in: a page arriving in Studio, Netrunner's glitch,
            // Synthwave's scan, and a theme revealed from the middle.
            ("mid-albums", View::Albums, false, Some(0)),
            ("mid-songs", View::Songs, false, Some(6)),
            ("mid-liked", View::Liked, false, Some(7)),
            ("mid-switch", View::Albums, false, Some(1)),
            ("stats", View::Stats, false, Some(8)),
            ("stats-end", View::Stats, false, Some(10)),
            // Wrapped for this year (the history the stats shot made): the opening, the song of
            // the year, the personality, the audiobooks and the card at the end.
            ("wrapped", View::Wrapped(0), false, Some(9)),
            ("wrapped-song", View::Wrapped(0), false, Some(2)),
            ("wrapped-persona", View::Wrapped(0), false, Some(11)),
            ("wrapped-books", View::Wrapped(0), false, Some(5)),
            ("wrapped-end", View::Wrapped(0), false, Some(0)),
            // A smart playlist (its plays come from the stats shot), and its rules open.
            ("smart", View::Playlist(smart), false, Some(0)),
            ("smart-edit", View::Playlist(smart), false, Some(6)),
            // Settings, after a look of the listener's own: another accent, solid glass, LED
            // meters, compact rows.
            ("look", View::Songs, false, Some(0)),
            ("settings-look", View::Settings, false, Some(0)),
            ("settings-playback", View::Settings, false, Some(0)),
            ("settings-eq", View::Settings, false, Some(6)),
            ("settings-books", View::Settings, false, Some(1)),
            ("settings-keys", View::Settings, false, Some(7)),
            // Folders, start-up and the Default apps button.
            ("settings-library", View::Settings, false, Some(0)),
            // The backups in it, with made-up ones beside the self-test's library, and the question.
            ("settings-backups", View::Settings, false, Some(0)),
            ("settings-backups-ask", View::Settings, false, Some(1)),
            // Updates, with a made-up newer release in place of GitHub's answer.
            ("settings-updates", View::Settings, false, Some(3)),
            ("settings-problems", View::Settings, false, Some(4)),
            // The card that offers it, over the songs.
            ("update-card", View::Songs, false, Some(4)),
            ("mini", View::Songs, false, Some(0)),
        ] };
        // ONGAKU_SELFTEST_ONLY=settings-library,mini: just these.
        let mut views = views;
        if let Ok(only) = std::env::var("ONGAKU_SELFTEST_ONLY") {
            views.retain(|v| only.split(',').any(|o| o == v.0));
            st.step = st.step.max(n);
        }
        let total = n + views.len();
        let shots_done = st.shots.load(std::sync::atomic::Ordering::Relaxed);
        // Mid-motion shots are taken a few frames after the change instead of once it settles.
        let mid = if st.step >= n && st.step < total { views[st.step - n].0 } else { "" };
        let wait = if mid.starts_with("mid-") { if since > 0.15 { 2 } else { usize::MAX } } else if since > 0.9 { 45 } else { usize::MAX };
        // The theme reveal is shot while the new scene is still coming in.
        let ready = ready || (mid == "mid-switch" && self.loaded);
        if st.started && st.step < total && ready && self.stats_job.is_none() && self.wrapped_job.is_none() && self.wrapped_goto.is_none() && self.wrapped_shown.is_none_or(|s| s.elapsed().as_secs_f32() > 1.4) && st.frames > wait && shots_done == st.asked {
            let name = if st.step < n {
                if self.t.index != st.step {
                    self.set_theme(ctx, st.step);
                    st.frames = 0;
                    self.selftest = Some(st);
                    // Don't rely on playback to wake the next frame: it may have stopped.
                    ctx.request_repaint();
                    return;
                }
                format!("theme-{}.png", self.t.id)
            } else {
                let (name, v, deck, th) = views[st.step - n];
                let want_search = if v == View::Search { "la" } else { "" };
                let section = match name {
                    "settings-playback" => 1,
                    "settings-eq" => 2,
                    "settings-books" => 3,
                    "settings-keys" => 4,
                    "settings-library" | "settings-backups" | "settings-backups-ask" => 5,
                    "settings-updates" => 6,
                    "settings-problems" => 7,
                    _ => 0,
                };
                let look = name == "look" && self.settings.look.accent.is_none();
                let mini = name.ends_with("mini") != self.mini.is_some();
                if self.view != v || self.settings.deck != deck || th.is_some_and(|i| self.t.index != i) || self.search != want_search || (v == View::Settings && self.prefs.section != section) || look || mini {
                    // A page caught arriving: its theme first, and the page once the scene settles.
                    if let Some(i) = th.filter(|&i| name.starts_with("mid-") && name != "mid-switch" && self.t.index != i) {
                        self.set_theme(ctx, i);
                        st.frames = 0;
                        self.selftest = Some(st);
                        ctx.request_repaint();
                        return;
                    }
                    if look {
                        let l = &mut self.settings.look;
                        l.accent = Some("#6c8cff".into());
                        l.glass = crate::settings::Glass::Solid;
                        l.visualizer = crate::settings::VizPick::Segments;
                        l.compact = true;
                        self.restyle(ctx);
                    }
                    if name != "settings-playback" {
                        self.settings.volume = 0.0;
                    } else {
                        // Shows the boost past 100% on the slider; the player itself stays silent.
                        let p = &mut self.settings.playback;
                        (p.boost, p.crossfade) = (true, 6.0);
                        self.settings.volume = 1.15;
                    }
                    if name == "settings-eq" {
                        self.settings.playback.eq = true;
                        self.settings.playback.bands = [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 1.0, 2.5, 3.0];
                        self.player.set_dsp(self.settings.dsp());
                    }
                    if mini {
                        self.toggle_mini(ctx);
                    }
                    if name == "stats"
                        && let Some(s) = &self.store
                    {
                        let songs: Vec<PathBuf> = self.lib.tracks.iter().take(40).map(|t| t.path.clone()).collect();
                        let book = self.lib.books.first().and_then(|b| b.files.first()).map(|f| f.path.clone());
                        let _ = s.seed_demo_listens(&songs, book.as_deref());
                        self.stats_view = None;
                        for (path, n, last) in s.plays().unwrap_or_default() {
                            if let Some(i) = self.lib.find(&path) {
                                (self.lib.tracks[i].plays, self.lib.tracks[i].last) = (n, last);
                            }
                        }
                        self.smart_gen += 1;
                    }
                    if name == "stats-end" {
                        self.stats_scroll = Some(f32::MAX);
                    }
                    self.smart_edit = (name == "smart-edit").then_some(smart);
                    if name.starts_with("settings-backups") {
                        if let Some(s) = &self.store {
                            s.seed_demo_backups(&crate::store::data_dir());
                        }
                        self.show_backups();
                        self.prefs.backups.ask_first = name.ends_with("ask");
                    }
                    if name == "settings-updates" || name == "update-card" {
                        self.fake_update();
                    }
                    self.updates.card = (name == "update-card").then(Instant::now);
                    if name == "deck-lyrics" {
                        self.tab = Tab::Lyrics;
                        const WORDS: [&str; 9] = [
                            "Lanterns drifting on the water",
                            "every light a word unspoken",
                            "",
                            "Hold the hour, hold it closer",
                            "paper moons above the harbour",
                            "Call me home before the morning",
                            "call me home",
                            "",
                            "Lanterns drifting, lanterns drifting",
                        ];
                        for &i in &self.queue {
                            let path = &self.lib.tracks[i].path;
                            let lrc = path.with_extension("lrc");
                            let step = self.lib.tracks[i].duration / (WORDS.len() as f64 + 1.0);
                            let text: String = WORDS.iter().enumerate().map(|(k, w)| format!("[00:{:05.2}]{w}\n", 0.3 + k as f64 * step)).collect();
                            if !lrc.exists() {
                                let _ = std::fs::write(&lrc, text);
                            }
                        }
                    } else if self.tab == Tab::Lyrics {
                        self.tab = Tab::Queue;
                    }
                    if let Some(which) = name.strip_prefix("wrapped") {
                        self.wrapped_goto = Some(match which {
                            "" => "intro",
                            "-song" => "song",
                            "-persona" => "persona",
                            "-books" => "books",
                            _ => "last",
                        });
                    }
                    self.prefs.section = section;
                    // The book views: a book playing at 1.25×, with its chapters and bookmarks.
                    if name == "shelf"
                        && self.book.is_none()
                        && let Some(b) = find(self, "The Cart")
                    {
                        self.play_book(b, None, true);
                    }
                    self.view = v;
                    self.settings.deck = deck;
                    self.search = want_search.into();
                    let old = self.t;
                    if let Some(i) = th {
                        self.set_theme(ctx, i);
                        if name == "mid-switch" {
                            let start = ctx.input(|i| i.time);
                            self.switch = Some(crate::motion::Switch { old: old.p.bg, glow: old.c.glow.unwrap_or(old.p.accent), at: ctx.content_rect().center(), start });
                        }
                    } else if self.t.index != 0 && st.step == n {
                        self.set_theme(ctx, 0);
                    }
                    st.frames = 0;
                    self.selftest = Some(st);
                    // Don't rely on playback to wake the next frame: it may have stopped.
                    ctx.request_repaint();
                    return;
                }
                if every { format!("{name}-{}.png", self.t.id) } else { format!("view-{name}.png") }
            };
            st.log += &format!("{name}: scene rendered in {:.1} ms\n", self.scene.last_render_ms);
            if std::env::var_os("ONGAKU_FIT").is_some() {
                st.log += &fit_report(ctx, &name);
            }
            let (dir, shots) = (st.dir.clone(), st.shots.clone());
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                let (dir, name, shots) = (dir.clone(), name.clone(), shots.clone());
                std::thread::spawn(move || {
                    let [wd, ht] = img.size;
                    let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                    if let Some(buf) = image::RgbaImage::from_raw(wd as u32, ht as u32, rgba) {
                        let _ = buf.save(dir.join(&name));
                    }
                    shots.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                });
            })));
            st.asked += 1;
            st.step += 1;
            self.perf.shot_frames = 2;
            st.frames = 0;
        }
        let soak_secs: f64 = std::env::var("ONGAKU_SELFTEST_SOAK").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        if st.step >= total && shots_done == st.asked && soak_secs > 0.0 {
            match st.soak {
                None => {
                    self.view = View::Album(0);
                    self.settings.deck = false;
                    self.set_theme(ctx, 6);
                    self.player.play();
                    st.log += &format!("soak: playing from {:.1} s\n", self.t0.elapsed().as_secs_f64());
                    crate::sampler::stop();
                    st.soak = Some((0, Instant::now(), self.perf.frames));
                    st.soak_cpu = crate::perf::cpu_seconds();
                }
                Some((phase, at, f0)) if phase < 3 && at.elapsed().as_secs_f64() > soak_secs => {
                    let secs = at.elapsed().as_secs_f64();
                    let fps = (self.perf.frames - f0) as f64 / secs;
                    let cpu = 100.0 * (crate::perf::cpu_seconds() - st.soak_cpu) / secs;
                    let what = ["playing", "paused", "playing, minimized"][phase];
                    st.log += &format!("soak: {fps:.1} frames/s and {cpu:.1}% of one core while {what}\n");
                    match phase {
                        0 => self.player.pause(),
                        1 => {
                            self.player.play();
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                            restore_after(st.hwnd, Duration::from_secs_f64(soak_secs + 0.5));
                        }
                        _ => {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                            self.player.pause();
                        }
                    }
                    st.soak = Some((phase + 1, Instant::now(), self.perf.frames));
                    self.perf.causes_on = phase == 0;
                    st.soak_cpu = crate::perf::cpu_seconds();
                    let _ = std::fs::write(st.dir.join("selftest.txt"), &st.log);
                }
                _ => {}
            }
            if st.soak.is_some_and(|s| s.0 < 3) {
                self.selftest = Some(st);
                // A tick to end each phase on time, even minimized (the app's own minimized tick).
                ctx.request_repaint_after(Duration::from_secs(1));
                return;
            }
        }
        if st.step >= total && shots_done == st.asked && !st.finished && !(self.book_checks(&mut st) && self.watch_checks(&mut st) && self.mini_checks(&mut st) && self.import_checks(&mut st)) {
            self.selftest = Some(st);
            ctx.request_repaint();
            return;
        }
        if st.step >= total && shots_done == st.asked && !st.finished {
            st.finished = true;
            crate::perf::mark("self-test done");
            let avg = self.perf.total / self.perf.frames.max(1) as f64;
            st.log += &format!(
                "first frame {:.0} ms after launch\nframes {}: average {:.2} ms, worst {:.2} ms of UI work\n",
                self.first_frame.unwrap_or(0.0),
                self.perf.frames,
                avg,
                self.perf.worst
            );
            st.log += &self.perf.summary();
            st.log += &crate::perf::timeline();
            st.log += &crate::sampler::report();
            let (ws, private) = crate::perf::memory();
            st.log += &format!(
                "memory: {:.0} MB working set, {:.0} MB private now; peak {:.0} MB working set, {:.0} MB private\n",
                mb(ws),
                mb(private),
                mb(self.perf.peak.0),
                mb(self.perf.peak.1)
            );
            let _ = std::fs::write(st.dir.join("selftest.txt"), &st.log);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.selftest = Some(st);
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib(paths: &[&str]) -> Library {
        let tracks = paths.iter().map(|p| crate::library::Track { path: p.into(), title: (*p).into(), ..Default::default() }).collect();
        crate::library::build(vec![], tracks, &Default::default(), &Default::default())
    }

    #[test]
    fn moved_songs_keep_their_place_in_the_queue() {
        let old = lib(&[r"D:\M\a.mp3", r"D:\M\b.mp3", r"D:\M\c.mp3", r"D:\M\d.mp3"]);
        let queue: Vec<usize> = ["d", "b", "a", "c", "b"].iter().map(|n| old.find(std::path::Path::new(&format!(r"D:\M\{n}.mp3"))).unwrap()).collect();
        let names = |l: &Library, q: &[usize]| q.iter().map(|&i| l.tracks[i].path.to_string_lossy().into_owned()).collect::<Vec<_>>();
        // All of them, to another drive, while the third one plays.
        let new = lib(&[r"E:\N\a.mp3", r"E:\N\b.mp3", r"E:\N\c.mp3", r"E:\N\d.mp3"]);
        let moved = ["a", "b", "c", "d"].iter().map(|n| (format!(r"D:\M\{n}.mp3").into(), format!(r"E:\N\{n}.mp3").into())).collect();
        let c = carry_queue(&queue, Some(2), &old, &new, &moved);
        assert_eq!(names(&new, &c.queue), [r"E:\N\d.mp3", r"E:\N\b.mp3", r"E:\N\a.mp3", r"E:\N\c.mp3", r"E:\N\b.mp3"]);
        assert_eq!((c.pos, c.shifted, c.followed), (Some(2), false, true));
        // Only the one playing, renamed; another one before it is gone for good.
        let new = lib(&[r"D:\M\z.mp3", r"D:\M\b.mp3", r"D:\M\c.mp3"]);
        let moved = [(r"D:\M\a.mp3".into(), r"D:\M\z.mp3".into())].into();
        let c = carry_queue(&queue, Some(2), &old, &new, &moved);
        assert_eq!(names(&new, &c.queue), [r"D:\M\b.mp3", r"D:\M\z.mp3", r"D:\M\c.mp3", r"D:\M\b.mp3"]);
        assert_eq!((c.pos, c.kept, c.shifted), (Some(1), 1, true));
        // Nothing moved: nothing to tell the player.
        let c = carry_queue(&queue, Some(2), &old, &old, &Default::default());
        assert_eq!((c.queue, c.pos, c.shifted, c.followed), (queue, Some(2), false, false));
    }
}
