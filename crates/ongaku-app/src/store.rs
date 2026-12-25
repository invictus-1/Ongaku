//! The library on disk: one SQLite file (WAL) with every track's tags, its waveform peaks, likes,
//! playlists, play counts and the last session. Each thread that needs it opens its own
//! connection; writes are small and quick.

use ongaku_words::{count, fill, key, sentences, tr};
use std::path::{Path, PathBuf};

use anyhow::Result;
use ongaku_problems::{Detail, Problem, note};
use rusqlite::{Connection, OptionalExtension, params};

use crate::library::Track;

/// Where a book is: book seconds, its speed, and whether it was finished.
#[derive(Clone, Debug, PartialEq)]
pub struct BookState {
    pub position: f64,
    pub speed: f32,
    pub finished: bool,
    /// When it was last played (Unix seconds); 0 for never.
    pub last: i64,
}

impl Default for BookState {
    fn default() -> Self {
        Self { position: 0.0, speed: 1.0, finished: false, last: 0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bookmark {
    pub id: i64,
    /// The book's id (see `library::Book::id`).
    pub book: String,
    /// Book seconds.
    pub time: f64,
    pub note: String,
    /// When it was made (Unix seconds).
    pub at: i64,
}

/// `%LOCALAPPDATA%\Ongaku`, or `ONGAKU_DATA` (the self-test points it at its own folder).
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("ONGAKU_DATA") {
        return PathBuf::from(d);
    }
    std::env::var_os("LOCALAPPDATA").map(|a| PathBuf::from(a).join("Ongaku")).unwrap_or_else(|| PathBuf::from("."))
}

/// The data folder of the unit tests: one for all of them, away from the real one.
#[cfg(test)]
pub fn test_data() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        // The one of the last run goes first, unless another run is still in it.
        let mut dir = std::env::temp_dir().join("ongaku-tests");
        if dir.exists() && std::fs::remove_dir_all(&dir).is_err() {
            dir = std::env::temp_dir().join(format!("ongaku-tests-{}", std::process::id()));
        }
        std::fs::create_dir_all(dir.join("data")).unwrap();
        // The only place that sets it, before anything in a test asks for it.
        unsafe {
            std::env::set_var("ONGAKU_DATA", dir.join("data"));
            std::env::set_var("ONGAKU_AIMP_DIR", dir.join("none"));
        }
        dir
    })
    .clone()
}

/// Deletes a library and its journal.
fn remove_library(file: &Path) {
    for end in ["", "-wal", "-shm"] {
        let mut name = file.as_os_str().to_owned();
        name.push(end);
        let _ = std::fs::remove_file(PathBuf::from(name));
    }
}

/// The library's backups that aren't empty files, the best first: yesterday's if there is listening
/// in it, then the fullest of those that were set aside.
fn backups(dir: &Path) -> Vec<PathBuf> {
    let mut all: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|f| f.metadata().is_ok_and(|m| m.is_file() && m.len() > 0))
        .map(|f| (f.file_name().to_string_lossy().into_owned(), f.path()))
        .filter(|(name, _)| name == "library.bak" || name.starts_with("library.older") && name.ends_with(".bak"))
        .map(|(name, path)| {
            let kept = Kept::of(&path);
            ((name == "library.bak" && kept.is_some_and(|k| k.heard > 0), kept), path)
        })
        .collect();
    all.sort_by_key(|(worth, _)| std::cmp::Reverse(*worth));
    all.into_iter().map(|(_, path)| path).collect()
}

/// Gives the daily backup a name that no later one takes, and says which.
fn set_aside(dir: &Path) -> std::io::Result<String> {
    let mut name = "library.older.bak".to_string();
    let mut n = 1;
    while dir.join(&name).exists() {
        n += 1;
        name = format!("library.older-{n}.bak");
    }
    std::fs::rename(dir.join("library.bak"), dir.join(&name))?;
    Ok(name)
}

/// The library a repair set aside, for "Show the old library" (taken once).
static SET_ASIDE: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Where the library a repair kept at this start is, once.
pub fn set_aside_library() -> Option<PathBuf> {
    SET_ASIDE.lock().ok()?.take()
}

/// SQLite said the library or its backup is damaged, after it was opened.
static DAMAGE_SEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static DAMAGE_TOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// SQLite's own log: damage it finds while Ongaku reads, deeper inside a library that opened, is
/// told on screen once. Everything goes on to the list of problems.
pub fn sqlite_log(code: i32, words: &str) {
    if matches!(code & 0xff, 11 | 26) {
        DAMAGE_SEEN.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    ongaku_problems::database(code, words);
}

/// Forgets damage seen while the library was opened or repaired, which the start already told of.
pub fn damage_before_now() {
    DAMAGE_SEEN.store(false, std::sync::atomic::Ordering::Relaxed);
}

/// True once per session, the first time damage was seen since the start.
pub fn damage_news() -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    DAMAGE_SEEN.load(Relaxed) && !DAMAGE_TOLD.swap(true, Relaxed)
}

// ---------- the backups, for a person to choose from ----------

/// Which library or backup a file is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Now,
    Daily,
    Older,
    /// The one that was in use until the listener went back to a backup.
    Before,
    /// Made before likes and counts went along with songs that were moved.
    Moved,
    /// One a repair took out of use, as it had lost its listening.
    Emptied,
}

/// One line of the backups page.
#[derive(Clone, Debug, PartialEq)]
pub struct Shelf {
    pub name: String,
    pub kind: Kind,
    /// When it was last written (Unix seconds).
    pub at: i64,
    /// None if it can't be read.
    pub holds: Option<Holds>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Holds {
    pub songs: usize,
    pub plays: usize,
    pub likes: usize,
    pub playlists: usize,
}

/// Only these exact names, never a path: the choice is read back from a file.
fn kind_of(name: &str) -> Option<Kind> {
    if name == "library.bak" {
        return Some(Kind::Daily);
    }
    [("library.older", ".bak", Kind::Older), ("library.moved", ".bak", Kind::Moved), ("library.before", ".db", Kind::Before), ("library.emptied", ".db", Kind::Emptied)].into_iter().find_map(|(start, end, kind)| {
        let n = name.strip_prefix(start)?.strip_suffix(end)?;
        let numbered = n.strip_prefix('-').is_some_and(|d| !d.is_empty() && d.len() < 7 && d.bytes().all(|b| b.is_ascii_digit()));
        (n.is_empty() || numbered).then_some(kind)
    })
}

/// The library in use, then everything that could take its place, newest first. Changes nothing.
pub fn shelf(dir: &Path) -> Vec<Shelf> {
    let look = |name: &str, kind| {
        let file = dir.join(name);
        let at = std::fs::metadata(&file).ok().filter(|m| m.is_file() && m.len() > 0)?.modified().ok()?;
        let holds = Connection::open_with_flags(&file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok().and_then(|db| {
            let sql = "SELECT (SELECT COUNT(*) FROM tracks), (SELECT COALESCE(SUM(count), 0) FROM plays), (SELECT COUNT(*) FROM liked), (SELECT COUNT(*) FROM playlists)";
            db.query_row(sql, [], |r| Ok(Holds { songs: r.get::<_, i64>(0)? as usize, plays: r.get::<_, i64>(1)? as usize, likes: r.get::<_, i64>(2)? as usize, playlists: r.get::<_, i64>(3)? as usize })).ok()
        });
        Some(Shelf { name: name.into(), kind, at: at.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64), holds })
    };
    let names = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|f| f.file_name().into_string().ok());
    let mut all: Vec<Shelf> = names.filter_map(|n| look(&n, kind_of(&n)?)).collect();
    all.sort_by_key(|s| std::cmp::Reverse(s.at));
    look("library.db", Kind::Now).into_iter().chain(all).collect()
}

const CHOICE: &str = "library.choice";
/// In the library: which choice brought it here, and how much listening the fullest had then.
const CHOSEN: &str = "chosen";
const CHOSEN_OVER: &str = "chosen-over";

/// Notes that this backup is to take the library's place at the next start, before anything has the
/// library open.
pub fn choose(dir: &Path, name: &str) -> std::io::Result<()> {
    if kind_of(name).is_none() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let stamp = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_nanos());
    let tmp = dir.join("library.choice.tmp");
    std::fs::write(&tmp, format!("{name}\n{stamp}"))?;
    std::fs::rename(tmp, dir.join(CHOICE))
}

/// Takes the choice back.
pub fn unchoose(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(CHOICE));
}

/// Puts the backup the listener chose in the library's place, and keeps the one that was there as
/// `library.before.db`. Says what became of it; None if nothing was chosen.
fn take_chosen(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(CHOICE)).ok()?;
    let (name, stamp) = text.split_once('\n').unwrap_or((&text, ""));
    let done = |kept: Option<String>| {
        let kept = kept.map_or(String::new(), |k| fill("The one before it is kept as {name}, under Settings › Library › Backups.", &[("name", &k)]));
        sentences(&[tr("Ongaku uses the library you chose."), &kept])
    };
    let file = dir.join("library.db");
    // A start that was cut off just before the choice was crossed off.
    let there = || Connection::open_with_flags(&file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?.query_row("SELECT value FROM state WHERE key = ?1", [CHOSEN], |r| r.get::<_, String>(0)).ok();
    let said = if file.is_file() && !stamp.is_empty() && there().as_deref() == Some(stamp) {
        done(None)
    } else {
        match put_chosen(dir, name, stamp) {
            Ok(kept) => done(kept),
            Err(e) => {
                log::warn!("the chosen backup: {e:#}");
                note(Problem::LibraryOpen, e.downcast_ref::<std::io::Error>().map_or(Detail::None, Detail::from));
                remove_library(&dir.join("library.part"));
                tr("The library you chose couldn't be used, so nothing was changed.").into()
            }
        }
    };
    unchoose(dir);
    Some(said)
}

fn put_chosen(dir: &Path, name: &str, stamp: &str) -> Result<Option<String>> {
    anyhow::ensure!(kind_of(name).is_some(), "not one of the backups");
    let (file, part, from) = (dir.join("library.db"), dir.join("library.part"), dir.join(name));
    let_go(&file, std::time::Duration::from_secs(10))?;
    let fullest = backups(dir).iter().chain([&file, &from]).filter_map(|f| Kept::of(f)).map(|k| k.heard).max().unwrap_or(0);
    // A copy beside the library, tried whole, before anything is moved.
    remove_library(&part);
    patiently(|| std::fs::copy(&from, &part))?;
    match patiently(|| std::fs::copy(dir.join(format!("{name}-wal")), dir.join("library.part-wal"))) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    let mut rights = std::fs::metadata(&part)?.permissions();
    if rights.readonly() {
        #[expect(clippy::permissions_set_readonly_false, reason = "Ongaku is for Windows only")]
        rights.set_readonly(false);
        std::fs::set_permissions(&part, rights)?;
    }
    let s = Store::open_at(&part)?;
    let well: String = s.db.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
    anyhow::ensure!(well == "ok" && s.kept().is_some(), "it is damaged");
    s.write_down(&Change::State(CHOSEN.into(), stamp.into()))?;
    s.write_down(&Change::State(CHOSEN_OVER.into(), fullest.to_string()))?;
    let busy: i64 = s.db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))?;
    s.db.close().map_err(|(_, e)| e)?;
    // All of it is in the one file now. An empty journal that something still looks at holds nothing.
    anyhow::ensure!(busy == 0 && std::fs::metadata(dir.join("library.part-wal")).map_or(0, |m| m.len()) == 0, "its journal is still beside it");
    // The library that goes takes its journal in first, so one file is all of it.
    if file.is_file() {
        drop(Store::open_at(&file));
    }
    let kept = free_name(dir, "before")?;
    place_library(dir, &kept, Some(&part))?;
    Ok(dir.join(&kept).is_file().then_some(kept))
}

/// Waits until no program has the library open. The Ongaku that made room for this one may take
/// seconds to be gone altogether, and until then its library can't be moved.
fn let_go(file: &Path, limit: std::time::Duration) -> std::io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    const DELETE: u32 = 0x1_0000;
    let since = std::time::Instant::now();
    for end in ["", "-wal", "-shm"] {
        let mut name = file.as_os_str().to_owned();
        name.push(end);
        // Asks for what moving it needs. Shared with everybody, so nobody is kept out meanwhile.
        while let Err(e) = std::fs::OpenOptions::new().access_mode(DELETE).share_mode(7).open(&name) {
            if !matches!(e.raw_os_error(), Some(32 | 33)) {
                break;
            }
            if since.elapsed() > limit {
                return Err(e);
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    Ok(())
}

/// Which backup took the library's place.
enum Back {
    Yesterdays,
    Older,
    /// There was none that works. The place is free for a new library.
    None,
}

/// Clears the library's place (see `Store::from_backup`) and puts the best backup there. An emptied
/// library still works, so it only makes room for a backup that works too.
fn put_back(dir: &Path, word: &str) -> std::io::Result<(Back, String)> {
    let (part, bak) = (dir.join("library.part"), dir.join("library.bak"));
    // If another program has yesterday's for itself, an older one mustn't win.
    if let Err(e) = patiently(|| std::fs::File::open(&bak))
        && matches!(e.raw_os_error(), Some(32 | 33))
    {
        return Err(e);
    }
    let mut back = Back::None;
    for backup in backups(dir) {
        // Without listening in it, it isn't what an emptied library lost.
        if word == "emptied" && Kept::of(&backup).is_none_or(|k| k.heard == 0) {
            continue;
        }
        // Copied and tried beside the library first, so half a copy or a bad one takes nothing's
        // place.
        remove_library(&part);
        match patiently(|| std::fs::copy(&backup, &part)) {
            Ok(_) => {}
            // Not allowed, or the disk can't read it any more (bad sectors, a damaged folder): that
            // won't change by itself.
            Err(e) if matches!(e.raw_os_error(), Some(5 | 23 | 27 | 483 | 1117 | 1392)) => continue,
            Err(e) => return Err(e),
        }
        // A write-protected backup gives a write-protected copy.
        let mut rights = std::fs::metadata(&part)?.permissions();
        if rights.readonly() {
            #[expect(clippy::permissions_set_readonly_false, reason = "Ongaku is for Windows only")]
            rights.set_readonly(false);
            std::fs::set_permissions(&part, rights)?;
        }
        match Store::open_at(&part) {
            Ok(_) => {
                back = if backup == bak { Back::Yesterdays } else { Back::Older };
                break;
            }
            Err(e) if for_now(&e) => return Err(std::io::Error::other(e)),
            Err(_) => {}
        }
    }
    let none = matches!(back, Back::None);
    if none {
        remove_library(&part);
        if word == "emptied" {
            return Ok((back, String::new()));
        }
    }
    let kept = free_name(dir, word)?;
    place_library(dir, &kept, (!none).then_some(part.as_path()))?;
    Ok((back, kept))
}

/// A name for a library that is kept. A second repair must not replace a previous library or mix
/// their journals. Even when only a side file survived, keep that whole name for its owner.
fn free_name(dir: &Path, word: &str) -> std::io::Result<String> {
    let mut kept = format!("library.{word}.db");
    let mut n = 1;
    'name: loop {
        for end in ["", "-wal", "-shm", "-journal"] {
            match std::fs::symlink_metadata(dir.join(format!("{kept}{end}"))) {
                Ok(_) => {
                    n += 1;
                    kept = format!("library.{word}-{n}.db");
                    continue 'name;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        return Ok(kept);
    }
}

// A name that was free a moment ago might now hold another program's file.
// MoveFileW won't replace it, on the way out or on the way back.
fn move_new(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileW(from: *const u16, to: *const u16) -> i32;
    }
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let (a, b) = (wide(from), wide(to));
    if unsafe { MoveFileW(a.as_ptr(), b.as_ptr()) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

fn place_library(dir: &Path, kept: &str, replacement: Option<&Path>) -> std::io::Result<()> {
    let mut moved = Vec::new();
    let mut place = || {
        for end in ["-wal", "-shm", "-journal", ""] {
            let (from, to) = (dir.join(format!("library.db{end}")), dir.join(format!("{kept}{end}")));
            match patiently(|| move_new(&from, &to)) {
                Ok(()) => moved.push((from, to)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        if let Some(part) = replacement {
            patiently(|| move_new(part, &dir.join("library.db")))?;
        }
        Ok(())
    };
    if let Err(e) = place() {
        // This includes the final move. On retry the original library still tells us
        // why the repair was needed. A failed rollback must not be reported as success.
        let mut failure = None;
        for (from, to) in moved.iter().rev() {
            if let Err(err) = patiently(|| move_new(to, from)) {
                // If the main file cannot come back, leave its journals beside it.
                if from == &dir.join("library.db") { return Err(err); }
                failure = Some(err);
            }
        }
        return Err(failure.unwrap_or(e));
    }
    Ok(())
}

#[test]
fn final_move_failure_keeps_the_reason_and_the_whole_family() {
    let dir = std::env::temp_dir().join(format!("ongaku-final-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let kept = "library.damaged-2.db";
    let parts = ["", "-wal", "-shm", "-journal"];
    std::fs::write(dir.join("library.damaged.db"), b"earlier").unwrap();
    for end in parts {
        std::fs::write(dir.join(format!("library.db{end}")), format!("damaged{end}")).unwrap();
    }
    // No replacement at the final step. The first repair's file must stay untouched.
    assert!(place_library(&dir, kept, Some(&dir.join("missing.part"))).is_err());
    for end in parts {
        assert_eq!(std::fs::read(dir.join(format!("library.db{end}"))).unwrap(), format!("damaged{end}").as_bytes());
        assert!(!dir.join(format!("{kept}{end}")).exists());
    }
    let part = dir.join("library.part");
    std::fs::write(&part, b"replacement").unwrap();
    place_library(&dir, kept, Some(&part)).unwrap();
    assert_eq!(std::fs::read(dir.join("library.db")).unwrap(), b"replacement");
    assert_eq!(std::fs::read(dir.join("library.damaged.db")).unwrap(), b"earlier");
    for end in parts {
        assert_eq!(std::fs::read(dir.join(format!("{kept}{end}"))).unwrap(), format!("damaged{end}").as_bytes());
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The disk or another program is in the way, and may not be the next time.
fn for_now(e: &anyhow::Error) -> bool {
    use rusqlite::ErrorCode::*;
    let code = e.downcast_ref::<rusqlite::Error>().and_then(|e| e.sqlite_error_code());
    matches!(code, Some(DatabaseBusy | DatabaseLocked | DiskFull | CannotOpen | SystemIoFailure | OutOfMemory))
}

/// Part of the file isn't a library any more.
fn damaged(e: &rusqlite::Error) -> bool {
    use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
    matches!(e.sqlite_error_code(), Some(DatabaseCorrupt | NotADatabase))
}

fn is_damage(e: &anyhow::Error) -> bool {
    e.downcast_ref::<rusqlite::Error>().is_some_and(damaged)
}

/// Does something with a file another program (a virus scanner) may be holding for a moment.
fn patiently<T>(mut what: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut tries = 0;
    loop {
        match what() {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && tries < 10 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            r => return r,
        }
    }
}

pub struct Store {
    db: Connection,
    later: std::cell::RefCell<Later>,
}

/// Something the listener did, to be written down.
#[derive(Clone, Debug)]
enum Change {
    Liked { path: PathBuf, on: bool, at: i64 },
    Play { path: PathBuf, at: i64 },
    Listen { path: PathBuf, book: bool, started: i64, seconds: f64 },
    BookPlace(String, BookState),
    BookAlbum(u64, bool),
    Bookmark(Bookmark),
    NoBookmark(i64),
    Playlist(Playlist, usize),
    NoPlaylist(i64),
    State(String, String),
}

impl Change {
    /// The later one says everything the earlier one did.
    fn replaces(&self, earlier: &Change) -> bool {
        use Change::*;
        match (self, earlier) {
            (Liked { path: a, .. }, Liked { path: b, .. }) => a == b,
            (BookPlace(a, _), BookPlace(b, _)) => a == b,
            (BookAlbum(a, _), BookAlbum(b, _)) => a == b,
            (Bookmark(a), Bookmark(b)) => a.id == b.id,
            (Playlist(a, _), Playlist(b, _)) => a.id == b.id,
            (State(a, _), State(b, _)) => a == b,
            _ => false,
        }
    }
}

/// What Ongaku would still write down if it ended now. Windows shutting down leaves no time to ask
/// the window, so this is kept ready, renewed every second.
#[derive(Default)]
pub struct Going {
    /// The song or book file being heard: since when, and how many seconds of it aren't saved yet.
    pub listen: Option<(PathBuf, bool, i64, f64)>,
    pub position: Option<f64>,
    pub book: Option<(String, BookState)>,
    pub settings: Option<crate::settings::Settings>,
}

pub static GOING: std::sync::Mutex<Option<Going>> = std::sync::Mutex::new(None);

/// Windows is shutting down.
pub fn last_words() {
    let Some(g) = GOING.lock().ok().and_then(|mut g| g.take()) else { return };
    if let Some(s) = &g.settings {
        s.save();
    }
    if let Ok(s) = Store::open() {
        // Windows waits five seconds at most.
        let _ = s.db.busy_timeout(std::time::Duration::from_secs(1));
        g.write(&s);
    }
}

impl Going {
    fn write(&self, s: &Store) {
        if let Some((path, book, started, seconds)) = self.listen.as_ref().filter(|l| l.3 >= 1.0) {
            s.add_listen(path, *book, *started, *seconds);
        }
        if let Some(p) = self.position {
            s.set("position", &format!("{p:.2}"));
        }
        if let Some((id, state)) = &self.book {
            s.set_book_state(id, state);
        }
    }
}

/// What couldn't be saved yet, in order.
#[derive(Default)]
struct Later {
    queue: std::collections::VecDeque<Change>,
    /// Nothing may be written until there is a copy of the damaged library.
    held: bool,
    /// The listener knows.
    told: bool,
    why: &'static str,
}

/// Why a backup took the library's place.
const DAMAGED: &str = key("The library file was damaged.");
const GONE: &str = key("The library file was gone.");
const EMPTIED: &str = key("The library had lost its listening history.");

const FULL_DISK: &str = key("The disk is full, so Ongaku can't save your changes just now. It keeps them and tries again by itself.");
const NOT_SAVED: &str = key("Ongaku can't save your changes just now. It keeps them and tries again by itself.");

/// What could be read of a table.
pub struct Found<T> {
    pub rows: Vec<T>,
    /// How many rows couldn't be: None if there are some, but nothing says how many.
    pub lost: Option<usize>,
}

/// How much of a damaged library couldn't be read, by kind.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unread {
    /// (one of them, several of them, how many)
    parts: Vec<(&'static str, &'static str, Option<usize>)>,
    /// The copy of the damaged library: None while there is none.
    pub kept: Option<String>,
}

impl Unread {
    /// Takes the rows, and notes how many are missing.
    pub fn take<T>(&mut self, one: &'static str, many: &'static str, found: Result<Found<T>>) -> Vec<T> {
        let Found { rows, lost } = found.unwrap_or_else(|e| {
            log::warn!("library: {many}: {e:#}");
            Found { rows: Vec::new(), lost: None }
        });
        if lost != Some(0) {
            self.parts.push((one, many, lost));
        }
        rows
    }

    pub fn any(&self) -> bool {
        !self.parts.is_empty()
    }

    pub fn add(&mut self, other: Unread) {
        for p in other.parts {
            if !self.parts.iter().any(|q| q.0 == p.0) {
                self.parts.push(p);
            }
        }
        self.kept = other.kept.or(self.kept.take());
    }

    /// For the person: what is missing, and where the damaged library is.
    pub fn words(&self) -> String {
        let parts: Vec<String> = self
            .parts
            .iter()
            .map(|&(one, many, n)| match (one, n) {
                ("like", Some(n)) => count("{n} likes", n as u64, &[]),
                ("like", None) => tr("some likes").into(),
                ("playlist", Some(n)) => count("{n} playlists", n as u64, &[]),
                ("playlist", None) => tr("some playlists").into(),
                ("book's place", Some(n)) => count("{n} book places", n as u64, &[]),
                ("book's place", None) => tr("some book places").into(),
                ("bookmark", Some(n)) => count("{n} bookmarks", n as u64, &[]),
                ("bookmark", None) => tr("some bookmarks").into(),
                ("play count", Some(n)) => count("{n} play counts", n as u64, &[]),
                ("play count", None) => tr("some play counts").into(),
                ("song", Some(n)) => count("{n} songs", n as u64, &[]),
                ("song", None) => tr("some songs").into(),
                _ => many.to_string(),
            })
            .collect();
        let kept = match &self.kept {
            Some(name) => fill("The damaged library is kept as {name}.", &[("name", name)]),
            None => tr("Nothing new is saved until a copy of the damaged library can be made: check that the disk isn't full.").into(),
        };
        let lost = fill("Part of Ongaku's library is damaged, and this couldn't be read: {list}. Everything else is here, and your music files are fine.", &[("list", &ongaku_words::list(&parts))]);
        sentences(&[&lost, &kept])
    }
}

/// How much a library holds that can't be found again by reading the music.
/// The fuller of two is the one with more listening, then the one with more made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Kept {
    /// Plays and stretches of listening. Nothing in Ongaku deletes these.
    heard: i64,
    /// Likes, playlists, bookmarks and books that were begun.
    made: i64,
}

impl Kept {
    /// From a file nobody has open, changing nothing. None if there is none, or it can't be read.
    fn of(file: &Path) -> Option<Self> {
        // SQLite would report one that isn't there, and that would end up in the problem log.
        if !file.is_file() {
            return None;
        }
        Self::ask(&Connection::open_with_flags(file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?)
    }

    fn ask(db: &Connection) -> Option<Self> {
        let sum = "SELECT (SELECT COUNT(*) FROM listens) + (SELECT COALESCE(SUM(count), 0) FROM plays),
            (SELECT COUNT(*) FROM liked) + (SELECT COUNT(*) FROM playlists) + (SELECT COUNT(*) FROM bookmarks) + (SELECT COUNT(*) FROM books)";
        db.query_row(sum, [], |r| Ok(Self { heard: r.get(0)?, made: r.get(1)? })).ok()
    }
}

/// A track as the scan last saw it: enough to tell whether the file changed.
pub struct Seen {
    pub id: i64,
    pub mtime: i64,
    pub size: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub items: Vec<PathBuf>,
    /// A smart playlist's rules; it keeps no items of its own.
    pub rules: Option<crate::smart::Smart>,
    /// Rules this version can't read (a newer Ongaku wrote them), kept as they are.
    pub unread_rules: String,
}

/// One year of listening, for Wrapped (see `Store::recap`). Times are local.
#[derive(Clone, Debug, Default)]
pub struct Recap {
    pub year: i32,
    /// Seconds of music and plays in the year.
    pub music: f64,
    pub plays: u64,
    /// The same year before, for comparison.
    pub last_year: f64,
    pub book_secs: f64,
    /// Seconds by audiobook file.
    pub book_files: Vec<(PathBuf, f64)>,
    /// By month, hour of the day and day of the week (0 is Sunday).
    pub months: [f64; 12],
    pub hours: [f64; 24],
    pub weekdays: [f64; 7],
    /// Every day with music, as "2026-12-04", in order.
    pub days: Vec<String>,
    /// The day with the most music, and how much.
    pub top_day: Option<(String, f64)>,
    /// The year's first song, and the day.
    pub first: Option<(PathBuf, String)>,
    /// Seconds and plays by file.
    pub secs: Vec<(PathBuf, f64)>,
    pub plays_by_path: Vec<(PathBuf, u32)>,
    /// Every year with any music, newest first.
    pub years: Vec<i32>,
}

/// What the Stats page is made from (see `Store::stats`).
#[derive(Clone, Debug, Default)]
pub struct Stats {
    /// Seconds of music this hour, today, this month, this year and in all.
    pub music: [f64; 5],
    /// Plays in the same periods.
    pub plays: [u64; 5],
    pub book_secs: f64,
    pub books_finished: u32,
    /// The day of the first listen kept, as a local date.
    pub since: Option<String>,
    /// Music by hour of the day, and by day of the week (0 is Sunday).
    pub by_hour: [f64; 24],
    pub by_weekday: [f64; 7],
    /// The last twelve months, oldest first: ("2026-12", seconds).
    pub months: Vec<(String, f64)>,
    /// Today and every day with any music, as local dates ("2026-12-04").
    pub today: String,
    pub days: Vec<String>,
    /// Seconds of listening, and (plays, last played), by file.
    pub secs: Vec<(PathBuf, f64)>,
    pub plays_by_path: Vec<(PathBuf, u32, i64)>,
    pub now: i64,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS tracks (
    id INTEGER PRIMARY KEY,
    path TEXT NOT NULL UNIQUE,
    mtime INTEGER NOT NULL,
    size INTEGER NOT NULL,
    title TEXT NOT NULL,
    artist TEXT NOT NULL,
    album TEXT NOT NULL,
    album_artist TEXT NOT NULL,
    number INTEGER NOT NULL,
    disc INTEGER NOT NULL,
    year INTEGER,
    duration REAL NOT NULL,
    codec TEXT NOT NULL,
    bits INTEGER,
    rate INTEGER,
    peaks BLOB
);
CREATE TABLE IF NOT EXISTS liked (path TEXT PRIMARY KEY, at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS plays (path TEXT PRIMARY KEY, count INTEGER NOT NULL, last INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS playlists (id INTEGER PRIMARY KEY, name TEXT NOT NULL, position INTEGER NOT NULL, items TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS books (id TEXT PRIMARY KEY, position REAL NOT NULL, speed REAL NOT NULL, finished INTEGER NOT NULL, last INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS bookmarks (id INTEGER PRIMARY KEY, book TEXT NOT NULL, time REAL NOT NULL, note TEXT NOT NULL, at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS book_albums (key INTEGER PRIMARY KEY);
-- Listening, a minute or less at a time: what played, from when, for how many seconds.
CREATE TABLE IF NOT EXISTS listens (id INTEGER PRIMARY KEY, path TEXT NOT NULL, book INTEGER NOT NULL, started INTEGER NOT NULL, seconds REAL NOT NULL);
CREATE INDEX IF NOT EXISTS listens_started ON listens (started);
-- Each counted play, with its time, so plays can be counted by period.
CREATE TABLE IF NOT EXISTS play_events (path TEXT NOT NULL, at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS play_events_at ON play_events (at);
-- What tells a song file from every other (see moved.rs), so it is known again in another place.
-- `since`: when it came into the library, 0 for the ones from before; `gone`: when it went missing;
-- `volume`: the disk it is on.
CREATE TABLE IF NOT EXISTS marks (path TEXT PRIMARY KEY, mtime INTEGER NOT NULL, size INTEGER NOT NULL, hash TEXT, since INTEGER NOT NULL, gone INTEGER NOT NULL DEFAULT 0, volume INTEGER NOT NULL DEFAULT 0);
-- LRCLIB's answers: 'found' with the LRC text, 'none' or 'instrumental', and when.
CREATE TABLE IF NOT EXISTS lyrics (path TEXT PRIMARY KEY, kind TEXT NOT NULL, text TEXT NOT NULL, at INTEGER NOT NULL);
";

/// Schema 2 added the narrator (composer tag) and embedded chapters to tracks. Stored files are
/// marked unseen so the next scan reads their tags again.
fn migrate(db: &Connection) -> Result<()> {
    let v: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if v < 2 {
        let cols: Vec<String> = db.prepare("PRAGMA table_info(tracks)")?.query_map([], |r| r.get::<_, String>(1))?.collect::<rusqlite::Result<_>>()?;
        if !cols.iter().any(|c| c == "composer") {
            db.execute_batch("ALTER TABLE tracks ADD COLUMN composer TEXT NOT NULL DEFAULT ''; ALTER TABLE tracks ADD COLUMN chapters TEXT NOT NULL DEFAULT '';")?;
        }
        db.execute_batch("UPDATE tracks SET mtime = 0; PRAGMA user_version = 2;")?;
    }
    // Schema 3: when each song was added. Songs already stored take their file's creation time,
    // which is when it came to this computer.
    if v < 3 {
        let cols: Vec<String> = db.prepare("PRAGMA table_info(tracks)")?.query_map([], |r| r.get::<_, String>(1))?.collect::<rusqlite::Result<_>>()?;
        if !cols.iter().any(|c| c == "added") {
            db.execute_batch("ALTER TABLE tracks ADD COLUMN added INTEGER NOT NULL DEFAULT 0;")?;
        }
        let rows: Vec<(i64, String, i64)> = db.prepare("SELECT id, path, mtime FROM tracks WHERE added = 0")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
        let tx = db.unchecked_transaction()?;
        {
            let mut up = tx.prepare("UPDATE tracks SET added = ?2 WHERE id = ?1")?;
            for (id, path, mtime) in rows {
                up.execute(params![id, added_at(Path::new(&path), mtime)])?;
            }
        }
        tx.execute_batch("PRAGMA user_version = 3;")?;
        tx.commit()?;
    }
    // Schema 4: smart playlists keep their rules (JSON) beside the name.
    if v < 4 {
        let cols: Vec<String> = db.prepare("PRAGMA table_info(playlists)")?.query_map([], |r| r.get::<_, String>(1))?.collect::<rusqlite::Result<_>>()?;
        if !cols.iter().any(|c| c == "rules") {
            db.execute_batch("ALTER TABLE playlists ADD COLUMN rules TEXT NOT NULL DEFAULT '';")?;
        }
        db.execute_batch("PRAGMA user_version = 4;")?;
    }
    if db.prepare("SELECT volume FROM marks").is_err() {
        db.execute_batch("ALTER TABLE marks ADD COLUMN volume INTEGER NOT NULL DEFAULT 0;")?;
    }
    Ok(())
}

/// When a file came to this computer: its creation time, never later than now. A file that
/// can't be read gives its modified time.
fn added_at(path: &Path, mtime: i64) -> i64 {
    std::fs::metadata(path)
        .ok()
        .and_then(|m| m.created().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(mtime, |d| d.as_secs() as i64)
        .min(now())
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// A playlist's songs and rules as they are stored.
/// What is known of a song file, by its content.
pub struct Mark {
    pub path: PathBuf,
    pub mtime: i64,
    pub size: u64,
    /// None until it is worked out; empty if the file has nothing that tells it apart.
    pub hash: Option<String>,
    pub since: i64,
    pub gone: i64,
    /// The disk it is on (see `moved::Disks`), 0 if not known.
    pub volume: i64,
}

/// Puts songs that were moved in a playlist where they were. One that is in it already stays alone.
pub fn follow_items(items: &mut [PathBuf], moved: &[(PathBuf, PathBuf)]) -> bool {
    let to: std::collections::HashMap<&Path, &PathBuf> = moved.iter().map(|(a, b)| (a.as_path(), b)).collect();
    let there: std::collections::HashSet<PathBuf> = items.iter().cloned().collect();
    let mut changed = false;
    for p in items {
        if let Some(&new) = to.get(p.as_path()).filter(|n| !there.contains(**n)) {
            *p = new.clone();
            changed = true;
        }
    }
    changed
}

fn playlist_text(p: &Playlist) -> (String, String) {
    let items = p.items.iter().map(|i| path_str(i) + "\n").collect();
    (items, p.rules.as_ref().and_then(|r| serde_json::to_string(r).ok()).unwrap_or_else(|| p.unread_rules.clone()))
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

// Only the startup connection may create or repair the library. A scanner or
// lyrics lookup must never undo a decision to leave a failed repair alone.
static LIBRARY_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[test]
fn workers_wait_for_repair() {
    let file = std::env::temp_dir().join(format!("absent-ongaku-{}.db", std::process::id()));
    assert!(!file.exists());
    let session = Store::worker(&file, false).unwrap();
    assert!(session.tracks().unwrap().is_empty());
    assert!(session.db.path().unwrap_or_default().is_empty());
    assert!(Store::worker(&file, true).is_err());
    assert!(!file.exists());
}

impl Store {
    pub fn allow_workers(&self) {
        LIBRARY_READY.store(true, std::sync::atomic::Ordering::Release);
    }

    pub fn open() -> Result<Self> {
        Self::worker(&data_dir().join("library.db"), LIBRARY_READY.load(std::sync::atomic::Ordering::Acquire))
    }

    fn worker(file: &Path, ready: bool) -> Result<Self> {
        if !ready {
            // The scanner can still display this session's tracks.
            return Self::open_at(Path::new(":memory:"));
        }
        let db = Connection::open_with_flags(file, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        Ok(Self { db, later: Default::default() })
    }

    /// Opens the library at launch. The last daily backup takes its place if the file is no longer a
    /// library (a power cut, a bad disk), if it's gone, or if it has lost all its listening; the text
    /// says what happened.
    /// Before that, a backup the listener chose takes its place.
    pub fn open_or_repair(dir: &Path) -> (Option<Self>, Option<String>) {
        let chosen = take_chosen(dir);
        let (store, said) = Self::open_checked(dir);
        (store, [chosen, said].into_iter().flatten().reduce(|a, b| format!("{a}\n{b}")))
    }

    fn open_checked(dir: &Path) -> (Option<Self>, Option<String>) {
        let (file, bak) = (dir.join("library.db"), dir.join("library.bak"));
        let gone = match std::fs::metadata(&file) {
            Ok(m) => m.is_file() && m.len() == 0,
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        };
        if gone && !backups(dir).is_empty() {
            // A repair that was cut off had moved it away already.
            let moved = std::fs::read_dir(dir).into_iter().flatten().flatten().any(|f| f.file_name().to_string_lossy().starts_with("library.damaged"));
            return Self::from_backup(dir, "gone", if moved { DAMAGED } else { GONE });
        }
        let opened = std::fs::create_dir_all(dir).map_err(anyhow::Error::from).and_then(|_| Self::open_at(&file));
        let e = match opened {
            // Fuller backups the listener chose this one over are no sign of a loss.
            Ok(s) => match (s.chosen_over(), s.kept().map(|k| k.heard)) {
                // An Ongaku before 0.5.0 began anew here, or a repair didn't work the last time.
                (known, Some(0)) if backups(dir).first().and_then(|b| Kept::of(b)).is_some_and(|b| b.heard > known.max(0)) => {
                    drop(s);
                    return Self::from_backup(dir, "emptied", EMPTIED);
                }
                // The same, and it was used since. Both have something, so a person has to look.
                (known, Some(heard)) if heard > 0 && Kept::of(&bak).is_some_and(|b| b.heard > known.max(heard)) => {
                    let Ok(name) = set_aside(dir) else { return (Some(s), None) };
                    note(Problem::LibraryLess, Detail::None);
                    return (Some(s), Some(fill("The library holds less than its last backup, so something may have been lost. That backup is kept beside it as {name}.", &[("name", &name)])));
                }
                _ => return (Some(s), None),
            },
            Err(e) => e,
        };
        use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
        let damaged = e.downcast_ref::<rusqlite::Error>().and_then(|e| e.sqlite_error_code()).is_some_and(|c| matches!(c, DatabaseCorrupt | NotADatabase));
        if !damaged {
            note(Problem::LibraryOpen, Detail::None);
            return (None, Some(fill("Ongaku couldn't open its library ({error}). Likes, playlists and book places from this session won't be kept.", &[("error", &e)])));
        }
        Self::from_backup(dir, "damaged", DAMAGED)
    }

    /// Puts the best backup in the library's place, or starts a new library if there is none that
    /// works. What was there is kept as `library.<word>.db`. If the disk or another program is in the
    /// way, nothing is opened, so that the next start can try again.
    fn from_backup(dir: &Path, word: &str, why: &'static str) -> (Option<Self>, Option<String>) {
        let back = put_back(dir, word);
        let store = back.as_ref().ok().and_then(|_| Self::open_at(&dir.join("library.db")).ok());
        let (Ok((back, name)), Some(store)) = (back, store) else {
            remove_library(&dir.join("library.part"));
            note(Problem::LibraryOpen, Detail::None);
            let said = sentences(&[tr(why), tr("Nothing could be put in its place just now. Likes, playlists and book places from this session won't be kept. Check that the disk isn't full. Ongaku tries again at the next start.")]);
            return (None, Some(said));
        };
        if word == "emptied" && matches!(back, Back::None) {
            return (Some(store), None);
        }
        note(if word == "damaged" { Problem::LibraryReplaced } else { Problem::LibraryGone }, Detail::None);
        let what = match back {
            Back::Yesterdays => tr("The last daily backup is back in place."),
            Back::Older => tr("An earlier backup is back in place."),
            Back::None => tr("Ongaku started a new library."),
        };
        let kept = if word == "gone" {
            String::new()
        } else {
            if let Ok(mut s) = SET_ASIDE.lock() {
                *s = Some(dir.join(&name));
            }
            fill("What was there is kept as {name}.", &[("name", &name)])
        };
        (Some(store), Some(sentences(&[tr(why), what, &kept])))
    }

    /// How much listening the fullest library had when the listener chose this one; -1 if nobody did.
    fn chosen_over(&self) -> i64 {
        self.get(CHOSEN_OVER).and_then(|v| v.parse().ok()).unwrap_or(-1)
    }

    /// What can't be found again by reading the music; None if this file can't be asked.
    fn kept(&self) -> Option<Kept> {
        Kept::ask(&self.db)
    }

    /// Copies the whole library to `to`.
    #[cfg(test)]
    fn backup(&self, to: &Path) -> Result<()> {
        std::fs::rename(self.copy_beside(to)?, to)?;
        Ok(())
    }

    fn copy_beside(&self, to: &Path) -> Result<PathBuf> {
        let tmp = to.with_extension("bak.tmp");
        let _ = std::fs::remove_file(&tmp);
        self.db.execute("VACUUM INTO ?1", [path_str(&tmp)])?;
        Ok(tmp)
    }

    /// Once a day, a backup beside the library.
    pub fn daily_backup(&self, dir: &Path) {
        if self.db.path().is_some_and(|p| !p.is_empty()) {
            self.daily_backup_in(dir);
        }
    }

    fn daily_backup_in(&self, dir: &Path) {
        let to = dir.join("library.bak");
        let fresh = std::fs::metadata(&to).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() < 86_400));
        if !fresh && let Err(e) = self.replace_backup(dir) {
            log::warn!("library backup: {e}");
            note(Problem::LibraryBackup, Detail::None);
        }
    }

    /// The new backup in the old one's place, unless the old one holds more: then something was lost
    /// since, and the old one stays, under another name if this library has something of its own.
    fn replace_backup(&self, dir: &Path) -> Result<()> {
        let to = dir.join("library.bak");
        let (now, before) = (self.kept(), Kept::of(&to));
        let nothing = Kept { heard: 0, made: 0 };
        if let (Some(now), Some(before)) = (now, before)
            && before.heard > self.chosen_over()
            && (now == nothing && before != nothing || now.heard == 0 && before.heard > 0)
        {
            return Ok(());
        }
        // First the new one, as that's what can fail.
        let tmp = self.copy_beside(&to)?;
        let lost = match (now, before) {
            // Likes and playlists may go one by one; listening only ever grows.
            (Some(now), Some(before)) => now.heard < before.heard || before.heard == 0 && now.made * 2 < before.made,
            _ => to.is_file(),
        };
        if lost {
            set_aside(dir)?;
        }
        std::fs::rename(&tmp, &to)?;
        Ok(())
    }

    pub fn open_at(file: &Path) -> Result<Self> {
        let db = Connection::open(file)?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.execute_batch(SCHEMA)?;
        migrate(&db)?;
        Ok(Self { db, later: Default::default() })
    }

    // ---------- saving ----------

    /// Writes a change down, or keeps it for later if that can't be done now: a full disk or another
    /// program in the way costs nothing the listener did.
    fn save(&self, c: Change) {
        let mut later = self.later.borrow_mut();
        // Behind the ones that wait already, so they stay in order.
        if !later.held && later.queue.is_empty() {
            let Err(e) = self.write_down(&c) else { return };
            log::warn!("library: a change waits: {e:#}");
            later.why = if e.downcast_ref::<rusqlite::Error>().and_then(|e| e.sqlite_error_code()) == Some(rusqlite::ErrorCode::DiskFull) { FULL_DISK } else { NOT_SAVED };
        }
        later.queue.retain(|old| !c.replaces(old));
        later.queue.push_back(c);
    }

    /// Writes nothing more until a copy of this damaged library could be made.
    pub fn hold(&self) {
        let mut later = self.later.borrow_mut();
        // The words about the damage say it already.
        (later.held, later.told) = (true, true);
    }

    /// Something waits to be saved.
    pub fn waiting(&self) -> bool {
        let later = self.later.borrow();
        later.held || !later.queue.is_empty()
    }

    /// Tries what waits again.
    pub fn try_again(&self, dir: &Path) {
        let mut later = self.later.borrow_mut();
        if later.held {
            if self.keep_copy(dir).is_none() {
                return;
            }
            later.held = false;
        }
        // This happens by itself, so nobody waits for it.
        let _ = self.db.busy_timeout(std::time::Duration::ZERO);
        // A damaged place takes nothing: that change waits, and the others go on.
        let mut stuck = std::collections::VecDeque::new();
        while let Some(c) = later.queue.pop_front() {
            match self.write_down(&c) {
                Ok(()) => {}
                Err(e) if is_damage(&e) => stuck.push_back(c),
                Err(_) => {
                    later.queue.push_front(c);
                    break;
                }
            }
        }
        stuck.append(&mut later.queue);
        later.queue = stuck;
        let _ = self.db.busy_timeout(std::time::Duration::from_secs(5));
    }

    /// What the listener should know about saving, once each time it changes.
    pub fn saving_news(&self) -> Option<&'static str> {
        let waits = self.waiting();
        let mut later = self.later.borrow_mut();
        if waits == later.told {
            return None;
        }
        later.told = waits;
        Some(if waits { tr(later.why) } else { tr("Everything is saved again.") })
    }

    fn write_down(&self, c: &Change) -> Result<()> {
        let _unplaced = ongaku_problems::unplaced();
        let db = &self.db;
        match c {
            Change::Liked { path, on: true, at } => db.execute("INSERT OR REPLACE INTO liked (path, at) VALUES (?1, ?2)", params![path_str(path), at])?,
            Change::Liked { path, on: false, .. } => db.execute("DELETE FROM liked WHERE path = ?1", [path_str(path)])?,
            Change::Play { path, at } => {
                let p = path_str(path);
                // Both or none, so trying again counts nothing twice.
                let tx = db.unchecked_transaction()?;
                tx.execute("INSERT INTO plays (path, count, last) VALUES (?1, 1, ?2) ON CONFLICT(path) DO UPDATE SET count = count + 1, last = ?2", params![p, at])?;
                tx.execute("INSERT INTO play_events (path, at) VALUES (?1, ?2)", params![p, at])?;
                tx.commit()?;
                0
            }
            Change::Listen { path, book, started, seconds } => db.execute("INSERT INTO listens (path, book, started, seconds) VALUES (?1, ?2, ?3, ?4)", params![path_str(path), book, started, seconds])?,
            Change::BookPlace(id, s) => db.execute(
                "INSERT INTO books (id, position, speed, finished, last) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET position = ?2, speed = ?3, finished = ?4, last = ?5",
                params![id, s.position, s.speed as f64, s.finished as i64, s.last],
            )?,
            Change::BookAlbum(key, true) => db.execute("INSERT OR IGNORE INTO book_albums (key) VALUES (?1)", [*key as i64])?,
            Change::BookAlbum(key, false) => db.execute("DELETE FROM book_albums WHERE key = ?1", [*key as i64])?,
            Change::Bookmark(b) => db.execute("INSERT OR REPLACE INTO bookmarks (id, book, time, note, at) VALUES (?1, ?2, ?3, ?4, ?5)", params![b.id, b.book, b.time, b.note, b.at])?,
            Change::NoBookmark(id) => db.execute("DELETE FROM bookmarks WHERE id = ?1", [id])?,
            Change::Playlist(p, position) => {
                let (items, rules) = playlist_text(p);
                db.execute(
                    "INSERT INTO playlists (id, name, position, items, rules) VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(id) DO UPDATE SET name = ?2, position = ?3, items = ?4, rules = ?5",
                    params![p.id, p.name, *position as i64, items, rules],
                )?
            }
            Change::NoPlaylist(id) => db.execute("DELETE FROM playlists WHERE id = ?1", [id])?,
            Change::State(key, value) => db.execute("INSERT OR REPLACE INTO state (key, value) VALUES (?1, ?2)", params![key, value])?,
        };
        Ok(())
    }

    /// A new entry's number is asked for now. If it can't be given one, or others wait, the caller
    /// gives it one itself and saves it again.
    fn may_number(&self) -> Result<()> {
        anyhow::ensure!(!self.waiting(), "others wait to be saved");
        Ok(())
    }

    // ---------- a damaged library ----------

    /// The rows of `table` that can still be read: one that can't costs only itself (or those that
    /// share its damaged page), never the rest.
    fn readable<T>(&self, table: &str, columns: &str, row: impl Fn(&rusqlite::Row) -> rusqlite::Result<T>) -> Result<Found<T>> {
        /// Rows from `from` up to (not including) `to`, until one can't be reached. True if none was in the way.
        fn part<T>(db: &Connection, sql: &str, from: i64, to: i64, row: &impl Fn(&rusqlite::Row) -> rusqlite::Result<T>, out: &mut Vec<Option<T>>, last: &mut Option<i64>) -> Result<bool> {
            let mut st = db.prepare_cached(sql)?;
            let at = st.column_count() - 1;
            let mut rows = st.query([from, to])?;
            loop {
                match rows.next() {
                    Ok(Some(r)) => {
                        *last = Some(r.get(at)?);
                        out.push(row(r).ok());
                    }
                    Ok(None) => return Ok(true),
                    Err(e) if damaged(&e) => return Ok(false),
                    Err(e) => return Err(e.into()),
                }
            }
        }
        let sql = format!("SELECT {columns}, rowid FROM {table} WHERE rowid >= ?1 AND rowid < ?2 ORDER BY rowid");
        let mut out = Vec::new();
        let mut last = None;
        // How much is there is known from the index, as long as that is whole.
        let all = || self.db.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get::<_, i64>(0)).ok().map(|n| n as usize);
        let top = i64::MAX;
        if part(&self.db, &sql, i64::MIN, top, &row, &mut out, &mut last)? {
            let lost = out.iter().filter(|r| r.is_none()).count();
            return Ok(Found { rows: out.into_iter().flatten().collect(), lost: Some(lost) });
        }
        // The highest number, if the end can be read; else as far as rows are likely to go.
        let start = last.map_or(1, |l| l + 1);
        let end = self.db.query_row(&format!("SELECT MAX(rowid) FROM {table}"), [], |r| r.get::<_, Option<i64>>(0)).ok().flatten().map_or(start.saturating_add(1 << 20), |m| m.saturating_add(1));
        // Halves of what is left, again and again: a damaged page is passed in a few steps.
        let mut gaps = vec![(start, end)];
        let mut tries = 400;
        while let Some((lo, hi)) = gaps.pop() {
            if lo >= hi || tries == 0 {
                continue;
            }
            tries -= 1;
            let mid = lo + (hi - lo) / 2;
            let mut last = None;
            if !part(&self.db, &sql, mid, hi, &row, &mut out, &mut last)? {
                gaps.push((last.map_or(mid, |l| l).saturating_add(1), hi));
            }
            gaps.push((lo, mid));
        }
        let rows: Vec<T> = out.into_iter().flatten().collect();
        let lost = all().map(|n| n.saturating_sub(rows.len())).filter(|&n| n > 0);
        Ok(Found { rows, lost })
    }

    /// Keeps a copy of this damaged library, once, before anything new is written to it. Its name, or
    /// None if there couldn't be one (a full disk): then nothing may be written.
    pub fn keep_copy(&self, dir: &Path) -> Option<String> {
        const KEY: &str = "damaged-copy";
        if let Some(name) = self.get(KEY).filter(|n| dir.join(n).is_file()) {
            return Some(name);
        }
        // The place for that note may be damaged itself. A few copies are enough then.
        let copies: Vec<String> = std::fs::read_dir(dir).ok()?.flatten().filter_map(|f| f.file_name().into_string().ok()).filter(|n| n.starts_with("library.damaged") && n.ends_with(".db")).collect();
        if copies.len() >= 5 {
            return copies.into_iter().max();
        }
        let name = free_name(dir, "damaged").ok()?;
        let (file, to) = (dir.join("library.db"), dir.join(&name));
        // Nobody else writes meanwhile, so the library and its journal belong together.
        self.db.execute_batch("BEGIN IMMEDIATE").ok()?;
        let copied = patiently(|| std::fs::copy(&file, &to)).and_then(|_| match patiently(|| std::fs::copy(dir.join("library.db-wal"), dir.join(format!("{name}-wal")))) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        });
        let _ = self.db.execute_batch("ROLLBACK");
        if let Err(e) = copied {
            log::warn!("keeping the damaged library: {e}");
            // Only the half copy this just made.
            remove_library(&to);
            return None;
        }
        let _ = self.write_down(&Change::State(KEY.into(), name.clone()));
        Some(name)
    }

    // ---------- tracks ----------

    /// Every track, as stored. Peaks are not loaded: they stay on disk until a track plays.
    #[cfg(test)]
    pub fn tracks(&self) -> Result<Vec<Track>> {
        Ok(self.tracks_left()?.rows)
    }

    /// Every track that can be read.
    pub fn tracks_left(&self) -> Result<Found<Track>> {
        self.readable("tracks", "id, path, mtime, size, title, artist, album, album_artist, number, disc, year, duration, codec, bits, rate, composer, chapters, added", |r| {
            let codec: String = r.get(12)?;
            Ok(Track {
                id: r.get(0)?,
                path: PathBuf::from(r.get::<_, String>(1)?).into(),
                mtime: r.get(2)?,
                size: r.get::<_, i64>(3)? as u64,
                title: r.get::<_, String>(4)?.into(),
                artist: r.get::<_, String>(5)?.into(),
                album: r.get::<_, String>(6)?.into(),
                album_artist: r.get::<_, String>(7)?.into(),
                number: r.get(8)?,
                disc: r.get(9)?,
                year: r.get(10)?,
                duration: r.get(11)?,
                codec: crate::library::codec_name(&codec),
                bits: r.get(13)?,
                rate: r.get(14)?,
                composer: r.get::<_, String>(15)?.into(),
                chapters: crate::chapters::decode(&r.get::<_, String>(16)?),
                added: r.get(17)?,
                ..Default::default()
            })
        })
    }

    pub fn seen(&self) -> Result<std::collections::HashMap<PathBuf, Seen>> {
        let found = self.readable("tracks", "id, path, mtime, size", |r| Ok((PathBuf::from(r.get::<_, String>(1)?), Seen { id: r.get(0)?, mtime: r.get(2)?, size: r.get::<_, i64>(3)? as u64 })))?;
        Ok(found.rows.into_iter().collect())
    }

    /// Writes new and changed tracks and drops removed ones, a few hundred at a time so nothing
    /// else has to wait long to write. A changed file loses its stored peaks, so they are
    /// measured again. Says how many a damaged part of the library was in the way of.
    pub fn apply(&mut self, upsert: &[Track], removed: &[i64]) -> Result<usize> {
        let mut stuck = 0;
        // One that can't be written holds up only itself.
        let mut one = |r: Result<()>| match r {
            Err(e) if is_damage(&e) => {
                stuck += 1;
                Ok(())
            }
            r => r,
        };
        for part in upsert.chunks(500) {
            // Asking a slow drive happens before the lock is taken.
            let added: Vec<i64> = part.iter().map(|t| if t.added > 0 { t.added.min(now()) } else { added_at(&t.path, t.mtime) }).collect();
            match self.write(part, &added, &[]) {
                Err(e) if is_damage(&e) => {
                    for (t, a) in part.iter().zip(&added) {
                        one(self.write(std::slice::from_ref(t), &[*a], &[]))?;
                    }
                }
                r => r?,
            }
        }
        for part in removed.chunks(500) {
            match self.write(&[], &[], part) {
                Err(e) if is_damage(&e) => {
                    for id in part {
                        one(self.write(&[], &[], &[*id]))?;
                    }
                }
                r => r?,
            }
        }
        Ok(stuck)
    }

    fn write(&mut self, upsert: &[Track], added: &[i64], removed: &[i64]) -> Result<()> {
        let tx = self.db.transaction()?;
        {
            let mut up = tx.prepare_cached(
                "INSERT INTO tracks (path, mtime, size, title, artist, album, album_artist, number, disc, year, duration, codec, bits, rate, composer, chapters, added, peaks)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, NULL)
                 ON CONFLICT(path) DO UPDATE SET mtime = ?2, size = ?3, title = ?4, artist = ?5, album = ?6, album_artist = ?7,
                   number = ?8, disc = ?9, year = ?10, duration = ?11, codec = ?12, bits = ?13, rate = ?14, composer = ?15, chapters = ?16, peaks = NULL",
            )?;
            for (t, added) in upsert.iter().zip(added) {
                up.execute(params![
                    path_str(&t.path),
                    t.mtime,
                    t.size as i64,
                    &*t.title,
                    &*t.artist,
                    &*t.album,
                    &*t.album_artist,
                    t.number,
                    t.disc,
                    t.year,
                    t.duration,
                    t.codec,
                    t.bits,
                    t.rate,
                    &*t.composer,
                    crate::chapters::encode(&t.chapters),
                    added
                ])?;
            }
            let mut del = tx.prepare_cached("DELETE FROM tracks WHERE id = ?1")?;
            for id in removed {
                del.execute([id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    // ---------- songs that were moved (see moved.rs) ----------

    pub fn marks(&self) -> Result<Vec<Mark>> {
        let mut q = self.db.prepare("SELECT path, size, hash, since, gone, mtime, volume FROM marks")?;
        let rows = q.query_map([], |r| Ok(Mark { path: PathBuf::from(r.get::<_, String>(0)?), size: r.get::<_, i64>(1)? as u64, hash: r.get(2)?, since: r.get(3)?, gone: r.get(4)?, mtime: r.get(5)?, volume: r.get(6)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Songs without a mark, or changed since they got theirs: path, time and size.
    pub fn unmarked(&self) -> Result<Vec<(PathBuf, i64, u64)>> {
        let mut q = self.db.prepare("SELECT t.path, t.mtime, t.size FROM tracks t LEFT JOIN marks m ON m.path = t.path WHERE m.hash IS NULL OR m.mtime != t.mtime OR m.size != t.size")?;
        let rows = q.query_map([], |r| Ok((PathBuf::from(r.get::<_, String>(0)?), r.get(1)?, r.get::<_, i64>(2)? as u64)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Song files and their marks: path, time, size, hash and disk.
    pub fn set_marks(&mut self, marks: &[(&Path, i64, u64, &str, i64)]) -> Result<()> {
        let tx = self.db.transaction()?;
        for (path, mtime, size, hash, volume) in marks {
            tx.prepare_cached("INSERT INTO marks (path, mtime, size, hash, since, volume) VALUES (?1, ?2, ?3, ?4, 0, ?5) ON CONFLICT(path) DO UPDATE SET mtime = ?2, size = ?3, hash = ?4, volume = ?5")?
                .execute(params![path_str(path), mtime, *size as i64, hash, volume])?;
        }
        Ok(tx.commit()?)
    }

    /// The disk of every song with a mark.
    pub fn volumes(&self) -> Result<std::collections::HashMap<PathBuf, i64>> {
        let mut q = self.db.prepare("SELECT path, volume FROM marks WHERE hash IS NOT NULL")?;
        let rows = q.query_map([], |r| Ok((PathBuf::from(r.get::<_, String>(0)?), r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Songs known already that are on another disk now.
    pub fn set_volumes(&mut self, on: &[(&Path, i64)]) -> Result<()> {
        let tx = self.db.transaction()?;
        for (path, volume) in on {
            tx.prepare_cached("UPDATE marks SET volume = ?2 WHERE path = ?1")?.execute(params![path_str(path), volume])?;
        }
        Ok(tx.commit()?)
    }

    /// Whether new songs were never compared with the missing ones: that reading was cut short.
    pub fn uncompared(&self) -> bool {
        self.db.query_row("SELECT EXISTS (SELECT 1 FROM marks WHERE since > 0 AND hash IS NULL)", [], |r| r.get(0)).unwrap_or(false)
    }

    /// Notes which songs came just now, and which went missing just now.
    pub fn note_marks(&mut self, came: &[(&Path, i64, u64)], went: &[&Path], now: i64) -> Result<()> {
        let tx = self.db.transaction()?;
        for (p, mtime, size) in came {
            tx.prepare_cached("INSERT INTO marks (path, mtime, size, hash, since) VALUES (?1, ?2, ?3, NULL, ?4) ON CONFLICT(path) DO UPDATE SET mtime = ?2, size = ?3, hash = NULL, since = ?4, gone = 0")?
                .execute(params![path_str(p), mtime, *size as i64, now])?;
        }
        for p in went {
            tx.prepare_cached("UPDATE marks SET gone = ?2 WHERE path = ?1")?.execute(params![path_str(p), now])?;
        }
        Ok(tx.commit()?)
    }

    #[cfg(test)]
    pub fn heard(&self, path: &Path) -> f64 {
        self.db.query_row("SELECT COALESCE(SUM(seconds), 0.0) FROM listens WHERE path = ?1", [path_str(path)], |r| r.get(0)).unwrap()
    }

    /// A backup before `follow`. One for a whole move: a big one is noticed a part at a time.
    pub fn backup_before_moving(&self, dir: &Path) -> Result<()> {
        let to = dir.join("library.moved.bak");
        let there = std::fs::metadata(&to).ok().filter(|m| m.is_file() && m.len() > 0).and_then(|m| m.modified().ok());
        if !there.is_some_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() < 600)) {
            std::fs::rename(self.copy_beside(&to)?, &to)?;
        }
        Ok(())
    }

    /// Everything the listener gave a song goes along to where it is now: (from, to). All or nothing.
    pub fn follow(&mut self, moved: &[(PathBuf, PathBuf)]) -> Result<()> {
        let tx = self.db.transaction()?;
        // All of them at once: song by song, a whole library would take minutes.
        tx.execute_batch("CREATE TEMP TABLE IF NOT EXISTS moving (old TEXT PRIMARY KEY, new TEXT NOT NULL, own INTEGER NOT NULL DEFAULT 0); DELETE FROM moving;")?;
        for (from, to) in moved {
            tx.prepare_cached("INSERT INTO moving (old, new) VALUES (?1, ?2)")?.execute([path_str(from), path_str(to)])?;
        }
        tx.execute_batch(
            "UPDATE OR IGNORE liked SET path = (SELECT new FROM moving WHERE old = path) WHERE path IN (SELECT old FROM moving);
             DELETE FROM liked WHERE path IN (SELECT old FROM moving);
             -- Counts it has already are its own: nothing is added to them.
             UPDATE moving SET own = 1 WHERE new IN (SELECT path FROM plays UNION SELECT path FROM play_events UNION SELECT path FROM listens);",
        )?;
        for table in ["plays", "play_events", "listens"] {
            tx.execute(&format!("UPDATE {table} SET path = (SELECT new FROM moving WHERE old = path) WHERE path IN (SELECT old FROM moving WHERE own = 0)"), [])?;
        }
        tx.execute_batch(
            "UPDATE OR IGNORE lyrics SET path = (SELECT new FROM moving WHERE old = path) WHERE path IN (SELECT old FROM moving);
             DELETE FROM marks WHERE path IN (SELECT old FROM moving);
             -- Still there if its whole folder is gone, as that alone takes no song out.
             DELETE FROM tracks WHERE path IN (SELECT old FROM moving);
             DELETE FROM moving;",
        )?;
        let lists: Vec<(i64, String)> = tx.prepare("SELECT id, items FROM playlists")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        for (id, items) in lists {
            let mut paths: Vec<PathBuf> = items.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect();
            if follow_items(&mut paths, moved) {
                tx.execute("UPDATE playlists SET items = ?2 WHERE id = ?1", params![id, paths.iter().map(|p| path_str(p) + "\n").collect::<String>()])?;
            }
        }
        Ok(tx.commit()?)
    }

    pub fn peaks(&self, path: &Path) -> Option<Vec<u8>> {
        self.db.query_row("SELECT peaks FROM tracks WHERE path = ?1", [path_str(path)], |r| r.get::<_, Option<Vec<u8>>>(0)).ok().flatten()
    }

    pub fn set_peaks(&self, path: &Path, peaks: &[u8]) -> Result<()> {
        self.db.execute("UPDATE tracks SET peaks = ?2 WHERE path = ?1", params![path_str(path), peaks])?;
        Ok(())
    }

    /// Tracks still without peaks, in library order of their paths.
    pub fn missing_peaks(&self) -> Result<Vec<PathBuf>> {
        let mut st = self.db.prepare("SELECT path FROM tracks WHERE peaks IS NULL ORDER BY path")?;
        let rows = st.query_map([], |r| Ok(PathBuf::from(r.get::<_, String>(0)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---------- books ----------

    #[cfg(test)]
    pub fn book_states(&self) -> Result<std::collections::HashMap<String, BookState>> {
        Ok(self.book_states_left()?.rows.into_iter().collect())
    }

    pub fn book_states_left(&self) -> Result<Found<(String, BookState)>> {
        let _unplaced = ongaku_problems::unplaced();
        self.readable("books", "id, position, speed, finished, last", |r| {
            Ok((r.get::<_, String>(0)?, BookState { position: r.get(1)?, speed: r.get::<_, f64>(2)? as f32, finished: r.get::<_, i64>(3)? != 0, last: r.get(4)? }))
        })
    }

    /// One transaction, so a crash mid-write keeps the previous place, never half a record.
    pub fn set_book_state(&self, id: &str, s: &BookState) {
        self.save(Change::BookPlace(id.into(), s.clone()));
    }

    pub fn bookmarks(&self) -> Result<Vec<Bookmark>> {
        Ok(self.bookmarks_left()?.rows)
    }

    /// By book, then time.
    pub fn bookmarks_left(&self) -> Result<Found<Bookmark>> {
        let _unplaced = ongaku_problems::unplaced();
        let mut found = self.readable("bookmarks", "id, book, time, note, at", |r| Ok(Bookmark { id: r.get(0)?, book: r.get(1)?, time: r.get(2)?, note: r.get(3)?, at: r.get(4)? }))?;
        found.rows.sort_by(|a, b| a.book.cmp(&b.book).then(a.time.total_cmp(&b.time)));
        Ok(found)
    }

    /// Saves a bookmark; id 0 means a new one. Returns its id.
    pub fn save_bookmark(&self, b: &Bookmark) -> Result<i64> {
        let _unplaced = ongaku_problems::unplaced();
        if b.id == 0 {
            self.may_number()?;
            self.db.execute("INSERT INTO bookmarks (book, time, note, at) VALUES (?1, ?2, ?3, ?4)", params![b.book, b.time, b.note, b.at])?;
            Ok(self.db.last_insert_rowid())
        } else {
            self.save(Change::Bookmark(b.clone()));
            Ok(b.id)
        }
    }

    pub fn delete_bookmark(&self, id: i64) {
        self.save(Change::NoBookmark(id));
    }

    /// Albums the listener moved into Audiobooks ("This is an audiobook").
    pub fn book_albums(&self) -> Result<std::collections::HashSet<u64>> {
        let _unplaced = ongaku_problems::unplaced();
        let mut st = self.db.prepare("SELECT key FROM book_albums")?;
        let rows = st.query_map([], |r| Ok(r.get::<_, i64>(0)? as u64))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_book_album(&self, key: u64, book: bool) {
        self.save(Change::BookAlbum(key, book));
    }

    // ---------- likes and plays ----------

    #[cfg(test)]
    pub fn liked(&self) -> Result<Vec<PathBuf>> {
        Ok(self.liked_left()?.rows)
    }

    /// In the order they were liked.
    pub fn liked_left(&self) -> Result<Found<PathBuf>> {
        let _unplaced = ongaku_problems::unplaced();
        let mut found = self.readable("liked", "path, at", |r| Ok((PathBuf::from(r.get::<_, String>(0)?), r.get::<_, i64>(1)?)))?;
        found.rows.sort_by_key(|(_, at)| *at);
        Ok(Found { rows: found.rows.into_iter().map(|(p, _)| p).collect(), lost: found.lost })
    }

    pub fn set_liked(&self, path: &Path, liked: bool) {
        self.save(Change::Liked { path: path.to_path_buf(), on: liked, at: now() });
    }

    pub fn add_play(&self, path: &Path) {
        self.save(Change::Play { path: path.to_path_buf(), at: now() });
    }

    /// The self-test's invented listening history: most days of the last ten months, a few
    /// sittings a day, the first songs played most. Only into a history under an hour long.
    pub fn seed_demo_listens(&self, songs: &[PathBuf], book: Option<&Path>) -> Result<()> {
        let heard: f64 = self.db.query_row("SELECT COALESCE(SUM(seconds), 0) FROM listens", [], |r| r.get(0))?;
        if songs.is_empty() || heard > 3600.0 {
            return Ok(());
        }
        let now = now();
        let midnight = now - now.rem_euclid(86_400);
        let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut rnd = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let tx = self.db.unchecked_transaction()?;
        for day in 0..300i64 {
            if day > 12 && rnd() % 10 < 3 {
                continue;
            }
            for _ in 0..1 + rnd() % 3 {
                let hour = [8, 12, 17, 19, 20, 21, 21, 22, 23, 1][(rnd() % 10) as usize];
                let mut at = midnight - day * 86_400 + hour * 3600 + (rnd() % 3600) as i64;
                if at > now - 3600 {
                    at = now - 3600 + (rnd() % 1800) as i64;
                }
                for _ in 0..3 + rnd() % 8 {
                    let k = ((rnd() % 1000) as f64 / 1000.0).powi(2) * songs.len() as f64;
                    let p = path_str(&songs[k as usize % songs.len()]);
                    let secs = 150.0 + (rnd() % 120) as f64;
                    tx.execute("INSERT INTO listens (path, book, started, seconds) VALUES (?1, 0, ?2, ?3)", params![p, at, secs])?;
                    tx.execute("INSERT INTO plays (path, count, last) VALUES (?1, 1, ?2) ON CONFLICT(path) DO UPDATE SET count = count + 1, last = MAX(last, ?2)", params![p, at])?;
                    tx.execute("INSERT INTO play_events (path, at) VALUES (?1, ?2)", params![p, at])?;
                    at += secs as i64;
                }
                if let Some(b) = book.filter(|_| rnd() % 4 == 0) {
                    tx.execute("INSERT INTO listens (path, book, started, seconds) VALUES (?1, 1, ?2, ?3)", params![path_str(b), at, 900.0 + (rnd() % 1800) as f64])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// The self-test's made-up backups: one of yesterday, a fuller one of last month and one that
    /// can't be read.
    pub fn seed_demo_backups(&self, dir: &Path) {
        let day = std::time::Duration::from_secs(86_400);
        for (name, age, less) in [("library.bak", 1, "DELETE FROM liked WHERE rowid % 3 = 0"), ("library.older.bak", 34, "DELETE FROM playlists; DELETE FROM play_events; UPDATE plays SET count = count * 2")] {
            let to = dir.join(name);
            if self.copy_beside(&to).and_then(|tmp| Ok(std::fs::rename(tmp, &to)?)).is_err() {
                continue;
            }
            let _ = Connection::open(&to).and_then(|db| db.execute_batch(less));
            let _ = std::fs::File::options().write(true).open(&to).and_then(|f| f.set_modified(std::time::SystemTime::now() - day * age));
        }
        let bad = dir.join("library.older-2.bak");
        if std::fs::write(&bad, [7u8; 9000]).is_ok() {
            let _ = std::fs::File::options().write(true).open(&bad).and_then(|f| f.set_modified(std::time::SystemTime::now() - day * 90));
        }
    }

    /// Seconds of listening to `path` from `started` (seconds since 1970).
    pub fn add_listen(&self, path: &Path, book: bool, started: i64, seconds: f64) {
        self.save(Change::Listen { path: path.to_path_buf(), book, started, seconds });
    }

    /// Everything the Stats page shows, in local time. A few small queries over indexed tables.
    pub fn stats(&self) -> Result<Stats> {
        let db = &self.db;
        let mut s = Stats::default();
        // The start of this hour, day, month and year, then the beginning of time.
        let b: [i64; 4] = db.query_row(
            "SELECT CAST(strftime('%s', strftime('%Y-%m-%d %H:00:00', 'now', 'localtime'), 'utc') AS INTEGER),
                    CAST(strftime('%s', 'now', 'localtime', 'start of day', 'utc') AS INTEGER),
                    CAST(strftime('%s', 'now', 'localtime', 'start of month', 'utc') AS INTEGER),
                    CAST(strftime('%s', 'now', 'localtime', 'start of year', 'utc') AS INTEGER)",
            [],
            |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?]),
        )?;
        for (i, from) in b.iter().copied().chain([i64::MIN]).enumerate() {
            s.music[i] = db.query_row("SELECT COALESCE(SUM(seconds), 0) FROM listens WHERE book = 0 AND started >= ?1", [from], |r| r.get(0))?;
            s.plays[i] = db.query_row("SELECT COUNT(*) FROM play_events WHERE at >= ?1", [from], |r| r.get::<_, i64>(0))? as u64;
        }
        // Plays counted before play times were kept still count for all time.
        let total: i64 = db.query_row("SELECT COALESCE(SUM(count), 0) FROM plays", [], |r| r.get(0))?;
        s.plays[4] = s.plays[4].max(total as u64);
        s.book_secs = db.query_row("SELECT COALESCE(SUM(seconds), 0) FROM listens WHERE book = 1", [], |r| r.get(0))?;
        s.books_finished = db.query_row("SELECT COUNT(*) FROM books WHERE finished = 1", [], |r| r.get(0))?;
        s.since = db.query_row("SELECT date(MIN(started), 'unixepoch', 'localtime') FROM listens WHERE book = 0", [], |r| r.get(0))?;
        let mut st = db.prepare("SELECT CAST(strftime('%H', started, 'unixepoch', 'localtime') AS INTEGER), CAST(strftime('%w', started, 'unixepoch', 'localtime') AS INTEGER), SUM(seconds) FROM listens WHERE book = 0 GROUP BY 1, 2")?;
        for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)? as usize, r.get::<_, i64>(1)? as usize, r.get::<_, f64>(2)?)))? {
            let (h, d, secs) = row?;
            s.by_hour[h.min(23)] += secs;
            s.by_weekday[d.min(6)] += secs;
        }
        let this_month: String = db.query_row("SELECT strftime('%Y-%m', 'now', 'localtime')", [], |r| r.get(0))?;
        let (mut y, mut m): (i32, i32) = (this_month[..4].parse().unwrap_or(2026), this_month[5..].parse().unwrap_or(1));
        let mut months = Vec::new();
        for _ in 0..12 {
            months.push(format!("{y:04}-{m:02}"));
            m -= 1;
            if m == 0 {
                m = 12;
                y -= 1;
            }
        }
        months.reverse();
        let mut per: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
        let mut st = db.prepare("SELECT strftime('%Y-%m', started, 'unixepoch', 'localtime'), SUM(seconds) FROM listens WHERE book = 0 AND started >= ?1 GROUP BY 1")?;
        for row in st.query_map([b[3] - 400 * 86_400], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)))? {
            let (k, v) = row?;
            per.insert(k, v);
        }
        s.months = months.into_iter().map(|k| {
            let v = per.get(&k).copied().unwrap_or(0.0);
            (k, v)
        }).collect();
        s.today = db.query_row("SELECT date('now', 'localtime')", [], |r| r.get(0))?;
        let mut st = db.prepare("SELECT DISTINCT date(started, 'unixepoch', 'localtime') FROM listens WHERE book = 0 ORDER BY 1")?;
        s.days = st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<_>>()?;
        let mut st = db.prepare("SELECT path, SUM(seconds) FROM listens WHERE book = 0 GROUP BY path")?;
        s.secs = st.query_map([], |r| Ok((PathBuf::from(r.get::<_, String>(0)?), r.get::<_, f64>(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut st = db.prepare("SELECT path, count, last FROM plays")?;
        s.plays_by_path = st.query_map([], |r| Ok((PathBuf::from(r.get::<_, String>(0)?), r.get::<_, u32>(1)?, r.get::<_, i64>(2)?)))?.collect::<rusqlite::Result<_>>()?;
        s.now = now();
        Ok(s)
    }

    /// The year it is here, in local time.
    pub fn this_year(&self) -> Result<i32> {
        Ok(self.db.query_row("SELECT CAST(strftime('%Y', 'now', 'localtime') AS INTEGER)", [], |r| r.get(0))?)
    }

    /// One year's listening for Wrapped. A handful of queries over the year's rows.
    pub fn recap(&self, year: i32) -> Result<Recap> {
        let db = &self.db;
        // Local midnight on 1 January, as seconds since 1970.
        let start = |y: i32| -> Result<i64> {
            Ok(db.query_row("SELECT CAST(strftime('%s', printf('%04d-01-01 00:00:00', ?1), 'utc') AS INTEGER)", [y], |r| r.get(0))?)
        };
        let (from, to) = (start(year)?, start(year + 1)?);
        let mut r = Recap { year, ..Default::default() };
        r.music = db.query_row("SELECT COALESCE(SUM(seconds), 0) FROM listens WHERE book = 0 AND started >= ?1 AND started < ?2", [from, to], |x| x.get(0))?;
        r.plays = db.query_row("SELECT COUNT(*) FROM play_events WHERE at >= ?1 AND at < ?2", [from, to], |x| x.get::<_, i64>(0))? as u64;
        r.last_year = db.query_row("SELECT COALESCE(SUM(seconds), 0) FROM listens WHERE book = 0 AND started >= ?1 AND started < ?2", [start(year - 1)?, from], |x| x.get(0))?;
        r.book_secs = db.query_row("SELECT COALESCE(SUM(seconds), 0) FROM listens WHERE book = 1 AND started >= ?1 AND started < ?2", [from, to], |x| x.get(0))?;
        let mut st = db.prepare("SELECT path, SUM(seconds) FROM listens WHERE book = 1 AND started >= ?1 AND started < ?2 GROUP BY path")?;
        r.book_files = st.query_map([from, to], |x| Ok((PathBuf::from(x.get::<_, String>(0)?), x.get::<_, f64>(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut st = db.prepare(
            "SELECT CAST(strftime('%m', started, 'unixepoch', 'localtime') AS INTEGER), CAST(strftime('%H', started, 'unixepoch', 'localtime') AS INTEGER),
                    CAST(strftime('%w', started, 'unixepoch', 'localtime') AS INTEGER), SUM(seconds)
             FROM listens WHERE book = 0 AND started >= ?1 AND started < ?2 GROUP BY 1, 2, 3",
        )?;
        for row in st.query_map([from, to], |x| Ok((x.get::<_, i64>(0)?, x.get::<_, i64>(1)?, x.get::<_, i64>(2)?, x.get::<_, f64>(3)?)))? {
            let (m, h, d, secs) = row?;
            r.months[(m - 1).clamp(0, 11) as usize] += secs;
            r.hours[h.clamp(0, 23) as usize] += secs;
            r.weekdays[d.clamp(0, 6) as usize] += secs;
        }
        let mut st = db.prepare("SELECT date(started, 'unixepoch', 'localtime'), SUM(seconds) FROM listens WHERE book = 0 AND started >= ?1 AND started < ?2 GROUP BY 1 ORDER BY 1")?;
        for row in st.query_map([from, to], |x| Ok((x.get::<_, String>(0)?, x.get::<_, f64>(1)?)))? {
            let (d, secs) = row?;
            if r.top_day.as_ref().is_none_or(|t| secs > t.1) {
                r.top_day = Some((d.clone(), secs));
            }
            r.days.push(d);
        }
        r.first = db
            .query_row(
                "SELECT path, date(started, 'unixepoch', 'localtime') FROM listens WHERE book = 0 AND started >= ?1 AND started < ?2 ORDER BY started LIMIT 1",
                [from, to],
                |x| Ok((PathBuf::from(x.get::<_, String>(0)?), x.get::<_, String>(1)?)),
            )
            .optional()?;
        let mut st = db.prepare("SELECT path, SUM(seconds) FROM listens WHERE book = 0 AND started >= ?1 AND started < ?2 GROUP BY path")?;
        r.secs = st.query_map([from, to], |x| Ok((PathBuf::from(x.get::<_, String>(0)?), x.get::<_, f64>(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut st = db.prepare("SELECT path, COUNT(*) FROM play_events WHERE at >= ?1 AND at < ?2 GROUP BY path")?;
        r.plays_by_path = st.query_map([from, to], |x| Ok((PathBuf::from(x.get::<_, String>(0)?), x.get::<_, u32>(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut st = db.prepare("SELECT DISTINCT CAST(strftime('%Y', started, 'unixepoch', 'localtime') AS INTEGER) FROM listens WHERE book = 0 ORDER BY 1 DESC")?;
        r.years = st.query_map([], |x| x.get::<_, i32>(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(r)
    }

    /// Each song's play count and when it last played.
    pub fn plays(&self) -> Result<Vec<(PathBuf, u32, i64)>> {
        Ok(self.plays_left()?.rows)
    }

    pub fn plays_left(&self) -> Result<Found<(PathBuf, u32, i64)>> {
        self.readable("plays", "path, count, last", |r| Ok((PathBuf::from(r.get::<_, String>(0)?), r.get(1)?, r.get(2)?)))
    }

    // ---------- lyrics ----------

    /// LRCLIB's answer for a song, as kept: kind, text and when it was asked.
    pub fn lyrics(&self, path: &Path) -> Option<(String, String, i64)> {
        let _unplaced = ongaku_problems::unplaced();
        self.db.query_row("SELECT kind, text, at FROM lyrics WHERE path = ?1", [path_str(path)], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional().ok().flatten()
    }

    pub fn set_lyrics(&self, path: &Path, kind: &str, text: &str) -> Result<()> {
        let _unplaced = ongaku_problems::unplaced();
        self.db.execute("INSERT OR REPLACE INTO lyrics (path, kind, text, at) VALUES (?1, ?2, ?3, ?4)", params![path_str(path), kind, text, now()])?;
        Ok(())
    }

    // ---------- playlists ----------

    #[cfg(test)]
    pub fn playlists(&self) -> Result<Vec<Playlist>> {
        Ok(self.playlists_left()?.rows)
    }

    /// In the listener's order.
    pub fn playlists_left(&self) -> Result<Found<Playlist>> {
        let _unplaced = ongaku_problems::unplaced();
        let mut found = self.readable("playlists", "id, name, items, rules, position", |r| {
            let items: String = r.get(2)?;
            let text: String = r.get(3)?;
            let rules = serde_json::from_str(&text).ok();
            Ok((r.get::<_, i64>(4)?, Playlist {
                id: r.get(0)?,
                name: r.get(1)?,
                items: items.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect(),
                unread_rules: if rules.is_none() { text } else { String::new() },
                rules,
            }))
        })?;
        found.rows.sort_by_key(|(position, p)| (*position, p.id));
        Ok(Found { rows: found.rows.into_iter().map(|(_, p)| p).collect(), lost: found.lost })
    }

    /// Creates or replaces a playlist; a new one (id 0) gets an id, which is returned.
    pub fn save_playlist(&self, p: &Playlist, position: usize) -> Result<i64> {
        let _unplaced = ongaku_problems::unplaced();
        if p.id == 0 {
            self.may_number()?;
            let (items, rules) = playlist_text(p);
            self.db.execute("INSERT INTO playlists (name, position, items, rules) VALUES (?1, ?2, ?3, ?4)", params![p.name, position as i64, items, rules])?;
            Ok(self.db.last_insert_rowid())
        } else {
            self.save(Change::Playlist(p.clone(), position));
            Ok(p.id)
        }
    }

    pub fn delete_playlist(&self, id: i64) {
        self.save(Change::NoPlaylist(id));
    }

    // ---------- session ----------

    pub fn get(&self, key: &str) -> Option<String> {
        self.db.query_row("SELECT value FROM state WHERE key = ?1", [key], |r| r.get(0)).optional().ok().flatten()
    }

    pub fn set(&self, key: &str, value: &str) {
        self.save(Change::State(key.into(), value.into()));
    }
}

/// Makes one page of a table unreadable, as a bad disk does: its first, or the `leaf`th of those that
/// hold its rows.
#[cfg(test)]
pub fn damage(file: &Path, table: &str, leaf: usize) {
    let db = Connection::open(file).unwrap();
    db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").unwrap();
    let root = db.query_row("SELECT rootpage FROM sqlite_schema WHERE name = ?1", [table], |r| r.get::<_, i64>(0)).unwrap() as usize;
    drop(db);
    let mut bytes = std::fs::read(file).unwrap();
    let start = (root - 1) * 4096;
    let page = if leaf == 0 {
        root
    } else {
        assert_eq!(bytes[start], 5, "the table has only one page");
        let cell = start + 12 + 2 * (leaf - 1);
        let at = start + u16::from_be_bytes([bytes[cell], bytes[cell + 1]]) as usize;
        u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
    };
    bytes[(page - 1) * 4096..page * 4096].fill(0x5a);
    std::fs::write(file, bytes).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listening_adds_up_by_period() {
        let dir = std::env::temp_dir().join(format!("ongaku-stats-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let s = Store::open_at(&dir.join("t.db")).unwrap();
        let (a, b, bk) = (Path::new(r"C:\m\a.flac"), Path::new(r"C:\m\b.flac"), Path::new(r"C:\b\1.m4b"));
        let t = now();
        s.add_listen(a, false, t - 30, 25.0);
        s.add_listen(b, false, t - 400 * 86_400, 100.0);
        s.add_listen(bk, true, t - 60, 50.0);
        s.add_play(a);
        s.add_play(a);
        let st = s.stats().unwrap();
        // Today, and in all; the book apart.
        assert_eq!(st.music[1], 25.0);
        assert_eq!(st.music[4], 125.0);
        assert_eq!(st.book_secs, 50.0);
        assert_eq!((st.plays[1], st.plays[4]), (2, 2));
        assert_eq!(st.by_hour.iter().sum::<f64>(), 125.0);
        // Wrapped for this year holds today's song and not the one from 400 days ago.
        let year: i32 = s.db.query_row("SELECT CAST(strftime('%Y', 'now', 'localtime') AS INTEGER)", [], |r| r.get(0)).unwrap();
        let w = s.recap(year).unwrap();
        assert_eq!((w.music, w.plays, w.book_secs), (25.0, 2, 50.0));
        assert_eq!(w.months.iter().sum::<f64>(), 25.0);
        assert_eq!(w.days.len(), 1);
        assert_eq!(w.first.as_ref().map(|f| f.0.as_path()), Some(a));
        assert_eq!(w.plays_by_path, vec![(a.to_path_buf(), 2)]);
        assert!(w.years.contains(&year));
        assert_eq!(st.months.len(), 12);
        assert_eq!(st.days.len(), 2);
        assert_eq!(st.days.last(), Some(&st.today));
        assert_eq!(st.plays_by_path.len(), 1);
        drop(s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tracks_playlists_and_likes_round_trip() {
        let dir = std::env::temp_dir().join(format!("ongaku-store-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("t.db");
        let mut s = Store::open_at(&file).unwrap();
        let t = Track { path: PathBuf::from(r"C:\m\a.flac").into(), title: "夜の音".into(), artist: "A".into(), duration: 61.5, codec: "FLAC", bits: Some(24), rate: Some(96_000), mtime: 7, size: 9, ..Default::default() };
        s.apply(&[t.clone()], &[]).unwrap();
        let back = s.tracks().unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(&*back[0].title, "夜の音");
        assert_eq!((back[0].codec, back[0].bits, back[0].rate), ("FLAC", Some(24), Some(96_000)));
        s.set_peaks(&t.path, &[1, 2, 3]).unwrap();
        assert_eq!(s.peaks(&t.path), Some(vec![1, 2, 3]));
        // A changed file keeps its id and loses its peaks.
        let id = back[0].id;
        s.apply(&[Track { mtime: 8, ..t.clone() }], &[]).unwrap();
        assert_eq!(s.seen().unwrap()[&*t.path].id, id);
        assert_eq!(s.peaks(&t.path), None);
        s.set_liked(&t.path, true);
        assert_eq!(s.liked().unwrap(), vec![t.path.to_path_buf()]);
        let pid = s.save_playlist(&Playlist { id: 0, name: "Late drive".into(), items: vec![t.path.to_path_buf()], ..Default::default() }, 0).unwrap();
        assert_eq!(s.playlists().unwrap()[0].id, pid);
        // A smart playlist keeps its rules.
        let smart = crate::smart::presets().remove(0).1;
        let sid = s.save_playlist(&Playlist { id: 0, name: "Heavy rotation".into(), rules: Some(smart.clone()), ..Default::default() }, 1).unwrap();
        assert_eq!(s.playlists().unwrap()[1].rules.as_ref(), Some(&smart));
        // Rules from a newer version stay as they were through a rename.
        s.db.execute("UPDATE playlists SET rules = '{\"new\":1}' WHERE id = ?1", [sid]).unwrap();
        let mut p = s.playlists().unwrap().remove(1);
        assert!(p.rules.is_none());
        p.name = "Renamed".into();
        s.save_playlist(&p, 1).unwrap();
        assert_eq!(s.playlists().unwrap()[1].unread_rules, "{\"new\":1}");
        // A backup opens as a library of its own.
        s.backup(&dir.join("t.bak")).unwrap();
        assert_eq!(Store::open_at(&dir.join("t.bak")).unwrap().playlists().unwrap().len(), 2);
        s.delete_playlist(sid);
        s.delete_playlist(pid);
        assert!(s.playlists().unwrap().is_empty());
        s.apply(&[], &[id]).unwrap();
        assert!(s.tracks().unwrap().is_empty());
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_second_repair_keeps_the_first_library_and_its_journal() {
        let dir = std::env::temp_dir().join(format!("ongaku-two-repairs-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let old = dir.join("library.damaged.db");
        let journal = dir.join("library.damaged.db-wal");
        let stray = dir.join("library.damaged-2.db-shm");
        std::fs::write(&old, b"first").unwrap();
        std::fs::write(&journal, b"first journal").unwrap();
        std::fs::write(&stray, b"older side file").unwrap();
        std::fs::write(dir.join("library.db"), vec![7u8; 9000]).unwrap();

        let (store, message) = Store::open_or_repair(&dir);
        assert!(store.is_some());
        assert_eq!(std::fs::metadata(&old).unwrap().len(), 5);
        assert_eq!(std::fs::read(old).unwrap(), b"first");
        assert_eq!(std::fs::read(journal).unwrap(), b"first journal");
        assert_eq!(std::fs::read(stray).unwrap(), b"older side file");
        assert_eq!(std::fs::metadata(dir.join("library.damaged-3.db")).unwrap().len(), 9000);
        assert!(message.unwrap().contains("library.damaged-3.db"));
    }

    #[test]
    fn a_damaged_library_gives_way_to_its_backup() {
        let dir = std::env::temp_dir().join(format!("ongaku-repair-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (s, said) = Store::open_or_repair(&dir);
        let s = s.unwrap();
        assert!(said.is_none());
        s.set_liked(Path::new("a"), true);
        s.backup(&dir.join("library.bak")).unwrap();
        drop(s);
        std::fs::write(dir.join("library.db"), vec![7u8; 9000]).unwrap();
        let (s, said) = Store::open_or_repair(&dir);
        assert_eq!(s.unwrap().liked().unwrap().len(), 1);
        assert!(said.unwrap().contains("backup") && dir.join("library.damaged.db").is_file());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A folder with a library and its backup, both with a like, a playlist and some listening.
    fn a_listeners_folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ongaku-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = Store::open_or_repair(&dir).0.unwrap();
        s.set_liked(Path::new("a"), true);
        s.save_playlist(&Playlist { name: "Late drive".into(), ..Default::default() }, 0).unwrap();
        for _ in 0..5 {
            s.add_play(Path::new("a"));
            s.add_listen(Path::new("a"), false, 1, 60.0);
        }
        s.backup(&dir.join("library.bak")).unwrap();
        dir
    }

    /// Makes the backup older than a day, so the next one is due.
    fn age(file: &Path) {
        let before = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 86_400);
        std::fs::File::options().write(true).open(file).unwrap().set_modified(before).unwrap();
    }

    const FULL: Kept = Kept { heard: 10, made: 2 };

    #[test]
    fn a_missing_library_comes_back_from_its_backup() {
        let dir = a_listeners_folder("gone");
        let (file, bak) = (dir.join("library.db"), dir.join("library.bak"));
        for empty in [false, true] {
            remove_library(&file);
            if empty {
                std::fs::write(&file, "").unwrap();
            }
            // Left over from the library that went: not to be read into the backup.
            std::fs::write(dir.join("library.db-wal"), vec![7u8; 5000]).unwrap();
            let (s, said) = Store::open_or_repair(&dir);
            let s = s.unwrap();
            assert_eq!(s.kept(), Some(FULL));
            assert_eq!(said.unwrap(), "The library file was gone. The last daily backup is back in place.");
            age(&bak);
            s.daily_backup_in(&dir);
            assert_eq!(Kept::of(&bak), Some(FULL));
        }
        // It says so once. The two old journals stay separate, even though the first had no database.
        assert!(Store::open_or_repair(&dir).1.is_none());
        let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!(names, ["library.bak", "library.db", "library.gone-2.db", "library.gone-2.db-wal", "library.gone.db-wal"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn without_a_backup_a_first_start_says_nothing() {
        let dir = std::env::temp_dir().join(format!("ongaku-first-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (s, said) = Store::open_or_repair(&dir);
        assert!(s.is_some() && said.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// An Ongaku before 0.5.0 began anew without a word, and the backup is still good.
    #[test]
    fn a_library_that_began_anew_gives_way_to_its_backup() {
        let dir = a_listeners_folder("anew");
        let file = dir.join("library.db");
        remove_library(&file);
        Store::open_at(&file).unwrap().set_liked(Path::new("new"), true);
        let (s, said) = Store::open_or_repair(&dir);
        assert_eq!(s.unwrap().kept(), Some(FULL));
        assert_eq!(said.unwrap(), "The library had lost its listening history. The last daily backup is back in place. What was there is kept as library.emptied.db.");
        assert_eq!(Kept::of(&dir.join("library.emptied.db")), Some(Kept { heard: 0, made: 1 }));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_backup_nobody_can_use_does_no_harm() {
        let dir = a_listeners_folder("nobak");
        let (file, bak) = (dir.join("library.db"), dir.join("library.bak"));
        remove_library(&file);
        std::fs::write(&bak, vec![7u8; 9000]).unwrap();
        let (s, said) = Store::open_or_repair(&dir);
        let s = s.unwrap();
        assert_eq!(s.kept(), Some(Kept { heard: 0, made: 0 }));
        assert_eq!(said.unwrap(), "The library file was gone. Ongaku started a new library.");
        assert!(!dir.join("library.part").exists());
        // Someone may still get something out of it.
        age(&bak);
        s.daily_backup_in(&dir);
        assert_eq!(std::fs::read(dir.join("library.older.bak")).unwrap(), vec![7u8; 9000]);
        assert_eq!(Kept::of(&bak), Some(Kept { heard: 0, made: 0 }));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Another program has the backup for itself: nothing is started that would be in the way later.
    #[test]
    fn a_backup_in_use_is_tried_again_at_the_next_start() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = a_listeners_folder("inuse");
        let (file, bak) = (dir.join("library.db"), dir.join("library.bak"));
        for anew in [false, true] {
            remove_library(&file);
            if anew {
                drop(Store::open_at(&file).unwrap());
            }
            age(&bak);
            let held = std::fs::File::options().read(true).share_mode(0).open(&bak).unwrap();
            let (s, said) = Store::open_or_repair(&dir);
            if anew {
                assert!(s.is_some() && said.is_none());
            } else {
                assert!(s.is_none() && said.unwrap().contains("tries again"));
            }
            drop(s);
            // The library's thread opens it all the same, and finds a backup due.
            let s = Store::open_at(&file).unwrap();
            s.daily_backup_in(&dir);
            drop(held);
            s.daily_backup_in(&dir);
            drop(s);
            assert_eq!(Kept::of(&bak), Some(FULL));
            let (s, said) = Store::open_or_repair(&dir);
            assert_eq!(s.unwrap().kept(), Some(FULL));
            assert!(said.unwrap().contains("The last daily backup is back in place"));
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// In use while another, older backup is at hand: yesterday's still comes first, later.
    #[test]
    fn an_older_backup_does_not_win_over_one_in_use() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = a_listeners_folder("older");
        std::fs::copy(dir.join("library.bak"), dir.join("library.older.bak")).unwrap();
        let s = Store::open_at(&dir.join("library.db")).unwrap();
        s.add_listen(Path::new("b"), false, 1, 60.0);
        s.backup(&dir.join("library.bak")).unwrap();
        drop(s);
        remove_library(&dir.join("library.db"));
        let held = std::fs::File::options().read(true).share_mode(0).open(dir.join("library.bak")).unwrap();
        assert!(Store::open_or_repair(&dir).0.is_none());
        drop(held);
        assert_eq!(Store::open_or_repair(&dir).0.unwrap().kept(), Some(Kept { heard: 11, ..FULL }));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_write_protected_backup_works_too() {
        let dir = a_listeners_folder("protected");
        let (file, bak) = (dir.join("library.db"), dir.join("library.bak"));
        let mut rights = std::fs::metadata(&bak).unwrap().permissions();
        rights.set_readonly(true);
        std::fs::set_permissions(&bak, rights.clone()).unwrap();
        remove_library(&file);
        let (s, said) = Store::open_or_repair(&dir);
        let s = s.unwrap();
        assert!(said.unwrap().contains("The last daily backup"));
        s.set_liked(Path::new("b"), true);
        assert_eq!(s.kept(), Some(Kept { made: 3, ..FULL }));
        drop(s);
        #[expect(clippy::permissions_set_readonly_false)]
        rights.set_readonly(false);
        std::fs::set_permissions(&bak, rights).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The backup can be asked, but not used: the library that works stays, start after start.
    #[test]
    fn an_emptied_library_stays_if_its_backup_does_not_work() {
        let dir = a_listeners_folder("stays");
        let (file, bak) = (dir.join("library.db"), dir.join("library.bak"));
        // One without the tracks' names, which opening looks for.
        let b = Connection::open(&bak).unwrap();
        b.execute_batch("DROP TABLE tracks; CREATE TABLE tracks (id INTEGER); PRAGMA user_version = 2;").unwrap();
        drop(b);
        remove_library(&file);
        // Nor does an older one without any listening take its place.
        Store::open_at(&dir.join("library.older.bak")).unwrap().set_liked(Path::new("old"), true);
        Store::open_at(&file).unwrap().set_liked(Path::new("new"), true);
        for _ in 0..3 {
            let (s, said) = Store::open_or_repair(&dir);
            assert_eq!(s.unwrap().kept(), Some(Kept { heard: 0, made: 1 }));
            assert!(said.is_none() && !dir.join("library.part").exists() && !dir.join("library.emptied.db").exists());
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Someone who only collects, and never listened here.
    #[test]
    fn likes_alone_are_worth_keeping_too() {
        let dir = std::env::temp_dir().join(format!("ongaku-likes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = Store::open_or_repair(&dir).0.unwrap();
        for n in 0..5 {
            s.set_liked(Path::new(&format!("{n}")), true);
        }
        s.daily_backup_in(&dir);
        s.db.execute_batch("DELETE FROM liked WHERE path <> '1'").unwrap();
        age(&dir.join("library.bak"));
        s.daily_backup_in(&dir);
        assert_eq!(Kept::of(&dir.join("library.older.bak")), Some(Kept { heard: 0, made: 5 }));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The library that can't be opened is in use too: it stays where it is.
    #[test]
    fn a_library_in_use_is_not_replaced() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = a_listeners_folder("stuck");
        let file = dir.join("library.db");
        std::fs::write(&file, vec![7u8; 9000]).unwrap();
        // Others may read and write it, but not move it.
        let held = std::fs::File::options().read(true).share_mode(3).open(&file).unwrap();
        let (s, said) = Store::open_or_repair(&dir);
        assert!(s.is_none() && said.unwrap().contains("tries again"));
        assert!(!dir.join("library.part").exists() && !dir.join("library.damaged.db").exists());
        drop(held);
        assert_eq!(Store::open_or_repair(&dir).0.unwrap().kept(), Some(FULL));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_fuller_backup_is_never_written_over() {
        let dir = a_listeners_folder("fuller");
        let (file, bak, older) = (dir.join("library.db"), dir.join("library.bak"), dir.join("library.older.bak"));
        let heard = |n| Some(Kept { heard: n, made: 0 });
        remove_library(&file);
        let s = Store::open_at(&file).unwrap();
        // One that holds nothing is no backup for one that holds something.
        age(&bak);
        s.daily_backup_in(&dir);
        assert!(!older.exists() && Kept::of(&bak) == Some(FULL));
        s.add_listen(Path::new("b"), false, 1, 60.0);
        drop(s);
        // The next start notices, once, and the next backup is an ordinary one.
        let (s, said) = Store::open_or_repair(&dir);
        assert!(said.unwrap().ends_with("kept beside it as library.older.bak."));
        assert!(Store::open_or_repair(&dir).1.is_none());
        let s = s.unwrap();
        s.daily_backup_in(&dir);
        assert_eq!((Kept::of(&older), Kept::of(&bak)), (Some(FULL), heard(1)));
        // A second loss, while Ongaku runs: each has a name of its own.
        for _ in 0..3 {
            s.add_listen(Path::new("b"), false, 2, 60.0);
        }
        age(&bak);
        s.daily_backup_in(&dir);
        s.db.execute_batch("DELETE FROM listens WHERE id > 2").unwrap();
        age(&bak);
        s.daily_backup_in(&dir);
        assert_eq!((Kept::of(&older), Kept::of(&dir.join("library.older-2.bak")), Kept::of(&bak)), (Some(FULL), heard(4), heard(2)));
        drop(s);
        // Those set aside are backups too, the fullest first, if the daily one is gone.
        remove_library(&file);
        std::fs::remove_file(&bak).unwrap();
        let (s, said) = Store::open_or_repair(&dir);
        assert_eq!(s.unwrap().kept(), Some(FULL));
        assert!(said.unwrap().contains("An earlier backup"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Damage that shows only here and there: no backup can be made, and the good one stays.
    #[test]
    fn a_half_damaged_library_keeps_its_backup() {
        let dir = a_listeners_folder("half");
        let (file, bak) = (dir.join("library.db"), dir.join("library.bak"));
        let s = Store::open_at(&file).unwrap();
        let page: i64 = s.db.query_row("SELECT rootpage FROM sqlite_schema WHERE name = 'plays'", [], |r| r.get(0)).unwrap();
        drop(s);
        let mut bytes = std::fs::read(&file).unwrap();
        let at = (page as usize - 1) * 4096;
        bytes[at..at + 4096].fill(0x5a);
        std::fs::write(&file, bytes).unwrap();
        let (s, _) = Store::open_or_repair(&dir);
        let s = s.unwrap();
        assert_eq!(s.kept(), None);
        age(&bak);
        s.daily_backup_in(&dir);
        drop(s);
        assert_eq!(Kept::of(&bak), Some(FULL));
        assert!(!dir.join("library.older.bak").exists());
        // Worse later on: the way back is still there.
        std::fs::write(&file, vec![7u8; 9000]).unwrap();
        assert_eq!(Store::open_or_repair(&dir).0.unwrap().kept(), Some(FULL));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The names of the libraries and backups in a folder.
    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).filter(|n| !n.ends_with("-shm")).collect();
        names.sort();
        names
    }

    /// A folder whose library has listened on since its backup.
    fn listened_on(name: &str) -> PathBuf {
        let dir = a_listeners_folder(name);
        let s = Store::open_at(&dir.join("library.db")).unwrap();
        for _ in 0..3 {
            s.add_play(Path::new("b"));
        }
        s.set_liked(Path::new("b"), true);
        dir
    }

    const MORE: Kept = Kept { heard: 13, made: 3 };

    /// Fewer plays, or none at all: what the person chose stays, start after start and backup after backup.
    #[test]
    fn a_chosen_backup_stays() {
        let dir = listened_on("chosen");
        // One without any listening, and a fuller one beside it.
        let empty = dir.join("library.older-2.bak");
        Store::open_at(&empty).unwrap().set_liked(Path::new("old"), true);
        for (name, holds, kept) in [("library.bak", FULL, "library.before.db"), ("library.older-2.bak", Kept { heard: 0, made: 1 }, "library.before-2.db")] {
            choose(&dir, name).unwrap();
            let (s, said) = Store::open_or_repair(&dir);
            assert_eq!(s.unwrap().kept(), Some(holds));
            assert_eq!(said.unwrap(), format!("Ongaku uses the library you chose. The one before it is kept as {kept}, under Settings › Library › Backups."));
            for _ in 0..3 {
                let (s, said) = Store::open_or_repair(&dir);
                assert_eq!((s.as_ref().unwrap().kept(), said), (Some(holds), None));
                age(&dir.join("library.bak"));
                s.unwrap().daily_backup_in(&dir);
            }
            assert!(Kept::of(&dir.join(name)).is_some(), "the backup is still there");
        }
        assert_eq!(Kept::of(&dir.join("library.before.db")), Some(MORE));
        // And back again.
        choose(&dir, "library.before.db").unwrap();
        assert_eq!(Store::open_or_repair(&dir).0.unwrap().kept(), Some(MORE));
        // A loss after that is still found.
        remove_library(&dir.join("library.db"));
        Store::open_at(&dir.join("library.db")).unwrap().set_liked(Path::new("new"), true);
        assert!(Store::open_or_repair(&dir).1.unwrap().contains("had lost its listening"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The Ongaku that was asked for it still has the library open for a while when the next one starts.
    /// Nothing was ever played, and the backup is a plain copy of a library, journal mode and all.
    #[test]
    fn a_choice_waits_until_the_last_ongaku_let_go() {
        let dir = std::env::temp_dir().join(format!("ongaku-letgo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = Store::open_or_repair(&dir).0.unwrap();
        s.set_liked(Path::new("a"), true);
        s.set_liked(Path::new("b"), true);
        drop(s);
        std::fs::copy(dir.join("library.db"), dir.join("library.older.bak")).unwrap();
        let last = Store::open_or_repair(&dir).0.unwrap();
        last.set_liked(Path::new("a"), false);
        assert_eq!(shelf(&dir).len(), 2);
        choose(&dir, "library.older.bak").unwrap();
        let going = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(3));
            drop(last);
        });
        let (s, said) = Store::open_or_repair(&dir);
        going.join().unwrap();
        assert_eq!(said.unwrap(), "Ongaku uses the library you chose. The one before it is kept as library.before.db, under Settings › Library › Backups.");
        assert_eq!(s.unwrap().kept(), Some(Kept { heard: 0, made: 2 }));
        assert_eq!(Kept::of(&dir.join("library.before.db")), Some(Kept { heard: 0, made: 1 }));
        // One that never lets go is not waited for forever.
        let s = Store::open_at(&dir.join("library.db")).unwrap();
        assert_eq!(let_go(&dir.join("library.db"), std::time::Duration::from_millis(100)).unwrap_err().raw_os_error(), Some(32));
        drop(s);
        assert!(let_go(&dir.join("library.db"), std::time::Duration::ZERO).is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_damaged_or_foreign_choice_changes_nothing() {
        let dir = listened_on("badchoice");
        std::fs::write(dir.join("library.older.bak"), vec![7u8; 9000]).unwrap();
        damage(&dir.join("library.bak"), "liked", 0);
        std::fs::write(dir.join("other.db"), "x").unwrap();
        let before = names(&dir);
        for name in ["library.older.bak", "library.bak", "library.older-3.bak"] {
            choose(&dir, name).unwrap();
            let (s, said) = Store::open_or_repair(&dir);
            assert_eq!(s.unwrap().kept(), Some(MORE), "{name}");
            assert_eq!(said.unwrap(), "The library you chose couldn't be used, so nothing was changed.");
            assert_eq!(names(&dir), before);
        }
        for name in ["other.db", "library.db", "..\\library.bak", "C:/x/library.bak", "library.older-..bak", "library.older/../library.bak", ""] {
            assert!(choose(&dir, name).is_err(), "{name}");
            // Written by something else.
            std::fs::write(dir.join(CHOICE), format!("{name}\n1")).unwrap();
            assert_eq!(Store::open_or_repair(&dir).0.unwrap().kept(), Some(MORE), "{name}");
            assert_eq!(names(&dir), before);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Ongaku ends at any point on the way (a power cut): the next start finishes, and no library is lost.
    #[test]
    fn a_choice_cut_off_anywhere_is_finished() {
        for cut in 0..4 {
            let dir = listened_on(&format!("choicecut{cut}"));
            choose(&dir, "library.bak").unwrap();
            let choice = std::fs::read(dir.join(CHOICE)).unwrap();
            match cut {
                0 => {}
                // Half a copy.
                1 => std::fs::write(dir.join("library.part"), vec![7u8; 5000]).unwrap(),
                // The old one moved, the new one not yet in.
                2 => {
                    std::fs::copy(dir.join("library.bak"), dir.join("library.part")).unwrap();
                    std::fs::rename(dir.join("library.db"), dir.join("library.before.db")).unwrap();
                }
                // All done but crossing it off.
                _ => {
                    drop(Store::open_or_repair(&dir));
                    std::fs::write(dir.join(CHOICE), choice).unwrap();
                }
            }
            for start in 0..2 {
                let (s, said) = Store::open_or_repair(&dir);
                assert_eq!(s.unwrap().kept(), Some(FULL), "{cut}");
                assert_eq!(said.is_some(), start == 0, "{cut}");
            }
            assert_eq!(names(&dir), ["library.bak", "library.before.db", "library.db"], "{cut}");
            assert_eq!(Kept::of(&dir.join("library.before.db")), Some(MORE), "{cut}");
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn the_backups_are_listed_with_what_they_hold() {
        let dir = listened_on("listed");
        age(&dir.join("library.bak"));
        std::fs::write(dir.join("library.older.bak"), vec![7u8; 9000]).unwrap();
        std::fs::write(dir.join("library.damaged.db"), vec![7u8; 9000]).unwrap();
        let all = shelf(&dir);
        assert_eq!(all.iter().map(|s| (s.name.as_str(), s.kind)).collect::<Vec<_>>(), [("library.db", Kind::Now), ("library.older.bak", Kind::Older), ("library.bak", Kind::Daily)]);
        assert_eq!(all[0].holds, Some(Holds { songs: 0, plays: 8, likes: 2, playlists: 1 }));
        assert_eq!(all[1].holds, None);
        assert_eq!(all[2].holds, Some(Holds { songs: 0, plays: 5, likes: 1, playlists: 1 }));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A repair that was cut off after it moved the damaged library away.
    #[test]
    fn a_repair_cut_off_says_what_it_was_about() {
        let dir = a_listeners_folder("words");
        std::fs::rename(dir.join("library.db"), dir.join("library.damaged.db")).unwrap();
        assert_eq!(Store::open_or_repair(&dir).1.unwrap(), "The library file was damaged. The last daily backup is back in place.");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// One bad page costs what is on it. The library is copied before anything is written, and once.
    #[test]
    fn a_damaged_page_costs_only_itself() {
        let dir = std::env::temp_dir().join(format!("ongaku-page-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("library.db");
        let s = Store::open_at(&file).unwrap();
        s.db.execute_batch("BEGIN").unwrap();
        for n in 0..3000 {
            s.set_liked(Path::new(&format!("C:/m/{n}.mp3")), true);
        }
        s.db.execute_batch("COMMIT").unwrap();
        drop(s);
        for leaf in [1, 7] {
            damage(&file, "liked", leaf);
        }
        let before = std::fs::read(&file).unwrap();
        let s = Store::open_at(&file).unwrap();
        let found = s.liked_left().unwrap();
        let lost = found.lost.unwrap();
        assert_eq!(found.rows.len() + lost, 3000);
        assert!(lost > 100 && lost < 600, "{lost}");
        let mut all = found.rows.clone();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), found.rows.len(), "none twice");
        let mut u = Unread::default();
        assert_eq!(u.take("like", "likes", Ok(found)).len(), 3000 - lost);
        u.kept = s.keep_copy(&dir);
        assert_eq!(std::fs::read(dir.join("library.damaged.db")).unwrap(), before);
        assert_eq!(s.keep_copy(&dir).as_deref(), Some("library.damaged.db"));
        assert!(!dir.join("library.damaged-2.db").exists());
        assert_eq!(u.words(), format!("Part of Ongaku's library is damaged, and this couldn't be read: {lost} likes. Everything else is here, and your music files are fine. The damaged library is kept as library.damaged.db."));
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// What was done while the disk was full is there once it has room, in order and counted once.
    #[test]
    fn a_full_disk_costs_no_change() {
        let dir = a_listeners_folder("full");
        let s = Store::open_at(&dir.join("library.db")).unwrap();
        assert!(s.saving_news().is_none());
        let pages: i64 = s.db.query_row("PRAGMA page_count", [], |r| r.get(0)).unwrap();
        let room = |n: i64| s.db.query_row(&format!("PRAGMA max_page_count = {n}"), [], |r| r.get::<_, i64>(0)).unwrap();
        room(pages);
        // More than fits.
        let long = "x".repeat(20_000);
        let p = Playlist { id: 7, name: long.clone(), ..Default::default() };
        assert!(s.save_playlist(&p, 1).is_ok());
        assert_eq!(s.saving_news(), Some(FULL_DISK));
        s.set_liked(Path::new("b"), true);
        s.set_liked(Path::new("b"), false);
        s.set_liked(Path::new("c"), true);
        s.add_play(Path::new("a"));
        s.save_playlist(&Playlist { name: "Morning".into(), ..p.clone() }, 1).unwrap();
        s.save_playlist(&Playlist { id: 8, name: long, ..Default::default() }, 2).unwrap();
        assert!(s.save_playlist(&Playlist { name: "New".into(), ..Default::default() }, 3).is_err(), "it gets its number from Ongaku");
        s.try_again(&dir);
        assert!(s.waiting() && s.saving_news().is_none(), "said once");
        room(pages + 1000);
        s.try_again(&dir);
        assert!(!s.waiting());
        assert_eq!(s.saving_news(), Some("Everything is saved again."));
        assert!(s.saving_news().is_none());
        drop(s);
        let s = Store::open_at(&dir.join("library.db")).unwrap();
        assert_eq!(s.liked().unwrap(), [PathBuf::from("a"), PathBuf::from("c")]);
        assert_eq!(s.plays().unwrap()[0].1, 6);
        assert_eq!(s.playlists().unwrap().iter().map(|p| p.name.len()).collect::<Vec<_>>(), [10, 7, 20_000]);
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_shutdown_keeps_the_listening_and_the_place() {
        let dir = a_listeners_folder("shutdown");
        let s = Store::open_at(&dir.join("library.db")).unwrap();
        s.set("position", "3.00");
        let g = Going { listen: Some(("a".into(), false, now(), 42.0)), position: Some(61.5), book: Some(("b".into(), BookState { position: 9.0, ..Default::default() })), settings: None };
        g.write(&s);
        assert_eq!((s.stats().unwrap().music[4], s.get("position").as_deref(), s.book_states().unwrap()["b"].position), (342.0, Some("61.50"), 9.0));
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Nothing is written to a damaged library while it can't be copied.
    #[test]
    fn a_held_library_is_copied_before_it_is_written_to() {
        let dir = a_listeners_folder("held");
        let s = Store::open_at(&dir.join("library.db")).unwrap();
        s.hold();
        s.set_liked(Path::new("b"), true);
        assert_eq!(s.liked().unwrap().len(), 1);
        s.try_again(&dir);
        assert!(!s.waiting());
        assert_eq!((Kept::of(&dir.join("library.damaged.db")).unwrap().made, s.liked().unwrap().len()), (2, 2));
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Taking back a like or deleting a playlist is nobody's loss.
    #[test]
    fn taking_back_a_like_sets_nothing_aside() {
        let dir = a_listeners_folder("unlike");
        let s = Store::open_or_repair(&dir).0.unwrap();
        s.set_liked(Path::new("a"), false);
        age(&dir.join("library.bak"));
        s.daily_backup_in(&dir);
        assert_eq!(Kept::of(&dir.join("library.bak")), Some(Kept { heard: 10, made: 1 }));
        assert!(!dir.join("library.older.bak").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn books_keep_their_place_chapters_and_bookmarks() {
        let dir = std::env::temp_dir().join(format!("ongaku-books-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("t.db");
        let mut s = Store::open_at(&file).unwrap();
        let chapters = vec![crate::chapters::Chapter { start: 0.0, title: "The Coast Survey".into() }, crate::chapters::Chapter { start: 61.25, title: "Ink and Tide".into() }];
        let t = Track { path: PathBuf::from(r"C:\b\d.m4b").into(), title: "D".into(), composer: "June Okafor".into(), chapters: chapters.clone(), duration: 120.0, codec: "AAC", ..Default::default() };
        s.apply(&[t], &[]).unwrap();
        let back = &s.tracks().unwrap()[0];
        assert_eq!((&*back.composer, &back.chapters), ("June Okafor", &chapters));
        let st = BookState { position: 4012.5, speed: 1.25, finished: false, last: 99 };
        s.set_book_state("abc", &st);
        s.set_book_state("abc", &BookState { position: 4100.0, ..st.clone() });
        assert_eq!(s.book_states().unwrap()["abc"].position, 4100.0);
        let id = s.save_bookmark(&Bookmark { id: 0, book: "abc".into(), time: 14640.0, note: "The map".into(), at: 5 }).unwrap();
        s.save_bookmark(&Bookmark { id, book: "abc".into(), time: 14640.0, note: "The map, aloud".into(), at: 5 }).unwrap();
        let marks = s.bookmarks().unwrap();
        assert_eq!((marks.len(), marks[0].note.as_str()), (1, "The map, aloud"));
        s.delete_bookmark(id);
        assert!(s.bookmarks().unwrap().is_empty());
        s.set_book_album(42, true);
        assert!(s.book_albums().unwrap().contains(&42));
        s.set_book_album(42, false);
        assert!(s.book_albums().unwrap().is_empty());
        drop(s);
        // Opening again migrates nothing twice and keeps the place.
        let s = Store::open_at(&file).unwrap();
        assert_eq!(s.book_states().unwrap()["abc"].speed, 1.25);
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A library as a crash leaves it: its last playlist only in the journal. Then its first page is
    /// made unreadable, so Ongaku finds it damaged.
    fn a_crashed_library(marker: &str) -> [Vec<u8>; 3] {
        let dir = std::env::temp_dir().join(format!("ongaku-crash-{marker}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("library.db");
        drop(Store::open_at(&file).unwrap());
        let s = Store::open_at(&file).unwrap();
        s.db.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
        s.save_playlist(&Playlist { name: marker.into(), ..Default::default() }, 0).unwrap();
        let mut main = std::fs::read(&file).unwrap();
        let (wal, shm) = (std::fs::read(dir.join("library.db-wal")).unwrap(), std::fs::read(dir.join("library.db-shm")).unwrap());
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
        main[..16].copy_from_slice(b"not a library!!\0");
        [main, wal, shm]
    }

    /// The playlists a kept library shows when it is read together with the journal of the same name.
    fn read_with_its_journal(dir: &Path, kept: &str) -> Vec<String> {
        let look = dir.join("look");
        let _ = std::fs::remove_dir_all(&look);
        std::fs::create_dir_all(&look).unwrap();
        let mut main = std::fs::read(dir.join(kept)).unwrap();
        main[..16].copy_from_slice(b"SQLite format 3\0");
        std::fs::write(look.join("library.db"), main).unwrap();
        if let Ok(wal) = std::fs::read(dir.join(format!("{kept}-wal"))) {
            std::fs::write(look.join("library.db-wal"), wal).unwrap();
        }
        let names = Store::open_at(&look.join("library.db")).unwrap().playlists().unwrap().into_iter().map(|p| p.name).collect();
        let _ = std::fs::remove_dir_all(look);
        names
    }

    #[test]
    fn a_repair_cut_off_halfway_splits_no_library_from_its_journal() {
        use std::os::windows::fs::OpenOptionsExt;
        let [first, first_wal, _] = a_crashed_library("Kept by the first repair");
        let [main, wal, shm] = a_crashed_library("Only in the journal");
        for end in ["-wal", "-shm", "-journal", ""] {
            let dir = a_listeners_folder(&format!("cut{end}"));
            remove_library(&dir.join("library.db"));
            std::fs::write(dir.join("library.damaged.db"), &first).unwrap();
            std::fs::write(dir.join("library.damaged.db-wal"), &first_wal).unwrap();
            std::fs::write(dir.join("library.db"), &main).unwrap();
            std::fs::write(dir.join("library.db-wal"), &wal).unwrap();
            std::fs::write(dir.join("library.db-shm"), &shm).unwrap();
            std::fs::write(dir.join("library.db-journal"), b"").unwrap();
            // Another program (a virus scanner) holds this one file, so it can't be moved. SQLite
            // folds an unheld journal into the library when Ongaku first tries to open it, so the
            // playlist must be found in what's kept either way.
            let held = std::fs::File::options().read(true).share_mode(3).open(dir.join(format!("library.db{end}"))).unwrap();
            let (s, said) = Store::open_or_repair(&dir);
            assert!(s.is_none(), "{end}: {said:?}");
            drop(held);
            // The next start.
            let (s, said) = Store::open_or_repair(&dir);
            assert!(s.is_some() && said.is_some(), "{end}");
            drop(s);
            let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
            for name in &names {
                if let Some(owner) = ["-wal", "-shm", "-journal"].iter().find_map(|e| name.strip_suffix(e)) {
                    assert!(names.iter().any(|n| n == owner), "{end}: {name} is apart from its library: {names:?}");
                }
            }
            assert_eq!(read_with_its_journal(&dir, "library.damaged.db"), ["Kept by the first repair"], "{end}");
            let mut kept: Vec<_> = names.iter().filter(|n| n.starts_with("library.damaged-") && n.ends_with(".db")).collect();
            assert_eq!(kept.len(), 1, "{end}: {names:?}");
            assert_eq!(read_with_its_journal(&dir, kept.remove(0)), ["Only in the journal"], "{end}: {names:?}");
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}
