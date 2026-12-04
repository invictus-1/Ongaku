//! The library on disk: one SQLite file (WAL) with every track's tags, its waveform peaks, likes,
//! playlists, play counts and the last session. Each thread that needs it opens its own
//! connection; writes are small and quick.

use std::path::{Path, PathBuf};

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

use crate::library::Track;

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

#[derive(Clone, Debug)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub items: Vec<PathBuf>,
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
";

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

    pub fn open_at(file: &Path) -> Result<Self> {
        let db = Connection::open(file)?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.execute_batch(SCHEMA)?;
        Ok(Self { db })
    }

    // ---------- tracks ----------

    /// Every track, as stored. Peaks are not loaded: they stay on disk until a track plays.
    pub fn tracks(&self) -> Result<Vec<Track>> {
        let mut st = self.db.prepare_cached(
            "SELECT id, path, mtime, size, title, artist, album, album_artist, number, disc, year, duration, codec, bits, rate FROM tracks",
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

    /// Writes new and changed tracks and drops removed ones, in one transaction. A changed file
    /// loses its stored peaks, so they are measured again.
    pub fn apply(&mut self, upsert: &[Track], removed: &[i64]) -> Result<()> {
        let tx = self.db.transaction()?;
        {
            let mut up = tx.prepare_cached(
                "INSERT INTO tracks (path, mtime, size, title, artist, album, album_artist, number, disc, year, duration, codec, bits, rate, peaks)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, NULL)
                 ON CONFLICT(path) DO UPDATE SET mtime = ?2, size = ?3, title = ?4, artist = ?5, album = ?6, album_artist = ?7,
                   number = ?8, disc = ?9, year = ?10, duration = ?11, codec = ?12, bits = ?13, rate = ?14, peaks = NULL",
            )?;
            for t in upsert {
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
                    t.rate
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

    // ---------- likes and plays ----------

    pub fn liked(&self) -> Result<Vec<PathBuf>> {
        let mut st = self.db.prepare("SELECT path FROM liked ORDER BY at")?;
        let rows = st.query_map([], |r| Ok(PathBuf::from(r.get::<_, String>(0)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_liked(&self, path: &Path, liked: bool) -> Result<()> {
        if liked {
            self.db.execute("INSERT OR REPLACE INTO liked (path, at) VALUES (?1, ?2)", params![path_str(path), now()])?;
        } else {
            self.db.execute("DELETE FROM liked WHERE path = ?1", [path_str(path)])?;
        }
        Ok(())
    }

    pub fn add_play(&self, path: &Path) -> Result<()> {
        self.db.execute(
            "INSERT INTO plays (path, count, last) VALUES (?1, 1, ?2) ON CONFLICT(path) DO UPDATE SET count = count + 1, last = ?2",
            params![path_str(path), now()],
        )?;
        Ok(())
    }

    pub fn plays(&self) -> Result<Vec<(PathBuf, u32)>> {
        let mut st = self.db.prepare("SELECT path, count FROM plays")?;
        let rows = st.query_map([], |r| Ok((PathBuf::from(r.get::<_, String>(0)?), r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---------- playlists ----------

    pub fn playlists(&self) -> Result<Vec<Playlist>> {
        let mut st = self.db.prepare("SELECT id, name, items FROM playlists ORDER BY position, id")?;
        let rows = st.query_map([], |r| {
            let items: String = r.get(2)?;
            Ok(Playlist { id: r.get(0)?, name: r.get(1)?, items: items.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect() })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Creates or replaces a playlist; a new one (id 0) gets an id, which is returned.
    pub fn save_playlist(&self, p: &Playlist, position: usize) -> Result<i64> {
        let items: String = p.items.iter().map(|i| path_str(i) + "\n").collect();
        if p.id == 0 {
            self.db.execute("INSERT INTO playlists (name, position, items) VALUES (?1, ?2, ?3)", params![p.name, position as i64, items])?;
            Ok(self.db.last_insert_rowid())
        } else {
            self.db.execute(
                "INSERT INTO playlists (id, name, position, items) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(id) DO UPDATE SET name = ?2, position = ?3, items = ?4",
                params![p.id, p.name, position as i64, items],
            )?;
            Ok(p.id)
        }
    }

    pub fn delete_playlist(&self, id: i64) -> Result<()> {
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
        let pid = s.save_playlist(&Playlist { id: 0, name: "Late drive".into(), items: vec![t.path.to_path_buf()] }, 0).unwrap();
        assert_eq!(s.playlists().unwrap()[0].id, pid);
        s.delete_playlist(pid).unwrap();
        assert!(s.playlists().unwrap().is_empty());
        s.apply(&[], &[id]).unwrap();
        assert!(s.tracks().unwrap().is_empty());
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }
}
