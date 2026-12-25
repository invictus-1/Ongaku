#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Ongaku: a music and audiobook player for Windows.
//!
//!     ongaku [--settings] [folder or file]...
//!
//! A song plays, a folder joins the library, a playlist file becomes a playlist. With an Ongaku
//! already running, it does that and this one leaves (see single.rs).
//!
//! Environment: ONGAKU_SELFTEST=<dir> renders every theme, writes screenshots and timings to
//! <dir>, and exits (ONGAKU_SIZE=<w>x<h> sets its window, ONGAKU_LOOK_SIZE=<90 to 130> its
//! interface size, ONGAKU_LOOK=<json> any other choices of Settings, Look, and
//! ONGAKU_SELFTEST_THEMES=1 takes six pages in every theme instead of every page in one,
//! ONGAKU_SELFTEST_ONLY=<view>,<view> only those views).
//! ONGAKU_THEME=<id> starts in that theme.

mod app;
mod art;
mod chapters;
mod icons;
mod import;
mod keys;
mod dlls;
mod licences;
mod library;
mod lyrics;
mod motion;
mod moved;
mod net;
mod perf;
mod sampler;
mod taskbar;
mod scene;
mod settings;
mod shell;
mod single;
mod smart;
mod store;
mod theme;
mod titlebar;
mod ui;
mod update;
mod viz;
mod watch;

use std::path::PathBuf;
use std::time::Instant;

fn main() -> eframe::Result {
    let t0 = Instant::now();
    dlls::from_system();
    // Before anything is read or written, and before an Ongaku already running is looked for.
    // Windows' language, until the settings are read below.
    ongaku_words::speak(None);
    if let Some(code) = ongaku_problems::refused(false, ongaku_words::tr("Close this window and open Ongaku normally, without Run as administrator. This also applies to setup and removal.")) {
        std::process::exit(code);
    }
    perf::start(t0);
    // Whole paths: an Ongaku already running has another current folder.
    let whole = |a: std::ffi::OsString| if a.to_string_lossy().starts_with("--") { a } else { std::path::absolute(&a).map_or(a, |p| p.into_os_string()) };
    let open: Vec<std::ffi::OsString> = std::env::args_os().skip(1).map(whole).collect();
    let selftest = std::env::var_os("ONGAKU_SELFTEST").map(PathBuf::from);
    match (&selftest, std::env::var("ONGAKU_LANG")) {
        // A self-test in one language, whatever this PC speaks.
        (Some(_), tag) => ongaku_words::set(tag.ok().and_then(|t| ongaku_words::Lang::from_tag(&t)).unwrap_or(ongaku_words::Lang::En)),
        _ => settings::speak(settings::dir().as_deref()),
    }
    if let Some(dir) = &selftest
        && std::env::var_os("ONGAKU_DATA").is_none()
    {
        // The self-test keeps its library store to itself. Nothing else runs yet.
        unsafe { std::env::set_var("ONGAKU_DATA", dir.join("data")) };
    }
    if selftest.is_none() && single::handed_over(&open) {
        return Ok(());
    }
    // From here on this is the one Ongaku that stays. SQLite tells the problem log itself, as many of
    // its failures aren't looked at where they happen. Nothing uses it yet.
    let ended_badly = ongaku_problems::start(&store::data_dir());
    let _ = unsafe { rusqlite::trace::config_log(Some(store::sqlite_log)) };
    let open: Vec<PathBuf> = open.into_iter().map(PathBuf::from).collect();
    // Screen places below are in real pixels (winit asks for the same a moment later).
    let _ = unsafe { windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    // The window as it was left: size, place, maximized or full screen (never in the self-test).
    let saved = if selftest.is_none() { settings::Settings::load().window } else { settings::WindowState::default() };
    // ONGAKU_SIZE=960x640: a self-test in a window of that size.
    let size = std::env::var("ONGAKU_SIZE").ok().filter(|_| selftest.is_some()).and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?])));
    let wanted = saved.size.filter(|_| saved.remember).or(size).unwrap_or([1280.0, 820.0]);
    let (pos, inner) = if selftest.is_some() { (None, wanted) } else { app::reopen(saved.pos.filter(|_| saved.remember), wanted) };
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Ongaku")
        .with_inner_size(inner)
        .with_min_inner_size([inner[0].min(960.), inner[1].min(640.)])
        .with_drag_and_drop(true)
        .with_icon(app::window_icon());
    if saved.remember {
        if let Some(p) = pos {
            viewport = viewport.with_position(p);
        }
        viewport = viewport.with_maximized(saved.maximized).with_fullscreen(saved.fullscreen);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    let ended = eframe::run_native("Ongaku", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, open, selftest, t0, ended_badly)))));
    if ended.is_err() {
        ongaku_problems::note(ongaku_problems::Problem::Page, ongaku_problems::Detail::None);
    }
    ongaku_problems::finish();
    ended
}
