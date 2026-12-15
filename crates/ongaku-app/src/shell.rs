//! Starting other programs (File Explorer, and a new version of Ongaku), and text for them.

use std::ffi::OsStr;
use std::path::Path;

use ongaku_problems::{Problem, note, quietly};

/// Opens a folder, a page or a place in Windows' settings. From here, so a failure in the problem log
/// doesn't say which.
pub fn open(what: impl AsRef<OsStr>) {
    if let Err(e) = quietly(|| std::process::Command::new(crate::dlls::windows_exe("explorer.exe")).arg(what).spawn()) {
        note(Problem::Shell, &e);
    }
}

/// Starts the Ongaku that just took this one's place.
pub fn start(exe: &Path) -> std::io::Result<()> {
    quietly(|| std::process::Command::new(exe).spawn()).map(drop).inspect_err(|e| note(Problem::UpdateStart, e))
}

/// Puts text on Windows' clipboard; false if another program holds it, so a button can say so.
/// (Copying and pasting in text fields goes through egui's own clipboard part.)
pub fn copy(text: &str) -> bool {
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    use windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
    const UNICODE_TEXT: u32 = 13;
    // Notepad and others want Windows' line ends.
    let wide: Vec<u16> = text.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain([0]).collect();
    // SAFETY: the memory is as large as the text with its closing zero, and belongs to Windows once
    // SetClipboardData took it; until then it is freed here.
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) else { return false };
        let place = GlobalLock(memory).cast::<u16>();
        let mut taken = false;
        if !place.is_null() {
            std::ptr::copy_nonoverlapping(wide.as_ptr(), place, wide.len());
            let _ = GlobalUnlock(memory);
            let window = GetActiveWindow();
            // Another program may be reading it just now.
            for wait in [0, 10, 30, 60] {
                std::thread::sleep(std::time::Duration::from_millis(wait));
                if OpenClipboard(Some(window)).is_ok() {
                    taken = EmptyClipboard().is_ok() && SetClipboardData(UNICODE_TEXT, Some(HANDLE(memory.0))).is_ok();
                    let _ = CloseClipboard();
                    break;
                }
            }
        }
        if !taken {
            let _ = GlobalFree(Some(memory));
        }
        taken
    }
}
