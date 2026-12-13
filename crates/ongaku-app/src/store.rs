//! The library on disk: one SQLite file (WAL) with every track's tags, its waveform peaks, likes,
//! playlists, play counts and the last session. Each thread that needs it opens its own
//! connection; writes are small and quick.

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

pub struct Store {
    db: Connection,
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

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

impl Store {
    pub fn open() -> Result<Self> {
        let dir = data_dir();
        std::fs::create_dir_all(&dir)?;
        Self::open_at(&dir.join("library.db"))
    }

    /// Opens the library at launch. A file that is no longer a library (a power cut, a bad disk)
    /// is moved aside and the last daily backup takes its place; the text says what happened.
    pub fn open_or_repair(dir: &Path) -> (Option<Self>, Option<String>) {
        let file = dir.join("library.db");
        let opened = std::fs::create_dir_all(dir).map_err(anyhow::Error::from).and_then(|_| Self::open_at(&file));
        let e = match opened {
            Ok(s) => return (Some(s), None),
            Err(e) => e,
        };
        use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
        let damaged = e.downcast_ref::<rusqlite::Error>().and_then(|e| e.sqlite_error_code()).is_some_and(|c| matches!(c, DatabaseCorrupt | NotADatabase));
        if !damaged {
            note(Problem::LibraryOpen, Detail::None);
            return (None, Some(format!("Ongaku couldn't open its library ({e}). Likes, playlists and book places from this session won't be kept.")));
        }
        note(Problem::LibraryReplaced, Detail::None);
        for end in ["", "-wal", "-shm"] {
            let _ = std::fs::rename(dir.join(format!("library.db{end}")), dir.join(format!("library.damaged.db{end}")));
        }
        let back = dir.join("library.bak").is_file() && std::fs::copy(dir.join("library.bak"), &file).is_ok();
        let store = Self::open_at(&file).or_else(|_| {
            let _ = std::fs::remove_file(&file);
            Self::open_at(&file)
        });
        let what = if back { "the last daily backup is back in place" } else { "Ongaku started a new one" };
        (store.ok(), Some(format!("The library file was damaged, so {what}. The damaged one is kept as library.damaged.db.")))
    }

    /// Copies the whole library to `to`.
    pub fn backup(&self, to: &Path) -> Result<()> {
        let tmp = to.with_extension("bak.tmp");
        let _ = std::fs::remove_file(&tmp);
        self.db.execute("VACUUM INTO ?1", [path_str(&tmp)])?;
        std::fs::rename(&tmp, to)?;
        Ok(())
    }

    /// Once a day, a backup beside the library.
    pub fn daily_backup(&self) {
        let to = data_dir().join("library.bak");
        let fresh = std::fs::metadata(&to).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() < 86_400));
        if !fresh && let Err(e) = self.backup(&to) {
            log::warn!("library backup: {e}");
            note(Problem::LibraryBackup, Detail::None);
        }
    }

    pub fn open_at(file: &Path) -> Result<Self> {
        let db = Connection::open(file)?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.execute_batch(SCHEMA)?;
        migrate(&db)?;
        Ok(Self { db })
    }

    // ---------- tracks ----------

    /// Every track, as stored. Peaks are not loaded: they stay on disk until a track plays.
    pub fn tracks(&self) -> Result<Vec<Track>> {
        let mut st = self.db.prepare_cached(
            "SELECT id, path, mtime, size, title, artist, album, album_artist, number, disc, year, duration, codec, bits, rate, composer, chapters, added FROM tracks",
        )?;
        let rows = st.query_map([], |r| {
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
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn seen(&self) -> Result<std::collections::HashMap<PathBuf, Seen>> {
        let mut st = self.db.prepare_cached("SELECT id, path, mtime, size FROM tracks")?;
        let rows = st.query_map([], |r| Ok((PathBuf::from(r.get::<_, String>(1)?), Seen { id: r.get(0)?, mtime: r.get(2)?, size: r.get::<_, i64>(3)? as u64 })))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Writes new and changed tracks and drops removed ones, a few hundred at a time so nothing
    /// else has to wait long to write. A changed file loses its stored peaks, so they are
    /// measured again.
    pub fn apply(&mut self, upsert: &[Track], removed: &[i64]) -> Result<()> {
        for part in upsert.chunks(500) {
            // Asking a slow drive happens before the lock is taken.
            let added: Vec<i64> = part.iter().map(|t| if t.added > 0 { t.added.min(now()) } else { added_at(&t.path, t.mtime) }).collect();
            self.write(part, &added, &[])?;
        }
        for part in removed.chunks(500) {
            self.write(&[], &[], part)?;
        }
        Ok(())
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

    pub fn book_states(&self) -> Result<std::collections::HashMap<String, BookState>> {
        let _unplaced = ongaku_problems::unplaced();
        let mut st = self.db.prepare("SELECT id, position, speed, finished, last FROM books")?;
        let rows = st.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, BookState { position: r.get(1)?, speed: r.get::<_, f64>(2)? as f32, finished: r.get::<_, i64>(3)? != 0, last: r.get(4)? }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// One transaction, so a crash mid-write keeps the previous place, never half a record.
    pub fn set_book_state(&self, id: &str, s: &BookState) -> Result<()> {
        let _unplaced = ongaku_problems::unplaced();
        self.db.execute(
            "INSERT INTO books (id, position, speed, finished, last) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET position = ?2, speed = ?3, finished = ?4, last = ?5",
            params![id, s.position, s.speed as f64, s.finished as i64, s.last],
        )?;
        Ok(())
    }

    pub fn bookmarks(&self) -> Result<Vec<Bookmark>> {
        let _unplaced = ongaku_problems::unplaced();
        let mut st = self.db.prepare("SELECT id, book, time, note, at FROM bookmarks ORDER BY book, time")?;
        let rows = st.query_map([], |r| Ok(Bookmark { id: r.get(0)?, book: r.get(1)?, time: r.get(2)?, note: r.get(3)?, at: r.get(4)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Saves a bookmark; id 0 means a new one. Returns its id.
    pub fn save_bookmark(&self, b: &Bookmark) -> Result<i64> {
        let _unplaced = ongaku_problems::unplaced();
        if b.id == 0 {
            self.db.execute("INSERT INTO bookmarks (book, time, note, at) VALUES (?1, ?2, ?3, ?4)", params![b.book, b.time, b.note, b.at])?;
            Ok(self.db.last_insert_rowid())
        } else {
            self.db.execute(
                "INSERT OR REPLACE INTO bookmarks (id, book, time, note, at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![b.id, b.book, b.time, b.note, b.at],
            )?;
            Ok(b.id)
        }
    }

    pub fn delete_bookmark(&self, id: i64) -> Result<()> {
        let _unplaced = ongaku_problems::unplaced();
        self.db.execute("DELETE FROM bookmarks WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Albums the listener moved into Audiobooks ("This is an audiobook").
    pub fn book_albums(&self) -> Result<std::collections::HashSet<u64>> {
        let _unplaced = ongaku_problems::unplaced();
        let mut st = self.db.prepare("SELECT key FROM book_albums")?;
        let rows = st.query_map([], |r| Ok(r.get::<_, i64>(0)? as u64))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_book_album(&self, key: u64, book: bool) -> Result<()> {
        let _unplaced = ongaku_problems::unplaced();
        if book {
            self.db.execute("INSERT OR IGNORE INTO book_albums (key) VALUES (?1)", [key as i64])?;
        } else {
            self.db.execute("DELETE FROM book_albums WHERE key = ?1", [key as i64])?;
        }
        Ok(())
    }

    // ---------- likes and plays ----------

    pub fn liked(&self) -> Result<Vec<PathBuf>> {
        let _unplaced = ongaku_problems::unplaced();
        let mut st = self.db.prepare("SELECT path FROM liked ORDER BY at")?;
        let rows = st.query_map([], |r| Ok(PathBuf::from(r.get::<_, String>(0)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_liked(&self, path: &Path, liked: bool) -> Result<()> {
        let _unplaced = ongaku_problems::unplaced();
        if liked {
            self.db.execute("INSERT OR REPLACE INTO liked (path, at) VALUES (?1, ?2)", params![path_str(path), now()])?;
        } else {
            self.db.execute("DELETE FROM liked WHERE path = ?1", [path_str(path)])?;
        }
        Ok(())
    }

    pub fn add_play(&self, path: &Path) -> Result<()> {
        let (p, at) = (path_str(path), now());
        self.db.execute("INSERT INTO plays (path, count, last) VALUES (?1, 1, ?2) ON CONFLICT(path) DO UPDATE SET count = count + 1, last = ?2", params![p, at])?;
        self.db.execute("INSERT INTO play_events (path, at) VALUES (?1, ?2)", params![p, at])?;
        Ok(())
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

    /// Seconds of listening to `path` from `started` (seconds since 1970).
    pub fn add_listen(&self, path: &Path, book: bool, started: i64, seconds: f64) -> Result<()> {
        self.db.execute("INSERT INTO listens (path, book, started, seconds) VALUES (?1, ?2, ?3, ?4)", params![path_str(path), book, started, seconds])?;
        Ok(())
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
        let mut st = self.db.prepare("SELECT path, count, last FROM plays")?;
        let rows = st.query_map([], |r| Ok((PathBuf::from(r.get::<_, String>(0)?), r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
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

    pub fn playlists(&self) -> Result<Vec<Playlist>> {
        let _unplaced = ongaku_problems::unplaced();
        let mut st = self.db.prepare("SELECT id, name, items, rules FROM playlists ORDER BY position, id")?;
        let rows = st.query_map([], |r| {
            let items: String = r.get(2)?;
            let text: String = r.get(3)?;
            let rules = serde_json::from_str(&text).ok();
            Ok(Playlist {
                id: r.get(0)?,
                name: r.get(1)?,
                items: items.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect(),
                unread_rules: if rules.is_none() { text } else { String::new() },
                rules,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Creates or replaces a playlist; a new one (id 0) gets an id, which is returned.
    pub fn save_playlist(&self, p: &Playlist, position: usize) -> Result<i64> {
        let _unplaced = ongaku_problems::unplaced();
        let items: String = p.items.iter().map(|i| path_str(i) + "\n").collect();
        let rules = p.rules.as_ref().and_then(|r| serde_json::to_string(r).ok()).unwrap_or_else(|| p.unread_rules.clone());
        if p.id == 0 {
            self.db.execute("INSERT INTO playlists (name, position, items, rules) VALUES (?1, ?2, ?3, ?4)", params![p.name, position as i64, items, rules])?;
            Ok(self.db.last_insert_rowid())
        } else {
            self.db.execute(
                "INSERT INTO playlists (id, name, position, items, rules) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET name = ?2, position = ?3, items = ?4, rules = ?5",
                params![p.id, p.name, position as i64, items, rules],
            )?;
            Ok(p.id)
        }
    }

    pub fn delete_playlist(&self, id: i64) -> Result<()> {
        let _unplaced = ongaku_problems::unplaced();
        self.db.execute("DELETE FROM playlists WHERE id = ?1", [id])?;
        Ok(())
    }

    // ---------- session ----------

    pub fn get(&self, key: &str) -> Option<String> {
        self.db.query_row("SELECT value FROM state WHERE key = ?1", [key], |r| r.get(0)).optional().ok().flatten()
    }

    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        self.db.execute("INSERT OR REPLACE INTO state (key, value) VALUES (?1, ?2)", params![key, value])?;
        Ok(())
    }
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
        s.add_listen(a, false, t - 30, 25.0).unwrap();
        s.add_listen(b, false, t - 400 * 86_400, 100.0).unwrap();
        s.add_listen(bk, true, t - 60, 50.0).unwrap();
        s.add_play(a).unwrap();
        s.add_play(a).unwrap();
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
        s.set_liked(&t.path, true).unwrap();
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
        s.delete_playlist(sid).unwrap();
        s.delete_playlist(pid).unwrap();
        assert!(s.playlists().unwrap().is_empty());
        s.apply(&[], &[id]).unwrap();
        assert!(s.tracks().unwrap().is_empty());
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_damaged_library_gives_way_to_its_backup() {
        let dir = std::env::temp_dir().join(format!("ongaku-repair-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (s, said) = Store::open_or_repair(&dir);
        let s = s.unwrap();
        assert!(said.is_none());
        s.set_liked(Path::new("a"), true).unwrap();
        s.backup(&dir.join("library.bak")).unwrap();
        drop(s);
        std::fs::write(dir.join("library.db"), vec![7u8; 9000]).unwrap();
        let (s, said) = Store::open_or_repair(&dir);
        assert_eq!(s.unwrap().liked().unwrap().len(), 1);
        assert!(said.unwrap().contains("backup") && dir.join("library.damaged.db").is_file());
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
        s.set_book_state("abc", &st).unwrap();
        s.set_book_state("abc", &BookState { position: 4100.0, ..st.clone() }).unwrap();
        assert_eq!(s.book_states().unwrap()["abc"].position, 4100.0);
        let id = s.save_bookmark(&Bookmark { id: 0, book: "abc".into(), time: 14640.0, note: "The map".into(), at: 5 }).unwrap();
        s.save_bookmark(&Bookmark { id, book: "abc".into(), time: 14640.0, note: "The map, aloud".into(), at: 5 }).unwrap();
        let marks = s.bookmarks().unwrap();
        assert_eq!((marks.len(), marks[0].note.as_str()), (1, "The map, aloud"));
        s.delete_bookmark(id).unwrap();
        assert!(s.bookmarks().unwrap().is_empty());
        s.set_book_album(42, true).unwrap();
        assert!(s.book_albums().unwrap().contains(&42));
        s.set_book_album(42, false).unwrap();
        assert!(s.book_albums().unwrap().is_empty());
        drop(s);
        // Opening again migrates nothing twice and keeps the place.
        let s = Store::open_at(&file).unwrap();
        assert_eq!(s.book_states().unwrap()["abc"].speed, 1.25);
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }
}
