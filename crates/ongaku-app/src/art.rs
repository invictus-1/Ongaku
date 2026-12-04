//! Cover art: decoded off the UI thread, kept as textures, with the cover's colour for the scene.
//! Albums without a cover get the design's placeholder art, drawn in the theme's colours.

use std::collections::HashMap;
use std::path::PathBuf;

use crossbeam_channel::{Receiver, Sender};
use egui::{Color32, ColorImage, TextureHandle, TextureId, TextureOptions};
use resvg::{tiny_skia, usvg};

use crate::theme::{Theme, hex};

/// Longest side of a decoded cover, in pixels: enough for the 320 px now-playing art at 1.5×.
const COVER_PX: u32 = 512;
const PLACEHOLDER_PX: u32 = 256;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Key {
    Cover(usize),
    Placeholder(u32, usize),
    Logo(usize),
}

enum Job {
    Cover { generation: u64, album: usize, file: PathBuf },
    Placeholder { hash: u32, theme: usize },
}

struct Done {
    generation: u64,
    key: Key,
    image: Option<(ColorImage, Option<Color32>)>,
}

enum Entry {
    Loading,
    Ready(TextureHandle, Option<Color32>),
    Missing,
}

pub struct ArtCache {
    tx: Sender<Job>,
    rx: Receiver<Done>,
    map: HashMap<Key, Entry>,
    generation: u64,
}

impl ArtCache {
    pub fn new(ctx: &egui::Context) -> Self {
        let (tx, jobs) = crossbeam_channel::unbounded::<Job>();
        let (dtx, rx) = crossbeam_channel::unbounded::<Done>();
        for i in 0..2 {
            let (jobs, dtx, ctx) = (jobs.clone(), dtx.clone(), ctx.clone());
            std::thread::Builder::new()
                .name(format!("ongaku-art-{i}"))
                .spawn(move || {
                    while let Ok(job) = jobs.recv() {
                        let done = match job {
                            Job::Cover { generation, album, file } => Done { generation, key: Key::Cover(album), image: load_cover(&file) },
                            Job::Placeholder { hash, theme } => Done { generation: u64::MAX, key: Key::Placeholder(hash, theme), image: Some((placeholder(hash, &Theme::get(theme)), None)) },
                        };
                        if dtx.send(done).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                })
                .expect("art thread");
        }
        Self { tx, rx, map: HashMap::new(), generation: 0 }
    }

    /// Forget every cover (a new library was loaded). Placeholders stay.
    pub fn reset(&mut self) {
        self.generation += 1;
        self.map.retain(|k, _| matches!(k, Key::Placeholder(..) | Key::Logo(..)));
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(d) = self.rx.try_recv() {
            if d.generation != u64::MAX && d.generation != self.generation {
                continue;
            }
            let name = format!("{:?}", d.key);
            let entry = match d.image {
                Some((img, tint)) => Entry::Ready(ctx.load_texture(name, img, TextureOptions::LINEAR), tint),
                None => Entry::Missing,
            };
            self.map.insert(d.key, entry);
        }
    }

    /// The cover of `album` (asking for it if needed), or its placeholder; with the cover's colour.
    pub fn get(&mut self, album: usize, file: &std::path::Path, title: &str, theme: &Theme) -> Option<(TextureId, Option<Color32>)> {
        let key = Key::Cover(album);
        match self.map.get(&key) {
            Some(Entry::Ready(t, tint)) => return Some((t.id(), *tint)),
            Some(Entry::Loading) => {}
            Some(Entry::Missing) => return self.placeholder(title, theme).map(|id| (id, None)),
            None => {
                self.map.insert(key, Entry::Loading);
                let _ = self.tx.send(Job::Cover { generation: self.generation, album, file: file.to_path_buf() });
            }
        }
        None
    }

    pub fn placeholder(&mut self, title: &str, theme: &Theme) -> Option<TextureId> {
        let key = Key::Placeholder(hash(title), theme.index);
        match self.map.get(&key) {
            Some(Entry::Ready(t, _)) => Some(t.id()),
            Some(_) => None,
            None => {
                self.map.insert(key, Entry::Loading);
                let _ = self.tx.send(Job::Placeholder { hash: hash(title), theme: theme.index });
                None
            }
        }
    }

    /// The Ongaku mark in this theme's accent.
    pub fn logo(&mut self, ctx: &egui::Context, t: &Theme, svg: &str) -> TextureId {
        let key = Key::Logo(t.index);
        if let Some(Entry::Ready(tex, _)) = self.map.get(&key) {
            return tex.id();
        }
        let px = (26.0 * ctx.pixels_per_point() * 2.0).ceil() as u32;
        let tex = ctx.load_texture(format!("logo-{}", t.id), render_svg(svg, px, px), TextureOptions::LINEAR);
        let id = tex.id();
        self.map.insert(key, Entry::Ready(tex, None));
        id
    }

    /// The colour a cover gives the scene; the placeholder's first colour when there is none.
    pub fn tint(&self, album: usize, title: &str, theme: &Theme) -> Color32 {
        if let Some(Entry::Ready(_, Some(c))) = self.map.get(&Key::Cover(album)) {
            return *c;
        }
        let set = ART_SETS[((hash(title) >> 4) as usize) % ART_SETS.len()][0];
        match set {
            2 => theme.p.book,
            5 => theme.p.viz_mid,
            _ => theme.p.accent,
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

fn load_cover(file: &std::path::Path) -> Option<(ColorImage, Option<Color32>)> {
    let bytes = crate::library::cover_bytes(file)?;
    let img = image::load_from_memory(&bytes).ok()?;
    let img = if img.width().max(img.height()) > COVER_PX { img.thumbnail(COVER_PX, COVER_PX) } else { img };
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

fn placeholder(k: u32, t: &Theme) -> ColorImage {
    render_svg(&placeholder_svg(k, t), PLACEHOLDER_PX, PLACEHOLDER_PX)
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
}
