#![windows_subsystem = "windows"]
//! Ongaku's setup: one window that installs Ongaku for the current user (no admin), adds its
//! shortcuts and registers it with Windows, and, run as `Uninstall Ongaku.exe` (or with
//! `--uninstall`), removes it again.
//!
//!     ongaku-setup [--uninstall] [--quiet]
//!
//! `--quiet` installs, updates or removes without a window; the exit code is 0 when it worked.
//!
//! ONGAKU_SETUP_SELFTEST=<dir> installs into <dir> (a registry key of its own, nothing real
//! touched), checks every file, shortcut and key, removes it all again, saves screenshots of
//! each screen, and exits. With `--quiet` it only installs there.

mod app;
#[path = "../../ongaku-app/src/dlls.rs"]
mod dlls;
mod install;
#[path = "../../ongaku-app/src/licences.rs"]
mod licences;
mod look;

use std::path::PathBuf;

fn main() -> eframe::Result {
    dlls::from_system();
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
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
        // In a new folder of its own: nobody else's files lie beside it.
        let stamp = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_nanos());
        let folder = std::env::temp_dir().join(format!("ongaku-uninstall-{}-{stamp}", std::process::id()));
        let tmp = folder.join("Uninstall Ongaku.exe");
        if std::fs::create_dir(&folder).is_ok() && std::fs::copy(exe, &tmp).is_ok() {
            let mut cmd = std::process::Command::new(&tmp);
            cmd.args(["--uninstall", "--from-temp"]);
            if has("--quiet") {
                // A script waits for the answer: pass the copy's on.
                cmd.arg("--quiet");
                if let Ok(status) = cmd.status() {
                    // The copy couldn't remove this exe while it waited: it goes now, and the
                    // folder with it if that leaves it empty.
                    remove_self_later(named_uninstall, named_uninstall);
                    std::process::exit(status.code().unwrap_or(1));
                }
            } else if cmd.spawn().is_ok() {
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
        let ok = install::uninstall(&places, false, &job).is_ok();
        remove_self_later(from_temp, from_temp);
        std::process::exit(if ok { 0 } else { 1 });
    }
    if has("--quiet") {
        let ok = install::install(&places, install::Options::usual(&places), None, &install::Shared::default()).is_ok();
        std::process::exit(if ok { 0 } else { 1 });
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
    let automatic = selftest.is_some();
    let result = eframe::run_native("Ongaku Setup", options, Box::new(move |cc| Ok(Box::new(app::Setup::new(cc, mode, places, selftest)))));
    if let Err(e) = &result
        && !automatic
    {
        without_window(uninstall, e);
    }
    remove_self_later(uninstall && from_temp, true);
    result
}

/// Some PCs have no OpenGL 2 for the window. Windows' own message boxes always work.
fn without_window(uninstall: bool, e: &eframe::Error) {
    use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
    let places = install::Places::real();
    let (what, done) = if uninstall { ("Uninstall", "uninstalled") } else { ("Install", "installed") };
    let text = format!("This PC's graphics driver can't show the setup window ({e}).\n\n{what} Ongaku without it?");
    if MessageDialog::new().set_title("Ongaku Setup").set_description(text).set_buttons(MessageButtons::YesNo).show() != MessageDialogResult::Yes {
        return;
    }
    let job = install::Shared::default();
    let result = if uninstall { install::uninstall(&places, false, &job) } else { install::install(&places, install::Options::usual(&places), None, &job) };
    let text = result.map_or_else(|e| e, |()| format!("Ongaku is {done}."));
    MessageDialog::new().set_title("Ongaku Setup").set_description(text).show();
}

/// The uninstaller deletes itself a moment after it closes, and its folder if `folder` and it's
/// empty by then (`rmdir` never removes a folder with anything in it).
fn remove_self_later(on: bool, folder: bool) {
    if !on {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new(dlls::windows_exe(r"System32\cmd.exe"))
            .arg("/C")
            .raw_arg(match exe.parent().filter(|_| folder) {
                Some(dir) => format!("%SystemRoot%\\System32\\ping.exe 127.0.0.1 -n 3 > nul & del /f /q \"{}\" & rmdir \"{}\"", exe.display(), dir.display()),
                None => format!("%SystemRoot%\\System32\\ping.exe 127.0.0.1 -n 3 > nul & del /f /q \"{}\"", exe.display()),
            })
            // Not from the folder it removes.
            .current_dir(std::env::temp_dir())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}
