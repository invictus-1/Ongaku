#![windows_subsystem = "windows"]
//! Ongaku's setup: one window that installs Ongaku for the current user (no admin), adds its
//! shortcuts and registers it with Windows, and, run as `Uninstall Ongaku.exe` (or with
//! `--uninstall`), removes it again.
//!
//!     ongaku-setup [--uninstall [--quiet]]
//!
//! ONGAKU_SETUP_SELFTEST=<dir> installs into <dir> (a registry key of its own, nothing real
//! touched), checks every file, shortcut and key, removes it all again, saves screenshots of
//! each screen, and exits.

mod app;
mod install;
mod look;

use std::path::PathBuf;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    let selftest = std::env::var_os("ONGAKU_SETUP_SELFTEST").map(PathBuf::from);
    let exe = std::env::current_exe().ok();
    let named_uninstall = exe.as_ref().and_then(|e| e.file_stem()).is_some_and(|s| s.to_string_lossy().to_lowercase().starts_with("uninstall"));
    let uninstall = selftest.is_none() && (has("--uninstall") || named_uninstall);
    let from_temp = has("--from-temp");

    // The uninstaller lives in the folder it removes, so it runs from a copy in the temp folder.
    if uninstall
        && !from_temp
        && let Some(exe) = &exe
    {
        let tmp = std::env::temp_dir().join(format!("ongaku-uninstall-{}.exe", std::process::id()));
        if std::fs::copy(exe, &tmp).is_ok() {
            let mut cmd = std::process::Command::new(&tmp);
            cmd.args(["--uninstall", "--from-temp"]);
            if has("--quiet") {
                cmd.arg("--quiet");
            }
            if cmd.spawn().is_ok() {
                return Ok(());
            }
        }
    }

    let places = match &selftest {
        Some(dir) => install::Places::test(dir),
        None => install::Places::real(),
    };

    if uninstall && has("--quiet") {
        let job = install::Shared::default();
        let _ = install::uninstall(&places, false, &job);
        remove_self_later(from_temp);
        return Ok(());
    }

    let viewport = egui::ViewportBuilder::default()
        .with_title(if uninstall { "Uninstall Ongaku" } else { "Ongaku Setup" })
        .with_inner_size([760.0, 480.0])
        .with_resizable(false)
        .with_maximize_button(false)
        .with_decorations(false)
        .with_icon(app::window_icon());
    let options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    let mode = if uninstall { app::Mode::Uninstall } else { app::Mode::Install };
    let result = eframe::run_native("Ongaku Setup", options, Box::new(move |cc| Ok(Box::new(app::Setup::new(cc, mode, places, selftest)))));
    remove_self_later(uninstall && from_temp);
    result
}

/// The uninstaller's temp copy deletes itself a moment after it closes.
fn remove_self_later(on: bool) {
    if !on {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("cmd")
            .arg("/C")
            .raw_arg(format!("ping 127.0.0.1 -n 3 > nul & del /f /q \"{}\"", exe.display()))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}
