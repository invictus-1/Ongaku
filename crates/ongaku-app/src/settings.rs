//! What Ongaku remembers between runs: %APPDATA%\Ongaku\settings.txt, one `key = value` a line.

use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Settings {
    pub theme: String,
    pub volume: f32,
    pub exclusive: bool,
    /// The Deck layout instead of Modern.
    pub deck: bool,
    pub roots: Vec<PathBuf>,
    /// Folders whose contents are audiobooks.
    pub book_roots: Vec<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { theme: "studio".into(), volume: 0.8, exclusive: false, deck: false, roots: Vec::new(), book_roots: Vec::new() }
    }
}

fn path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Ongaku").join("settings.txt"))
}

impl Settings {
    pub fn load() -> Self {
        let mut s = Self::default();
        let Some(text) = path().and_then(|p| std::fs::read_to_string(p).ok()) else {
            return s;
        };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "theme" => s.theme = v.to_string(),
                "volume" => s.volume = v.parse().unwrap_or(s.volume),
                "exclusive" => s.exclusive = v == "true",
                "layout" => s.deck = v == "deck",
                "folder" => s.roots.push(PathBuf::from(v)),
                "book_folder" => s.book_roots.push(PathBuf::from(v)),
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) {
        let Some(p) = path() else { return };
        let layout = if self.deck { "deck" } else { "modern" };
        let mut out = format!("theme = {}\nvolume = {:.3}\nexclusive = {}\nlayout = {layout}\n", self.theme, self.volume, self.exclusive);
        for r in &self.roots {
            out += &format!("folder = {}\n", r.display());
        }
        for r in &self.book_roots {
            out += &format!("book_folder = {}\n", r.display());
        }
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(p, out);
    }
}
