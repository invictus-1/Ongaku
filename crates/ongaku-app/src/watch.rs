//! Watching the library folders. Windows signals a change anywhere under a folder; once the
//! changes have gone quiet for a moment the app runs an incremental rescan, which reads only
//! the files whose size or time changed. A long copy still shows up bit by bit: during a
//! steady stream of changes a rescan is asked for at least every [`MAX_WAIT`].
//!
//! Folders that aren't there (an unplugged drive) are looked for again every half minute, and
//! one coming back counts as a change.

use std::path::PathBuf;
use std::time::Duration;

/// The longest a stream of changes holds back a rescan.
pub const MAX_WAIT: Duration = Duration::from_secs(20);
/// How often folders that are missing are looked for.
const RECHECK: Duration = Duration::from_secs(30);

pub struct Watcher {
    /// One message per rescan wanted.
    pub rx: crossbeam_channel::Receiver<()>,
    /// The folders being watched, as asked for.
    pub roots: Vec<PathBuf>,
    #[cfg(windows)]
    stop: isize,
}

#[cfg(windows)]
impl Watcher {
    /// Watches `roots` and everything under them. Once changes have been quiet for `settle`,
    /// sends on `rx` and calls `wake`.
    pub fn start(roots: Vec<PathBuf>, settle: Duration, wake: impl Fn() + Send + 'static) -> Option<Watcher> {
        use windows::Win32::System::Threading::CreateEventW;
        use windows::core::PCWSTR;
        let stop = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.ok()?;
        let stop = stop.0 as isize;
        let (tx, rx) = crossbeam_channel::unbounded();
        let watched = roots.clone();
        std::thread::Builder::new()
            .name("ongaku-watch".into())
            .spawn(move || run(watched, settle, stop, tx, wake))
            .ok()?;
        Some(Watcher { rx, roots, stop })
    }
}

#[cfg(windows)]
impl Drop for Watcher {
    fn drop(&mut self) {
        // The thread closes the event itself. Nobody waits for it: it may be asking a network
        // folder that takes a minute to not answer.
        let _ = unsafe { windows::Win32::System::Threading::SetEvent(windows::Win32::Foundation::HANDLE(self.stop as *mut _)) };
    }
}

#[cfg(windows)]
fn run(roots: Vec<PathBuf>, settle: Duration, stop: isize, tx: crossbeam_channel::Sender<()>, wake: impl Fn()) {
    use std::os::windows::ffi::OsStrExt;
    use std::time::Instant;
    use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows::Win32::Storage::FileSystem::{
        FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FindCloseChangeNotification,
        FindFirstChangeNotificationW, FindNextChangeNotification,
    };
    use windows::Win32::System::Threading::WaitForMultipleObjects;
    use windows::core::PCWSTR;

    let stop = HANDLE(stop as *mut _);
    let open = |root: &PathBuf| -> Option<HANDLE> {
        let wide: Vec<u16> = root.as_os_str().encode_wide().chain(Some(0)).collect();
        let filter = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE;
        unsafe { FindFirstChangeNotificationW(PCWSTR(wide.as_ptr()), true, filter) }.ok()
    };
    // Each watched folder with its handle; None while it isn't there.
    let mut watched: Vec<(PathBuf, Option<HANDLE>)> = roots.into_iter().map(|r| (r, None)).collect();
    let mut first_pass = true;
    let mut looked = Instant::now();
    // Changes not yet passed on: when the first came, and the latest.
    let mut pending: Option<(Instant, Instant)> = None;
    loop {
        if first_pass || looked.elapsed() >= RECHECK {
            looked = Instant::now();
            for (root, h) in &mut watched {
                if h.is_none()
                    && root.is_dir()
                    && let Some(n) = open(root)
                {
                    *h = Some(n);
                    if !first_pass {
                        // A folder came back (a drive plugged in): its songs may be new to us.
                        let now = Instant::now();
                        pending = Some((pending.map_or(now, |p| p.0), now));
                    }
                }
            }
            first_pass = false;
        }
        let mut list = vec![stop];
        let mut which = Vec::new();
        // Windows waits on at most 64 handles: past 63 folders the rest aren't watched (the scan
        // at start-up still finds their changes), rather than nothing being watched at all.
        for (i, (_, h)) in watched.iter().enumerate() {
            if list.len() >= 64 {
                break;
            }
            if let Some(h) = h {
                list.push(*h);
                which.push(i);
            }
        }
        let timeout = match pending {
            Some((_, last)) => settle.saturating_sub(last.elapsed()),
            None => RECHECK.saturating_sub(looked.elapsed()),
        };
        let r = unsafe { WaitForMultipleObjects(&list, false, timeout.as_millis().min(u32::MAX as u128) as u32) };
        let now = Instant::now();
        if r == WAIT_OBJECT_0 {
            break;
        } else if r != WAIT_TIMEOUT {
            let k = r.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
            if k >= 1 && k < list.len() {
                pending = Some((pending.map_or(now, |p| p.0), now));
                let i = which[k - 1];
                if let Some(h) = watched[i].1
                    && unsafe { FindNextChangeNotification(h) }.is_err()
                {
                    // The folder went away (deleted, or the drive pulled): look for it again later.
                    unsafe {
                        let _ = FindCloseChangeNotification(h);
                    }
                    watched[i].1 = None;
                }
            } else {
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        if let Some((first, last)) = pending
            && (now.duration_since(last) >= settle || now.duration_since(first) >= MAX_WAIT)
        {
            pending = None;
            if tx.send(()).is_err() {
                break;
            }
            wake();
        }
    }
    for (_, h) in watched {
        if let Some(h) = h {
            unsafe {
                let _ = FindCloseChangeNotification(h);
            }
        }
    }
    // The app's side may still hold this handle to signal it: wait for that before closing.
    unsafe {
        let _ = windows::Win32::System::Threading::WaitForSingleObject(stop, windows::Win32::System::Threading::INFINITE);
        let _ = windows::Win32::Foundation::CloseHandle(stop);
    }
}

#[cfg(not(windows))]
impl Watcher {
    pub fn start(_roots: Vec<PathBuf>, _settle: Duration, _wake: impl Fn() + Send + 'static) -> Option<Watcher> {
        None
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_new_file_and_a_removed_one_are_noticed() {
        let dir = std::env::temp_dir().join(format!("ongaku-watch-{}", std::process::id()));
        let sub = dir.join("Artist").join("Album");
        std::fs::create_dir_all(&sub).unwrap();
        let w = Watcher::start(vec![dir.clone()], Duration::from_millis(300), || {}).expect("watcher");
        // Nothing has changed yet.
        assert!(w.rx.recv_timeout(Duration::from_millis(600)).is_err());
        let song = sub.join("01 Song.flac");
        std::fs::write(&song, b"not really audio").unwrap();
        assert!(w.rx.recv_timeout(Duration::from_secs(5)).is_ok(), "a new file deep inside wasn't noticed");
        // A burst of changes comes through as one.
        while w.rx.try_recv().is_ok() {}
        std::fs::remove_file(&song).unwrap();
        assert!(w.rx.recv_timeout(Duration::from_secs(5)).is_ok(), "a removed file wasn't noticed");
        drop(w);
        let _ = std::fs::remove_dir_all(dir);
    }
}
