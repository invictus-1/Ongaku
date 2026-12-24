//! The problem log's place in Ongaku: where it is, what may be noted, and the few questions to Windows
//! that go with it. The log itself is `problems.rs`.

// Unchanged in every app of the suite, so it keeps its own layout.
#[macro_use]
#[allow(clippy::all)]
#[rustfmt::skip]
mod problems;
mod problem_list;
#[path = "../elsewhere/unplaced.rs"]
mod unplaced;

pub use problem_list::Problem;
pub use problems::{Detail, Shown, finish, is_on, list, report};

use std::cell::Cell;
use std::ffi::c_void;
use std::panic::{Location, PanicHookInfo, UnwindSafe};
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering::SeqCst};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use problem_list::{FILES, TELLING};

static KEEPER: AtomicU8 = AtomicU8::new(0);

/// Who keeps the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Keeper {
    /// Nobody: it wasn't started, or there is no place for it.
    Nobody = 0,
    Here = 1,
    /// Another Ongaku, that was still open when this one came.
    Another = 2,
    /// Nobody, as this Ongaku runs as administrator: someone else could lead it to a folder only
    /// administrators may write to.
    Administrator = 3,
}

pub fn keeper() -> Keeper {
    match KEEPER.load(SeqCst) {
        1 => Keeper::Here,
        2 => Keeper::Another,
        3 => Keeper::Administrator,
        _ => Keeper::Nobody,
    }
}

/// Call once, early, with Ongaku's data folder. Never in the setup. True if the last run ended
/// without closing.
pub fn start(data: &Path) -> bool {
    let who = if raised() {
        Keeper::Administrator
    } else if std::fs::create_dir_all(data).is_err() {
        Keeper::Nobody
    } else if !first_in(data) {
        Keeper::Another
    } else {
        Keeper::Here
    };
    KEEPER.store(who as u8, SeqCst);
    if who != Keeper::Here {
        return false;
    }
    let crashed = problems::start(&data.join("Problems"));
    let known = problems::list().into_iter().filter(|p| p.code == Problem::Crash as u16 && p.version == env!("CARGO_PKG_VERSION"));
    *seen() = known.filter_map(|p| Some((p.spot, day(&p.when)?))).collect();
    let crash = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if is_news(info) {
            crash(info);
        }
    }));
    crashed
}

// ---- crashes --------------------------------------------------------------------------

thread_local! {
    /// How many `caught` this thread is in.
    static EXPECTED: Cell<u32> = const { Cell::new(0) };
    /// How many `Unplaced` this thread holds.
    static UNPLACED: Cell<u32> = const { Cell::new(0) };
}

/// The crashes in the list, and their day. Asking the list itself isn't safe in a crash.
static SEEN: Mutex<Vec<(String, i64)>> = Mutex::new(Vec::new());

fn seen() -> std::sync::MutexGuard<'static, Vec<(String, i64)>> {
    SEEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// "Delete all". True if the list is empty now. What it had is news again.
pub fn clear() -> bool {
    let done = problems::clear();
    if done {
        seen().clear();
    }
    done
}

/// Turns the list on or off, which empties it. True if that worked.
pub fn set_on(on: bool) -> bool {
    let done = problems::set_on(on);
    if done {
        seen().clear();
    }
    done
}

/// While this is held, a crash on this thread is noted without its place: for code about audiobooks,
/// playlists, likes and lyrics in files that are about more than that. Its line would tell that
/// someone has them.
pub struct Unplaced(());

pub fn unplaced() -> Unplaced {
    UNPLACED.set(UNPLACED.get() + 1);
    Unplaced(())
}

impl Drop for Unplaced {
    fn drop(&mut self) {
        UNPLACED.set(UNPLACED.get() - 1);
    }
}

/// Like `catch_unwind`, for work on files that others made. A damaged one can crash the part that
/// reads it. That is no problem of Ongaku's, and noting it would say how many such files there are.
pub fn caught<T>(work: impl FnOnce() -> T + UnwindSafe) -> std::thread::Result<T> {
    EXPECTED.set(EXPECTED.get() + 1);
    let done = std::panic::catch_unwind(work);
    EXPECTED.set(EXPECTED.get() - 1);
    done
}

/// Whether a crash belongs in the list, with its place. A crash in Ongaku's own code is always a
/// mistake of ours, also in `caught`. Once in a few days is enough, as it could happen once per file.
fn is_news(info: &PanicHookInfo) -> bool {
    let own = info.location().filter(|at| is_ours(at.file()));
    if own.is_none() && EXPECTED.get() > 0 {
        return false;
    }
    // Never for a crash in the log itself, which may have the list open: `unplaced` would wait for it.
    let telling = own.filter(|at| !at.file().contains("ongaku-problems")).is_some_and(|at| UNPLACED.get() > 0 || TELLING.contains(&name(at.file())));
    let spot = own.filter(|_| !telling).map_or_else(|| OTHER.into(), spot);
    // Waits for nobody in a crash.
    if let Ok(mut seen) = SEEN.try_lock() {
        let today = today();
        if seen.iter().any(|(s, d)| *s == spot && (today - d).abs() < quiet_days(Problem::Crash)) {
            return false;
        }
        seen.retain(|(s, _)| *s != spot);
        seen.push((spot, today));
    }
    if telling {
        unplaced::crash();
    }
    !telling
}

/// How the list writes a place that isn't one of `FILES`.
const OTHER: &str = "other-code 0";

/// How the list writes a place in our own code.
fn spot(at: &Location) -> String {
    let name = name(at.file());
    if FILES.contains(&name) { format!("{name} {}", at.line()) } else { OTHER.into() }
}

fn name(file: &str) -> &str {
    file.rsplit(['/', '\\']).next().unwrap_or_default()
}

/// Cargo names the files of this project from its top folder, and those of others by their full path.
fn is_ours(file: &str) -> bool {
    let parts: Vec<&str> = file.split(['/', '\\']).collect();
    matches!(parts[..], ["crates", _, "src", ..])
}

// ---- noting ---------------------------------------------------------------------------

/// For how many days the same problem isn't noted again. A line for every time that something in the
/// background fails would tell when Ongaku was open. A day more than it says, for the time zones.
fn quiet_days(problem: Problem) -> i64 {
    use Problem::*;
    match problem {
        // Only when someone does something.
        UpdateDownload | UpdateDamaged | UpdateUnsafe | UpdateSave | UpdateStart | Write | Shell => 2,
        _ => 7,
    }
}

/// Notes a problem, unless the list has the same one from the last days. The list itself remembers,
/// also after a restart, and an emptied one notes it again.
#[track_caller]
pub fn note(problem: Problem, detail: impl Into<Detail>) {
    if keeper() != Keeper::Here {
        return;
    }
    // Several threads may note the same at once, and they mustn't all find the list without it.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    if !worth_asking() {
        return;
    }
    let (detail, spot) = (detail.into(), spot(Location::caller()));
    let number = match detail {
        Detail::None => String::new(),
        Detail::System(n) => format!("Windows error {n}"),
        Detail::Http(n) => format!("web answer {n}"),
        Detail::Files(n) => format!("files: {n}"),
        Detail::Page(l, c) => format!("page {l}:{c}"),
    };
    let today = today();
    let recent = |when: &str| day(when).is_some_and(|d| (today - d).abs() < quiet_days(problem));
    let same = |p: &Shown| p.code == problem as u16 && p.detail == number && p.spot == spot;
    if !problems::list().iter().any(|p| same(p) && p.version == env!("CARGO_PKG_VERSION") && recent(&p.when)) {
        problems::note(problem, detail);
    }
}

/// A list that is off or can't be read is read again for every question. A library with a lot of damage
/// would ask thousands of times, so then once a minute has to do.
fn worth_asking() -> bool {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if is_on() {
        *last = None;
        return true;
    }
    if last.is_some_and(|l| l.elapsed() < Duration::from_secs(60)) {
        return false;
    }
    *last = Some(Instant::now());
    true
}

fn today() -> i64 {
    std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs() / 86_400) as i64
}

/// "2026-12-13 …" as days since 1970.
fn day(when: &str) -> Option<i64> {
    let mut parts = when.get(..10)?.split('-').map(|n| n.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    // Years that start in March, so that the leap day comes last.
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    Some(365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719_468)
}

/// A file couldn't be written: a theme, the licences or a picture. From here, as the place would say which.
pub fn not_written(e: &std::io::Error) {
    note(Problem::Write, e);
}

/// What SQLite says went wrong with the library, in whatever Ongaku was doing with it. `words` can hold
/// a path or a question to the library, so only Windows' number is taken from it.
pub fn database(code: i32, words: &str) {
    // The main number, of which the others are kinds.
    let problem = match code & 0xff {
        11 | 26 => Problem::LibraryDamaged,
        // Not allowed, read-only, couldn't read or write, couldn't open.
        3 | 8 | 10 | 14 => Problem::LibraryAccess,
        13 => Problem::LibraryFull,
        // Busy, a question to it that makes no sense, and mere remarks.
        _ => return,
    };
    let number = windows_number(words);
    // SQLite tells the same again in its own words, after the one with Windows' number.
    static TOLD: Mutex<Option<Instant>> = Mutex::new(None);
    if problem == Problem::LibraryAccess {
        let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
        if number != Detail::None {
            *told = Some(Instant::now());
        } else if told.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
            return;
        }
    }
    note(problem, number);
}

/// The 5 in "os_win.c:47851: (5) winOpen(C:\…) - Access is denied".
fn windows_number(words: &str) -> Detail {
    let number = || {
        let (line, rest) = words.strip_prefix("os_win.c:")?.split_once(": (")?;
        let (n, _) = rest.split_once(") ")?;
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        (digits(line) && digits(n)).then(|| n.parse::<i32>().ok()).flatten().filter(|n| *n != 0)
    };
    number().map_or(Detail::None, Detail::System)
}

// ---- Windows --------------------------------------------------------------------------

/// Whether this is the only Ongaku that uses that folder. The name is held until the process ends.
fn first_in(dir: &Path) -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(security: *const c_void, owned: i32, name: *const u16) -> *mut c_void;
        fn GetLastError() -> u32;
    }
    const ALREADY_EXISTS: u32 = 183;
    let whole = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.into());
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in whole.to_string_lossy().to_lowercase().bytes() {
        h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    let name: Vec<u16> = format!("Local\\OngakuProblems-{h:016x}\0").encode_utf16().collect();
    unsafe { !CreateMutexW(std::ptr::null(), 0, name.as_ptr()).is_null() && GetLastError() != ALREADY_EXISTS }
}

/// Runs `start`, which starts a program. If that program's file is damaged, Windows would show a box of
/// its own and hold Ongaku up until someone closes it. This way the start just fails.
pub fn quietly<T>(start: impl FnOnce() -> T) -> T {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetThreadErrorMode(mode: u32, before: *mut u32) -> i32;
    }
    const FAIL_CRITICAL_ERRORS: u32 = 0x0001;
    const NO_OPEN_FILE_ERROR_BOX: u32 = 0x8000;
    let mut before = 0;
    let set = unsafe { SetThreadErrorMode(FAIL_CRITICAL_ERRORS | NO_OPEN_FILE_ERROR_BOX, &mut before) } != 0;
    let result = start();
    if set {
        unsafe { SetThreadErrorMode(before, std::ptr::null_mut()) };
    }
    result
}

/// Windows signs out or shuts down, and ends Ongaku without its usual way out: `last` saves what is
/// left to save. Call on the window's thread.
pub fn at_sign_out(hwnd: isize, last: fn()) {
    type SubclassProc = unsafe extern "system" fn(*mut c_void, u32, usize, isize, usize, usize) -> isize;
    #[link(name = "comctl32")]
    extern "system" {
        fn SetWindowSubclass(hwnd: *mut c_void, proc: SubclassProc, id: usize, data: usize) -> i32;
        fn DefSubclassProc(hwnd: *mut c_void, msg: u32, w: usize, l: isize) -> isize;
    }
    unsafe extern "system" fn heard(hwnd: *mut c_void, msg: u32, w: usize, l: isize, _: usize, last: usize) -> isize {
        const WM_ENDSESSION: u32 = 0x16;
        if msg == WM_ENDSESSION && w != 0 {
            // SAFETY: it is the function given below.
            let last: fn() = unsafe { std::mem::transmute(last) };
            last();
            problems::finish();
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
    unsafe { SetWindowSubclass(hwnd as *mut c_void, heard, 0x4F70, last as usize) };
}

/// Ongaku, its setup and its uninstaller work with files, shortcuts and settings that any program of
/// this person can change, so none of them goes on with "Run as administrator". The code to end with
/// right away, or None to go on. Ask before anything is read, written or handed over.
pub fn refused(quiet: bool) -> Option<i32> {
    let (say, code) = refusal(quiet, raised())?;
    if say {
        normal_start();
    }
    Some(code)
}

/// Whether to show the message, and the exit code. The quiet setup has no window: it only fails, and
/// has changed nothing.
fn refusal(quiet: bool, raised: bool) -> Option<(bool, i32)> {
    raised.then_some(if quiet { (false, 1) } else { (true, 0) })
}

#[test]
fn nothing_of_ongaku_runs_as_administrator() {
    for quiet in [false, true] {
        assert_eq!(refusal(quiet, false), None);
    }
    assert_eq!(refusal(false, true), Some((true, 0)));
    assert_eq!(refusal(true, true), Some((false, 1)));
}

/// One message, also when Explorer starts one Ongaku for each selected song.
fn normal_start() {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(owner: *mut c_void, text: *const u16, title: *const u16, kind: u32) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(security: *const c_void, owned: i32, name: *const u16) -> *mut c_void;
        fn GetLastError() -> u32;
    }
    const ERROR_ALREADY_EXISTS: u32 = 183;
    const INFORMATION: u32 = 0x40;
    const FOREGROUND: u32 = 0x10000;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (name, title) = (wide("Local\\Ongaku normal start"), wide("Ongaku"));
    let text = wide("Close this window and open Ongaku normally, without Run as administrator. This also applies to setup and removal.");
    // Windows takes the mutex back when the program ends.
    unsafe {
        let _shown = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if GetLastError() != ERROR_ALREADY_EXISTS {
            MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), INFORMATION | FOREGROUND);
        }
    }
}

/// Whether someone chose "Run as administrator". Not where Windows gives every program those rights.
pub fn raised() -> bool {
    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(process: *mut c_void, access: u32, token: *mut *mut c_void) -> i32;
        fn GetTokenInformation(token: *mut c_void, what: i32, into: *mut c_void, room: u32, size: *mut u32) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn CloseHandle(h: *mut c_void) -> i32;
    }
    const TOKEN_QUERY: u32 = 8;
    const TOKEN_ELEVATION_TYPE: i32 = 18;
    const FULL: i32 = 2;
    let (mut token, mut kind, mut size) = (std::ptr::null_mut(), 0i32, 0);
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return true;
        }
        let asked = GetTokenInformation(token, TOKEN_ELEVATION_TYPE, (&raw mut kind).cast(), 4, &mut size);
        CloseHandle(token);
        asked == 0 || kind == FULL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_counted_right() {
        assert_eq!(day("1970-01-01 00:00"), Some(0));
        assert_eq!(day("2024-02-29 12:00"), Some(19782));
        assert_eq!(day("2026-12-13 06:14"), Some(20800));
        assert_eq!(day("nothing"), None);
    }

    #[test]
    fn our_own_files_are_told_apart() {
        assert!(is_ours(file!()) && is_ours("crates\\ongaku-app\\src\\app\\books.rs"));
        for other in ["~\\.cargo\\registry\\src\\x\\symphonia-0.6.0\\src\\lib.rs", "/rustc/1/library/core/src/option.rs", ""] {
            assert!(!is_ours(other), "{other}");
        }
        assert!(TELLING.iter().all(|t| FILES.contains(t)));
    }

    #[test]
    fn the_library_gives_windows_number_only() {
        assert_eq!(windows_number(r"os_win.c:47851: (5) winOpen(C:\Users\Hanako\library.db) - Access is denied."), Detail::System(5));
        for words in [
            r"cannot open file at line 47881 of [873d4e274b]",
            r"os_win.c:47851: (0) winOpen(C:\x) - ",
            r"C:\Music\(5) Hana\os_win.c:1: (5) x",
            "os_win.c:12 Hana: (5) x",
            "os_win.c:1: (5 Hana) x",
            "os_win.c:1: (99999999999) x",
            "",
        ] {
            assert_eq!(windows_number(words), Detail::None, "{words}");
        }
    }

    #[test]
    fn a_damaged_program_only_fails_to_start() {
        let file = std::env::temp_dir().join(format!("ongaku-damaged-{}.exe", std::process::id()));
        std::fs::write(&file, b"MZ, and then nothing that could run").unwrap();
        let started = quietly(|| std::process::Command::new(&file).spawn().map(drop));
        std::fs::remove_file(&file).unwrap();
        assert!(started.is_err());
    }
}
