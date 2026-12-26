//! One Ongaku at a time. Two would overwrite each other's settings, queue and places, so a second
//! one hands over what it was asked to open (a song, a folder, Settings) and leaves.
//!
//! The first Ongaku holds a named mutex and keeps a hidden "inbox" window.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender};
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowExW, GetMessageW, GetWindowThreadProcessId, HWND_MESSAGE, IsIconic, IsWindowVisible, MSG, RegisterClassW, SMTO_ABORTIFHUNG, SW_RESTORE, SW_SHOW,
    SendMessageTimeoutW, SetForegroundWindow, ShowWindowAsync, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COPYDATA, WNDCLASSW,
};
use windows::core::{HSTRING, PCWSTR};

/// Opens the Settings page, in place of a file (the Seikatsu hub uses it).
pub const SETTINGS: &str = "--settings";
/// Nothing to open: just come forward.
pub const SHOW: &str = "--show";
const TAG: usize = 0x4f6e_6761;
/// Far more than any list of files Windows can start a program with.
const MOST: u32 = 256 * 1024;

static INBOX: OnceLock<(Sender<PathBuf>, egui::Context)> = OnceLock::new();
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static CLOSED: AtomicBool = AtomicBool::new(false);
/// Held while a start is taken in, and by `close`: once `close` returns, nothing more arrives.
static GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Test runs with their own data folder don't meet the real Ongaku.
fn name() -> HSTRING {
    let own = std::env::var_os("ONGAKU_DATA").unwrap_or_default();
    let own: String = own.to_string_lossy().chars().filter(|c| c.is_alphanumeric()).collect();
    HSTRING::from(format!("Ongaku-inbox-{}", &own.chars().rev().take(100).collect::<String>()))
}

/// True if a running Ongaku took `wanted`, so this one has nothing left to do. One that is just
/// closing is given ten seconds to finish saving.
pub fn handed_over(wanted: &[OsString]) -> bool {
    let name = name();
    let show = [OsString::from(SHOW)];
    let text: Vec<u16> = if wanted.is_empty() { &show[..] } else { wanted }.join(OsStr::new("\0")).encode_wide().collect();
    let data = COPYDATASTRUCT { dwData: TAG, cbData: (text.len() * 2) as u32, lpData: text.as_ptr() as _ };
    for _ in 0..100 {
        // Kept until the process ends, if this is the first.
        let Ok(mutex) = (unsafe { CreateMutexW(None, false, &name) }) else { return false };
        if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
            return false;
        }
        let _ = unsafe { CloseHandle(mutex) };
        if let Ok(inbox) = unsafe { FindWindowExW(Some(HWND_MESSAGE), None, &name, PCWSTR::null()) } {
            let mut took = 0usize;
            unsafe {
                let mut process = 0;
                GetWindowThreadProcessId(inbox, Some(&mut process));
                let _ = AllowSetForegroundWindow(process);
                SendMessageTimeoutW(inbox, WM_COPYDATA, WPARAM(0), LPARAM(&raw const data as isize), SMTO_ABORTIFHUNG, 3000, Some(&mut took));
            }
            if took == 1 {
                return true;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// Opens the inbox. What arrives goes to `to`.
pub fn listen(to: Sender<PathBuf>, ctx: egui::Context) {
    if INBOX.set((to, ctx)).is_err() {
        return;
    }
    let _ = std::thread::Builder::new().name("ongaku-inbox".into()).spawn(|| unsafe {
        let name = name();
        let Ok(module) = GetModuleHandleW(None) else { return };
        let class = WNDCLASSW { lpfnWndProc: Some(receive), hInstance: module.into(), lpszClassName: PCWSTR(name.as_ptr()), ..Default::default() };
        RegisterClassW(&class);
        if CreateWindowExW(WINDOW_EX_STYLE(0), &name, &name, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(module.into()), None).is_err() {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    });
}

/// The window to bring to the front when something arrives.
pub fn set_window(hwnd: isize) {
    WINDOW.store(hwnd, Ordering::Relaxed);
}

/// This Ongaku is going: the next one opens its files itself. A start being taken in finishes
/// first, so whatever arrived is in the channel when this returns (see `pass_on`).
pub fn close() {
    let _taking = GATE.lock().unwrap_or_else(|e| e.into_inner());
    CLOSED.store(true, Ordering::Relaxed);
}

/// Starts the Ongaku that is to follow this one, which opens its own window instead of handing over
/// to this one. If it can't start, this one stays, and files come here again.
pub fn make_way(start: impl FnOnce() -> std::io::Result<()>) -> std::io::Result<()> {
    close();
    start().inspect_err(|_| {
        let _taking = GATE.lock().unwrap_or_else(|e| e.into_inner());
        CLOSED.store(false, Ordering::Relaxed);
    })
}

#[test]
fn files_come_here_again_if_the_next_one_cannot_start() {
    let missing = std::env::temp_dir().join("ongaku-not-there").join("Ongaku.exe");
    let r = make_way(|| {
        assert!(CLOSED.load(Ordering::Relaxed));
        crate::shell::start(&missing)
    });
    assert!(r.is_err() && !CLOSED.load(Ordering::Relaxed));
}

/// What later starts asked for is opened one turn of the window after it came. Windows tells of a
/// click on the X between two turns, so one made before a start is known by then, however long the
/// window was busy, and the start goes to the next Ongaku instead of closing with this one.
#[derive(Default)]
pub struct Arrived(Vec<PathBuf>);

impl Arrived {
    /// What came before the last turn, to be opened now.
    pub fn turn(&mut self, inbox: &Receiver<PathBuf>) -> Vec<PathBuf> {
        std::mem::replace(&mut self.0, inbox.try_iter().collect())
    }

    pub fn waiting(&self) -> bool {
        !self.0.is_empty()
    }

    /// What this one no longer opens (see `pass_on`).
    pub fn left(&mut self, inbox: &Receiver<PathBuf>) -> Vec<PathBuf> {
        std::mem::take(&mut self.0).into_iter().chain(inbox.try_iter()).collect()
    }
}

#[test]
fn a_start_made_while_a_busy_window_closes_goes_to_the_next_one() {
    let (to, inbox) = crossbeam_channel::unbounded();
    let mut arrived = Arrived::default();
    to.send(PathBuf::from(SHOW)).unwrap();
    // The turn that was busy when the X was clicked takes it in, and opens nothing yet.
    assert!(arrived.turn(&inbox).is_empty() && arrived.waiting());
    to.send(PathBuf::from("song.flac")).unwrap();
    assert_eq!(arrived.left(&inbox), [PathBuf::from(SHOW), PathBuf::from("song.flac")]);
    // Not closed: opened one turn later, and only once.
    to.send(PathBuf::from("song.flac")).unwrap();
    assert!(arrived.turn(&inbox).is_empty());
    assert_eq!(arrived.turn(&inbox), [PathBuf::from("song.flac")]);
    assert!(!arrived.waiting() && arrived.left(&inbox).is_empty());
}

/// What arrived while this Ongaku was closing goes to a new one, which waits until this one has
/// saved and gone (see `handed_over`). Without it a start made just as the window closed was
/// lost: no Ongaku at all.
pub fn pass_on(arrived: Vec<PathBuf>) {
    if arrived.is_empty() {
        return;
    }
    let args: Vec<PathBuf> = arrived.into_iter().filter(|p| p.as_os_str() != SHOW).collect();
    if let Ok(exe) = std::env::current_exe() {
        let _ = ongaku_problems::quietly(|| std::process::Command::new(exe).args(args).spawn());
    }
}

unsafe extern "system" fn receive(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg != WM_COPYDATA {
        return unsafe { DefWindowProcW(hwnd, msg, w, l) };
    }
    // Windows has copied the sender's data into this process, as long as it says.
    let Some(data) = (unsafe { (l.0 as *const COPYDATASTRUCT).as_ref() }) else { return LRESULT(0) };
    let fits = data.dwData == TAG && !data.lpData.is_null() && data.cbData % 2 == 0 && data.cbData <= MOST;
    let _taking = GATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some((to, ctx)) = INBOX.get().filter(|_| fits && !CLOSED.load(Ordering::Relaxed)) else { return LRESULT(0) };
    let text = unsafe { std::slice::from_raw_parts(data.lpData as *const u16, data.cbData as usize / 2) };
    for part in text.split(|&c| c == 0).filter(|p| !p.is_empty()) {
        let _ = to.send(OsString::from_wide(part).into());
    }
    let window = HWND(WINDOW.load(Ordering::Relaxed) as _);
    if !window.is_invalid() {
        unsafe {
            // Minimized comes back; a window not shown yet (or hidden by anything) is shown, so a
            // second start never leaves a running Ongaku out of sight. Async: this is the inbox's
            // thread, and the window belongs to the main one.
            if IsIconic(window).as_bool() {
                let _ = ShowWindowAsync(window, SW_RESTORE);
            } else if !IsWindowVisible(window).as_bool() {
                let _ = ShowWindowAsync(window, SW_SHOW);
            }
            let _ = SetForegroundWindow(window);
        }
    }
    ctx.request_repaint();
    LRESULT(1)
}
