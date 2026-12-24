//! Songs moved or renamed outside Ongaku keep their likes, playlists and play counts.
//!
//! Every song file gets a mark from its content. When one song is missing and one new file has exactly
//! its mark, it is that song in another place. Anything less certain (two that fit, a drive that is
//! away, a song without a mark) moves nothing.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::library::within;
use crate::store::{Mark, Store};

/// A move to another drive copies first and deletes after, and may be noticed in parts: a song is
/// "just missing" and "just new" for this many seconds.
const AWHILE: i64 = 600;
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

/// Compares what is missing with what is new, and lets everything the listener gave a moved song go
/// along: (from, to). `files` is all that was found, `silent` the folders that didn't answer.
pub fn follow(store: &mut Store, dir: &Path, files: &[Here], gone: &[(PathBuf, u64)], roots: &[PathBuf], silent: &[PathBuf], first: bool, now: i64) -> anyhow::Result<Vec<(PathBuf, PathBuf)>> {
    let came: Vec<(&Path, i64, u64)> = files.iter().filter(|f| f.new && !first).map(|f| (f.path, f.mtime, f.size)).collect();
    let marks = store.marks()?;
    let here: HashSet<&Path> = files.iter().map(|f| f.path).collect();
    // Really gone, while the folder of the library it was in is there and answers.
    let missing = |p: &Path| {
        roots.iter().any(|r| within(p, r) && r.is_dir()) && !silent.iter().any(|s| within(p, s)) && std::fs::symlink_metadata(p).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    };
    let (mut lost, mut went, mut forget): (Vec<&Mark>, Vec<&Path>, Vec<&Path>) = Default::default();
    for m in marks.iter().filter(|m| !here.contains(m.path.as_path())) {
        if !missing(&m.path) {
            continue;
        }
        if m.gone == 0 {
            went.push(&m.path);
        }
        if m.gone == 0 || (0..AWHILE).contains(&(now - m.gone)) {
            lost.push(m);
        } else {
            forget.push(&m.path);
        }
    }
    store.note_marks(&came, &went, &forget, now)?;
    if lost.is_empty() {
        return Ok(Vec::new());
    }

    // Sizes for which not everything is known: another one could fit as well.
    let mut unsure: HashSet<u64> = lost.iter().filter(|m| m.hash.as_ref().is_none_or(|h| h.is_empty())).map(|m| m.size).collect();
    let marked: HashSet<&Path> = marks.iter().map(|m| m.path.as_path()).collect();
    unsure.extend(gone.iter().filter(|(p, _)| !marked.contains(p.as_path())).map(|(_, size)| *size));
    let sizes: HashSet<u64> = lost.iter().map(|m| m.size).filter(|s| !unsure.contains(s)).collect();
    let fresh: HashSet<&Path> = marks.iter().filter(|m| m.since > 0 && (0..AWHILE).contains(&(now - m.since))).map(|m| m.path.as_path()).collect();

    let mut fits: HashMap<(u64, String), (Vec<&Path>, Vec<&Path>)> = HashMap::new();
    for m in &lost {
        fits.entry((m.size, m.hash.clone().unwrap_or_default())).or_default().0.push(&m.path);
    }
    for f in files.iter().filter(|f| sizes.contains(&f.size) && (f.new || fresh.contains(f.path))) {
        match mark(f.path, f.size) {
            Some(h) if !h.is_empty() => {
                store.set_mark(f.path, f.mtime, f.size, &h)?;
                if let Some(fit) = fits.get_mut(&(f.size, h)) {
                    fit.1.push(f.path);
                }
            }
            _ => {
                unsure.insert(f.size);
            }
        }
    }
    let moved: Vec<(PathBuf, PathBuf)> = fits
        .iter()
        .filter(|((size, _), _)| !unsure.contains(size))
        .filter_map(|(_, (from, to))| match (&from[..], &to[..]) {
            ([a], [b]) => Some((a.to_path_buf(), b.to_path_buf())),
            _ => None,
        })
        .collect();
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
    use crate::library::tests::scan_all;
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

        /// Reads the folders again; what was said to have moved.
        fn read(&self) -> Vec<(PathBuf, PathBuf)> {
            let (_, said) = scan_all(&self.dir, self.roots.clone(), true, false);
            said.into_iter().find_map(|m| if let LibMsg::Moved(v) = m { Some(v) } else { None }).unwrap_or_default()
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
        let c = Case::new("away");
        std::fs::copy(&c.a, c.roots[1].join("x.mp3")).unwrap();
        // The whole folder of the library, as an unplugged drive takes it along.
        std::fs::rename(&c.roots[0], c.dir.join("unplugged")).unwrap();
        assert_eq!(c.read(), []);
        assert_eq!(c.has(&c.a), ALL);
        std::fs::rename(c.dir.join("unplugged"), &c.roots[0]).unwrap();
        assert_eq!(c.read(), []);
        assert_eq!(c.has(&c.a), ALL);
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
        assert_eq!(follow(&mut s, &c.dir, &here, &[], &c.roots, &silent, false, 1000).unwrap(), []);
        assert_eq!(c.has(&c.a), ALL);
        // It answers again: now it is certain.
        assert_eq!(follow(&mut s, &c.dir, &here, &[], &c.roots, &[], false, 1100).unwrap(), [(c.a.clone(), x.clone())]);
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
