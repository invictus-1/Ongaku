//! What Ongaku remembers between runs: %APPDATA%\Ongaku\settings.json. The older settings.txt
//! (one `key = value` a line) is read once if there is no settings.json yet, and left in place.
//!
//! Every field has a default, so a file from an older or newer version still loads: missing
//! fields take their defaults and unknown ones are ignored.

use ongaku_words::{fill, key, tr};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ongaku_problems::{Detail, Problem, note as log_problem};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    /// Follow Windows' light or dark mode with these two themes.
    pub match_windows: bool,
    pub light_theme: String,
    pub dark_theme: String,
    /// The Deck layout instead of Modern.
    pub deck: bool,
    pub volume: f32,
    pub look: Look,
    pub playback: Playback,
    pub books: BookPrefs,
    pub keys: Keys,
    pub startup: Startup,
    /// How Songs and Albums are ordered.
    pub sort: Sorting,
    #[serde(rename = "music_folders")]
    pub roots: Vec<PathBuf>,
    /// Folders whose contents are audiobooks.
    #[serde(rename = "book_folders")]
    pub book_roots: Vec<PathBuf>,
    /// Pick up songs added, changed or removed in those folders while Ongaku is open.
    pub watch_folders: bool,
    pub mini: MiniPrefs,
    pub window: WindowState,
    /// The six extra themes are known here (false in a file from before 0.7.0).
    pub extra_themes: bool,
    /// "de", "ja" and so on. Empty, or one Ongaku doesn't speak: the same as Windows.
    pub language: String,
}

/// The mini player (Ctrl+M).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MiniPrefs {
    /// Floats over other windows.
    pub on_top: bool,
    /// How solid it is, in percent, while the pointer is elsewhere (100: always solid).
    pub opacity: u8,
}

impl Default for MiniPrefs {
    fn default() -> Self {
        Self { on_top: true, opacity: 100 }
    }
}

/// The main window as it was last left, to open the same way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowState {
    /// Open at the last size and place, maximized or full screen if it was.
    pub remember: bool,
    /// The normal (not maximized, not full screen) window's place and inner size, in points.
    pub pos: Option<[f32; 2]>,
    pub size: Option<[f32; 2]>,
    pub maximized: bool,
    pub fullscreen: bool,
    /// Closed while minimized: the size and place above are from before. Ongaku still opens
    /// restored (the suite's rule for a start by hand; it never starts with Windows).
    pub minimized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self { remember: true, pos: None, size: None, maximized: false, fullscreen: false, minimized: false }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "studio".into(),
            match_windows: false,
            light_theme: "liner".into(),
            dark_theme: "studio".into(),
            deck: false,
            volume: 0.8,
            look: Look::default(),
            playback: Playback::default(),
            books: BookPrefs::default(),
            keys: Keys::default(),
            startup: Startup::default(),
            sort: Sorting::default(),
            roots: Vec::new(),
            book_roots: Vec::new(),
            watch_folders: true,
            mini: MiniPrefs::default(),
            window: WindowState::default(),
            language: String::new(),
            extra_themes: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum VizPick {
    /// Each theme's own visualizer.
    #[default]
    Theme,
    Bars,
    Segments,
    Peaks,
    Line,
    Rain,
    Mirror,
    Off,
}

impl VizPick {
    pub const ALL: [VizPick; 8] = [VizPick::Theme, VizPick::Bars, VizPick::Segments, VizPick::Peaks, VizPick::Line, VizPick::Rain, VizPick::Mirror, VizPick::Off];
    pub const LABELS: [&str; 8] = [key("Theme"), key("Bars||visualizer"), key("LED"), key("Peaks||visualizer"), key("Line||visualizer"), key("Rain||visualizer"), key("Mirror||visualizer"), key("Off")];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Glow {
    #[default]
    On,
    Soft,
    Off,
}

/// How much the interface moves (design/project/motion.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Motion {
    /// Every detail: hovers, presses, selections, page entrances, pops, theme reveals.
    #[default]
    Full,
    /// Hovers fade and selections glide; nothing enters, pops or glitches.
    Calm,
    /// Everything appears in its final state.
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SceneMode {
    /// Moves with the music.
    #[default]
    Full,
    /// The picture without the moving layer.
    Still,
    /// The theme's colours only.
    Plain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Glass {
    Clear,
    #[default]
    Frosted,
    Solid,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub visualizer: VizPick,
    /// The visualizer strip across the Deck.
    pub strip: bool,
    pub glow: Glow,
    pub scene: SceneMode,
    /// The scene's glow takes the playing album's colour.
    pub follow_album: bool,
    pub glass: Glass,
    /// `#rrggbb`, replacing the theme's accent when it passes the contrast check.
    pub accent: Option<String>,
    /// Shorter rows in lists.
    pub compact: bool,
    /// Interface size, in percent (90 to 130).
    pub size: u32,
    pub motion: Motion,
    /// The twelve main themes show only their colours, without the drawn scene. The extra
    /// themes keep theirs.
    pub plain_background: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self { visualizer: VizPick::Theme, strip: true, glow: Glow::On, scene: SceneMode::Full, follow_album: true, glass: Glass::Frosted, accent: None, compact: false, size: 100, motion: Motion::Full, plain_background: false }
    }
}

impl Look {
    /// The scene as theme `t` shows it: plain for a main theme while Plain background is on.
    pub fn scene_for(&self, t: &crate::theme::Theme) -> SceneMode {
        if self.plain_background && t.is_main() { SceneMode::Plain } else { self.scene }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Rg {
    #[default]
    Off,
    Track,
    Album,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Playback {
    /// WASAPI exclusive mode: bit-perfect at 100% volume.
    pub exclusive: bool,
    /// Output device id; none follows the Windows default.
    pub device: Option<String>,
    pub replay_gain: Rg,
    /// dB added to tracks that have ReplayGain tags.
    pub preamp: f32,
    pub eq: bool,
    /// dB per band: 31, 62, 125, 250, 500 Hz, 1, 2, 4, 8, 16 kHz.
    pub bands: [f32; 10],
    /// Ask LRCLIB for lyrics a song doesn't have beside it or inside it (off unless turned on).
    pub lyrics_online: bool,
    /// Let the volume go past 100% (to 125%), with a limiter so loud parts don't clip.
    pub boost: bool,
    /// Seconds one song fades into the next; 0 is gapless.
    pub crossfade: f32,
    /// Songs from the same folder still meet gaplessly when crossfade is on.
    pub crossfade_albums: bool,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            exclusive: false,
            device: None,
            replay_gain: Rg::Off,
            preamp: 0.0,
            eq: false,
            bands: [0.0; 10],
            lyrics_online: false,
            boost: false,
            crossfade: 0.0,
            crossfade_albums: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BookPrefs {
    /// Seconds the back and forward buttons move.
    pub skip_back: u32,
    pub skip_forward: u32,
    /// Seconds a book starts before where it stopped.
    pub rewind: u32,
    /// Speed for a book heard for the first time.
    pub speed: f32,
}

impl Default for BookPrefs {
    fn default() -> Self {
        Self { skip_back: 30, skip_forward: 30, rewind: 5, speed: 1.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Keys {
    /// Action id → keys, inside Ongaku. Actions not listed keep their default.
    pub app: BTreeMap<String, String>,
    /// Hotkeys that work while another app has focus.
    pub global_on: bool,
    pub global: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Startup {
    /// "last", or a view name ("songs", "albums", "shelf", ...).
    pub view: String,
    /// Bring back the queue and the book, paused where they were.
    pub resume: bool,
    /// Ask GitHub for a newer release at start (once a day).
    pub check_updates: bool,
}

impl Default for Startup {
    fn default() -> Self {
        Self { view: "last".into(), resume: true, check_updates: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SongSort {
    /// By artist, then album, then track number: the library's own order.
    #[default]
    Artist,
    Title,
    Album,
    Added,
    Modified,
    Plays,
    Length,
    Year,
}

impl SongSort {
    pub const ALL: [SongSort; 8] = [SongSort::Artist, SongSort::Title, SongSort::Album, SongSort::Added, SongSort::Modified, SongSort::Plays, SongSort::Length, SongSort::Year];
    pub const LABELS: [&str; 8] = [key("Artist"), key("Title"), key("Album"), key("Date added"), key("Date modified"), key("Plays"), key("Length"), key("Year")];
    /// The order each sort means first, and reversed.
    pub const WAYS: [(&str, &str); 8] = [
        (key("A to Z"), key("Z to A")),
        (key("A to Z"), key("Z to A")),
        (key("A to Z"), key("Z to A")),
        (key("newest first"), key("oldest first")),
        (key("newest first"), key("oldest first")),
        (key("most played first"), key("least played first")),
        (key("longest first"), key("shortest first")),
        (key("newest first"), key("oldest first")),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AlbumSort {
    #[default]
    Artist,
    Title,
    Year,
    Added,
    Plays,
    Length,
}

impl AlbumSort {
    pub const ALL: [AlbumSort; 6] = [AlbumSort::Artist, AlbumSort::Title, AlbumSort::Year, AlbumSort::Added, AlbumSort::Plays, AlbumSort::Length];
    pub const LABELS: [&str; 6] = [key("Artist"), key("Title"), key("Year"), key("Date added"), key("Plays"), key("Length")];
    pub const WAYS: [(&str, &str); 6] = [
        (key("A to Z"), key("Z to A")),
        (key("A to Z"), key("Z to A")),
        (key("newest first"), key("oldest first")),
        (key("newest first"), key("oldest first")),
        (key("most played first"), key("least played first")),
        (key("longest first"), key("shortest first")),
    ];
}

/// A sort, and whether it runs the other way from its usual one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Sorting {
    pub songs: SongSort,
    pub songs_reversed: bool,
    pub albums: AlbumSort,
    pub albums_reversed: bool,
}

static NOTE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// settings.json is there but couldn't be read: nothing may be written over it.
static FROZEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Writes `file` whole: through a temporary file that has reached the disk before it takes the
/// place, so neither a crash nor a power cut leaves half a file or an empty one.
pub fn write_whole(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(".tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, file)
}

/// Reads a file another program (a backup, a virus scanner) may be holding for a moment.
fn read_patiently(file: &Path) -> std::io::Result<Vec<u8>> {
    let mut tries = 0;
    loop {
        match std::fs::read(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && tries < 20 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            r => return r,
        }
    }
}

/// Speaks the language that was chosen. Asked before the settings are read, as that may have something to say.
pub fn speak(dir: Option<&Path>) {
    let chosen = |file: &str| -> Option<String> {
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(dir?.join(file)).ok()?).ok()?;
        Some(v.get("language")?.as_str()?.to_string())
    };
    let tag = chosen("settings.json").or_else(|| chosen("settings.json.prev"));
    ongaku_words::speak(tag.as_deref().and_then(ongaku_words::Lang::from_tag));
}

/// Keeps `msg` to tell the listener once the window is up.
pub fn note(msg: String) {
    log::warn!("{msg}");
    let mut n = NOTE.lock().unwrap();
    *n = Some(joined(n.take(), msg));
}

fn joined(before: Option<String>, msg: String) -> String {
    match before {
        // The settings are read twice at a start, and say the same both times.
        Some(before) if before.lines().any(|l| l == msg) => before,
        Some(before) => format!("{before}\n{msg}"),
        None => msg,
    }
}

/// What went wrong reading the settings, once (to tell the listener).
pub fn load_note() -> Option<String> {
    NOTE.lock().ok()?.take()
}

/// Settings from JSON that doesn't fully read: each value is laid over the defaults and kept if
/// the whole still reads, going into sections value by value. None if it isn't JSON at all.
/// The second part names what was left out.
fn salvage(text: &str) -> Option<(Settings, Vec<String>)> {
    use serde_json::Value;
    let given: Value = serde_json::from_str(text).ok()?;
    given.as_object()?;
    let mut acc = serde_json::to_value(Settings::default()).ok()?;
    let mut dropped = Vec::new();
    fn fits(v: &Value) -> bool {
        serde_json::from_value::<Settings>(v.clone()).is_ok()
    }
    fn put(root: &mut Value, at: &[String], val: Value) -> bool {
        let Some((last, parent)) = at.split_last() else { return false };
        let mut node = root;
        for k in parent {
            match node.get_mut(k.as_str()) {
                Some(n) => node = n,
                None => return false,
            }
        }
        match node.as_object_mut() {
            Some(o) => {
                o.insert(last.clone(), val);
                true
            }
            None => false,
        }
    }
    fn merge(acc: &mut Value, at: Vec<String>, val: &Value, dropped: &mut Vec<String>) {
        let mut trial = acc.clone();
        if put(&mut trial, &at, val.clone()) && fits(&trial) {
            *acc = trial;
            return;
        }
        match val.as_object() {
            Some(o) if !o.is_empty() => {
                for (k, v) in o {
                    let mut next = at.clone();
                    next.push(k.clone());
                    merge(acc, next, v, dropped);
                }
            }
            _ => dropped.push(at.join(".")),
        }
    }
    if let Some(o) = given.as_object() {
        for (k, v) in o {
            merge(&mut acc, vec![k.clone()], v, &mut dropped);
        }
    }
    let s = serde_json::from_value(acc).ok()?;
    Some((s, dropped))
}

/// `%APPDATA%\Ongaku`.
pub fn dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Ongaku"))
}

impl Settings {
    /// A theme file that was there before an extra theme took its name keeps being chosen.
    /// Once only: afterwards the plain name means the built-in one.
    pub fn keep_custom_themes(&mut self, customs: &[crate::theme::Custom]) {
        if std::mem::replace(&mut self.extra_themes, true) {
            return;
        }
        for id in [&mut self.theme, &mut self.light_theme, &mut self.dark_theme] {
            let own = format!("{id}-custom");
            if crate::theme::THEME_IDS[crate::theme::EXTRA_FROM..].contains(&id.as_str()) && customs.iter().any(|c| c.theme.id == own) {
                *id = own;
            }
        }
    }

    pub fn load() -> Self {
        dir().map_or_else(Self::default, |d| Self::load_from(&d))
    }

    pub fn load_from(dir: &Path) -> Self {
        let json = dir.join("settings.json");
        // The last file that read well, for when this one is damaged or gone.
        let prev = dir.join("settings.json.prev");
        let before = || std::fs::read(&prev).ok().and_then(|b| serde_json::from_slice::<Settings>(&b).ok());
        let bytes = match read_patiently(&json) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if let Some(s) = before() {
                    note(tr("The settings file was gone, so Ongaku uses the settings from its start before.").into());
                    return s.clean();
                }
                return std::fs::read_to_string(dir.join("settings.txt")).map_or_else(|_| Self::default(), |t| Self::from_txt(&t));
            }
            Err(e) => {
                FROZEN.store(true, std::sync::atomic::Ordering::Relaxed);
                log_problem(Problem::SettingsRead, &e);
                note(fill("settings.json couldn't be read ({error}), so Ongaku started with its defaults. Nothing you change is saved until it restarts.", &[("error", &e)]));
                return Self::default();
            }
        };
        let text = String::from_utf8_lossy(&bytes);
        if let Ok(s) = serde_json::from_str::<Settings>(&text) {
            // One that names no folders says less than a copy that does.
            let folders = |s: &Settings| !s.roots.is_empty() || !s.book_roots.is_empty();
            if std::fs::read(&prev).ok().as_ref() != Some(&bytes) && (folders(&s) || !before().is_some_and(|b| folders(&b))) {
                let _ = write_whole(&prev, &bytes);
            }
            return s.clean();
        }
        // A hand edit went wrong: a copy of the file is kept to fix, and everything that still
        // reads is kept rather than starting over (a reset would also forget the music folders).
        let _ = std::fs::copy(&json, dir.join("settings.json.bad"));
        log_problem(Problem::SettingsRead, Detail::None);
        match salvage(&text) {
            Some((s, dropped)) => {
                note(fill("Part of settings.json couldn't be read ({what}), so that part is back to its defaults. The file as it was is in settings.json.bad.", &[("what", &dropped.join(", "))]));
                s.clean()
            }
            None if let Some(s) = before() => {
                note(tr("settings.json was damaged, so Ongaku uses the settings from its start before. The damaged file is in settings.json.bad.").into());
                s.clean()
            }
            None => {
                note(tr("settings.json couldn't be read, so Ongaku started with its defaults. The file as it was is in settings.json.bad.").into());
                Self::default()
            }
        }
    }

    /// The first settings file: `key = value` lines.
    fn from_txt(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "theme" => s.theme = v.to_string(),
                "volume" => s.volume = v.parse().unwrap_or(s.volume),
                "exclusive" => s.playback.exclusive = v == "true",
                "layout" => s.deck = v == "deck",
                "folder" => s.roots.push(PathBuf::from(v)),
                "book_folder" => s.book_roots.push(PathBuf::from(v)),
                _ => {}
            }
        }
        s.clean()
    }

    /// Values a hand-edited file might have put out of range.
    fn clean(mut self) -> Self {
        let top = if self.playback.boost { ongaku_engine::MAX_VOLUME } else { 1.0 };
        self.volume = if self.volume.is_finite() { self.volume.clamp(0.0, top) } else { 0.8 };
        self.mini.opacity = self.mini.opacity.clamp(30, 100);
        let w = &mut self.window;
        w.pos = w.pos.filter(|p| p.iter().all(|v| v.is_finite() && v.abs() < 100_000.0));
        w.size = w.size.filter(|s| s.iter().all(|v| v.is_finite())).map(|s| [s[0].clamp(960.0, 16_000.0), s[1].clamp(640.0, 16_000.0)]);
        self.playback.crossfade = if self.playback.crossfade.is_finite() { self.playback.crossfade.clamp(0.0, 12.0) } else { 0.0 };
        self.look.size = self.look.size.clamp(90, 130);
        for b in &mut self.playback.bands {
            *b = if b.is_finite() { b.clamp(-12.0, 12.0) } else { 0.0 };
        }
        self.playback.preamp = if self.playback.preamp.is_finite() { self.playback.preamp.clamp(-12.0, 12.0) } else { 0.0 };
        self.books.speed = if self.books.speed.is_finite() { self.books.speed.clamp(0.5, 3.0) } else { 1.0 };
        self.books.skip_back = self.books.skip_back.clamp(5, 300);
        self.books.skip_forward = self.books.skip_forward.clamp(5, 300);
        self.books.rewind = self.books.rewind.min(60);
        self
    }

    /// False if they couldn't be written.
    pub fn save(&self) -> bool {
        dir().is_none_or(|d| self.save_to(&d))
    }

    /// Writes settings.json whole, through a temporary file, so a crash never leaves half a file.
    pub fn save_to(&self, dir: &Path) -> bool {
        let Ok(text) = serde_json::to_string_pretty(self) else { return true };
        let file = dir.join("settings.json");
        if FROZEN.load(std::sync::atomic::Ordering::Relaxed) || std::fs::read(&file).is_ok_and(|old| old == text.as_bytes()) {
            return true;
        }
        let _ = std::fs::create_dir_all(dir);
        if let Err(e) = write_whole(&file, text.as_bytes()) {
            log::warn!("settings: {e}");
            log_problem(Problem::SettingsSave, &e);
            return false;
        }
        true
    }

    /// The engine's view of the playback settings.
    pub fn dsp(&self) -> ongaku_engine::Dsp {
        let p = &self.playback;
        ongaku_engine::Dsp {
            eq: p.eq,
            bands: p.bands,
            replay_gain: match p.replay_gain {
                Rg::Off => ongaku_engine::ReplayGain::Off,
                Rg::Track => ongaku_engine::ReplayGain::Track,
                Rg::Album => ongaku_engine::ReplayGain::Album,
            },
            preamp: p.preamp,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bad_value_keeps_the_rest() {
        let dir = std::env::temp_dir().join(format!("ongaku-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = Settings { roots: vec![PathBuf::from("D:/Music")], volume: 0.5, ..Settings::default() };
        let mut v = serde_json::to_value(&good).unwrap();
        v["look"]["glass"] = serde_json::Value::String("frosty-nonsense".into());
        v["volume"] = serde_json::Value::String("loud".into());
        std::fs::write(dir.join("settings.json"), v.to_string()).unwrap();
        let s = Settings::load_from(&dir);
        assert_eq!(s.roots, good.roots);
        assert!(dir.join("settings.json.bad").is_file() && dir.join("settings.json").is_file());
        assert!(load_note().is_some_and(|n| n.contains("volume") && n.contains("look.glass")), "the note names what was left out");
        // Not JSON at all: the last good settings, or defaults; the file kept.
        good.save_to(&dir);
        assert_eq!(Settings::load_from(&dir).roots, good.roots);
        std::fs::write(dir.join("settings.json"), [0u8; 300]).unwrap();
        assert_eq!(Settings::load_from(&dir).roots, good.roots, "the copy of the last good file");
        std::fs::remove_file(dir.join("settings.json.prev")).unwrap();
        std::fs::write(dir.join("settings.json"), "{ roots: oops").unwrap();
        assert_eq!(Settings::load_from(&dir).roots, Vec::<PathBuf>::new());
        assert!(dir.join("settings.json").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The file went (a cleaning program, a crash while a sync program moved it); the copy didn't.
    #[test]
    fn a_missing_file_gives_way_to_its_copy() {
        let dir = temp("missing");
        std::fs::create_dir_all(&dir).unwrap();
        let good = Settings { roots: vec![PathBuf::from("D:/Music")], ..Settings::default() };
        good.save_to(&dir);
        Settings::load_from(&dir);
        std::fs::remove_file(dir.join("settings.json")).unwrap();
        for _ in 0..2 {
            assert_eq!(Settings::load_from(&dir).roots, good.roots);
        }
        let copy = std::fs::read(dir.join("settings.json.prev")).unwrap();
        assert_eq!(serde_json::from_slice::<Settings>(&copy).unwrap().roots, good.roots);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The language that was chosen is spoken at the next start; an unknown or damaged one is Windows' own.
    #[test]
    fn the_language_is_kept() {
        let dir = temp("language");
        std::fs::create_dir_all(&dir).unwrap();
        let windows = {
            ongaku_words::speak(None);
            ongaku_words::lang()
        };
        for l in ongaku_words::Lang::ALL {
            Settings { language: l.tag().into(), ..Settings::default() }.save_to(&dir);
            assert_eq!(Settings::load_from(&dir).language, l.tag());
            speak(Some(&dir));
            assert_eq!(ongaku_words::lang(), l);
        }
        for bad in ["\"\"", "\"xx\"", "\"../de\"", "7", "null"] {
            std::fs::write(dir.join("settings.json"), format!("{{\"language\": {bad}, \"volume\": 0.5}}")).unwrap();
            let _ = std::fs::remove_file(dir.join("settings.json.prev"));
            speak(Some(&dir));
            assert_eq!(ongaku_words::lang(), windows, "{bad}");
            assert_eq!(Settings::load_from(&dir).volume, 0.5, "{bad}: the rest stays");
        }
        // The file is damaged altogether: its copy still knows.
        Settings { language: "ja".into(), roots: vec![PathBuf::from("D:/Music")], ..Settings::default() }.save_to(&dir);
        Settings::load_from(&dir);
        std::fs::write(dir.join("settings.json"), [0u8; 40]).unwrap();
        speak(Some(&dir));
        assert_eq!(ongaku_words::lang(), ongaku_words::Lang::Ja);
        ongaku_words::set(ongaku_words::Lang::En);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_message_is_told_once() {
        let mut said = None;
        for m in ["one", "two", "one"] {
            said = Some(joined(said, m.into()));
        }
        assert_eq!(said.unwrap(), "one\ntwo");
    }

    /// A settings file without folders, whatever made it, is no reason to forget the ones the copy has.
    #[test]
    fn the_copy_is_never_replaced_by_less() {
        let dir = temp("less");
        std::fs::create_dir_all(&dir).unwrap();
        let good = Settings { roots: vec![PathBuf::from("D:/Music")], ..Settings::default() };
        good.save_to(&dir);
        Settings::load_from(&dir);
        Settings::default().save_to(&dir);
        assert!(Settings::load_from(&dir).roots.is_empty());
        std::fs::write(dir.join("settings.json"), [0u8; 300]).unwrap();
        assert_eq!(Settings::load_from(&dir).roots, good.roots);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ongaku-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_old_file_is_read_once_and_kept() {
        let d = temp("migrate");
        std::fs::write(d.join("settings.txt"), "theme = netrunner\nvolume = 0.650\nexclusive = true\nlayout = deck\nfolder = D:\\Music\nbook_folder = D:\\Books\n").unwrap();
        let s = Settings::load_from(&d);
        assert_eq!(s.theme, "netrunner");
        assert!((s.volume - 0.65).abs() < 1e-6);
        assert!(s.playback.exclusive && s.deck);
        assert_eq!(s.roots, vec![PathBuf::from("D:\\Music")]);
        assert_eq!(s.book_roots, vec![PathBuf::from("D:\\Books")]);
        s.save_to(&d);
        assert!(d.join("settings.txt").exists(), "the old file stays as it was");
        assert_eq!(Settings::load_from(&d), s, "settings.json wins from now on");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn missing_and_unknown_fields_and_bad_values() {
        let d = temp("partial");
        std::fs::write(d.join("settings.json"), r#"{ "theme": "kissa", "look": { "size": 400, "glass": "solid" }, "playback": { "bands": [99, 0, 0, 0, 0, 0, 0, 0, 0, -3] }, "from_the_future": 1 }"#).unwrap();
        let s = Settings::load_from(&d);
        assert_eq!(s.theme, "kissa");
        assert_eq!(s.look.size, 130);
        assert_eq!(s.look.glass, Glass::Solid);
        assert_eq!(s.look.scene, SceneMode::Full);
        assert_eq!(s.playback.bands[0], 12.0);
        assert_eq!(s.playback.bands[9], -3.0);
        assert_eq!(s.books.skip_back, 30);
        std::fs::write(d.join("settings.json"), "{ not json").unwrap();
        std::fs::remove_file(d.join("settings.json.prev")).unwrap();
        assert_eq!(Settings::load_from(&d), Settings::default());
        assert!(d.join("settings.json.bad").exists(), "a broken file is kept aside, not overwritten");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn plain_background_is_kept_and_off_in_an_older_file() {
        let d = temp("plain");
        let mut s = Settings::default();
        assert!(!s.look.plain_background, "off unless turned on");
        s.look.plain_background = true;
        s.save_to(&d);
        assert!(Settings::load_from(&d).look.plain_background);
        // A file from before the switch: no such field, in a look that has others.
        std::fs::write(d.join("settings.json"), r#"{ "theme": "club", "look": { "scene": "still", "glass": "clear" } }"#).unwrap();
        let old = Settings::load_from(&d);
        assert_eq!((old.theme.as_str(), old.look.scene, old.look.glass), ("club", SceneMode::Still, Glass::Clear));
        assert!(!old.look.plain_background);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn plain_background_leaves_the_extra_themes_their_scenes() {
        use crate::theme::{EXTRA_FROM, THEME_COUNT, Theme};
        let mut look = Look::default();
        for t in Theme::all() {
            assert_eq!(look.scene_for(&t), SceneMode::Full, "{}: off changes nothing", t.id);
        }
        look.plain_background = true;
        for i in 0..EXTRA_FROM {
            assert_eq!(look.scene_for(&Theme::get(i)), SceneMode::Plain, "{}", Theme::get(i).id);
        }
        for i in EXTRA_FROM..THEME_COUNT {
            assert_eq!(look.scene_for(&Theme::get(i)), SceneMode::Full, "{}", Theme::get(i).id);
        }
        // Your own themes go by the scene they paint.
        let own = |i: usize| Theme { index: THEME_COUNT, ..Theme::get(i) };
        assert_eq!(look.scene_for(&own(6)), SceneMode::Plain);
        assert_eq!(look.scene_for(&own(EXTRA_FROM)), SceneMode::Full);
        // An extra theme still follows the Scene choice.
        look.scene = SceneMode::Still;
        assert_eq!(look.scene_for(&Theme::get(EXTRA_FROM)), SceneMode::Still);
        assert_eq!(look.scene_for(&Theme::get(0)), SceneMode::Plain);
    }
}
