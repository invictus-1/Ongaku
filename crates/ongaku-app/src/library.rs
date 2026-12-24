//! The library in memory: tracks, albums, artists and folders, built on a worker thread from the
//! store, then kept up to date by a rescan that reads tags only for new or changed files.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::{Accessor, ItemKey};
use ongaku_problems::{Detail, Problem, note};

use crate::store::Store;

/// Shared text: an artist's name is stored once however many tracks carry it.
pub type Text = Arc<str>;

#[derive(Clone, Debug, Default)]
pub struct Track {
    #[allow(dead_code)]
    pub id: i64,
    pub path: PathBuf,
    pub mtime: i64,
    /// When the file came to this computer (its creation time), seconds since 1970.
    pub added: i64,
    pub size: u64,
    pub title: Text,
    pub artist: Text,
    pub album: Text,
    pub album_artist: Text,
    pub number: u32,
    pub disc: u32,
    pub year: Option<u32>,
    pub duration: f64,
    pub codec: &'static str,
    pub bits: Option<u8>,
    pub rate: Option<u32>,
    /// Audiobooks keep the narrator here.
    pub composer: Text,
    /// Chapters embedded in the file (audiobooks).
    pub chapters: Vec<crate::chapters::Chapter>,
    pub plays: u32,
    /// When it last counted as a play, seconds since 1970 (0: never).
    pub last: i64,
    pub album_index: usize,
    pub folder_index: usize,
}

impl Track {
    pub fn lossless(&self) -> bool {
        matches!(self.codec, "FLAC" | "ALAC" | "WAV" | "AIFF" | "APE" | "WV")
    }

    /// "24/96" for lossless; lossy files show the codec alone.
    pub fn detail(&self) -> Option<String> {
        if !self.lossless() {
            return None;
        }
        let (b, r) = (self.bits?, self.rate?);
        let khz = r as f32 / 1000.0;
        Some(if khz.fract() == 0.0 { format!("{b}/{}", khz as u32) } else { format!("{b}/{khz:.1}") })
    }

    /// The artist an album files this track under.
    pub fn credited(&self) -> &Text {
        if self.album_artist.is_empty() { &self.artist } else { &self.album_artist }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Album {
    pub title: Text,
    pub artist: Text,
    pub year: Option<u32>,
    /// Indices into `Library::tracks`, in play order.
    pub tracks: Vec<usize>,
    pub duration: f64,
    /// Stable across rescans: the art cache's file name and how views find the album again.
    pub key: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Artist {
    pub name: Text,
    pub albums: Vec<usize>,
    /// Every track they're credited on, by album then track order.
    pub tracks: Vec<usize>,
    pub duration: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Folder {
    pub path: PathBuf,
    pub name: String,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    /// Tracks directly in this folder.
    pub tracks: Vec<usize>,
    /// Tracks anywhere below it.
    pub total: usize,
}

#[derive(Default)]
pub struct Library {
    pub roots: Vec<PathBuf>,
    pub tracks: Vec<Track>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
    pub folders: Vec<Folder>,
    /// One folder per root that holds music.
    pub top: Vec<usize>,
    pub index: Index,
    by_path: HashMap<u64, usize>,
    /// By the path without capitals.
    by_name: HashMap<u64, usize>,
    pub build_ms: f64,
    /// Audiobooks: kept apart from the music above.
    pub books: Vec<Book>,
}

/// What makes a book: folders marked as audiobook folders, albums moved in by hand, and any .m4b.
#[derive(Clone, Debug, Default)]
pub struct BookSpec {
    pub roots: Vec<PathBuf>,
    pub albums: std::collections::HashSet<u64>,
}

#[derive(Clone, Debug)]
pub struct BookFile {
    pub path: PathBuf,
    /// Book seconds where this file starts.
    pub start: f64,
    pub duration: f64,
}

#[derive(Clone, Debug)]
pub struct BookChapter {
    pub title: String,
    /// Book seconds.
    pub start: f64,
    pub duration: f64,
}

/// One audiobook, however many files it has.
#[derive(Clone, Debug)]
pub struct Book {
    /// The progress key: title, author, chapter count and length, so moving or renaming the
    /// folder keeps the listener's place.
    pub id: String,
    /// The album key it was grouped under (for art and for "This is an audiobook").
    pub key: u64,
    pub title: Text,
    pub author: Text,
    pub narrator: Text,
    pub files: Vec<BookFile>,
    pub chapters: Vec<BookChapter>,
    pub duration: f64,
    pub mtime: i64,
    /// Moved in from the music library by hand.
    pub moved: bool,
}

impl Book {
    /// The chapter playing at book second `pos`.
    pub fn chapter_at(&self, pos: f64) -> usize {
        let _unplaced = ongaku_problems::unplaced();
        self.chapters.iter().rposition(|c| c.start <= pos + 0.001).unwrap_or(0)
    }

    /// The file holding book second `pos`, and the seconds into it.
    pub fn file_at(&self, pos: f64) -> (usize, f64) {
        let i = self.files.iter().rposition(|f| f.start <= pos + 0.001).unwrap_or(0);
        (i, (pos - self.files[i].start).clamp(0.0, self.files[i].duration.max(0.0)))
    }

    pub fn cover(&self) -> crate::art::CoverRef<'_> {
        crate::art::CoverRef { key: self.key, file: &self.files[0].path, stamp: self.mtime, title: &self.title }
    }
}

impl Library {
    /// The song at `path`, whatever its capitals: for Windows they make no difference.
    pub fn find(&self, path: &Path) -> Option<usize> {
        let exact = self.by_path.get(&hash_path(path)).copied().filter(|&i| self.tracks[i].path == path);
        exact.or_else(|| {
            let name = folded(path);
            self.by_name.get(&fnv(name.as_bytes())).copied().filter(|&i| folded(&self.tracks[i].path) == name)
        })
    }

    pub fn album_by_key(&self, key: u64) -> Option<usize> {
        self.albums.iter().position(|a| a.key == key)
    }

    pub fn artist_by_name(&self, name: &str) -> Option<usize> {
        self.artists.binary_search_by(|a| sort_name(&a.name).cmp(&sort_name(name)).then_with(|| (*a.name).cmp(name))).ok()
    }

    pub fn folder_by_path(&self, path: &Path) -> Option<usize> {
        self.folders.iter().position(|f| f.path == path)
    }
}

pub enum LibMsg {
    /// A library to show: first what the store held, then again if the rescan changed it.
    Loaded(Box<Library>),
    Progress { done: usize, total: usize },
    /// Songs found again in another place, (from, to). Comes before the library with them in it.
    Moved(Vec<(PathBuf, PathBuf)>),
    /// Part of the stored library is damaged, and this much of it couldn't be read.
    Unread(crate::store::Unread),
    /// The rescan finished; `changed` tracks were new, changed or gone (`added` and `removed`
    /// of them new or gone).
    Scanned { changed: usize, added: usize, removed: usize, ms: u128 },
}

/// A running load: the store, then a rescan of `roots`, then waveform peaks for new tracks.
pub struct Loader {
    pub rx: crossbeam_channel::Receiver<LibMsg>,
    stop: Arc<AtomicBool>,
    scanned: Arc<AtomicBool>,
}

impl Loader {
    /// True once the rescan is done (waveforms may still be being measured).
    pub fn scanned(&self) -> bool {
        self.scanned.load(Ordering::Relaxed)
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn load(roots: Vec<PathBuf>, spec: BookSpec, ctx: egui::Context) -> Loader {
    start(roots, spec, ctx, false, false)
}

/// After the listener removed their last folder: with no folders left, the songs that were in
/// them go too. (`load` with no folders keeps them: an empty list may only mean the settings
/// couldn't be read.)
pub fn load_without_folders(spec: BookSpec, ctx: egui::Context) -> Loader {
    start(Vec::new(), spec, ctx, false, true)
}

/// A rescan while the library is already showing (a watched folder changed): sends a new
/// library only if something changed.
pub fn rescan(roots: Vec<PathBuf>, spec: BookSpec, ctx: egui::Context) -> Loader {
    start(roots, spec, ctx, true, false)
}

fn start(roots: Vec<PathBuf>, spec: BookSpec, ctx: egui::Context, quiet: bool, forget: bool) -> Loader {
    let (tx, rx) = crossbeam_channel::unbounded();
    let stop = Arc::new(AtomicBool::new(false));
    let scanned = Arc::new(AtomicBool::new(false));
    let (stop2, scanned2) = (stop.clone(), scanned.clone());
    std::thread::Builder::new()
        .name("ongaku-library".into())
        .spawn(move || {
            if let Err(e) = run(roots, spec, &tx, &ctx, &stop2, &scanned2, quiet, forget) {
                log::error!("library: {e:#}");
                note(Problem::LibraryRead, Detail::None);
            }
            scanned2.store(true, Ordering::Relaxed);
            ctx.request_repaint();
        })
        .expect("library thread");
    Loader { rx, stop, scanned }
}

#[allow(clippy::too_many_arguments)]
fn run(roots: Vec<PathBuf>, spec: BookSpec, tx: &crossbeam_channel::Sender<LibMsg>, ctx: &egui::Context, stop: &AtomicBool, scanned: &AtomicBool, quiet: bool, forget: bool) -> anyhow::Result<()> {
    // Without its library Ongaku still shows what is in the folders.
    let store = Store::open().or_else(|e| {
        log::error!("library: {e:#}");
        note(Problem::LibraryRead, Detail::None);
        Store::open_at(Path::new(":memory:"))
    })?;
    run_in(store, &crate::store::data_dir(), roots, spec, tx, ctx, stop, scanned, quiet, forget)
}

#[allow(clippy::too_many_arguments)]
fn run_in(mut store: Store, dir: &Path, roots: Vec<PathBuf>, mut spec: BookSpec, tx: &crossbeam_channel::Sender<LibMsg>, ctx: &egui::Context, stop: &AtomicBool, scanned: &AtomicBool, quiet: bool, forget: bool) -> anyhow::Result<()> {
    // What a damaged part of the library holds is left out, never the rest with it.
    let mut unread = crate::store::Unread::default();
    let mut plays: HashMap<PathBuf, (u32, i64)> = unread.take("play count", "play counts", store.plays_left()).into_iter().map(|(p, n, last)| (p, (n, last))).collect();
    // A quiet rescan has a library showing already, so the stored one isn't needed.
    let stored = if quiet { Vec::new() } else { unread.take("song", "songs", store.tracks_left()) };
    let had = quiet || !stored.is_empty();
    // Nothing is written to a damaged library before there is a copy of it.
    let mut writable = true;
    let intact = !unread.any();
    if !intact {
        unread.kept = store.keep_copy(dir);
        writable = unread.kept.is_some();
        if !quiet {
            let _ = tx.send(LibMsg::Unread(unread));
        }
    }
    // A self-test can add invented songs on top of the scan, to time a big library.
    let fake = fake_count();
    // Book files get no waveform: a twelve-hour book would take minutes to measure.
    let mut book_files: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    let mut with_fake = |mut roots: Vec<PathBuf>, mut tracks: Vec<Track>, plays: &HashMap<PathBuf, (u32, i64)>, spec: &BookSpec| {
        if fake > 0 {
            roots.push(PathBuf::from(FAKE_ROOT));
            tracks.extend(synthetic(fake));
        }
        let lib = build(roots, tracks, plays, spec);
        book_files = lib.books.iter().flat_map(|b| b.files.iter().map(|f| f.path.clone())).collect();
        lib
    };
    if had && !quiet {
        let _ = tx.send(LibMsg::Loaded(Box::new(with_fake(roots.clone(), stored, &plays, &spec))));
        ctx.request_repaint();
    }

    // The day's backup first: looking through the folders can take long (a drive waking up, a big
    // library on a network), or never end while Ongaku is open.
    if had {
        store.daily_backup(dir);
    }

    // Rescan: stat every file, read tags only where the size or time changed.
    let t0 = Instant::now();
    let seen = store.seen()?;
    let mut files: Vec<Seen> = Vec::new();
    // Folders that didn't answer (a drive waking up, a network share dropping out).
    let mut silent: Vec<PathBuf> = Vec::new();
    let mut all_roots: Vec<PathBuf> = Vec::new();
    for r in roots.iter().chain(&spec.roots) {
        // The same folder in other capitals is read once.
        if !all_roots.iter().any(|m| within(r, m)) {
            all_roots.push(r.clone());
        }
    }
    for r in all_roots.iter().take_while(|_| !stop.load(Ordering::Relaxed)) {
        walk(r, &mut files, &mut silent);
    }
    // A song the library has under other capitals is that song, and keeps the name it has there.
    let mut names: HashMap<String, &PathBuf> = HashMap::new();
    if files.iter().any(|f| !seen.contains_key(&f.path)) {
        names.extend(seen.keys().map(|p| (folded(p), p)));
    }
    for f in files.iter_mut().filter(|f| !seen.contains_key(&f.path)) {
        if let Some(p) = names.get(&folded(&f.path)) {
            f.path = (*p).clone();
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files.dedup_by(|a, b| a.path == b.path);
    let todo: Vec<&Seen> = files.iter().filter(|f| seen.get(&f.path).is_none_or(|x| x.mtime != f.mtime || x.size != f.size)).collect();
    // Gone: stored tracks not found, unless their folder couldn't be read (an unplugged drive
    // keeps its music).
    let found: std::collections::HashSet<&Path> = files.iter().map(|f| f.path.as_path()).collect();
    // An earlier version could store a song twice, by its capitals: neither row is touched here.
    let found_names: std::collections::HashSet<String> = if seen.keys().all(|p| found.contains(p.as_path())) { Default::default() } else { files.iter().map(|f| folded(&f.path)).collect() };
    let in_silent = |p: &Path| silent.iter().any(|u| within(p, u));
    // Songs outside every folder go (a folder was removed), but never all of them because the
    // folder list came up empty, unless the listener removed the last folder themselves.
    let outside_goes = forget || !all_roots.is_empty();
    let removed: Vec<i64> = seen
        .iter()
        .filter(|(p, _)| !found.contains(p.as_path()) && !found_names.contains(&folded(p)) && if all_roots.iter().any(|r| within(p, r)) { !in_silent(p) } else { outside_goes })
        .map(|(_, s)| s.id)
        .collect();
    let total = todo.len();
    let done = std::sync::atomic::AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
    let mut read: Vec<Track> = Vec::with_capacity(total);
    if total > 0 {
        let chunk = total.div_ceil(workers).max(1);
        std::thread::scope(|s| {
            let handles: Vec<_> = todo
                .chunks(chunk)
                .map(|part| {
                    let (done, seen) = (&done, &seen);
                    s.spawn(move || {
                        part.iter()
                            .take_while(|_| !stop.load(Ordering::Relaxed))
                            .filter_map(|f| {
                                // A tag reader that panics on a broken file costs that one
                                // file its tags, not the rest of the batch.
                                let p = &f.path;
                                let t = match ongaku_problems::caught(|| read_track(p)) {
                                    Ok(Some(t)) => Some((t, f.mtime)),
                                    // It can't be read just now: what is known stays, and a new
                                    // file goes in by name, to be read at the next scan.
                                    Ok(None) => (!seen.contains_key(p)).then(|| (bare_track(p), 0)),
                                    Err(_) => Some((bare_track(p), f.mtime)),
                                };
                                let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                                if n % 64 == 0 {
                                    let _ = tx.send(LibMsg::Progress { done: n, total });
                                    ctx.request_repaint();
                                }
                                t.map(|(t, mtime)| Track { mtime, size: f.size, added: f.added, ..t })
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            for h in handles {
                read.extend(h.join().unwrap_or_default());
            }
        });
    }
    // Another reading has begun, by newer choices: what this one saw is no longer asked for.
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    let changed = read.len() + removed.len();
    let added = read.iter().filter(|t| !seen.contains_key(&t.path)).count();
    // What couldn't be written (a full disk, a damaged part) is shown all the same, and read again
    // the next time.
    let whole = changed == 0
        || writable
            && match store.apply(&read, &removed) {
                Ok(stuck) => stuck == 0,
                Err(e) => {
                    log::error!("library: {e:#}");
                    note(Problem::LibraryRead, Detail::None);
                    false
                }
            };
    let mut disks = crate::moved::Disks::default();
    let mut moved_on = Vec::new();
    // A whole folder that is gone takes no song out by itself, but its songs may be elsewhere now.
    if (changed > 0 || all_roots.iter().any(|r| disks.gone(r)) || store.uncompared()) && whole && intact {
        let here: Vec<crate::moved::Here> = files.iter().map(|f| crate::moved::Here { path: &f.path, mtime: f.mtime, size: f.size, new: !seen.contains_key(&f.path) }).collect();
        let removed: std::collections::HashSet<i64> = removed.iter().copied().collect();
        let gone: Vec<(PathBuf, u64)> = seen.iter().filter(|(_, s)| removed.contains(&s.id)).map(|(p, s)| (p.clone(), s.size)).collect();
        let progress = |done, total| {
            let _ = tx.send(LibMsg::Progress { done, total });
            ctx.request_repaint();
        };
        let look = crate::moved::Look { files: &here, gone: &gone, roots: &all_roots, silent: &silent, stop, progress: &progress };
        match crate::moved::follow(&mut store, dir, &look, &mut disks, crate::store::now()) {
            Ok(moved) if !moved.is_empty() => {
                plays = store.plays_left()?.rows.into_iter().map(|(p, n, last)| (p, (n, last))).collect();
                let _ = tx.send(LibMsg::Moved(moved.clone()));
                moved_on = moved;
            }
            Ok(_) => {}
            Err(e) => {
                log::warn!("library: moved songs: {e:#}");
                note(Problem::LibraryRead, Detail::None);
            }
        }
    }
    if changed > 0 || !had || !moved_on.is_empty() {
        let mut tracks = store.tracks_left().map(|f| f.rows).unwrap_or_default();
        for key in moved_books(&spec.albums, &tracks, &moved_on) {
            store.set_book_album(key, true);
            spec.albums.insert(key);
        }
        if !whole {
            let gone: std::collections::HashSet<i64> = removed.iter().copied().collect();
            let new: std::collections::HashSet<&Path> = read.iter().map(|t| t.path.as_path()).collect();
            tracks.retain(|t| !gone.contains(&t.id) && !new.contains(t.path.as_path()));
            tracks.append(&mut read);
        }
        let _ = tx.send(LibMsg::Loaded(Box::new(with_fake(roots, tracks, &plays, &spec))));
    }
    let ms = t0.elapsed().as_millis();
    log::info!("library: rescan of {} files, {changed} changed, in {ms} ms", files.len());
    let _ = tx.send(LibMsg::Scanned { changed, added, removed: removed.len(), ms });
    scanned.store(true, Ordering::Relaxed);
    ctx.request_repaint();
    if quiet && changed == 0 && moved_on.is_empty() {
        return Ok(()); // nothing new to measure
    }
    store.daily_backup(dir);
    crate::art::prune(180);

    // Waveform peaks for every track that has none, quietly in the background.
    if !cfg!(test) {
        background_priority();
    }
    // What tells each song from the others, so it is known again elsewhere.
    for (path, mtime, size) in store.unmarked()? {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        if let Some(hash) = crate::moved::mark(&path, size) {
            let disk = path.parent().and_then(|d| disks.of(d)).unwrap_or(0);
            let _ = store.set_marks(&[(&path, mtime, size, &hash, disk)]);
        }
    }
    // A library copied to a new disk that got the old one's letter. Asking for every folder takes
    // seconds, so only those are asked whose songs aren't on the disk of the library's folder.
    let on = store.volumes()?;
    let tops: Vec<(&PathBuf, i64)> = all_roots.iter().filter_map(|r| Some((r, disks.of(r)?))).collect();
    let other: Vec<(&Path, i64)> = files
        .iter()
        .filter_map(|f| {
            let v = *on.get(&f.path)?;
            if tops.iter().any(|(r, d)| *d == v && within(&f.path, r)) {
                return None;
            }
            disks.of(f.path.parent()?).filter(|d| *d != 0 && *d != v).map(|d| (f.path.as_path(), d))
        })
        .collect();
    if !other.is_empty() {
        let _ = store.set_volumes(&other);
    }
    for path in store.missing_peaks()? {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if book_files.contains(&path) {
            continue;
        }
        // Offline or in use: another time.
        if std::fs::File::open(&path).is_err() {
            continue;
        }
        if let Some(p) = crate::viz::peaks(&path) {
            let _ = store.set_peaks(&path, &crate::viz::quantize(&p));
        } else {
            // Unreadable: store an empty set so it isn't tried on every start.
            let _ = store.set_peaks(&path, &[]);
        }
    }
    Ok(())
}

/// Lowers this thread's CPU and disk priority (Windows background mode).
fn background_priority() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
}

/// A song file as the walk finds it.
struct Seen {
    path: PathBuf,
    mtime: i64,
    size: u64,
    /// Its creation time.
    added: i64,
}

impl Seen {
    fn new(path: PathBuf, m: &std::fs::Metadata) -> Self {
        let secs = |t: std::io::Result<std::time::SystemTime>| t.ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
        Self { path, mtime: secs(m.modified()), size: m.len(), added: secs(m.created()) }
    }
}

/// Every song under `root` (which may be a single song). Folders that can't be read go to `unread`.
fn walk(root: &Path, out: &mut Vec<Seen>, unread: &mut Vec<PathBuf>) {
    if ongaku_engine::is_audio(root) && !root.is_dir() {
        match std::fs::metadata(root) {
            Ok(m) => out.push(Seen::new(root.to_path_buf(), &m)),
            // Gone only if its folder is there without it.
            Err(_) if root.parent().is_some_and(Path::is_dir) => {}
            Err(_) => unread.push(root.to_path_buf()),
        }
        return;
    }
    // A list, not recursion: an archive can hold a tree deep enough to run out of stack.
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            unread.push(dir);
            continue;
        };
        for e in rd {
            let Ok(e) = e else {
                unread.push(dir.clone());
                break;
            };
            let p = e.path();
            let Ok(ft) = e.file_type() else {
                unread.push(p);
                continue;
            };
            if ft.is_dir() {
                dirs.push(p);
            } else if ongaku_engine::is_audio(&p) {
                match e.metadata() {
                    Ok(m) => out.push(Seen::new(p, &m)),
                    Err(_) => unread.push(p),
                }
            }
        }
    }
}

fn stem(p: &Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

pub fn codec_name(ext_or_name: &str) -> &'static str {
    match ext_or_name.to_ascii_lowercase().as_str() {
        "flac" => "FLAC",
        "mp3" => "MP3",
        "m4a" | "m4b" | "mp4" | "aac" => "AAC",
        "alac" => "ALAC",
        "wav" => "WAV",
        "aif" | "aiff" => "AIFF",
        "ogg" | "oga" => "OGG",
        "opus" => "OPUS",
        "ape" => "APE",
        "wv" => "WV",
        _ => "AUDIO",
    }
}

/// A song known only by its name and folder.
fn bare_track(path: &Path) -> Track {
    let folder = path.parent().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    Track { path: path.to_path_buf(), title: stem(path).into(), album: folder.into(), disc: 1, ..Default::default() }
}

/// A file's tags; a file whose tags make no sense by its name. None if it can't be read now.
fn read_track(path: &Path) -> Option<Track> {
    let mut t = bare_track(path);
    t.codec = codec_name(path.extension().and_then(|e| e.to_str()).unwrap_or(""));
    let f = match lofty::read_from_path(path) {
        Ok(f) => f,
        Err(e) => {
            let passing = matches!(e.kind(), lofty::error::ErrorKind::Io(e) if !matches!(e.kind(), std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::InvalidData | std::io::ErrorKind::InvalidInput));
            return (!passing && std::fs::File::open(path).is_ok()).then_some(t);
        }
    };
    let props = f.properties();
    t.duration = props.duration().as_secs_f64();
    t.bits = props.bit_depth();
    t.rate = props.sample_rate();
    if t.codec == "AAC" && matches!(f.file_type(), lofty::file::FileType::Mp4) && t.bits.is_some() {
        // MP4 with a bit depth is Apple Lossless.
        t.codec = "ALAC";
    }
    if let Some(tag) = f.primary_tag().or_else(|| f.first_tag()) {
        if let Some(v) = tag.title() {
            t.title = v.trim().into();
        }
        if let Some(v) = tag.artist() {
            t.artist = v.trim().into();
        }
        if let Some(v) = tag.album() {
            t.album = v.trim().into();
        }
        t.album_artist = tag.get_string(&ItemKey::AlbumArtist).map(str::trim).unwrap_or_default().into();
        t.number = tag.track().unwrap_or(0);
        t.disc = tag.disk().unwrap_or(1);
        t.year = tag.year();
        t.composer = tag.get_string(&ItemKey::Composer).map(str::trim).unwrap_or_default().into();
    }
    t.chapters = crate::chapters::read(path);
    Some(t)
}

// ---------- building ----------

/// Names sort without a leading "The", case-insensitively.
pub fn sort_name(s: &str) -> String {
    let l = s.to_lowercase();
    l.strip_prefix("the ").map(str::to_string).unwrap_or(l)
}

/// A path without its capitals, to compare.
fn folded(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

/// Whether `p` is `root` or somewhere in it, whatever the capitals.
pub fn within(p: &Path, root: &Path) -> bool {
    p.starts_with(root) || {
        let (mut a, mut b) = (p.components(), root.components());
        b.all(|r| a.next().is_some_and(|c| c == r || c.as_os_str().to_string_lossy().to_lowercase() == r.as_os_str().to_string_lossy().to_lowercase()))
    }
}

fn hash_path(p: &Path) -> u64 {
    fnv(p.as_os_str().as_encoded_bytes())
}

pub fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

struct Interner(HashMap<Text, ()>);

impl Interner {
    fn get(&mut self, s: &Text) -> Text {
        if let Some((k, _)) = self.0.get_key_value(s) {
            return k.clone();
        }
        self.0.insert(s.clone(), ());
        s.clone()
    }
}

/// Where invented songs live: a drive letter nothing is mounted on.
pub(crate) const FAKE_ROOT: &str = r"Q:\Invented library";

/// `ONGAKU_FAKE=<n>` with `ONGAKU_SELFTEST`: how many invented songs to add.
fn fake_count() -> usize {
    if std::env::var_os("ONGAKU_SELFTEST").is_none() {
        return 0;
    }
    std::env::var("ONGAKU_FAKE").ok().and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// `n` invented songs: about 12 to an album, 4 albums to an artist, names from a small word list
/// (some in Japanese), for timing builds, search and lists at a size nobody's demo folder has.
pub fn synthetic(n: usize) -> Vec<Track> {
    const A: [&str; 24] = [
        "Paper", "Velvet", "Hollow", "Silver", "Quiet", "Neon", "Amber", "Northern", "Glass", "Low", "Static", "Golden", "Midnight", "Coral", "Iron",
        "Paper", "Salt", "Winter", "Electric", "Distant", "夜の", "青い", "静かな", "遠い",
    ];
    const B: [&str; 24] = [
        "Lanterns", "Harbour", "Orbit", "Engines", "Gardens", "Signals", "Rivers", "Tides", "Lights", "Machines", "Ghosts", "Weather", "Static",
        "Satellites", "Foxes", "Rooms", "Trains", "Waves", "Mirrors", "Hours", "海", "月", "電車", "部屋",
    ];
    const C: [&str; 16] = ["of", "in", "under", "after", "before", "for", "on", "with", "beyond", "and", "from", "at", "the", "my", "your", "no"];
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut rnd = move |m: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % m as u64) as usize
    };
    let mut out = Vec::with_capacity(n);
    let (mut artist, mut album, mut year): (Text, Text, u32) = ("".into(), "".into(), 2000);
    for i in 0..n {
        let (album_no, number) = (i / 12, (i % 12) as u32 + 1);
        if i % 48 == 0 {
            artist = format!("{} {}", A[rnd(A.len())], B[rnd(B.len())]).into();
        }
        if number == 1 {
            album = format!("{} {} {} #{album_no}", B[rnd(B.len())], C[rnd(C.len())], B[rnd(B.len())]).into();
            year = 1970 + rnd(57) as u32;
        }
        let title = match rnd(3) {
            0 => format!("{} {}", A[rnd(A.len())], B[rnd(B.len())]),
            1 => format!("{} {} {}", B[rnd(B.len())], C[rnd(C.len())], B[rnd(B.len())]),
            _ => format!("{} {} {} {}", A[rnd(A.len())], B[rnd(B.len())], C[rnd(C.len())], B[rnd(B.len())]),
        };
        let lossless = rnd(3) > 0;
        out.push(Track {
            path: PathBuf::from(format!(r"{FAKE_ROOT}\{artist}\{album}\{number:02} {title}.{}", if lossless { "flac" } else { "mp3" })),
            title: title.into(),
            artist: artist.clone(),
            album: album.clone(),
            album_artist: "".into(),
            number,
            disc: 1,
            year: Some(year),
            duration: 120.0 + rnd(300) as f64,
            codec: if lossless { "FLAC" } else { "MP3" },
            bits: lossless.then_some(if rnd(2) == 0 { 16 } else { 24 }),
            rate: Some(if lossless && rnd(2) == 0 { 96_000 } else { 44_100 }),
            ..Default::default()
        });
    }
    out
}

/// Albums: by album artist and title; without an album artist, by folder and title, so
/// "feat." credits don't split an album.
fn group(t: &Track, path: &Path) -> (String, String, String) {
    if t.album_artist.is_empty() {
        (String::new(), path.parent().map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default(), t.album.to_lowercase())
    } else {
        (sort_name(&t.album_artist), String::new(), t.album.to_lowercase())
    }
}

fn group_key(k: &(String, String, String)) -> u64 {
    fnv(format!("{}\0{}\0{}", k.0, k.1, k.2).as_bytes())
}

/// Albums the listener made audiobooks that were moved, and are known by their folder: their new keys.
fn moved_books(albums: &std::collections::HashSet<u64>, tracks: &[Track], moved: &[(PathBuf, PathBuf)]) -> Vec<u64> {
    if albums.is_empty() || moved.is_empty() {
        return Vec::new();
    }
    let from: HashMap<&Path, &Path> = moved.iter().map(|(a, b)| (b.as_path(), a.as_path())).collect();
    let mut keys: Vec<u64> = tracks.iter().filter_map(|t| albums.contains(&group_key(&group(t, from.get(t.path.as_path())?))).then(|| group_key(&group(t, &t.path)))).filter(|k| !albums.contains(k)).collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

pub fn build(roots: Vec<PathBuf>, mut tracks: Vec<Track>, plays: &HashMap<PathBuf, (u32, i64)>, spec: &BookSpec) -> Library {
    let t0 = Instant::now();
    let mut names = Interner(HashMap::new());
    for t in &mut tracks {
        t.artist = names.get(&t.artist);
        t.album = names.get(&t.album);
        t.album_artist = names.get(&t.album_artist);
        (t.plays, t.last) = plays.get(&t.path).copied().unwrap_or((0, 0));
    }
    // Group by key in one pass, then order each album's songs: sorting 100k string keys costs
    // a quarter of a second; hashing them costs a few milliseconds.
    let mut by_key: HashMap<(String, String, String), usize> = HashMap::new();
    let mut groups: Vec<(u64, Vec<usize>)> = Vec::new();
    for (i, t) in tracks.iter().enumerate() {
        let k = group(t, &t.path);
        let g = match by_key.get(&k) {
            Some(&g) => g,
            None => {
                groups.push((group_key(&k), Vec::new()));
                by_key.insert(k, groups.len() - 1);
                groups.len() - 1
            }
        };
        groups[g].1.push(i);
    }
    drop(by_key);
    let mut albums: Vec<Album> = Vec::with_capacity(groups.len());
    let mut books: Vec<Book> = Vec::new();
    let in_book_root = |p: &Path| spec.roots.iter().any(|r| within(p, r)) || p.extension().is_some_and(|e| e.eq_ignore_ascii_case("m4b"));
    for (key, mut members) in groups {
        members.sort_by(|&a, &b| (tracks[a].disc, tracks[a].number).cmp(&(tracks[b].disc, tracks[b].number)).then_with(|| tracks[a].path.cmp(&tracks[b].path)));
        let moved = spec.albums.contains(&key);
        if moved || members.iter().any(|&i| in_book_root(&tracks[i].path)) {
            books.push(make_book(key, &members, &tracks, moved));
            continue;
        }
        let first = &tracks[members[0]];
        let mut al = Album { title: first.album.clone(), artist: first.credited().clone(), year: first.year, key, ..Default::default() };
        for &i in &members {
            let t = &tracks[i];
            al.duration += t.duration;
            if al.year.is_none() {
                al.year = t.year;
            }
            if t.album_artist.is_empty() && *al.artist != *t.artist && !al.artist.is_empty() {
                al.artist = names.get(&Text::from("Various artists"));
            }
        }
        al.tracks = members;
        albums.push(al);
    }
    // Albums by artist then title (so an artist's albums sit together), and songs in album order.
    let mut aorder: Vec<usize> = (0..albums.len()).collect();
    aorder.sort_by_cached_key(|&a| (sort_name(&albums[a].artist), albums[a].year.unwrap_or(0), albums[a].title.to_lowercase(), albums[a].key));
    let mut song_order: Vec<usize> = Vec::with_capacity(tracks.len());
    let mut new_albums: Vec<Album> = Vec::with_capacity(albums.len());
    for (na, &oa) in aorder.iter().enumerate() {
        let mut al = std::mem::take(&mut albums[oa]);
        for t in &mut al.tracks {
            song_order.push(*t);
            tracks[*t].album_index = na;
            *t = song_order.len() - 1;
        }
        new_albums.push(al);
    }
    let mut slots: Vec<Option<Track>> = tracks.into_iter().map(Some).collect();
    let mut tracks: Vec<Track> = song_order.iter().map(|&o| slots[o].take().unwrap()).collect();
    let albums = new_albums;

    // Artists: album artists and track artists alike.
    let mut by_artist: HashMap<Text, usize> = HashMap::new();
    let mut artists: Vec<Artist> = Vec::new();
    let mut artist_of = |name: &Text, artists: &mut Vec<Artist>| -> Option<usize> {
        if name.is_empty() || &**name == "Various artists" {
            return None;
        }
        Some(*by_artist.entry(name.clone()).or_insert_with(|| {
            artists.push(Artist { name: name.clone(), ..Default::default() });
            artists.len() - 1
        }))
    };
    for (ai, al) in albums.iter().enumerate() {
        if let Some(a) = artist_of(&al.artist, &mut artists) {
            artists[a].albums.push(ai);
        }
        for &ti in &al.tracks {
            let t = &tracks[ti];
            let mut credit = |name: &Text, artists: &mut Vec<Artist>| {
                if let Some(a) = artist_of(name, artists)
                    && artists[a].tracks.last() != Some(&ti)
                {
                    artists[a].tracks.push(ti);
                    artists[a].duration += t.duration;
                }
            };
            credit(&t.album_artist.clone(), &mut artists);
            credit(&t.artist.clone(), &mut artists);
            if let Some(a) = artist_of(&t.artist, &mut artists)
                && artists[a].albums.last() != Some(&ai)
                && al.artist != t.artist
            {
                // Appears on someone else's album: show it among theirs.
                artists[a].albums.push(ai);
            }
        }
    }
    artists.sort_by(|a, b| sort_name(&a.name).cmp(&sort_name(&b.name)).then_with(|| a.name.cmp(&b.name)));

    // Folders: every directory between a root and its music.
    let mut folders: Vec<Folder> = Vec::new();
    let mut by_dir: HashMap<PathBuf, usize> = HashMap::new();
    let mut top = Vec::new();
    let mut last: Option<(std::ffi::OsString, usize)> = None;
    for ti in 0..tracks.len() {
        let parent_dir = tracks[ti].path.parent().unwrap_or(Path::new(""));
        // Songs come album by album, so most share the previous song's folder.
        if let Some((d, f)) = &last
            && d.as_os_str() == parent_dir.as_os_str()
        {
            folders[*f].tracks.push(ti);
            tracks[ti].folder_index = *f;
            continue;
        }
        let dir = parent_dir.to_path_buf();
        let f = match by_dir.get(&dir) {
            Some(&f) => f,
            None => {
                let root = roots.iter().filter(|r| within(&dir, r)).max_by_key(|r| r.as_os_str().len()).cloned().unwrap_or_else(|| dir.clone());
                let mut chain = vec![dir.clone()];
                let mut d = dir.clone();
                while d != root {
                    match d.parent() {
                        Some(p) if within(p, &root) => {
                            d = p.to_path_buf();
                            chain.push(d.clone());
                        }
                        _ => break,
                    }
                }
                let mut parent: Option<usize> = None;
                for p in chain.iter().rev() {
                    let id = match by_dir.get(p) {
                        Some(&i) => i,
                        None => {
                            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string());
                            folders.push(Folder { path: p.clone(), name, parent, ..Default::default() });
                            let i = folders.len() - 1;
                            by_dir.insert(p.clone(), i);
                            match parent {
                                Some(pi) => folders[pi].children.push(i),
                                None => top.push(i),
                            }
                            i
                        }
                    };
                    parent = Some(id);
                }
                by_dir[&dir]
            }
        };
        folders[f].tracks.push(ti);
        tracks[ti].folder_index = f;
        last = Some((dir.into_os_string(), f));
    }
    // A folder is always made after its parent, so one backward pass adds every total up.
    for i in (0..folders.len()).rev() {
        folders[i].total += folders[i].tracks.len();
        if let Some(p) = folders[i].parent {
            folders[p].total += folders[i].total;
        }
    }
    let names_of: Vec<String> = folders.iter().map(|f| f.name.to_lowercase()).collect();
    for f in &mut folders {
        f.children.sort_by(|&a, &b| names_of[a].cmp(&names_of[b]));
    }

    let by_path = tracks.iter().enumerate().map(|(i, t)| (hash_path(&t.path), i)).collect();
    let by_name = tracks.iter().enumerate().rev().map(|(i, t)| (fnv(folded(&t.path).as_bytes()), i)).collect();
    let index = Index::new(&tracks, &albums, &artists);
    books.sort_by_cached_key(|b| (sort_name(&b.title), b.id.clone()));
    Library { roots, tracks, albums, artists, folders, top, index, by_path, by_name, build_ms: t0.elapsed().as_secs_f64() * 1000.0, books }
}

/// One book from an album group: its files in order, and chapters from the files' own chapter
/// lists or, without them, one chapter per file.
fn make_book(key: u64, members: &[usize], tracks: &[Track], moved: bool) -> Book {
    let _unplaced = ongaku_problems::unplaced();
    let first = &tracks[members[0]];
    let title: Text = if first.album.is_empty() { first.title.clone() } else { first.album.clone() };
    let author = first.credited().clone();
    let mut files = Vec::with_capacity(members.len());
    let mut chapters: Vec<BookChapter> = Vec::new();
    let mut start = 0.0;
    for &i in members {
        let t = &tracks[i];
        files.push(BookFile { path: t.path.clone(), start, duration: t.duration });
        let own: Vec<&crate::chapters::Chapter> = t.chapters.iter().filter(|c| c.start < t.duration).collect();
        if own.is_empty() {
            let name = if members.len() == 1 { title.to_string() } else if t.title.is_empty() { stem(&t.path) } else { t.title.to_string() };
            chapters.push(BookChapter { title: name, start, duration: t.duration });
        } else {
            for (k, c) in own.iter().enumerate() {
                // Audio before the first marked chapter belongs to it.
                let at = if k == 0 { 0.0 } else { c.start };
                let end = own.get(k + 1).map_or(t.duration, |n| n.start.min(t.duration));
                let name = if c.title.trim().is_empty() { format!("Chapter {}", chapters.len() + 1) } else { c.title.trim().to_string() };
                chapters.push(BookChapter { title: name, start: start + at, duration: (end - at).max(0.0) });
            }
        }
        start += t.duration;
    }
    // Lengths are rounded to 5 s: tag readers disagree by a fraction of a second.
    let id_src = format!("{}\0{}\0{}\0{}", title.to_lowercase(), author.to_lowercase(), chapters.len(), (start / 5.0).round() as u64);
    Book {
        id: format!("{:016x}", fnv(id_src.as_bytes())),
        key,
        title,
        author,
        narrator: first.composer.clone(),
        files,
        chapters,
        duration: start,
        mtime: first.mtime,
        moved,
    }
}

// ---------- search ----------

/// Lowercase, without accents, full-width letters as ASCII and katakana as hiragana, so "cafe"
/// finds "Café", "ＡＢＣ" finds "abc" and "よる" finds "ヨル".
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let c = match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{30A1}'..='\u{30F6}' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
            _ => c,
        };
        for l in c.to_lowercase() {
            out.push(match l {
                'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' => 'a',
                'ç' | 'č' | 'ć' => 'c',
                'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' => 'e',
                'ì' | 'í' | 'î' | 'ï' | 'ī' => 'i',
                'ñ' | 'ń' => 'n',
                'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' => 'o',
                'ù' | 'ú' | 'û' | 'ü' | 'ū' => 'u',
                'ý' | 'ÿ' => 'y',
                'š' | 'ś' => 's',
                'ž' | 'ź' | 'ż' => 'z',
                'ł' => 'l',
                _ => l,
            });
        }
    }
    out
}

/// One folded string per kind, records separated by newlines: a search is a few memchr passes.
#[derive(Default)]
pub struct Index {
    songs: Field,
    albums: Field,
    artists: Field,
}

#[derive(Default)]
struct Field {
    hay: String,
    starts: Vec<u32>,
}

impl Field {
    fn push(&mut self, parts: &[&str]) {
        self.starts.push(self.hay.len() as u32);
        for (i, p) in parts.iter().enumerate() {
            if i > 0 {
                self.hay.push('\u{1}');
            }
            self.hay.push_str(&fold(p).replace(['\n', '\u{1}'], " "));
        }
        self.hay.push('\n');
    }

    /// Records containing every term, in record order.
    fn find(&self, terms: &[String]) -> Vec<usize> {
        let n = self.starts.len();
        if terms.is_empty() || n == 0 {
            return Vec::new();
        }
        let mut marks = vec![0u8; n];
        for (k, term) in terms.iter().enumerate() {
            let finder = memchr::memmem::Finder::new(term.as_bytes());
            let mut rec = 0usize;
            for pos in finder.find_iter(self.hay.as_bytes()) {
                // Positions rise, so walk the record starts forward.
                while rec + 1 < n && self.starts[rec + 1] as usize <= pos {
                    rec += 1;
                }
                if marks[rec] as usize == k {
                    marks[rec] += 1;
                }
            }
        }
        let want = terms.len().min(255) as u8;
        (0..n).filter(|&i| marks[i] == want).collect()
    }

    fn record(&self, i: usize) -> &str {
        let a = self.starts[i] as usize;
        let b = self.starts.get(i + 1).map_or(self.hay.len(), |&s| s as usize);
        &self.hay[a..b]
    }
}

#[derive(Default, Clone)]
pub struct Hits {
    pub songs: Vec<usize>,
    pub albums: Vec<usize>,
    pub artists: Vec<usize>,
    pub ms: f64,
}

impl Index {
    #[cfg(test)]
    fn bytes(&self) -> usize {
        [&self.songs, &self.albums, &self.artists].iter().map(|f| f.hay.capacity() + f.starts.capacity() * 4).sum()
    }

    fn new(tracks: &[Track], albums: &[Album], artists: &[Artist]) -> Self {
        let mut ix = Index::default();
        for t in tracks {
            ix.songs.push(&[&t.title, &t.artist, &t.album]);
        }
        for a in albums {
            ix.albums.push(&[&a.title, &a.artist]);
        }
        for a in artists {
            ix.artists.push(&[&a.name]);
        }
        ix
    }

    /// Every term must appear. Songs whose title starts with the query come first, then titles
    /// that contain it, then the rest, each in library order.
    pub fn search(&self, query: &str) -> Hits {
        let t0 = Instant::now();
        let q = fold(query.trim());
        let terms: Vec<String> = q.split_whitespace().map(str::to_string).collect();
        let mut songs = self.songs.find(&terms);
        if songs.len() <= 20_000 && !q.is_empty() {
            songs.sort_by_cached_key(|&i| {
                let title = self.songs.record(i).split('\u{1}').next().unwrap_or("");
                if title.starts_with(&q) {
                    0
                } else if title.contains(&q) {
                    1
                } else {
                    2
                }
            });
        }
        let mut artists = self.artists.find(&terms);
        artists.sort_by_key(|&i| !self.artists.record(i).starts_with(&q));
        Hits { songs, albums: self.albums.find(&terms), artists, ms: t0.elapsed().as_secs_f64() * 1000.0 }
    }
}

// ---------- art and text helpers ----------

/// Cover art for a file: its embedded picture (front cover first), else an image in its folder.
pub fn cover_bytes(file: &Path) -> Option<Vec<u8>> {
    if let Ok(f) = lofty::read_from_path(file) {
        for tag in f.tags() {
            let pics = tag.pictures();
            let front = pics.iter().find(|p| p.pic_type() == lofty::picture::PictureType::CoverFront).or_else(|| pics.first());
            if let Some(p) = front {
                return Some(p.data().to_vec());
            }
        }
    }
    let dir = file.parent()?;
    for name in ["cover.jpg", "cover.png", "folder.jpg", "folder.png", "front.jpg", "front.png", "Cover.jpg", "Folder.jpg", "AlbumArt.jpg"] {
        let f = dir.join(name);
        if std::fs::metadata(&f).is_ok_and(|m| m.len() <= 64 << 20)
            && let Ok(b) = std::fs::read(&f)
        {
            return Some(b);
        }
    }
    None
}

pub fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

pub fn minutes(secs: f64) -> String {
    let m = (secs / 60.0).round() as u64;
    if m >= 60 { format!("{} hr {} min", m / 60, m % 60) } else { format!("{m} min") }
}

/// "1 song", "12 songs".
pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", grouped(n), if n == 1 { one } else { many })
}

/// 100021 as "100,021".
pub fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn track(path: &str, title: &str, artist: &str, album: &str, album_artist: &str, n: u32) -> Track {
        Track { path: PathBuf::from(path), title: title.into(), artist: artist.into(), album: album.into(), album_artist: album_artist.into(), number: n, disc: 1, duration: 100.0, codec: "FLAC", ..Default::default() }
    }

    fn lib() -> Library {
        let tracks = vec![
            track(r"C:\m\Kurose\Lanterns\2.flac", "Tidewater", "Hana Kurose", "Paper Lanterns", "", 2),
            track(r"C:\m\Kurose\Lanterns\1.flac", "Lanterns on the Water", "Hana Kurose", "Paper Lanterns", "", 1),
            track(r"C:\m\Mix\1.flac", "Night Bus", "Ollie Vance", "Late Drive", "Various artists", 1),
            track(r"C:\m\Mix\2.flac", "Café Neon", "Mira Sol feat. Hana Kurose", "Late Drive", "Various artists", 2),
            track(r"C:\m\夜\1.flac", "ヨルの音", "Ame", "夜の音", "", 1),
        ];
        build(vec![PathBuf::from(r"C:\m")], tracks, &HashMap::new(), &BookSpec::default())
    }

    #[test]
    fn books_are_kept_apart_with_their_chapters() {
        use crate::chapters::Chapter;
        let mut tracks = vec![
            track(r"C:\m\Kurose\Lanterns\1.flac", "Lanterns on the Water", "Hana Kurose", "Paper Lanterns", "", 1),
            // A folder book: one chapter per file.
            track(r"C:\Books\Arden\Rain\02.mp3", "The First Storm", "Tomas Arden", "A Short History of Rain", "", 2),
            track(r"C:\Books\Arden\Rain\01.mp3", "Before the Clouds", "Tomas Arden", "A Short History of Rain", "", 1),
            // An .m4b in the music folder is a book too, with its own chapters.
            track(r"C:\m\Hollis\Daughter.m4b", "The Cartographer's Daughter", "E. M. Hollis", "The Cartographer's Daughter", "", 1),
        ];
        tracks[3].duration = 300.0;
        tracks[3].composer = "June Okafor".into();
        tracks[3].chapters = vec![Chapter { start: 2.0, title: "Coast".into() }, Chapter { start: 120.0, title: "Ink".into() }];
        let spec = BookSpec { roots: vec![PathBuf::from(r"C:\Books")], ..Default::default() };
        let l = build(vec![PathBuf::from(r"C:\m")], tracks, &HashMap::new(), &spec);
        assert_eq!(l.tracks.len(), 1, "books stay out of the music");
        assert_eq!(l.books.len(), 2);
        let rain = l.books.iter().find(|b| &*b.title == "A Short History of Rain").unwrap();
        let names: Vec<&str> = rain.chapters.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(names, ["Before the Clouds", "The First Storm"]);
        assert_eq!((rain.duration, rain.chapters[1].start), (200.0, 100.0));
        assert_eq!(rain.file_at(150.0), (1, 50.0));
        let d = l.books.iter().find(|b| b.title.starts_with("The Cart")).unwrap();
        assert_eq!(&*d.narrator, "June Okafor");
        assert_eq!((d.chapters[0].start, d.chapters[0].duration), (0.0, 120.0), "audio before the first mark is chapter one");
        assert_eq!(d.chapter_at(119.0), 0);
        assert_eq!(d.chapter_at(120.0), 1);
        // The same book found in another folder keeps its id, so its progress follows it.
        let mut moved = d.clone();
        moved.files[0].path = PathBuf::from(r"D:\Elsewhere\x.m4b");
        assert_eq!(moved.id, d.id);
    }

    /// A folder with made-up songs (no sound in them) and a library beside it that has read them.
    fn scanned(name: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("ongaku-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let music = dir.join("Music");
        std::fs::create_dir_all(&music).unwrap();
        for n in 0..300 {
            std::fs::write(music.join(format!("{n:03}.mp3")), b"x").unwrap();
        }
        let (lib, _) = scan_one(&dir, &music, false, false);
        assert_eq!(lib.unwrap().tracks.len(), 300);
        (dir, music)
    }

    /// One reading of `music`: the last library it sent, and everything else it said.
    fn scan_one(dir: &Path, music: &Path, quiet: bool, stop: bool) -> (Option<Library>, Vec<LibMsg>) {
        scan_all(dir, vec![music.to_path_buf()], quiet, stop)
    }

    pub(crate) fn scan_all(dir: &Path, roots: Vec<PathBuf>, quiet: bool, stop: bool) -> (Option<Library>, Vec<LibMsg>) {
        scan(dir, roots, quiet, stop, false)
    }

    pub(crate) fn scan(dir: &Path, roots: Vec<PathBuf>, quiet: bool, stop: bool, forget: bool) -> (Option<Library>, Vec<LibMsg>) {
        read(dir, roots, BookSpec::default(), quiet, stop, forget)
    }

    pub(crate) fn scan_with(dir: &Path, roots: Vec<PathBuf>, spec: BookSpec) -> (Option<Library>, Vec<LibMsg>) {
        read(dir, roots, spec, false, false, false)
    }

    fn read(dir: &Path, roots: Vec<PathBuf>, spec: BookSpec, quiet: bool, stop: bool, forget: bool) -> (Option<Library>, Vec<LibMsg>) {
        let store = Store::open_at(&dir.join("library.db")).unwrap();
        let (tx, rx) = crossbeam_channel::unbounded();
        let done = run_in(store, dir, roots, spec, &tx, &egui::Context::default(), &AtomicBool::new(stop), &AtomicBool::new(false), quiet, forget);
        drop(tx);
        let (mut lib, mut rest) = (None, Vec::new());
        for m in rx {
            match m {
                LibMsg::Loaded(l) => lib = Some(*l),
                m => rest.push(m),
            }
        }
        if let Err(e) = done {
            println!("the reading ended early: {e:#}");
        }
        (lib, rest)
    }

    #[test]
    fn damaged_counts_do_not_hide_the_songs() {
        let (dir, music) = scanned("badcounts");
        let s = Store::open_at(&dir.join("library.db")).unwrap();
        for n in 0..5 {
            s.add_play(&music.join(format!("{n:03}.mp3")));
        }
        drop(s);
        crate::store::damage(&dir.join("library.db"), "plays", 0);
        let (lib, _) = scan_one(&dir, &music, false, false);
        assert_eq!(lib.expect("a library to show").tracks.len(), 300);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn damaged_songs_do_not_hide_the_others() {
        let (dir, music) = scanned("badsongs");
        crate::store::damage(&dir.join("library.db"), "tracks", 2);
        // The files are out of reach (a drive that is off), so only the library knows them.
        std::fs::rename(&music, dir.join("away")).unwrap();
        let (lib, said) = scan_one(&dir, &music, false, false);
        let n = lib.expect("a library to show").tracks.len();
        assert!(n > 100 && n < 300, "{n}");
        let words = said.iter().find_map(|m| if let LibMsg::Unread(u) = m { Some(u.words()) } else { None }).expect("it says so");
        assert!(words.contains(&format!("{} songs couldn't be read", 300 - n)) && words.contains("library.damaged.db"), "{words}");
        std::fs::rename(dir.join("away"), &music).unwrap();
        let (lib, _) = scan_one(&dir, &music, false, false);
        assert_eq!(lib.expect("a library to show").tracks.len(), 300, "the scan finds the others again");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_backup_does_not_wait_for_new_songs() {
        let (dir, music) = scanned("backup");
        let bak = dir.join("library.bak");
        std::fs::remove_file(&bak).unwrap();
        scan_one(&dir, &music, true, false);
        assert!(bak.is_file(), "a quiet look that found nothing new");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Windows takes "Music" and "MUSIC" for one folder: a playlist from another program may write either.
    #[test]
    fn capitals_make_no_second_song() {
        let (dir, music) = scanned("capitals");
        let ids = |dir: &Path| {
            let mut v: Vec<_> = Store::open_at(&dir.join("library.db")).unwrap().tracks().unwrap().into_iter().map(|t| (t.id, t.path, t.added)).collect();
            v.sort();
            v
        };
        let before = ids(&dir);
        let store = Store::open_at(&dir.join("library.db")).unwrap();
        for roots in [vec![dir.join("MUSIC")], vec![music.clone(), dir.join("MUSIC")], vec![dir.join("musiC"), music.join("..").join("Music")]] {
            let roots: Vec<PathBuf> = roots.into_iter().filter(|r| !r.components().any(|c| c == std::path::Component::ParentDir)).collect();
            let (lib, _) = scan_all(&dir, roots, false, false);
            let lib = lib.unwrap();
            assert_eq!(lib.tracks.len(), 300);
            assert_eq!(ids(&dir), before, "no row changed");
            assert_eq!(lib.find(&dir.join("music").join("007.MP3")), lib.find(&music.join("007.mp3")));
            assert!(lib.find(&music.join("007.mp3")).is_some() && lib.find(&music.join("7.mp3")).is_none());
        }
        drop(store);
        assert!(within(&dir.join("MUSIC").join("x"), &music) && !within(&dir.join("Music 2"), &music));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_scan_that_was_stopped_changes_nothing() {
        let (dir, music) = scanned("stopped");
        std::fs::remove_file(music.join("000.mp3")).unwrap();
        scan_one(&dir, &music, false, true);
        assert_eq!(Store::open_at(&dir.join("library.db")).unwrap().tracks().unwrap().len(), 300);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_folder_that_does_not_answer_is_not_an_empty_one() {
        let dir = std::env::temp_dir().join(format!("ongaku-walk-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("a")).unwrap();
        for f in ["a/1.mp3", "2.mp3", "x.txt"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let look = |p: &Path| {
            let (mut out, mut unread) = (Vec::new(), Vec::new());
            walk(p, &mut out, &mut unread);
            (out.len(), unread.len())
        };
        assert_eq!(look(&dir), (2, 0));
        assert_eq!(look(&dir.join("2.mp3")), (1, 0), "a single song");
        assert_eq!(look(&dir.join("gone.mp3")), (0, 0), "a deleted song");
        assert_eq!(look(&dir.join("gone").join("1.mp3")), (0, 1), "its drive is away");
        assert_eq!(look(&dir.join("gone")), (0, 1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn albums_artists_and_folders_group() {
        let l = lib();
        assert_eq!(l.albums.len(), 3);
        let pl = l.albums.iter().find(|a| &*a.title == "Paper Lanterns").unwrap();
        let titles: Vec<&str> = pl.tracks.iter().map(|&i| &*l.tracks[i].title).collect();
        assert_eq!(titles, ["Lanterns on the Water", "Tidewater"]);
        // Songs are in album order, and every album points at its own tracks.
        for (ai, a) in l.albums.iter().enumerate() {
            assert!(a.tracks.iter().all(|&t| l.tracks[t].album_index == ai));
        }
        let kurose = l.artist_by_name("Hana Kurose").unwrap();
        assert_eq!(l.artists[kurose].tracks.len(), 2);
        assert!(l.artists.iter().all(|a| &*a.name != "Various artists"));
        assert_eq!(l.top.len(), 1);
        let root = &l.folders[l.top[0]];
        assert_eq!(root.total, 5);
        assert_eq!(root.children.len(), 3);
        let p = &l.tracks[0].path;
        assert_eq!(l.find(p), Some(0));
    }

    #[test]
    fn search_folds_and_ranks() {
        let l = lib();
        let h = l.index.search("cafe");
        assert_eq!(h.songs.len(), 1);
        assert_eq!(&*l.tracks[h.songs[0]].title, "Café Neon");
        let h = l.index.search("よる");
        assert_eq!(h.songs.len(), 1);
        assert_eq!(h.albums.len(), 0);
        // Every term must match, in any field.
        assert_eq!(l.index.search("kurose tide").songs.len(), 1);
        // Title matches come before artist matches.
        let h = l.index.search("lanterns");
        assert_eq!(&*l.tracks[h.songs[0]].title, "Lanterns on the Water");
        assert_eq!(l.index.search("hana").artists.len(), 2);
        assert_eq!(count(100_021, "song", "songs"), "100,021 songs");
        assert_eq!(grouped(999), "999");
    }

    /// 100,000 songs: store write and read, build, and search. Run with
    /// `cargo test --release -p ongaku-app -- --ignored --nocapture hundred_thousand`.
    #[test]
    #[ignore]
    fn hundred_thousand_songs() {
        let n = 100_000;
        let mem = |what: &str| {
            let (ws, private) = crate::perf::memory();
            println!("100k memory {what}: {:.0} MB ws, {:.0} MB private", crate::perf::mb(ws), crate::perf::mb(private));
        };
        mem("at start");
        let t0 = Instant::now();
        let tracks = synthetic(n);
        let made = t0.elapsed();
        let dir = std::env::temp_dir().join(format!("ongaku-100k-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut store = crate::store::Store::open_at(&dir.join("t.db")).unwrap();
        let t1 = Instant::now();
        store.apply(&tracks, &[]).unwrap();
        let wrote = t1.elapsed();
        let t2 = Instant::now();
        let back = store.tracks().unwrap();
        let read = t2.elapsed();
        assert_eq!(back.len(), n);
        let t3 = Instant::now();
        let seen = store.seen().unwrap();
        let stat = t3.elapsed();
        assert_eq!(seen.len(), n);
        mem("with the invented tracks and the store's copy");
        drop(tracks);
        let l = build(vec![PathBuf::from(FAKE_ROOT)], back, &HashMap::new(), &BookSpec::default());

        drop(seen);
        mem("with only the built library");
        let paths: usize = l.tracks.iter().map(|t| t.path.as_os_str().len()).sum();
        let titles: usize = l.tracks.iter().map(|t| t.title.len()).sum();
        println!("100k: Track is {} bytes, paths {} KB, titles {} KB, index {} KB, folders {}, album track lists {} KB", std::mem::size_of::<Track>(), paths / 1024, titles / 1024, l.index.bytes() / 1024, l.folders.len(), l.albums.iter().map(|a| a.tracks.capacity() * 8).sum::<usize>() / 1024);
        println!(
            "100k: invented in {made:.0?}, stored in {wrote:.0?}, read in {read:.0?}, rescan map in {stat:.0?}, built in {:.0} ms",
            l.build_ms
        );
        println!("100k: {} albums, {} artists, {} folders", l.albums.len(), l.artists.len(), l.folders.len());
        let mut worst = 0.0f64;
        for q in ["a", "la", "paper", "glass weather", "夜", "ハーバー", "zzzz", "silver tides of"] {
            let h = l.index.search(q);
            println!("100k: search {q:?}: {} songs, {} albums, {} artists in {:.2} ms", h.songs.len(), h.albums.len(), h.artists.len(), h.ms);
            worst = worst.max(h.ms);
        }

        let _ = std::fs::remove_dir_all(&dir);
        // One keystroke must not cost a frame.
        assert!(worst < 16.0, "search took {worst:.1} ms");
        assert!(l.build_ms < 1000.0, "build took {:.0} ms", l.build_ms);
    }
}
