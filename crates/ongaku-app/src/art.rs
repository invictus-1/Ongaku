//! Cover art: decoded off the UI thread at two sizes, kept on disk as small JPEGs so each cover is
//! decoded from its file once, and in memory only while it is on screen (least recently used go
//! first). Albums without a cover get the design's placeholder art, drawn in the theme's colours.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crossbeam_channel::{Receiver, Sender};
use egui::{Color32, ColorImage, TextureHandle, TextureId, TextureOptions};
use resvg::{tiny_skia, usvg};

use crate::theme::{Theme, hex};

/// Small for list rows, thumbnails for tiles and the player bar (art-md at 1.5×), large for the
/// hero and Deck.
const SMALL_PX: u32 = 96;
const THUMB_PX: u32 = 256;
const LARGE_PX: u32 = 512;
const PLACEHOLDER_PX: u32 = 256;
/// Textures kept: enough for a screen of tiles and some scrolling either way.
const KEEP_SMALL: usize = 240;
const KEEP_THUMBS: usize = 160;
const KEEP_LARGE: usize = 6;
const UPLOADS_PER_FRAME: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Size {
    Small,
    Thumb,
    Large,
}

impl Size {
    fn px(self) -> u32 {
        match self {
            Size::Small => SMALL_PX,
            Size::Thumb => THUMB_PX,
            Size::Large => LARGE_PX,
        }
    }

    /// The size to load for art drawn `points` wide.
    pub fn for_points(points: f32, ppp: f32) -> Self {
        let px = points * ppp;
        if px <= SMALL_PX as f32 + 4.0 {
            Size::Small
        } else if px <= THUMB_PX as f32 + 8.0 {
            Size::Thumb
        } else {
            Size::Large
        }
    }
}

/// What identifies an album's cover: its stable key, a file to read it from, and that file's
/// modified time (a new cover means a new cache entry).
#[derive(Clone, Copy)]
pub struct CoverRef<'a> {
    pub key: u64,
    pub file: &'a Path,
    pub stamp: i64,
    pub title: &'a str,
}

/// The theme and the colours it is drawn in (an accent override changes them).
fn look_key(t: &Theme) -> u64 {
    let c = |c: Color32| u32::from_le_bytes(c.to_array()) as u64;
    ((t.index as u64) << 56) ^ (c(t.p.accent) << 24) ^ c(t.p.surface_raised) ^ (c(t.p.ink_faint) << 8)
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Key {
    Cover(u64, Size),
    Placeholder(u32, u64, bool),
    Logo(u64),
}

enum Job {
    Cover { key: u64, size: Size, file: PathBuf, stamp: i64 },
    Placeholder { hash: u32, theme: Box<Theme>, small: bool },
}

struct Done {
    key: Key,
    image: Option<(ColorImage, Option<Color32>)>,
}

enum Entry {
    Loading,
    Ready(TextureHandle, Option<Color32>),
    Missing,
}

/// What is still to be loaded. The covers asked for last come first, those asked for together in
/// their order: after a quick scroll the ones on screen don't wait for all that went by.
struct Waiting<T>(Mutex<Vec<(u64, T)>>);

impl<T> Waiting<T> {
    fn put(&self, frame: u64, job: T) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).push((frame, job));
    }

    fn next(&self) -> Option<T> {
        let mut jobs = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let newest = jobs.last()?.0;
        let first = jobs.partition_point(|j| j.0 < newest);
        Some(jobs.remove(first).1)
    }
}

#[test]
fn the_covers_on_screen_come_first() {
    let w = Waiting(Mutex::default());
    for (frame, cover) in [(1, "a"), (1, "b"), (2, "c"), (5, "d"), (5, "e")] {
        w.put(frame, cover);
    }
    assert_eq!((w.next(), w.next()), (Some("d"), Some("e")));
    w.put(6, "f");
    assert_eq!([w.next(), w.next(), w.next(), w.next(), w.next()], [Some("f"), Some("c"), Some("a"), Some("b"), None]);
}

pub struct ArtCache {
    waiting: Arc<Waiting<Job>>,
    /// One for each job put in there.
    tx: Sender<()>,
    rx: Receiver<Done>,
    map: HashMap<Key, (Entry, u64)>,
    frame: u64,
}

fn cache_dir() -> PathBuf {
    crate::store::data_dir().join("art")
}

fn cache_file(key: u64, stamp: i64, size: Size) -> PathBuf {
    cache_dir().join(format!("{key:016x}-{stamp:x}-{}.jpg", size.px()))
}

/// The large cached cover for the media overlay, if it has been made.
pub fn cached_large(c: CoverRef) -> Option<Vec<u8>> {
    std::fs::read(cache_file(c.key, c.stamp, Size::Large)).ok()
}

impl ArtCache {
    pub fn new(ctx: &egui::Context) -> Self {
        let (tx, jobs) = crossbeam_channel::unbounded::<()>();
        let waiting = Arc::new(Waiting(Mutex::default()));
        let (dtx, rx) = crossbeam_channel::unbounded::<Done>();
        let _ = std::fs::create_dir_all(cache_dir());
        for i in 0..2 {
            let (jobs, dtx, ctx, waiting) = (jobs.clone(), dtx.clone(), ctx.clone(), waiting.clone());
            std::thread::Builder::new()
                .name(format!("ongaku-art-{i}"))
                .spawn(move || {
                    while let Ok(()) = jobs.recv() {
                        let Some(job) = waiting.next() else { continue };
                        let done = match job {
                            // A picture or tag that makes its reader panic is a missing cover.
                            Job::Cover { key, size, file, stamp } => Done { key: Key::Cover(key, size), image: ongaku_problems::caught(|| load_cover(key, size, &file, stamp)).unwrap_or(None) },
                            Job::Placeholder { hash, theme, small } => Done { key: Key::Placeholder(hash, look_key(&theme), small), image: Some((placeholder(hash, &theme, small), None)) },
                        };
                        if dtx.send(done).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                })
                .expect("art thread");
        }
        Self { waiting, tx, rx, map: HashMap::new(), frame: 0 }
    }

    /// Takes finished images and lets go of textures not drawn for a while.
    pub fn poll(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        // A few covers a frame: a screenful arriving at once would make one long frame of uploads.
        for _ in 0..UPLOADS_PER_FRAME {
            let Ok(d) = self.rx.try_recv() else { break };
            let name = format!("{:?}", d.key);
            let entry = match d.image {
                Some((img, tint)) => Entry::Ready(ctx.load_texture(name, img, TextureOptions::LINEAR), tint),
                None => Entry::Missing,
            };
            let used = self.map.get(&d.key).map_or(self.frame, |e| e.1);
            self.map.insert(d.key, (entry, used));
        }
        if !self.rx.is_empty() {
            ctx.request_repaint();
        }
        for (keep, pick) in [(KEEP_SMALL, Size::Small), (KEEP_THUMBS, Size::Thumb), (KEEP_LARGE, Size::Large)] {
            let mut ready: Vec<(u64, Key)> = self
                .map
                .iter()
                .filter(|(k, e)| matches!(e.0, Entry::Ready(..)) && (matches!(k, Key::Cover(_, s) if *s == pick) || (pick == Size::Thumb && matches!(k, Key::Placeholder(_, _, false))) || (pick == Size::Small && matches!(k, Key::Placeholder(_, _, true)))))
                .map(|(k, e)| (e.1, k.clone()))
                .collect();
            if ready.len() > keep {
                ready.sort_by_key(|r| r.0);
                // Newest first; past the first `keep`, drop what wasn't drawn in the last frames.
                for (used, k) in ready.iter().rev().skip(keep) {
                    if used + 2 < self.frame {
                        self.map.remove(k);
                    }
                }
            }
        }
    }

    /// The cover at `size` (asking for it if needed), or the other size while it loads, or the
    /// placeholder when there is none; with the cover's colour.
    pub fn get(&mut self, c: CoverRef, size: Size, theme: &Theme) -> Option<(TextureId, Option<Color32>)> {
        let frame = self.frame;
        let key = Key::Cover(c.key, size);
        let state = match self.map.get_mut(&key) {
            Some((e, used)) => {
                *used = frame;
                match e {
                    Entry::Ready(t, tint) => return Some((t.id(), *tint)),
                    Entry::Loading => 0,
                    Entry::Missing => 1,
                }
            }
            None => {
                self.map.insert(key, (Entry::Loading, frame));
                self.ask(Job::Cover { key: c.key, size, file: c.file.to_path_buf(), stamp: c.stamp });
                0
            }
        };
        if state == 1 {
            return self.placeholder_at(c.title, theme, size == Size::Small).map(|id| (id, None));
        }
        for other in [Size::Thumb, Size::Large, Size::Small] {
            if other == size {
                continue;
            }
            if let Some((Entry::Ready(t, tint), used)) = self.map.get_mut(&Key::Cover(c.key, other)) {
                *used = frame;
                return Some((t.id(), *tint));
            }
        }
        None
    }

    fn ask(&self, job: Job) {
        self.waiting.put(self.frame, job);
        let _ = self.tx.send(());
    }

    pub fn placeholder(&mut self, title: &str, theme: &Theme) -> Option<TextureId> {
        self.placeholder_at(title, theme, false)
    }

    /// `small`: drawn at the list rows' size.
    fn placeholder_at(&mut self, title: &str, theme: &Theme, small: bool) -> Option<TextureId> {
        let frame = self.frame;
        let key = Key::Placeholder(hash(title), look_key(theme), small);
        match self.map.get_mut(&key) {
            Some((Entry::Ready(t, _), used)) => {
                *used = frame;
                Some(t.id())
            }
            Some(_) => None,
            None => {
                self.map.insert(key, (Entry::Loading, frame));
                self.ask(Job::Placeholder { hash: hash(title), theme: Box::new(*theme), small });
                None
            }
        }
    }

    /// The Ongaku mark in this theme's accent.
    pub fn logo(&mut self, ctx: &egui::Context, t: &Theme, svg: &str) -> TextureId {
        let key = Key::Logo(look_key(t));
        if let Some((Entry::Ready(tex, _), _)) = self.map.get(&key) {
            return tex.id();
        }
        let px = (26.0 * ctx.pixels_per_point() * 2.0).ceil() as u32;
        let tex = ctx.load_texture(format!("logo-{}", t.id), render_svg(svg, px, px), TextureOptions::LINEAR);
        let id = tex.id();
        self.map.insert(key, (Entry::Ready(tex, None), u64::MAX));
        id
    }

    /// The colour a cover gives the scene; the placeholder's first colour when there is none.
    pub fn tint(&self, key: u64, title: &str, theme: &Theme) -> Color32 {
        for size in [Size::Large, Size::Thumb, Size::Small] {
            if let Some((Entry::Ready(_, Some(c)), _)) = self.map.get(&Key::Cover(key, size)) {
                return *c;
            }
        }
        let set = ART_SETS[((hash(title) >> 4) as usize) % ART_SETS.len()][0];
        match set {
            2 => theme.p.book,
            5 => theme.p.viz_mid,
            _ => theme.p.accent,
        }
    }
}

/// Lets go of cached covers that haven't been made or used for `days` (a retagged album leaves its
/// old ones behind). What is still in use is simply made again.
pub fn prune(days: u64) {
    for e in std::fs::read_dir(cache_dir()).into_iter().flatten().flatten() {
        let ours = e.path().extension().is_some_and(|x| x == "jpg" || x == "none");
        let old = e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|a| a.as_secs() > days * 86_400));
        if ours && old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// The design's string hash (FNV-1a over UTF-16 units), so placeholders match the mockups.
pub fn hash(s: &str) -> u32 {
    let mut x: u32 = 2166136261;
    for u in s.encode_utf16() {
        x ^= u as u32;
        x = x.wrapping_mul(16777619);
    }
    x
}

/// The cached JPEG if there is one; otherwise the cover from the file, shrunk, cached, and
/// marked as missing (an empty `.none` file) when the album has none.
fn load_cover(key: u64, size: Size, file: &Path, stamp: i64) -> Option<(ColorImage, Option<Color32>)> {
    let cached = cache_file(key, stamp, size);
    let none = cache_dir().join(format!("{key:016x}-{stamp:x}.none"));
    let img = if let Ok(img) = image::open(&cached) {
        img
    } else if let Some(img) = (size == Size::Small).then(|| image::open(cache_file(key, stamp, Size::Thumb)).ok()).flatten() {
        // A row's cover from the tile's cached one: no need to open the music file again.
        let img = img.thumbnail(SMALL_PX, SMALL_PX);
        if let Ok(f) = std::fs::File::create(&cached) {
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(f), 90);
            let _ = enc.encode_image(&img.to_rgb8());
        }
        img
    } else {
        // Still none, unless the folder changed since (a cover.jpg put there).
        let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        if let Some(noted) = modified(&none)
            && file.parent().and_then(modified).is_none_or(|t| t <= noted)
        {
            return None;
        }
        let Some(bytes) = crate::library::cover_bytes(file) else {
            // A drive that is away says nothing about the cover.
            if std::fs::File::open(file).is_ok() {
                let _ = std::fs::write(&none, b"");
            }
            return None;
        };
        // A cover claiming to be enormous isn't decoded (two art threads, each at full size).
        let mut reader = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(10_000);
        limits.max_image_height = Some(10_000);
        limits.max_alloc = Some(256 << 20);
        reader.limits(limits);
        let img = reader.decode().ok()?;
        let px = size.px();
        let img = if img.width().max(img.height()) > px { img.thumbnail(px, px) } else { img };
        let rgb = img.to_rgb8();
        if let Ok(f) = std::fs::File::create(&cached) {
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(f), 90);
            let _ = enc.encode_image(&rgb);
        }
        img
    };
    let rgba = img.to_rgba8();
    let tint = dominant(&rgba);
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some((ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()), tint))
}

/// The cover's most present vivid colour: hues binned and weighted by how colourful each pixel is.
fn dominant(img: &image::RgbaImage) -> Option<Color32> {
    let mut bins = [[0f32; 4]; 12];
    let step = ((img.width() * img.height()) as usize / 4096).max(1);
    for (i, p) in img.pixels().enumerate() {
        if i % step != 0 {
            continue;
        }
        let [r, g, b, _] = p.0;
        let (rf, gf, bf) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
        let max = rf.max(gf).max(bf);
        let min = rf.min(gf).min(bf);
        let sat = if max > 0.0 { (max - min) / max } else { 0.0 };
        let weight = sat * sat * max;
        if weight < 0.02 {
            continue;
        }
        let hue = if max == min {
            0.0
        } else if max == rf {
            ((gf - bf) / (max - min)).rem_euclid(6.0)
        } else if max == gf {
            (bf - rf) / (max - min) + 2.0
        } else {
            (rf - gf) / (max - min) + 4.0
        };
        let bin = &mut bins[((hue / 6.0 * 12.0) as usize).min(11)];
        bin[0] += rf * weight;
        bin[1] += gf * weight;
        bin[2] += bf * weight;
        bin[3] += weight;
    }
    let best = bins.iter().max_by(|a, b| a[3].total_cmp(&b[3]))?;
    if best[3] < 1.0 {
        return None;
    }
    let c = |v: f32| ((v / best[3]).clamp(0.0, 1.0) * 255.0) as u8;
    Some(Color32::from_rgb(c(best[0]), c(best[1]), c(best[2])))
}

/// Colour slots: 1 accent, 2 book, 3 ink, 4 surface-sunken, 5 viz-mid, 6 accent-soft, 7 book-soft.
const ART_SETS: [[u8; 4]; 5] = [[1, 2, 5, 4], [2, 1, 3, 4], [1, 5, 2, 6], [2, 5, 1, 7], [5, 1, 2, 4]];

fn slot(t: &Theme, n: u8) -> String {
    let p = t.p;
    let c = match n {
        1 => p.accent,
        2 => p.book,
        3 => p.ink,
        4 => p.surface_sunken,
        5 => p.viz_mid,
        6 => p.accent_soft,
        _ => p.book_soft,
    };
    // Soft colours are translucent: lay them on the sunken surface.
    let c = if c.a() < 255 { crate::theme::lerp_color(p.surface_sunken, Color32::from_rgb(c.r(), c.g(), c.b()), c.a() as f32 / 255.0) } else { c };
    hex(c)
}

/// The design's placeholder compositions (`COMPOSITIONS` in bundle.src.js).
fn placeholder_svg(k: u32, t: &Theme) -> String {
    let set = ART_SETS[((k >> 4) as usize) % ART_SETS.len()];
    let c: Vec<String> = set.iter().map(|&n| slot(t, n)).collect();
    let (c0, c1, c2, c3) = (&c[0], &c[1], &c[2], &c[3]);
    let body = match k % 5 {
        0 => format!(r#"<rect width="100" height="100" fill="{c3}"/><circle cx="58" cy="46" r="30" fill="{c0}"/><rect x="12" y="72" width="76" height="14" fill="{c1}"/>"#),
        1 => format!(
            r#"<rect width="100" height="100" fill="{c3}"/><rect y="58" width="100" height="8" fill="{c0}"/><rect y="66" width="100" height="8" fill="{c2}"/><rect y="74" width="100" height="8" fill="{c1}"/><circle cx="26" cy="30" r="10" fill="{c0}"/>"#
        ),
        2 => format!(
            r#"<rect width="100" height="100" fill="{c3}"/><path d="M0 50A50 50 0 0 1 50 0v50z" fill="{c0}"/><path d="M50 100a50 50 0 0 1 50-50v50z" fill="{c1}"/><path d="M50 50h50A50 50 0 0 1 50 100z" fill="{c2}"/>"#
        ),
        3 => format!(
            r#"<rect width="100" height="100" fill="{c3}"/><path d="M10 100a40 40 0 0 1 80 0z" fill="{c0}"/><rect x="62" y="14" width="24" height="24" rx="12" fill="{c1}"/><rect x="10" y="22" width="36" height="4" fill="{c2}"/>"#
        ),
        _ => {
            let mut s = format!(r#"<rect width="100" height="100" fill="{c3}"/>"#);
            for i in 0..8 {
                let h = 18 + (i * 37) % 52;
                let f = if i % 3 == 2 { c1 } else { c0 };
                s += &format!(r#"<rect x="{}" y="{}" width="6" height="{h}" rx="3" fill="{f}"/>"#, 10.0 + i as f32 * 10.5, 86 - h);
            }
            s
        }
    };
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">{body}</svg>"#)
}

fn placeholder(k: u32, t: &Theme, small: bool) -> ColorImage {
    let px = if small { SMALL_PX } else { PLACEHOLDER_PX };
    render_svg(&placeholder_svg(k, t), px, px)
}

pub fn render_svg(svg: &str, w: u32, h: u32) -> ColorImage {
    let mut pix = tiny_skia::Pixmap::new(w, h).unwrap();
    if let Ok(tree) = usvg::Tree::from_str(svg, &usvg::Options::default()) {
        let s = tree.size();
        resvg::render(&tree, tiny_skia::Transform::from_scale(w as f32 / s.width(), h as f32 / s.height()), &mut pix.as_mut());
    }
    ColorImage::from_rgba_premultiplied([w as usize, h as usize], pix.data())
}

#[cfg(test)]
mod tests {
    #[test]
    fn hash_matches_the_design() {
        // Values from bundle.src.js's hash(), run in node.
        assert_eq!(super::hash("Paper Lanterns"), 1389087610);
        assert_eq!(super::hash("夜の音"), 999127508);
    }

    /// Folder art is found, shrunk, cached as JPEG and read back from the cache; an album with no
    /// art is remembered so its files aren't opened again.
    #[test]
    fn covers_are_cached_and_missing_ones_remembered() {
        use super::*;
        let dir = std::env::temp_dir().join(format!("ongaku-art-{}", std::process::id()));
        let (with, without) = (dir.join("with"), dir.join("without"));
        std::fs::create_dir_all(&with).unwrap();
        std::fs::create_dir_all(&without).unwrap();
        // The only test that touches the data folder, so setting it here races nothing.
        unsafe { std::env::set_var("ONGAKU_DATA", dir.join("data")) };
        std::fs::create_dir_all(cache_dir()).unwrap();
        image::RgbImage::from_pixel(1200, 1200, image::Rgb([255, 107, 87])).save(with.join("folder.jpg")).unwrap();
        let (song, other) = (with.join("01.flac"), without.join("01.flac"));
        std::fs::write(&song, b"").unwrap();
        std::fs::write(&other, b"").unwrap();

        let (img, tint) = load_cover(7, Size::Thumb, &song, 42).expect("folder art");
        assert_eq!(img.size, [THUMB_PX as usize, THUMB_PX as usize]);
        let c = tint.expect("a vivid cover has a tint");
        assert!(c.r() > 200 && c.g() < 160, "tint {c:?}");
        assert!(cache_file(7, 42, Size::Thumb).exists());
        // From the cache now, even with the folder art gone.
        std::fs::remove_file(with.join("folder.jpg")).unwrap();
        assert!(load_cover(7, Size::Thumb, &song, 42).is_some());

        assert!(load_cover(8, Size::Thumb, &other, 42).is_none());
        assert!(cache_dir().join(format!("{:016x}-{:x}.none", 8, 42)).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod icon_assets {
    /// Renders the app icon from `assets/icon/*.svg` into the PNGs and the .ico beside them,
    /// which build.rs puts into the exe. Run after changing the SVGs:
    /// `cargo test -p ongaku-app icon_assets -- --ignored`.
    #[test]
    #[ignore]
    fn icon_assets() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("icon");
        let big = std::fs::read_to_string(dir.join("ongaku.svg")).unwrap();
        let small = std::fs::read_to_string(dir.join("ongaku-small.svg")).unwrap();
        use image::ImageEncoder;
        let mut entries = Vec::new();
        for px in [256u32, 64, 48, 40, 32, 24, 20, 16] {
            // Below 48 px the fine bars and the play arrow blur: the simpler drawing reads better.
            let img = super::render_svg(if px >= 48 { &big } else { &small }, px, px);
            let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
            let mut png = Vec::new();
            image::codecs::png::PngEncoder::new_with_quality(&mut png, image::codecs::png::CompressionType::Best, image::codecs::png::FilterType::Adaptive)
                .write_image(&rgba, px, px, image::ExtendedColorType::Rgba8)
                .unwrap();
            std::fs::write(dir.join(format!("{px}.png")), &png).unwrap();
            entries.push((px, png));
        }
        // The .ico: a directory of PNG images (Windows Vista and later read these at every size).
        let mut ico = Vec::new();
        ico.extend_from_slice(&[0, 0, 1, 0]);
        ico.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        let mut offset = 6 + 16 * entries.len() as u32;
        for (px, png) in &entries {
            let side = if *px >= 256 { 0 } else { *px as u8 };
            ico.extend_from_slice(&[side, side, 0, 0]);
            ico.extend_from_slice(&1u16.to_le_bytes());
            ico.extend_from_slice(&32u16.to_le_bytes());
            ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
            ico.extend_from_slice(&offset.to_le_bytes());
            offset += png.len() as u32;
        }
        for (_, png) in &entries {
            ico.extend_from_slice(png);
        }
        std::fs::write(dir.join("ongaku.ico"), ico).unwrap();
    }
}
