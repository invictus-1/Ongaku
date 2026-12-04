//! The library: folders the user opened, read into tracks and albums on background threads.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::{Accessor, ItemKey};

#[derive(Clone, Debug, Default)]
pub struct Track {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub number: u32,
    pub disc: u32,
    pub year: Option<u32>,
    pub duration: f64,
    pub codec: &'static str,
    pub bits: Option<u8>,
    pub rate: Option<u32>,
    pub album_index: usize,
}

impl Track {
    pub fn lossless(&self) -> bool {
        matches!(self.codec, "FLAC" | "ALAC" | "WAV" | "AIFF" | "APE" | "WV")
    }

    /// "24/96" for hi-res lossless, "320" style kbps is not known here, so lossy shows nothing.
    pub fn detail(&self) -> Option<String> {
        if !self.lossless() {
            return None;
        }
        let (b, r) = (self.bits?, self.rate?);
        let khz = r as f32 / 1000.0;
        Some(if khz.fract() == 0.0 { format!("{b}/{}", khz as u32) } else { format!("{b}/{khz:.1}") })
    }
}

#[derive(Clone, Debug, Default)]
pub struct Album {
    pub title: String,
    pub artist: String,
    pub year: Option<u32>,
    /// Indices into `Library::tracks`, in play order.
    pub tracks: Vec<usize>,
    pub duration: f64,
    /// A file whose embedded picture or folder holds the cover.
    pub cover_from: PathBuf,
}

#[derive(Default)]
pub struct Library {
    pub roots: Vec<PathBuf>,
    pub tracks: Vec<Track>,
    pub albums: Vec<Album>,
    pub scan_ms: u128,
}

pub enum ScanMsg {
    Progress { done: usize, total: usize },
    Done(Library),
}

/// Reads `roots` on worker threads; progress and the finished library arrive on the channel.
pub fn scan(roots: Vec<PathBuf>, ctx: egui::Context) -> crossbeam_channel::Receiver<ScanMsg> {
    let (tx, rx) = crossbeam_channel::unbounded();
    std::thread::Builder::new()
        .name("ongaku-scan".into())
        .spawn(move || {
            let t0 = Instant::now();
            let mut files = Vec::new();
            for r in &roots {
                walk(r, &mut files);
            }
            files.sort();
            files.dedup();
            let total = files.len();
            let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
            let done = std::sync::atomic::AtomicUsize::new(0);
            let chunk = total.div_ceil(workers).max(1);
            let mut tracks: Vec<Track> = Vec::with_capacity(total);
            std::thread::scope(|s| {
                let handles: Vec<_> = files
                    .chunks(chunk)
                    .map(|part| {
                        let (done, tx, ctx) = (&done, tx.clone(), ctx.clone());
                        s.spawn(move || {
                            part.iter()
                                .map(|p| {
                                    let t = read_track(p);
                                    let n = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                                    if n % 64 == 0 {
                                        let _ = tx.send(ScanMsg::Progress { done: n, total });
                                        ctx.request_repaint();
                                    }
                                    t
                                })
                                .collect::<Vec<_>>()
                        })
                    })
                    .collect();
                for h in handles {
                    tracks.extend(h.join().unwrap_or_default());
                }
            });
            let mut lib = build(roots, tracks);
            lib.scan_ms = t0.elapsed().as_millis();
            log::info!("library: {} tracks, {} albums in {} ms", lib.tracks.len(), lib.albums.len(), lib.scan_ms);
            let _ = tx.send(ScanMsg::Done(lib));
            ctx.request_repaint();
        })
        .expect("scan thread");
    rx
}

fn walk(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        if let Ok(rd) = std::fs::read_dir(path) {
            for e in rd.flatten() {
                walk(&e.path(), out);
            }
        }
    } else if ongaku_engine::is_audio(path) {
        out.push(path.to_path_buf());
    }
}

fn stem(p: &Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

fn read_track(path: &Path) -> Track {
    let folder = path.parent().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut t = Track { path: path.to_path_buf(), title: stem(path), album: folder, ..Default::default() };
    t.codec = match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "flac" => "FLAC",
        "mp3" => "MP3",
        "m4a" | "m4b" | "mp4" | "aac" => "AAC",
        "alac" => "ALAC",
        "wav" => "WAV",
        "aif" | "aiff" => "AIFF",
        "ogg" | "oga" => "OGG",
        "opus" => "OPUS",
        _ => "AUDIO",
    };
    let Ok(f) = lofty::read_from_path(path) else {
        return t;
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
            t.title = v.into_owned();
        }
        if let Some(v) = tag.artist() {
            t.artist = v.into_owned();
        }
        if let Some(v) = tag.album() {
            t.album = v.into_owned();
        }
        t.album_artist = tag.get_string(&ItemKey::AlbumArtist).map(str::to_string).unwrap_or_default();
        t.number = tag.track().unwrap_or(0);
        t.disc = tag.disk().unwrap_or(1);
        t.year = tag.year();
    }
    t
}

fn build(roots: Vec<PathBuf>, mut tracks: Vec<Track>) -> Library {
    // Albums by (album artist or artist, album title) within a folder tree.
    let key = |t: &Track| {
        let who = if t.album_artist.is_empty() { t.artist.clone() } else { t.album_artist.clone() };
        (who.to_lowercase(), t.album.to_lowercase())
    };
    tracks.sort_by(|a, b| key(a).cmp(&key(b)).then(a.disc.cmp(&b.disc)).then(a.number.cmp(&b.number)).then(a.path.cmp(&b.path)));
    let mut albums: Vec<Album> = Vec::new();
    let mut index: HashMap<(String, String), usize> = HashMap::new();
    // Albums whose tracks disagree on the artist ("feat." credits) are still one album: when no
    // album artist is set, group a folder's tracks with the same album title together.
    for i in 0..tracks.len() {
        let t = &tracks[i];
        let k = if t.album_artist.is_empty() {
            (t.path.parent().map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default(), t.album.to_lowercase())
        } else {
            key(t)
        };
        let a = *index.entry(k).or_insert_with(|| {
            albums.push(Album {
                title: t.album.clone(),
                artist: if t.album_artist.is_empty() { t.artist.clone() } else { t.album_artist.clone() },
                year: t.year,
                cover_from: t.path.clone(),
                ..Default::default()
            });
            albums.len() - 1
        });
        albums[a].tracks.push(i);
        albums[a].duration += t.duration;
        if albums[a].artist != t.artist && t.album_artist.is_empty() && !albums[a].artist.is_empty() {
            albums[a].artist = "Various artists".into();
        }
        tracks[i].album_index = a;
    }
    // Keep track order inside each album (disc, number) and albums by artist then title.
    for a in &mut albums {
        a.tracks.sort_by(|&x, &y| (tracks[x].disc, tracks[x].number, &tracks[x].path).cmp(&(tracks[y].disc, tracks[y].number, &tracks[y].path)));
    }
    let mut order: Vec<usize> = (0..albums.len()).collect();
    order.sort_by(|&a, &b| (albums[a].artist.to_lowercase(), albums[a].title.to_lowercase()).cmp(&(albums[b].artist.to_lowercase(), albums[b].title.to_lowercase())));
    let mut remap = vec![0; albums.len()];
    for (new, &old) in order.iter().enumerate() {
        remap[old] = new;
    }
    let mut sorted: Vec<Album> = order.iter().map(|&o| std::mem::take(&mut albums[o])).collect();
    for t in &mut tracks {
        t.album_index = remap[t.album_index];
    }
    // Songs view order: album order, then track order.
    let mut song_order: Vec<usize> = sorted.iter().flat_map(|a| a.tracks.iter().copied()).collect();
    let mut new_index = vec![0; tracks.len()];
    for (n, &o) in song_order.iter().enumerate() {
        new_index[o] = n;
    }
    let tracks: Vec<Track> = {
        let mut slots: Vec<Option<Track>> = tracks.into_iter().map(Some).collect();
        song_order.iter_mut().map(|o| slots[*o].take().unwrap()).collect()
    };
    for a in &mut sorted {
        for t in &mut a.tracks {
            *t = new_index[*t];
        }
    }
    Library { roots, tracks, albums: sorted, scan_ms: 0 }
}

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
        if let Ok(b) = std::fs::read(dir.join(name)) {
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
