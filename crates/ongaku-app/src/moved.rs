//! Songs moved or renamed outside Ongaku keep their likes, playlists and play counts.
//!
//! Every song file gets a mark from its content. When one song is missing and one new file has exactly
//! its mark, it is that song in another place. A song that went before it ever got a mark is known by
//! its name, size and time together. Anything less certain (two that fit, a drive that is away) moves
//! nothing.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::library::within;
use crate::store::{Mark, Store};

/// A move to another drive copies first and deletes after, and may be noticed in parts: a song is
/// "just missing" and "just new" for this many seconds.
const AWHILE: i64 = 600;
/// A whole library takes longer: copied, looked at, and the old folder deleted only then.
const DAY: i64 = 86_400;
const BLOCK: u64 = 16 << 10;
const BLOCKS: u64 = 8;

/// A song file as found by the scan.
pub struct Here<'a> {
    pub path: &'a Path,
    pub mtime: i64,
    pub size: u64,
    /// Not in the library before.
    pub new: bool,
}

/// What tells a file from every other: its size and a hash of eight pieces spread evenly over it (of
/// all of it if it is small). Empty if its pieces are alike (silence). None if it can't be read, or
/// is still being written.
pub fn mark(path: &Path, size: u64) -> Option<String> {
    let mut f = std::fs::File::open(path).ok()?;
    if f.metadata().ok()?.len() != size {
        return None;
    }
    let mut all = Vec::new();
    if size <= BLOCK * BLOCKS {
        f.read_to_end(&mut all).ok()?;
        if all.len() as u64 != size {
            return None;
        }
    } else {
        let mut alike = HashSet::new();
        for i in 0..BLOCKS {
            let mut piece = vec![0; BLOCK as usize];
            f.seek(SeekFrom::Start((size - BLOCK) * i / (BLOCKS - 1))).ok()?;
            f.read_exact(&mut piece).ok()?;
            all.extend_from_slice(&piece);
            if !alike.insert(piece) {
                return Some(String::new());
            }
        }
    }
    if all.is_empty() {
        return Some(String::new());
    }
    crate::net::sha256(&all)
}

/// The number of the disk `dir` is on. 0 if Windows doesn't say.
fn volume(dir: &Path) -> i64 {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{GetVolumeInformationW, GetVolumePathNameW};
    use windows::core::PCWSTR;
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut top = vec![0u16; wide.len().max(260) + 1];
    let mut serial = 0u32;
    let known = unsafe { GetVolumePathNameW(PCWSTR(wide.as_ptr()), &mut top).is_ok() && GetVolumeInformationW(PCWSTR(top.as_ptr()), None, Some(&mut serial), None, None, None).is_ok() };
    if known { serial as i64 } else { 0 }
}

/// Which disk each folder is on, asked once.
#[derive(Default)]
pub struct Disks(HashMap<PathBuf, Option<i64>>);

impl Disks {
    /// The disk a folder is on, or was on if it is gone. None while that can't be said: its drive
    /// isn't there, or it doesn't answer.
    pub fn of(&mut self, dir: &Path) -> Option<i64> {
        if let Some(v) = self.0.get(dir) {
            return *v;
        }
        let v = match std::fs::symlink_metadata(dir) {
            Ok(_) => std::fs::read_dir(dir).is_ok().then(|| volume(dir)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => dir.parent().and_then(|p| self.of(p)),
            Err(_) => None,
        };
        self.0.insert(dir.to_path_buf(), v);
        v
    }

    /// Whether `p` is certainly not there any more, not only out of reach.
    pub fn gone(&mut self, p: &Path) -> bool {
        std::fs::symlink_metadata(p).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) && p.parent().is_some_and(|d| self.of(d).is_some())
    }
}

/// How a reading of the folders went.
pub struct Look<'a> {
    /// All that was found.
    pub files: &'a [Here<'a>],
    /// Songs that just left the library, with their time and size.
    pub gone: &'a [(PathBuf, i64, u64)],
    pub roots: &'a [PathBuf],
    /// Folders that didn't answer.
    pub silent: &'a [PathBuf],
    pub stop: &'a AtomicBool,
    pub progress: &'a (dyn Fn(usize, usize) + Sync),
}

/// One mark's songs: missing and here, each just now or some time ago.
#[derive(Default)]
struct Fit<'a> {
    lost: [Vec<&'a Path>; 2],
    here: [Vec<&'a Path>; 2],
}

/// Those of just now count; only without any, the others.
fn only<'a>(v: &[Vec<&'a Path>; 2]) -> Option<&'a Path> {
    let v = if v[0].is_empty() { &v[1] } else { &v[0] };
    if let [p] = v[..] { Some(p) } else { None }
}

/// Songs that went before they ever got a mark (moved before a version with marks had read the library):
/// the one new file with the same name, size and time, if nothing else in the library has these.
fn unmarked<'a>(look: &Look<'a>, marked: &HashMap<&Path, &Mark>, disks: &mut Disks) -> Vec<(&'a Path, &'a Path)> {
    type Key<'a> = (&'a std::ffi::OsStr, i64, u64);
    /// The missing songs, and what is here (new or not).
    type Both<'a> = (Vec<&'a Path>, Vec<(&'a Path, bool)>);
    let key = |p: &'a Path, mtime: i64, size: u64| -> Option<Key<'a>> { (mtime > 0 && size > 0).then_some((p.file_name()?, mtime, size)) };
    let mut fits: HashMap<Key, Both> = HashMap::new();
    for (p, mtime, size) in look.gone {
        if let Some(k) = key(p, *mtime, *size) {
            fits.entry(k).or_default().0.push(p);
        }
    }
    for f in look.files {
        if let Some(fit) = key(f.path, f.mtime, f.size).and_then(|k| fits.get_mut(&k)) {
            fit.1.push((f.path, f.new));
        }
    }
    let one = |(lost, here): Both<'a>| if let ([p], [(to, true)]) = (&lost[..], &here[..]) { Some((*p, *to)) } else { None };
    let there: Vec<&PathBuf> = look.roots.iter().filter(|r| r.is_dir()).collect();
    fits.into_values().filter_map(one).filter(|(p, _)| !marked.contains_key(p) && there.iter().any(|r| within(p, r)) && disks.gone(p)).collect()
}

/// Compares what is missing with what is new, and lets everything the listener gave a moved song go
/// along: (from, to).
pub fn follow(store: &mut Store, dir: &Path, look: &Look, disks: &mut Disks, now: i64) -> anyhow::Result<Vec<(PathBuf, PathBuf)>> {
    let marks = store.marks()?;
    let first = marks.is_empty();
    let came: Vec<(&Path, i64, u64)> = look.files.iter().filter(|f| f.new && !first).map(|f| (f.path, f.mtime, f.size)).collect();
    let marked: HashMap<&Path, &Mark> = marks.iter().map(|m| (m.path.as_path(), m)).collect();
    // The songs that may be moved ones, and whether they came just now. One without a hash came in
    // a reading that was cut short, and was never compared.
    let mut fresh: Vec<(&Here, bool)> = Vec::new();
    for f in look.files {
        if f.new {
            fresh.push((f, true));
        } else if let Some(m) = marked.get(f.path).filter(|m| m.since > 0 && (0..DAY).contains(&(now - m.since))) {
            fresh.push((f, m.hash.is_none() || now - m.since < AWHILE));
        }
    }
    let sizes: HashSet<u64> = fresh.iter().map(|(f, _)| f.size).collect();
    let here: HashSet<&Path> = look.files.iter().map(|f| f.path).collect();
    let there: Vec<&PathBuf> = look.roots.iter().filter(|r| r.is_dir()).collect();
    let (mut lost, mut went): (Vec<(&Mark, bool)>, Vec<&Path>) = Default::default();
    for m in marks.iter().filter(|m| !here.contains(m.path.as_path())) {
        let p = m.path.as_path();
        // In a folder of the library that is there, or in one that was taken out or is gone itself.
        // Then only the disk it was on can say that it isn't merely out of reach.
        let listed = there.iter().any(|r| within(p, r));
        if (!listed || m.gone > 0) && !sizes.contains(&m.size) || listed && look.silent.iter().any(|s| within(p, s)) {
            continue;
        }
        let disk = p.parent().and_then(|d| disks.of(d)).unwrap_or(0);
        if !(disk == m.volume && disk != 0 || listed && (disk == 0 || m.volume == 0)) || !disks.gone(p) {
            continue;
        }
        if m.gone == 0 {
            went.push(p);
        }
        lost.push((m, m.gone == 0 || (0..AWHILE).contains(&(now - m.gone))));
    }
    store.note_marks(&came, &went, now)?;
    let early: Vec<(PathBuf, PathBuf)> = unmarked(look, &marked, disks).into_iter().map(|(a, b)| (a.to_path_buf(), b.to_path_buf())).collect();
    if lost.is_empty() {
        return moved_on(store, dir, early);
    }

    // Sizes for which not everything is known: another one could fit as well.
    let mut unsure: HashSet<u64> = lost.iter().filter(|(m, _)| m.hash.as_ref().is_none_or(|h| h.is_empty())).map(|(m, _)| m.size).collect();
    unsure.extend(look.gone.iter().filter(|(p, ..)| !marked.contains_key(p.as_path())).map(|(.., size)| *size));
    let sizes: HashSet<u64> = lost.iter().map(|(m, _)| m.size).filter(|s| !unsure.contains(s)).collect();
    let mut fits: HashMap<(u64, String), Fit> = HashMap::new();
    for (m, just) in &lost {
        fits.entry((m.size, m.hash.clone().unwrap_or_default())).or_default().lost[!just as usize].push(&m.path);
    }
    fresh.retain(|(f, _)| sizes.contains(&f.size));

    // A whole library is a lot to read: several at once, as with the tags.
    let known = |f: &Here| marked.get(f.path).filter(|m| !f.new && m.mtime == f.mtime && m.size == f.size).and_then(|m| m.hash.clone());
    let done = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
    let hashes: Vec<Option<String>> = std::thread::scope(|s| {
        let parts: Vec<_> = fresh
            .chunks(fresh.len().div_ceil(workers).max(1))
            .map(|part| {
                let (done, known, total) = (&done, &known, fresh.len());
                let work = move || {
                    let one = |f: &Here| {
                        let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                        if n % 64 == 0 {
                            (look.progress)(n, total);
                        }
                        if look.stop.load(Ordering::Relaxed) { None } else { known(f).or_else(|| mark(f.path, f.size)) }
                    };
                    part.iter().map(|(f, _)| one(f)).collect::<Vec<_>>()
                };
                (part.len(), s.spawn(work))
            })
            .collect();
        parts.into_iter().flat_map(|(n, h)| h.join().unwrap_or_else(|_| vec![None; n])).collect()
    });
    // Cut short: nothing is noted, so the next reading compares them again.
    if look.stop.load(Ordering::Relaxed) {
        return Ok(Vec::new());
    }
    let mut new_marks: Vec<(&Path, i64, u64, &str, i64)> = Vec::new();
    for ((f, just), hash) in fresh.iter().zip(&hashes) {
        match hash {
            Some(h) if !h.is_empty() => {
                new_marks.push((f.path, f.mtime, f.size, h, f.path.parent().and_then(|d| disks.of(d)).unwrap_or(0)));
                if let Some(fit) = fits.get_mut(&(f.size, h.clone())) {
                    fit.here[!just as usize].push(f.path);
                }
            }
            _ => {
                unsure.insert(f.size);
            }
        }
    }
    store.set_marks(&new_marks)?;
    let mut moved: Vec<(PathBuf, PathBuf)> =
        fits.iter().filter(|((size, _), _)| !unsure.contains(size)).filter_map(|(_, fit)| Some((only(&fit.lost)?.to_path_buf(), only(&fit.here)?.to_path_buf()))).collect();
    // No size is in both: those of songs without a mark are unsure.
    moved.extend(early);
    moved_on(store, dir, moved)
}

fn moved_on(store: &mut Store, dir: &Path, moved: Vec<(PathBuf, PathBuf)>) -> anyhow::Result<Vec<(PathBuf, PathBuf)>> {
    if !moved.is_empty() {
        store.backup_before_moving(dir)?;
        store.follow(&moved)?;
        log::info!("library: {} moved songs keep what they had", moved.len());
    }
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibMsg;
    use crate::library::tests::{scan, scan_all, scan_with};
    use crate::store::Playlist;

    /// A made-up song without sound: its content depends on `seed` alone.
    fn song(p: &Path, seed: u64) {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let bytes: Vec<u8> = (0..200_000).map(|_| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; (x >> 24) as u8 }).collect();
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }

    struct Case {
        dir: PathBuf,
        roots: Vec<PathBuf>,
        a: PathBuf,
    }

    impl Case {
        /// Three songs in two folders of the library; the first is liked, in a playlist and played.
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("ongaku-moved-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let roots = vec![dir.join("Music"), dir.join("More")];
            let a = roots[0].join("Kurose").join("a.mp3");
            for (p, seed) in [(a.clone(), 1), (roots[0].join("b.mp3"), 2), (roots[1].join("c.mp3"), 3)] {
                song(&p, seed);
            }
            let c = Self { dir, roots, a };
            scan_all(&c.dir, c.roots.clone(), false, false);
            let s = c.store();
            s.set_liked(&c.a, true);
            s.add_play(&c.a);
            s.add_play(&c.a);
            s.add_listen(&c.a, false, 100, 50.0);
            s.save_playlist(&Playlist { id: 0, name: "Mine".into(), items: vec![c.roots[0].join("b.mp3"), c.a.clone()], rules: None, unread_rules: String::new() }, 0).unwrap();
            c
        }

        fn store(&self) -> Store {
            Store::open_at(&self.dir.join("library.db")).unwrap()
        }

        /// As if every song had been on a disk that isn't there any more.
        fn on_another_disk(&self) {
            let mut s = self.store();
            let marks = s.marks().unwrap();
            assert!(marks.iter().all(|m| m.volume != 0), "every mark knows its disk");
            s.set_volumes(&marks.iter().map(|m| (m.path.as_path(), m.volume + 1)).collect::<Vec<_>>()).unwrap();
        }

        /// A new place for the first folder of the library, and where its songs go.
        fn elsewhere(&self) -> (PathBuf, Vec<(PathBuf, PathBuf)>) {
            let to = self.dir.join("Other").join("My Music");
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            let songs = [self.a.clone(), self.roots[0].join("b.mp3")].map(|p| (p.clone(), to.join(p.strip_prefix(&self.roots[0]).unwrap())));
            (to, songs.to_vec())
        }

        /// Reads the folders again; what was said to have moved.
        fn read(&self) -> Vec<(PathBuf, PathBuf)> {
            let (_, said) = scan_all(&self.dir, self.roots.clone(), true, false);
            let mut v = said.into_iter().find_map(|m| if let LibMsg::Moved(v) = m { Some(v) } else { None }).unwrap_or_default();
            v.sort();
            v
        }

        /// (liked, plays, seconds heard, in the playlist) of a song.
        fn has(&self, p: &Path) -> (bool, u32, f64, bool) {
            let s = self.store();
            let plays = s.plays_left().unwrap().rows.into_iter().find(|r| r.0 == p).map_or(0, |r| r.1);
            let heard = s.heard(p);
            (s.liked_left().unwrap().rows.contains(&p.to_path_buf()), plays, heard, s.playlists_left().unwrap().rows[0].items.contains(&p.to_path_buf()))
        }
    }

    impl Drop for Case {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    const ALL: (bool, u32, f64, bool) = (true, 2, 50.0, true);
    const NONE: (bool, u32, f64, bool) = (false, 0, 0.0, false);

    /// Moved while a version without marks was in use: known by name, size and time, or not at all.
    #[test]
    fn moved_before_it_had_a_mark() {
        let to = |c: &Case| c.roots[1].join("New").join("a.mp3");
        let go = |c: &Case, to: &Path| {
            rusqlite::Connection::open(c.dir.join("library.db")).unwrap().execute("DELETE FROM marks", []).unwrap();
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::rename(&c.a, to).unwrap();
        };
        let c = Case::new("early");
        go(&c, &to(&c));
        assert_eq!(c.read(), [(c.a.clone(), to(&c))]);
        assert_eq!((c.has(&to(&c)), c.has(&c.a)), (ALL, NONE));

        // Another name, another time, or two that fit: nothing moves, and nothing is lost.
        for (n, what) in ["name", "time", "two"].into_iter().enumerate() {
            let c = Case::new(&format!("early-{what}"));
            let new = if n == 0 { to(&c).with_file_name("z.mp3") } else { to(&c) };
            go(&c, &new);
            let file = std::fs::File::options().write(true).open(&new).unwrap();
            let time = file.metadata().unwrap().modified().unwrap();
            if n == 1 {
                file.set_modified(time - std::time::Duration::from_secs(60)).unwrap();
            }
            if n == 2 {
                let second = c.roots[0].join("Second").join("a.mp3");
                std::fs::create_dir_all(second.parent().unwrap()).unwrap();
                std::fs::copy(&new, &second).unwrap();
                std::fs::File::options().write(true).open(&second).unwrap().set_modified(time).unwrap();
            }
            drop(file);
            assert_eq!(c.read(), [], "{what}");
            assert_eq!((c.has(&new), c.has(&c.a)), (NONE, ALL), "{what}");
        }
    }

    #[test]
    fn moved_renamed_and_back() {
        let c = Case::new("ways");
        let mut at = c.a.clone();
        // Renamed, moved to another folder of the library, moved and renamed, its folder renamed, and back.
        for to in [c.a.with_file_name("z.mp3"), c.roots[1].join("z.mp3"), c.roots[0].join("New").join("y.mp3"), c.roots[0].join("Newer").join("y.mp3"), c.a.clone()] {
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::rename(&at, &to).unwrap();
            assert_eq!(c.read(), [(at.clone(), to.clone())]);
            assert_eq!((c.has(&at), c.has(&to)), (NONE, ALL), "{}", to.display());
            assert!(c.dir.join("library.moved.bak").is_file(), "a backup first");
            assert_eq!(c.read(), [], "once");
            at = to;
        }
        assert_eq!(c.store().playlists_left().unwrap().rows[0].items, [c.roots[0].join("b.mp3"), c.a.clone()], "in its place");
    }

    /// The whole folder goes to another place, and the listener puts the new one in and takes the
    /// old one out, in either order.
    #[test]
    fn a_whole_library_moves() {
        for out_first in [false, true] {
            for only_one in [false, true] {
                let mut c = Case::new(&format!("whole{out_first}{only_one}"));
                if only_one {
                    c.roots.truncate(1);
                    scan_all(&c.dir, c.roots.clone(), false, false);
                }
                let (to, songs) = c.elsewhere();
                std::fs::rename(&c.roots[0], &to).unwrap();
                assert_eq!(c.read(), [], "not there, and nowhere else yet");
                let old = c.roots.remove(0);
                if out_first {
                    // The last folder taken out is another way in.
                    scan(&c.dir, c.roots.clone(), false, false, true);
                    assert_eq!(c.has(&c.a), ALL, "kept until it is found");
                } else {
                    c.roots.push(old.clone());
                }
                c.roots.push(to.clone());
                assert_eq!(c.read(), songs, "taken out first: {out_first}, the only folder: {only_one}");
                assert_eq!((c.has(&c.a), c.has(&songs[0].1)), (NONE, ALL));
                assert_eq!(c.store().playlists_left().unwrap().rows[0].items, [songs[1].1.clone(), songs[0].1.clone()]);
                assert!(c.dir.join("library.moved.bak").is_file(), "a backup first");
                assert!(c.store().tracks().unwrap().iter().all(|t| !within(&t.path, &old)), "no song twice");
                c.roots.retain(|r| *r != old);
                assert_eq!(c.read(), []);
                assert_eq!(c.has(&songs[0].1), ALL);
            }
        }
    }

    /// Copied to the other drive, put in, looked at, and the old folder deleted later.
    #[test]
    fn a_library_that_is_in_both_places_keeps_the_old_one() {
        for out_first in [false, true] {
            let mut c = Case::new(&format!("both{out_first}"));
            let (to, songs) = c.elsewhere();
            for (from, to) in &songs {
                std::fs::create_dir_all(to.parent().unwrap()).unwrap();
                std::fs::copy(from, to).unwrap();
            }
            c.roots.push(to);
            assert_eq!(c.read(), []);
            let old = c.roots[0].clone();
            if out_first {
                c.roots.remove(0);
                assert_eq!(c.read(), []);
            }
            assert_eq!((c.has(&c.a), c.has(&songs[0].1)), (ALL, NONE));
            if !out_first {
                std::fs::remove_dir_all(&old).unwrap();
                assert_eq!(c.read(), songs, "now it is certain");
                assert_eq!(c.has(&songs[0].1), ALL);
            }
        }
    }

    /// Closed, or another folder chosen, while the songs were being compared.
    #[test]
    fn a_comparison_cut_short_is_made_again() {
        let mut c = Case::new("cut");
        let (to, songs) = c.elsewhere();
        std::fs::rename(&c.roots[0], &to).unwrap();
        c.roots.push(to);
        let mut s = c.store();
        let time = |p: &Path| std::fs::metadata(p).unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        let new: Vec<crate::library::Track> = songs.iter().map(|(_, p)| crate::library::Track { path: p.clone(), mtime: time(p), size: 200_000, ..Default::default() }).collect();
        s.apply(&new, &[]).unwrap();
        let here: Vec<Here> = new.iter().map(|t| Here { path: &t.path, mtime: t.mtime, size: t.size, new: true }).collect();
        let look = Look { files: &here, gone: &[], roots: &c.roots, silent: &[], stop: &AtomicBool::new(true), progress: &|_, _| {} };
        assert_eq!(follow(&mut s, &c.dir, &look, &mut Disks::default(), crate::store::now() - 5000).unwrap(), []);
        assert_eq!(c.has(&c.a), ALL);
        assert_eq!(c.read(), songs, "though nothing changed since");
        assert_eq!(c.has(&songs[0].1), ALL);
    }

    /// Copied to a new disk that got the old one's letter: from the next reading on, that is its disk.
    #[test]
    fn a_new_disk_with_the_old_letter_is_noted() {
        let c = Case::new("newdisk");
        c.on_another_disk();
        scan_all(&c.dir, c.roots.clone(), false, false);
        let x = c.a.with_file_name("x.mp3");
        std::fs::rename(&c.a, &x).unwrap();
        assert_eq!(c.read(), [(c.a.clone(), x)]);
    }

    /// An album made an audiobook by hand is known by its folder; its place and bookmarks by its title.
    #[test]
    fn an_audiobook_stays_one() {
        let c = Case::new("book");
        let before = scan_all(&c.dir, c.roots.clone(), false, false).0.unwrap();
        let key = before.albums[before.tracks[before.find(&c.a).unwrap()].album_index].key;
        c.store().set_book_album(key, true);
        let spec = |c: &Case| crate::library::BookSpec { roots: vec![], albums: c.store().book_albums().unwrap() };
        let was = scan_with(&c.dir, c.roots.clone(), spec(&c)).0.unwrap();
        assert_eq!(was.books.len(), 1);
        let (to, songs) = c.elsewhere();
        std::fs::rename(&c.roots[0], &to).unwrap();
        let now = scan_with(&c.dir, vec![to, c.roots[1].clone()], spec(&c)).0.unwrap();
        assert_eq!(now.books.len(), 1);
        assert_eq!((&now.books[0].id, &now.books[0].files[0].path), (&was.books[0].id, &songs[0].1));
        assert!(c.store().book_albums().unwrap().contains(&now.books[0].key));
    }

    /// 20,000 songs, looked at again and again, and then all moved. Run with
    /// `cargo test --release -p ongaku-app -- --ignored --nocapture twenty_thousand`.
    #[test]
    #[ignore]
    fn twenty_thousand_songs_move() {
        let dir = std::env::temp_dir().join(format!("ongaku-moved-20k-{}", std::process::id()));
        let (old, new) = (dir.join("Music"), dir.join("New"));
        for n in 0..20_000u64 {
            let p = old.join(format!("{:04}", n / 12)).join(format!("{n}.mp3"));
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            let mut b = vec![0u8; 140_000 + (n % 5000) as usize];
            b.chunks_mut(8).enumerate().for_each(|(i, c)| c.copy_from_slice(&(n * 1_000_003 + i as u64).to_le_bytes()[..c.len()]));
            std::fs::write(p, b).unwrap();
        }
        let time = |what: &str, roots: Vec<PathBuf>| {
            let t = std::time::Instant::now();
            let (_, said) = scan_all(&dir, roots, false, false);
            let ms = said.iter().find_map(|m| if let LibMsg::Scanned { ms, .. } = m { Some(*ms) } else { None }).unwrap();
            let moved = said.iter().find_map(|m| if let LibMsg::Moved(v) = m { Some(v.len()) } else { None }).unwrap_or(0);
            println!("20k {what}: scan {ms} ms, with what comes after {:.0?}, {moved} moved", t.elapsed());
            moved
        };
        time("first", vec![old.clone()]);
        for _ in 0..3 {
            time("again", vec![old.clone()]);
        }
        {
            let s = Store::open_at(&dir.join("library.db")).unwrap();
            for n in (0..20_000u64).step_by(4) {
                let p = old.join(format!("{:04}", n / 12)).join(format!("{n}.mp3"));
                s.set_liked(&p, true);
                s.add_play(&p);
                s.add_listen(&p, false, 100, 50.0);
            }
        }
        std::fs::rename(&old, &new).unwrap();
        time("gone", vec![old.clone()]);
        assert_eq!(time("moved", vec![old.clone(), new.clone()]), 20_000);
        time("after, old folder still in", vec![old, new.clone()]);
        time("after", vec![new]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn copies_move_nothing() {
        let c = Case::new("copies");
        let (x, y) = (c.roots[1].join("x.mp3"), c.roots[1].join("y.mp3"));
        // A copy: the first one is still there.
        std::fs::copy(&c.a, &x).unwrap();
        assert_eq!(c.read(), []);
        assert_eq!((c.has(&c.a), c.has(&x)), (ALL, NONE));
        // Two copies and the first one gone: which is it?
        std::fs::copy(&c.a, &y).unwrap();
        std::fs::rename(&c.a, c.dir.join("away.mp3")).unwrap();
        assert_eq!(c.read(), []);
        assert_eq!((c.has(&c.a), c.has(&x), c.has(&y)), (ALL, NONE, NONE));
    }

    #[test]
    fn two_missing_copies_move_nothing() {
        let c = Case::new("twins");
        let twin = c.roots[0].join("twin.mp3");
        std::fs::copy(&c.a, &twin).unwrap();
        // Long in the library, with its mark.
        scan_all(&c.dir, c.roots.clone(), false, false);
        std::fs::rename(&twin, c.roots[1].join("n.mp3")).unwrap();
        std::fs::rename(&c.a, c.dir.join("away.mp3")).unwrap();
        assert_eq!(c.read(), []);
        assert_eq!(c.has(&c.a), ALL);
    }

    #[test]
    fn a_drive_or_folder_that_is_away_is_no_move() {
        let mut c = Case::new("away");
        std::fs::copy(&c.a, c.roots[1].join("x.mp3")).unwrap();
        // The whole folder of the library, as an unplugged drive takes it along: what has its letter
        // now, if anything, is another disk.
        c.on_another_disk();
        std::fs::rename(&c.roots[0], c.dir.join("unplugged")).unwrap();
        assert_eq!(c.read(), []);
        assert_eq!(c.has(&c.a), ALL);
        // Also not once it was taken out of the library.
        let (all, out) = (c.roots.clone(), vec![c.roots[1].clone()]);
        c.roots = out;
        assert_eq!(c.read(), []);
        assert_eq!(c.has(&c.a), ALL);
        c.roots = all;
        std::fs::rename(c.dir.join("unplugged"), &c.roots[0]).unwrap();
        assert_eq!(c.read(), []);
        assert_eq!(c.has(&c.a), ALL);
        // A letter without any disk says nothing at all.
        let none = ('D'..='Z').map(|l| PathBuf::from(format!(r"{l}:\"))).find(|p| std::fs::symlink_metadata(p).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound));
        if let Some(d) = none {
            let mut disks = Disks::default();
            assert!(disks.of(&d.join("Music")).is_none() && !disks.gone(&d.join("Music").join("a.mp3")));
        }
    }

    #[test]
    fn a_folder_that_does_not_answer_is_no_move() {
        let c = Case::new("silent");
        let x = c.roots[1].join("x.mp3");
        std::fs::rename(&c.a, &x).unwrap();
        let m = std::fs::metadata(&x).unwrap();
        let here = [Here { path: &x, mtime: 1, size: m.len(), new: true }];
        let mut s = c.store();
        let silent = [c.a.parent().unwrap().to_path_buf()];
        let look = Look { files: &here, gone: &[], roots: &c.roots, silent: &silent, stop: &AtomicBool::new(false), progress: &|_, _| {} };
        assert_eq!(follow(&mut s, &c.dir, &look, &mut Disks::default(), 1000).unwrap(), []);
        assert_eq!(c.has(&c.a), ALL);
        // It answers again: now it is certain.
        assert_eq!(follow(&mut s, &c.dir, &Look { silent: &[], ..look }, &mut Disks::default(), 1100).unwrap(), [(c.a.clone(), x.clone())]);
        assert_eq!(c.has(&x), ALL);
    }

    /// To another drive: the new one is there before the old one goes.
    #[test]
    fn a_slow_move_is_followed_too() {
        let c = Case::new("slow");
        let x = c.roots[1].join("x.mp3");
        std::fs::copy(&c.a, &x).unwrap();
        assert_eq!(c.read(), []);
        std::fs::remove_file(&c.a).unwrap();
        assert_eq!(c.read(), [(c.a.clone(), x.clone())]);
        assert_eq!(c.has(&x), ALL);
        // The other way round: gone first, there at the next look.
        std::fs::rename(&x, c.dir.join("under way.mp3")).unwrap();
        assert_eq!(c.read(), []);
        std::fs::rename(c.dir.join("under way.mp3"), &c.a).unwrap();
        assert_eq!(c.read(), [(x, c.a.clone())]);
        assert_eq!(c.has(&c.a), ALL);
    }

    #[test]
    fn counts_of_its_own_stay() {
        let c = Case::new("own");
        let x = c.roots[1].join("x.mp3");
        c.store().add_play(&x);
        std::fs::rename(&c.a, &x).unwrap();
        assert_eq!(c.read().len(), 1);
        assert_eq!(c.has(&x), (true, 1, 0.0, true), "neither added up nor replaced");
    }

    #[test]
    fn without_a_backup_nothing_moves() {
        let c = Case::new("nobackup");
        std::fs::create_dir_all(c.dir.join("library.moved.bak").join("in the way")).unwrap();
        let x = c.roots[1].join("x.mp3");
        std::fs::rename(&c.a, &x).unwrap();
        assert_eq!(c.read(), []);
        assert_eq!((c.has(&c.a), c.has(&x)), (ALL, NONE));
    }

    #[test]
    fn a_mark_is_the_content_alone() {
        let c = Case::new("mark");
        let (x, y) = (c.dir.join("x"), c.dir.join("y"));
        std::fs::copy(&c.a, &x).unwrap();
        let of = |p: &Path| mark(p, std::fs::metadata(p).unwrap().len());
        assert_eq!(of(&x), of(&c.a));
        assert_ne!(of(&x), of(&c.roots[0].join("b.mp3")), "the same size");
        std::fs::write(&y, vec![0u8; 400_000]).unwrap();
        assert_eq!(of(&y).as_deref(), Some(""), "silence tells nothing");
        assert_eq!(mark(&x, 5), None, "still being written");
        assert_eq!(mark(&c.dir.join("none"), 5), None);
    }
}
