#![windows_subsystem = "windows"]
//! Ongaku: a music and audiobook player for Windows.
//!
//!     ongaku [folder or file]...
//!
//! Environment: ONGAKU_SELFTEST=<dir> renders every theme, writes screenshots and timings to
//! <dir>, and exits. ONGAKU_THEME=<id> starts in that theme.

mod app;
mod art;
mod chapters;
mod icons;
mod keys;
mod library;
mod lyrics;
mod motion;
mod net;
mod perf;
mod sampler;
mod scene;
mod settings;
mod smart;
mod store;
mod theme;
mod ui;
mod update;
mod viz;
mod watch;

use std::path::PathBuf;
use std::time::Instant;

fn main() -> eframe::Result {
    let t0 = Instant::now();
    perf::start(t0);
    let folders: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let selftest = std::env::var_os("ONGAKU_SELFTEST").map(PathBuf::from);
    if let Some(dir) = &selftest
        && std::env::var_os("ONGAKU_DATA").is_none()
    {
        // The self-test keeps its library store to itself. Nothing else runs yet.
        unsafe { std::env::set_var("ONGAKU_DATA", dir.join("data")) };
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Ongaku")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([960.0, 640.0])
            .with_drag_and_drop(true)
            .with_icon(app::window_icon()),
        ..Default::default()
    };
    eframe::run_native("Ongaku", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, folders, selftest, t0)))))
}
