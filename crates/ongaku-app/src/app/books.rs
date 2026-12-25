//! Audiobooks: a book plays through the engine's queue (one entry per file) and keeps its place,
//! its speed and its bookmarks; the sleep timer; the Audiobooks and Bookmarks pages; the player
//! bar's book mode. Everything here is book-toned and set in the serif.

use ongaku_voice as voice;
use egui::accesskit::Role;
use ongaku_words::{count, fill, key, tr};
use std::time::{Duration, Instant};

use egui::{Color32, FontFamily, FontId, Pos2, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use ongaku_engine::State;
use ongaku_media::{Playback, Track as MediaTrack};

use super::{App, Undo, View};
use crate::art::Size;
use crate::library::{clock};
use crate::store::{BookState, Bookmark};
use crate::theme::{self, SPACE_2, SPACE_3, SPACE_4, SPACE_5, SPACE_6, Theme, alpha};
use crate::ui::{self as w, GlassSource};

pub(crate) const SPEEDS: [f32; 7] = [0.8, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];
/// Sleep choices: minutes, 0 for off, `u32::MAX` for the end of the chapter.
const SLEEPS: [(&str, u32); 6] = [(key("Off"), 0), ("", 15), ("", 30), ("", 45), ("", 60), (key("End of chapter"), u32::MAX)];
/// A jump further than this offers "Back to …".
const FAR: f64 = 60.0;
/// How often the place is saved while playing.
pub(crate) const SAVE_EVERY: Duration = Duration::from_secs(5);
const CARD_H: f32 = 120.0;
/// From the middle of the player's last line of chips to its bottom edge.
const PLAYER_END: f32 = 14.0 + 32.0;
const PLAYER_H: f32 = 32.0 + 180.0 + 20.0 + 24.0 + 16.0 + 48.0 + 16.0 + 28.0 + 8.0 + 28.0 + 32.0;
const MARK_H: f32 = 66.0;

/// The book being heard.
pub(crate) struct BookNow {
    pub id: String,
    /// The engine's queue entry (file) last reported.
    pub file: usize,
}

#[derive(Clone, Copy)]
enum SleepEnd {
    At(Instant),
    /// When this chapter ends.
    Chapter(usize),
}

pub(crate) struct Sleep {
    choice: usize,
    end: SleepEnd,
    faded: bool,
    /// It has had more than a minute to go, so stirring now means "not asleep yet".
    armed: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum MarkAct {
    Jump,
    Edit,
    Copy,
    Delete,
}

pub(crate) fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// The design's `fmtLeft`: "<1 m left", "16 m left", "6 h 40 m left".
pub(crate) fn fmt_left(secs: f64) -> String {
    fill("{time} left", &[("time", &brief(secs))])
}

/// "<1 m", "16 m", "6 h 40 m".
fn brief(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    if s < 60 {
        return tr("<1 m").into();
    }
    let (h, m) = (s / 3600, s % 3600 / 60);
    if h > 0 { fill("{h} h {m} m", &[("h", &h), ("m", &m)]) } else { fill("{m} m", &[("m", &m)]) }
}

pub(crate) fn fmt_speed(s: f32) -> String {
    {
        let s = ((s * 100.0).round() / 100.0).to_string();
        let digits = s.split_once('.').map_or(0, |p| p.1.len());
        format!("{}×", ongaku_words::decimal(s.parse().unwrap_or(1.0), digits))
    }
}

/// "Today", "Yesterday", "3 days ago", "2 weeks ago", "5 months ago".
fn when(at: i64) -> String {
    // Calendar days here, not spans of 24 hours.
    let day = |t: i64| (t + local_offset()).div_euclid(86_400);
    let days = (day(now_secs()) - day(at)).max(0);
    match days {
        0 => tr("Today").into(),
        1 => tr("Yesterday").into(),
        2..=13 => count("{n} days ago", days as u64, &[]),
        14..=59 => count("{n} weeks ago", days as u64 / 7, &[]),
        60..=729 => count("{n} months ago", days as u64 / 30, &[]),
        _ => count("{n} years ago", days as u64 / 365, &[]),
    }
}

/// Seconds this PC's clock is ahead of UTC.
pub(super) fn local_offset() -> i64 {
    use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    let mut z = TIME_ZONE_INFORMATION::default();
    let summer = unsafe { GetTimeZoneInformation(&mut z) } == 2;
    -60 * (z.Bias + if summer { z.DaylightBias } else { z.StandardBias }) as i64
}

pub(crate) fn serif(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("serif".into()))
}

/// "E. M. Hollis · read by June Okafor".
fn byline(author: &str, narrator: &str) -> String {
    // Some files already say "Read by …" where the narrator's name goes.
    let narrator = if narrator.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("read by ")) { narrator[8..].trim() } else { narrator };
    match (author.is_empty(), narrator.is_empty()) {
        (_, true) => author.to_string(),
        (true, false) => fill("Read by {name}", &[("name", &narrator)]),
        (false, false) if author.eq_ignore_ascii_case(narrator) => fill("{author} · read by the author", &[("author", &author)]),
        (false, false) => fill("{author} · read by {name}", &[("author", &author), ("name", &narrator)]),
    }
}

fn pill(t: &Theme, h: f32) -> f32 {
    if t.c.corner > 0.0 { h / 2.0 } else { 0.0 }
}

impl App {
    // ---------- state ----------

    /// The playing book's index in the library.
    pub(crate) fn book_index(&self) -> Option<usize> {
        let id = &self.book.as_ref()?.id;
        self.lib.books.iter().position(|b| &b.id == id)
    }

    /// A book heard for the first time starts at the default speed from Settings.
    pub(crate) fn book_state(&self, b: usize) -> BookState {
        self.book_states.get(&self.lib.books[b].id).cloned().unwrap_or(BookState { speed: self.settings.books.speed, ..Default::default() })
    }

    /// Seconds the back or forward buttons move (Settings › Audiobooks).
    pub(crate) fn skip_secs(&self, fwd: bool) -> f64 {
        (if fwd { self.settings.books.skip_forward } else { self.settings.books.skip_back }) as f64
    }

    /// Book seconds being heard.
    pub(crate) fn book_pos(&self) -> f64 {
        let (Some(now), Some(b)) = (&self.book, self.book_index()) else { return 0.0 };
        let files = &self.lib.books[b].files;
        let file = self.status.track.unwrap_or(now.file);
        files.get(file).map_or(0.0, |f| f.start) + self.status.position
    }

    /// Where book `b` is: live while it plays, otherwise its saved place.
    pub(crate) fn place(&self, b: usize) -> f64 {
        if self.book_index() == Some(b) && self.status.state != State::Stopped { self.book_pos() } else { self.book_state(b).position }
    }

    fn started(&self, b: usize) -> bool {
        let s = self.book_state(b);
        !s.finished && (s.position > 0.5 || self.book_index() == Some(b))
    }

    /// The book the Audiobooks page shows when none is picked: the one playing, else the last
    /// one heard, else the first.
    fn focus_book(&self) -> usize {
        self.book_index()
            .or_else(|| (0..self.lib.books.len()).filter(|&b| self.started(b)).max_by_key(|&b| self.book_state(b).last))
            .unwrap_or(0)
    }

    pub(crate) fn save_book(&mut self) {
        let Some(b) = self.book_index() else { return };
        if self.status.state == State::Stopped {
            return;
        }
        let pos = self.book_pos();
        let playing = self.status.state == State::Playing;
        self.put_state(b, |st| {
            st.position = pos;
            st.last = now_secs();
            // Listening to a book marked as finished starts it again.
            st.finished &= !playing;
        });
        self.book_saved = Instant::now();
    }

    pub(crate) fn put_state(&mut self, b: usize, f: impl FnOnce(&mut BookState)) {
        let id = self.lib.books[b].id.clone();
        let mut st = self.book_state(b);
        f(&mut st);
        if let Some(s) = &self.store {
            s.set_book_state(&id, &st);
        }
        self.book_states.insert(id, st);
    }

    // ---------- playback ----------

    /// Plays book `b` from `at` (book seconds), or resumes it a few seconds before its place.
    pub(crate) fn play_book(&mut self, b: usize, at: Option<f64>, play: bool) {
        if b >= self.lib.books.len() {
            return;
        }
        if self.book_index() != Some(b) {
            self.save_book();
        }
        self.play_serial += 1;
        self.queue.clear();
        self.qpos = None;
        self.rev += 1;
        let book = &self.lib.books[b];
        let id = book.id.clone();
        let mut st = self.book_state(b);
        let pos = match at {
            Some(t) => t,
            None if st.finished => 0.0,
            None => st.position - self.settings.books.rewind as f64,
        };
        let pos = pos.clamp(0.0, (book.duration - 1.0).max(0.0));
        st.finished = false;
        st.position = pos;
        st.last = now_secs();
        let (file, off) = book.file_at(pos);
        let paths = book.files.iter().map(|f| f.path.clone()).collect();
        self.player.set_speed(st.speed);
        // A part that can't be read stops the book there, rather than skipping on.
        self.player.set_strict(true);
        if play {
            self.player.set_queue(paths, file);
            if off > 0.05 {
                self.player.seek_to(file, off);
            }
        } else {
            self.player.set_queue_paused(paths, file, off);
        }
        self.status = self.player.status();
        self.book = Some(BookNow { id: id.clone(), file });
        if let Some(s) = &self.store {
            s.set_book_state(&id, &st);
        }
        self.book_states.insert(id, st);
        self.book_saved = Instant::now();
        self.book_media();
        self.save_session();
    }

    /// Leaving the book for music: its place is kept and music plays at 1×.
    pub(crate) fn leave_book(&mut self) {
        if self.book.is_some() {
            self.save_book();
            self.book = None;
            self.rev += 1;
            // The timer was for the book.
            self.set_sleep(0);
        }
        self.player.set_speed(1.0);
    }

    /// The media overlay shows the book, its author and the chapter.
    pub(crate) fn book_media(&mut self) {
        let (Some(b), true) = (self.book_index(), self.media.is_some()) else { return };
        let first = self.lib.books[b].files[0].path.clone();
        let art = crate::art::cached_large(self.lib.books[b].cover()).or_else(|| self.overlay_cover(&first));
        let Some(m) = &self.media else { return };
        let bk = &self.lib.books[b];
        let ch = bk.chapters.get(bk.chapter_at(self.book_pos())).map(|c| c.title.clone()).unwrap_or_default();
        let _ = m.set_track(&MediaTrack { title: &bk.title, artist: &bk.author, album: &ch, art: art.as_deref() });
        let _ = m.set_playback(if self.status.state == State::Playing { Playback::Playing } else { Playback::Paused });
    }

    /// The player has nothing more to play. At the end of the last file the book is finished and
    /// its place goes back to the start; anywhere else (a drive gone, a damaged file) it is kept.
    pub(crate) fn book_ended(&mut self, failed: bool) {
        let Some(b) = self.book_index() else { return };
        // As last seen while it played.
        let at = self.book_pos();
        let (last, dur) = (self.lib.books[b].files.len() - 1, self.lib.books[b].duration);
        let file = self.status.track.or(self.book.as_ref().map(|n| n.file));
        // Lengths read from tags can be off: the last tenth of the last file will do.
        let near = ((dur - self.lib.books[b].files[last].start) * 0.1).max(30.0);
        if failed || file != Some(last) || dur - at > near {
            self.put_state(b, |s| {
                s.position = at;
                s.last = now_secs();
            });
            self.set_sleep(0);
            if let Some(m) = &self.media {
                let _ = m.set_playback(Playback::Stopped);
            }
            let title = self.lib.books[b].title.to_string();
            self.toast(&fill("{title} stopped: the rest couldn't be read. Your place at {time} is kept.", &[("title", &title), ("time", &clock(at))]), None);
            return;
        }
        self.put_state(b, |s| {
            s.finished = true;
            s.position = 0.0;
            s.last = now_secs();
        });
        self.set_sleep(0);
        if let Some(m) = &self.media {
            let _ = m.set_playback(Playback::Stopped);
        }
        let title = self.lib.books[b].title.to_string();
        self.toast(&fill("Finished {title}", &[("title", &title)]), None);
    }

    /// Goes to book second `pos`; `far` offers the way back after a long jump.
    pub(crate) fn book_seek(&mut self, b: usize, pos: f64, far: bool) {
        if self.book_index() != Some(b) || self.status.state == State::Stopped {
            return self.play_book(b, Some(pos), true);
        }
        let book = &self.lib.books[b];
        let pos = pos.clamp(0.0, (book.duration - 0.5).max(0.0));
        let old = self.book_pos();
        let (file, off) = book.file_at(pos);
        let chapter = book.chapter_at(pos);
        self.player.seek_to(file, off);
        // "End of chapter" means the one being heard.
        if let Some(Sleep { end: SleepEnd::Chapter(c), .. }) = &mut self.sleep {
            *c = chapter;
        }
        if let Some(now) = &mut self.book {
            now.file = file;
        }
        self.status = self.player.status();
        if far && (pos - old).abs() > FAR {
            let msg = if pos > old { tr("Jumped ahead") } else { tr("Jumped back") };
            self.toast(msg, Some(Undo::Seek(old)));
        }
        self.save_book();
        self.last_timeline = None;
    }

    pub(crate) fn book_skip(&mut self, d: f64) {
        if let Some(b) = self.book_index() {
            let p = self.book_pos();
            self.book_seek(b, p + d, false);
        }
    }

    /// The previous chapter, or the start of this one when more than 3 s in.
    pub(crate) fn book_chapter_step(&mut self, d: i32) {
        let Some(b) = self.book_index() else { return };
        let pos = self.book_pos();
        let bk = &self.lib.books[b];
        let c = bk.chapter_at(pos);
        let to = if d > 0 {
            match bk.chapters.get(c + 1) {
                Some(n) => n.start,
                None => return,
            }
        } else if pos - bk.chapters[c].start > 3.0 || c == 0 {
            bk.chapters[c].start
        } else {
            bk.chapters[c - 1].start
        };
        self.book_seek(b, to, false);
    }

    pub(crate) fn set_book_speed(&mut self, b: usize, s: f32) {
        let s = ((s * 100.0).round() / 100.0).clamp(0.5, 3.0);
        self.put_state(b, |st| st.speed = s);
        if self.book_index() == Some(b) {
            self.player.set_speed(s);
        }
    }

    /// Ticks the sleep timer: the last 10 s fade out, movement or a key in the last minute adds 5.
    pub(crate) fn sleep_tick(&mut self) {
        let stirred = std::mem::take(&mut self.stirred);
        let Some(sl) = &self.sleep else { return };
        let playing = self.status.state == State::Playing;
        let remaining = match sl.end {
            SleepEnd::At(at) => at.saturating_duration_since(Instant::now()).as_secs_f64(),
            SleepEnd::Chapter(c) => match self.book_index() {
                Some(b) => {
                    let ch = &self.lib.books[b].chapters[c.min(self.lib.books[b].chapters.len() - 1)];
                    (ch.start + ch.duration - self.book_pos()) / self.player.speed() as f64
                }
                None => 0.0,
            },
        };
        if !playing {
            if matches!(sl.end, SleepEnd::At(_)) && remaining <= 0.0 {
                self.set_sleep(0);
            }
            return;
        }
        if remaining < 12.0 {
            // A smooth fade, also while minimized.
            self.ctx.request_repaint_after(Duration::from_millis(100));
        }
        if remaining < 60.0 && remaining > 0.0 && stirred && sl.armed {
            let choice = sl.choice;
            self.restore_volume();
            self.sleep = Some(Sleep { choice, end: SleepEnd::At(Instant::now() + Duration::from_secs_f64(remaining + 300.0)), faded: false, armed: false });
            self.toast(tr("Sleep timer: 5 more minutes"), None);
            return;
        }
        if remaining <= 0.0 {
            self.player.pause();
            self.status = self.player.status();
            self.save_book();
            self.set_sleep(0);
            self.toast(tr("Paused by the sleep timer"), None);
        } else if remaining < 10.0 {
            self.player.set_volume(self.settings.volume * (remaining / 10.0) as f32);
            if let Some(sl) = &mut self.sleep {
                sl.faded = true;
            }
        } else if sl.faded {
            self.restore_volume();
        }
        if remaining >= 60.0
            && let Some(sl) = &mut self.sleep
        {
            sl.armed = true;
        }
    }

    /// A sleep timer `secs` from now (the self-test).
    pub(crate) fn sleep_in(&mut self, secs: f64) {
        self.restore_volume();
        self.sleep = Some(Sleep { choice: 1, end: SleepEnd::At(Instant::now() + Duration::from_secs_f64(secs)), faded: false, armed: false });
    }

    fn restore_volume(&mut self) {
        self.player.set_volume(self.settings.volume);
        if let Some(sl) = &mut self.sleep {
            sl.faded = false;
        }
    }

    pub(crate) fn set_sleep(&mut self, choice: usize) {
        self.restore_volume();
        self.sleep = match SLEEPS.get(choice).map_or(0, |s| s.1) {
            0 => None,
            u32::MAX => self.book_index().map(|b| Sleep { choice, end: SleepEnd::Chapter(self.lib.books[b].chapter_at(self.book_pos())), faded: false, armed: false }),
            m => Some(Sleep { choice, end: SleepEnd::At(Instant::now() + Duration::from_secs(m as u64 * 60)), faded: false, armed: false }),
        };
    }

    fn sleep_hint(&self) -> String {
        match &self.sleep {
            None => tr("Sleep timer").into(),
            Some(Sleep { end: SleepEnd::Chapter(_), .. }) => tr("Sleeps at the end of the chapter").into(),
            Some(Sleep { end: SleepEnd::At(at), .. }) => fill("Sleeps in {time}", &[("time", &brief(at.saturating_duration_since(Instant::now()).as_secs_f64()))]),
        }
    }

    // ---------- bookmarks ----------

    pub(crate) fn add_bookmark(&mut self) {
        if let Some(b) = self.book_index() {
            self.add_bookmark_at(b, self.book_pos());
        }
    }

    /// Bookmarks any book, whatever is playing.
    pub(crate) fn add_bookmark_at(&mut self, b: usize, time: f64) {
        let mut m = Bookmark { id: 0, book: self.lib.books[b].id.clone(), time, note: String::new(), at: now_secs() };
        let id = self.number_bookmark(&mut m);
        self.bookmarks.push(m);
        self.sort_marks();
        // The note field opens where the book's bookmarks are showing.
        if matches!(self.view, View::Shelf) || self.view == View::Book(b) {
            self.mark_edit = Some((id, String::new(), true));
        }
        self.toast(&fill("Bookmark added at {time}", &[("time", &clock(time))]), None);
    }

    /// Saves a bookmark. A new one gets a number, from the library or, while that can't be written,
    /// the next one free.
    fn number_bookmark(&self, m: &mut Bookmark) -> i64 {
        let save = |m: &Bookmark| self.store.as_ref().and_then(|s| s.save_bookmark(m).ok());
        m.id = save(m).unwrap_or_else(|| {
            if m.id == 0 {
                m.id = self.bookmarks.iter().map(|m| m.id).max().unwrap_or(0) + 1;
                save(m);
            }
            m.id
        });
        m.id
    }

    fn sort_marks(&mut self) {
        self.bookmarks.sort_by(|a, b| a.book.cmp(&b.book).then(a.time.total_cmp(&b.time)));
        self.rev += 1;
    }

    fn save_note(&mut self, id: i64, note: &str) {
        let Some(m) = self.bookmarks.iter_mut().find(|m| m.id == id) else { return };
        m.note = note.trim().to_string();
        if let Some(s) = &self.store {
            let _ = s.save_bookmark(m);
        }
    }

    pub(crate) fn delete_bookmark(&mut self, id: i64) {
        let Some(pos) = self.bookmarks.iter().position(|m| m.id == id) else { return };
        let m = self.bookmarks.remove(pos);
        if let Some(s) = &self.store {
            s.delete_bookmark(id);
        }
        self.rev += 1;
        self.toast(tr("Bookmark deleted"), Some(Undo::Bookmark(m)));
    }

    pub(crate) fn restore_bookmark(&mut self, mut m: Bookmark) {
        // Its number may have gone to a bookmark made since.
        if self.bookmarks.iter().any(|o| o.id == m.id) {
            m.id = 0;
        }
        self.number_bookmark(&mut m);
        self.bookmarks.push(m);
        self.sort_marks();
    }

    // ---------- library ----------

    /// A book is known by its title, author and length, so new tags or an added file make it a
    /// different one: its place, speed and bookmarks move along with its files. `reading` is the
    /// book playing and its place, by the old library.
    pub(crate) fn carry_books(&mut self, old: &crate::library::Library, reading: Option<(usize, f64)>, state: State) {
        let mut by_file = std::collections::HashMap::new();
        for (b, bk) in self.lib.books.iter().enumerate() {
            by_file.extend(bk.files.iter().map(|f| (f.path.clone(), b)));
        }
        for (o, was) in old.books.iter().enumerate() {
            let same = self.lib.books.iter().position(|b| b.id == was.id);
            let now = same.or_else(|| was.files.iter().find_map(|f| by_file.get(&f.path).copied()));
            if let (None, Some(b)) = (same, now)
                && !self.book_states.contains_key(&self.lib.books[b].id)
            {
                let id = self.lib.books[b].id.clone();
                if let Some(st) = self.book_states.get(&was.id).cloned() {
                    self.put_state(b, |s| *s = st);
                }
                for m in self.bookmarks.iter_mut().filter(|m| m.book == was.id) {
                    m.book = id.clone();
                    if let Some(s) = &self.store {
                        let _ = s.save_bookmark(m);
                    }
                }
                self.sort_marks();
            }
            let Some((_, at)) = reading.filter(|r| r.0 == o) else { continue };
            match now {
                Some(b) if same.is_some() && self.lib.books[b].files.iter().map(|f| &f.path).eq(was.files.iter().map(|f| &f.path)) => {}
                Some(b) if state != State::Stopped => {
                    self.book = None;
                    self.play_book(b, Some(at), state == State::Playing);
                }
                _ => {
                    // It went back to the music, or is gone.
                    self.book = None;
                    self.set_sleep(0);
                    self.player.set_queue_paused(Vec::new(), 0, 0.0);
                    self.player.set_speed(1.0);
                }
            }
        }
    }

    pub(crate) fn book_spec(&self) -> crate::library::BookSpec {
        crate::library::BookSpec { roots: self.settings.book_roots.clone(), albums: self.store.as_ref().and_then(|s| s.book_albums().ok()).unwrap_or_default() }
    }

    pub(crate) fn reload_library(&mut self, ctx: &egui::Context) {
        let roots = if self.lib.roots.is_empty() { self.settings.roots.clone() } else { self.lib.roots.clone() };
        let roots = roots.into_iter().filter(|r| r.as_os_str() != crate::library::FAKE_ROOT).collect();
        self.loader = Some(crate::library::load(roots, self.book_spec(), ctx.clone()));
        self.scanning = Some((0, 0));
    }

    pub(crate) fn add_book_folder(&mut self, ctx: &egui::Context, dir: std::path::PathBuf) {
        if !self.settings.book_roots.iter().any(|r| crate::library::within(&dir, r)) {
            self.settings.book_roots.retain(|r| !crate::library::within(r, &dir));
            self.settings.book_roots.push(dir);
            self.save_settings();
        }
        self.reload_library(ctx);
    }

    /// "This is an audiobook" on an album, or moving a book back to the music.
    pub(crate) fn set_book_album(&mut self, ctx: &egui::Context, key: u64, book: bool) {
        if let Some(s) = &self.store {
            s.set_book_album(key, book);
        }
        self.reload_library(ctx);
        self.toast(if book { tr("Moved to Audiobooks") } else { tr("Moved back to the music") }, None);
        if book {
            self.go(View::Shelf);
        } else {
            self.go(View::Albums);
        }
    }

    // ---------- drawing pieces ----------

    pub(crate) fn paint_book_art(&mut self, ctx: &egui::Context, p: &egui::Painter, b: usize, r: Rect, radius: f32) {
        let t = self.t;
        let size = Size::for_points(r.width(), ctx.pixels_per_point());
        let hit = match self.lib.books.get(b) {
            Some(bk) => self.art.get(bk.cover(), size, &t),
            None => None,
        };
        match hit {
            Some((tex, _)) => w::image(p, tex, r, radius),
            None => {
                p.rect_filled(r, radius, t.p.surface_raised);
            }
        }
    }

    /// A filled book-tone button ending at `right`, `h` tall.
    #[allow(clippy::too_many_arguments)]
    fn book_button(&mut self, ui: &mut Ui, id: &str, right: f32, cy: f32, h: f32, label: &str, icon: Option<&'static str>) -> egui::Response {
        let t = self.t;
        let p = ui.painter().clone();
        let g = w::line(&p, label, w::font_sb(13.0), t.p.on_book, 300.0);
        let wdt = 12.0 * 2.0 + g.size().x + if icon.is_some() { 16.0 + 6.0 } else { 0.0 };
        let r = Rect::from_min_size(pos2(right - wdt, cy - h / 2.0), vec2(wdt, h));
        let resp = ui.interact(r, ui.scope_id().with(id), Sense::click());
        w::hover_cursor(ui, &resp);
        let c = if resp.hovered() { theme::lerp_color(t.p.book, Color32::WHITE, 0.08) } else { t.p.book };
        w::fill(&p, r, &t, t.c.corner_sm.min(h / 2.0), c);
        let mut x = r.left() + 12.0;
        if let Some(i) = icon {
            self.icons.paint(ui.ctx(), &p, i, Rect::from_center_size(pos2(x + 8.0, cy), vec2(16.0, 16.0)), 16.0, t.p.on_book);
            x += 22.0;
        }
        w::put(&p, g, x, cy);
        resp
    }

    /// `.og-chips`, in as many lines as fit before `edge`: returns the chip clicked, and the last
    /// one's right end and middle.
    #[allow(clippy::too_many_arguments)]
    fn chips(&mut self, ui: &mut Ui, id: &str, x0: f32, cy: f32, edge: f32, labels: &[String], sel: Option<usize>) -> (Option<usize>, egui::Pos2) {
        let t = self.t;
        let p = ui.painter().clone();
        let (mut x, mut cy) = (x0, cy);
        let mut out = None;
        let group = voice::named(ui.ctx());
        voice::open(&p, Role::RadioGroup, &group);
        for (i, label) in labels.iter().enumerate() {
            let on = sel == Some(i);
            let g = w::line(&p, label, if on { w::font_sb(12.0) } else { w::font(12.0) }, t.p.ink, 200.0);
            if x > x0 && x + g.size().x + 20.0 > edge {
                (x, cy) = (x0, cy + 32.0);
            }
            let r = Rect::from_min_size(pos2(x, cy - 14.0), vec2(g.size().x + 20.0, 28.0));
            let resp = ui.interact(r, ui.scope_id().with((id, i)), Sense::click());
            if ["−", "+"].contains(&label.as_str()) {
                voice::name(&resp, &format!("{group} {label}"));
            } else {
                voice::choice(&resp, on);
            }
            w::hover_cursor(ui, &resp);
            let radius = pill(&t, 28.0);
            if on {
                p.rect_filled(r, radius, t.p.book);
            } else {
                p.rect_stroke(r.shrink(0.5), radius, egui::Stroke::new(1.0, t.p.line_strong), egui::StrokeKind::Middle);
            }
            let color = if on { t.p.on_book } else if resp.hovered() { t.p.ink } else { t.p.ink_muted };
            let g = w::line(&p, label, if on { w::font_sb(12.0) } else { w::font(12.0) }, color, 200.0);
            w::put(&p, g, r.left() + 10.0, cy);
            if resp.clicked() {
                out = Some(i);
            }
            x = r.right() + 4.0;
        }
        voice::close(&p);
        (out, pos2(x - 4.0, cy))
    }

    /// The round book-tone play button.
    fn book_play_button(&mut self, ui: &mut Ui, id: &str, r: Rect, playing: bool) -> egui::Response {
        let t = self.t;
        w::play_button_tone(ui, &mut self.icons, &t, id, r, playing, t.p.book, t.p.on_book)
    }

    /// Skip back or forward, with the seconds in the glyph.
    fn skip_button(&mut self, ui: &mut Ui, id: &str, r: Rect, fwd: bool, size: f32) -> bool {
        let t = self.t;
        let resp = w::icon_button(ui, &mut self.icons, &t, id, r, if fwd { "skip-fwd" } else { "skip-back" }, size, false);
        let p = ui.painter();
        let secs = self.skip_secs(fwd) as u32;
        let g = w::line(p, &format!("{secs}"), w::mono((size * 0.36).round()), if resp.hovered() { t.p.ink } else { t.p.ink_muted }, 40.0);
        let gw = g.size().x;
        w::put(p, g, r.center().x - gw / 2.0, r.center().y + size * 0.06);
        let hint = if fwd { count("Forward {n} seconds", secs as u64, &[]) } else { count("Back {n} seconds", secs as u64, &[]) };
        voice::name(&resp, &hint);
        resp.on_hover_text(hint).clicked()
    }

    /// The seek bar in book tone: `lo..hi` book seconds, bookmarks as `book` ticks, chapter edges
    /// as `line-strong` ticks.
    #[allow(clippy::too_many_arguments)]
    fn book_seek_bar(&mut self, ui: &mut Ui, id: &'static str, r: Rect, b: usize, lo: f64, hi: f64, pos: f64) {
        let t = self.t;
        let span = (hi - lo).max(0.001);
        let resp = ui.interact(r, ui.scope_id().with(("book-seek", id)), Sense::click_and_drag());
        if let Some(to) = super::views::seek_slide(&resp, pos - lo, hi - lo) {
            self.book_seek(b, lo + to, true);
        }
        w::hover_cursor(ui, &resp);
        let shown = match self.book_drag {
            Some((d, f)) if d == id => lo + f as f64 * span,
            _ => pos,
        };
        let p = ui.painter();
        let k = ((shown - lo) / span).clamp(0.0, 1.0) as f32;
        let track = Rect::from_center_size(r.center(), vec2(r.width(), 4.0));
        p.rect_filled(track, 2.0, t.p.surface_sunken);
        p.rect_stroke(track, 2.0, egui::Stroke::new(1.0, t.p.line), egui::StrokeKind::Inside);
        let split = track.left() + track.width() * k;
        p.rect_filled(Rect::from_min_max(track.min, pos2(split, track.bottom())), 2.0, t.p.book);
        let x_of = |s: f64| track.left() + track.width() * ((s - lo) / span) as f32;
        let bk = &self.lib.books[b];
        for c in bk.chapters.iter().skip(1) {
            if c.start > lo + 0.5 && c.start < hi - 0.5 {
                let x = x_of(c.start).round() + 0.5;
                p.line_segment([pos2(x, r.center().y - 5.0), pos2(x, r.center().y + 5.0)], egui::Stroke::new(1.0, t.p.line_strong));
            }
        }
        for m in self.bookmarks.iter().filter(|m| m.book == bk.id && m.time >= lo && m.time <= hi) {
            let x = x_of(m.time);
            p.rect_filled(Rect::from_center_size(pos2(x, r.center().y), vec2(3.0, 12.0)), 1.0, t.p.book);
        }
        let active = resp.hovered() || resp.dragged();
        if active {
            p.circle_filled(pos2(split, r.center().y), 6.0, t.p.ink);
            if let Some(hp) = resp.hover_pos() {
                let f = ((hp.x - track.left()) / track.width()).clamp(0.0, 1.0) as f64;
                let tip = w::line(p, &clock(f * span), w::mono(11.0), t.p.ink, 80.0);
                let trk = Rect::from_center_size(pos2(hp.x, r.top() - 12.0), tip.size() + vec2(12.0, 4.0));
                p.rect_filled(trk, theme::RADIUS_XS, t.p.surface_raised);
                w::put(p, tip, trk.left() + 6.0, trk.center().y);
            }
        }
        let at = resp.interact_pointer_pos().map(|pp| ((pp.x - track.left()) / track.width()).clamp(0.0, 1.0));
        if resp.dragged() {
            self.book_drag = at.map(|f| (id, f));
        }
        if resp.drag_stopped() || resp.clicked() {
            let f = at.or(self.book_drag.map(|d| d.1));
            self.book_drag = None;
            if let Some(f) = f {
                self.book_seek(b, lo + f as f64 * span, true);
            }
        }
    }

    // ---------- the Audiobooks page ----------

    pub(crate) fn books_page(&mut self, ui: &mut Ui, inner: Rect, src: GlassSource, pick: Option<usize>) {
        let t = self.t;
        let n = self.lib.books.len();
        let reading = (0..n).filter(|&b| self.started(b)).count();
        let sub = if n == 0 { tr("Nothing on the shelf yet").to_string() } else { format!("{} · {}", count("{n} books", n as u64, &[]), count("{n} in progress", reading as u64, &[])) };
        let bottom = self.header(ui, inner, tr("Library"), tr("Audiobooks"), &sub, false);
        let label = tr("Add audiobook folder");
        let lw = w::line(ui.painter(), label, w::font_sb(14.0), t.p.ink, 400.0).size().x + 32.0 + 26.0;
        let (resp, _) = w::button(ui, &mut self.icons, &t, "add-books", pos2(inner.right() - lw, inner.top() + 24.0), label, Some("plus"), false);
        if resp.clicked()
            && let Some(dir) = rfd::FileDialog::new().set_title(tr("Add an audiobook folder")).pick_folder()
        {
            self.add_book_folder(ui.ctx(), dir);
        }
        let body = Rect::from_min_max(pos2(inner.left(), bottom + SPACE_5), inner.max);
        if n == 0 {
            self.books_empty(ui, body, src);
            return;
        }
        let focus = pick.filter(|&b| b < n).unwrap_or_else(|| self.focus_book());
        let panel_w = if body.width() < 860.0 { 264.0 } else { 340.0 };
        let stacked = body.width() < 664.0;
        let left = if stacked { body } else { Rect::from_min_max(body.min, pos2(body.right() - panel_w - SPACE_5, body.bottom())) };
        let right = Rect::from_min_max(pos2(left.right() + SPACE_5, body.top()), body.max);
        // The player and the shelf scroll together.
        ui.scope_builder(UiBuilder::new().max_rect(left), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical().id_salt("books-left").auto_shrink(false).show(ui, |ui| {
                // As tall as it was last time: the chips take more lines in a narrow window.
                let hid = egui::Id::unique("book-player-h");
                let tall = ui.data(|d| d.get_temp(hid)).unwrap_or(PLAYER_H);
                let (pr, _) = ui.allocate_exact_size(vec2(ui.available_width(), tall), Sense::hover());
                let need = self.book_player(ui, pr, src, focus);
                if need != tall {
                    ui.data_mut(|d| d.insert_temp(hid, need));
                    ui.ctx().request_repaint();
                }
                if stacked {
                    ui.add_space(SPACE_5);
                    let (panel, _) = ui.allocate_exact_size(vec2(ui.available_width(), 360.0), Sense::hover());
                    self.book_panel(ui, panel, src, focus);
                }
                self.shelf(ui, focus);
            });
        });
        if !stacked {
            self.book_panel(ui, right, src, focus);
        }
    }

    fn books_empty(&mut self, ui: &mut Ui, body: Rect, src: GlassSource) {
        let t = self.t;
        let card = Rect::from_min_size(body.min, vec2(body.width().min(560.0), 200.0));
        w::glass(ui.painter(), src, card, &t, t.c.corner, false);
        let p = ui.painter().clone();
        let x = card.left() + 32.0;
        w::put(&p, w::line(&p, tr("Your shelf is empty"), serif(24.0), t.p.ink, card.width() - 64.0), x, card.top() + 48.0);
        let msg = tr("Choose a folder of audiobooks. Each folder of files, or each .m4b, is one book.");
        w::put(&p, w::line(&p, msg, w::font(14.0), t.p.ink_muted, card.width() - 64.0), x, card.top() + 84.0);
        let msg2 = tr("You can also open an album and choose This is an audiobook.");
        w::put(&p, w::line(&p, msg2, w::font(14.0), t.p.ink_muted, card.width() - 64.0), x, card.top() + 106.0);
        if self.book_button(ui, "books-empty-add", x + 170.0, card.top() + 150.0, 36.0, tr("Choose folder"), Some("folder")).clicked()
            && let Some(dir) = rfd::FileDialog::new().set_title(tr("Add an audiobook folder")).pick_folder()
        {
            self.add_book_folder(ui.ctx(), dir);
        }
    }

    /// `.og-bp`: art, title, who wrote and reads it, the chapter, the time left at this speed, the
    /// seek bar, transport, and the speed and sleep choices.
    /// Returns the height it needs.
    fn book_player(&mut self, ui: &mut Ui, card: Rect, src: GlassSource, b: usize) -> f32 {
        let t = self.t;
        let ctx = ui.ctx().clone();
        let p = ui.painter().clone();
        w::glass(&p, src, card, &t, t.c.corner, false);
        // The book's colour along the top edge.
        p.rect_filled(Rect::from_min_size(card.min + vec2(t.c.corner.max(t.c.chamfer), 0.0), vec2(card.width() - 2.0 * t.c.corner.max(t.c.chamfer), 2.0)), 0.0, alpha(t.p.book, 0.8));
        let live = self.book_index() == Some(b);
        let playing = live && self.status.state == State::Playing;
        let st = self.book_state(b);
        let pos = self.place(b);
        let (title, by, chapters, dur) = {
            let bk = &self.lib.books[b];
            (bk.title.to_string(), byline(&bk.author, &bk.narrator), bk.chapters.len(), bk.duration)
        };
        let c = self.lib.books[b].chapter_at(pos);
        let (ch_title, ch_start, ch_dur) = {
            let ch = &self.lib.books[b].chapters[c];
            (ch.title.clone(), ch.start, ch.duration)
        };
        let speed = st.speed as f64;
        let small = card.width() < 520.0;
        let pad = if small { 20.0 } else { SPACE_6 };
        let art = Rect::from_min_size(card.min + vec2(pad, pad), if small { vec2(120.0, 120.0) } else { vec2(180.0, 180.0) });
        self.paint_book_art(&ctx, &p, b, art, t.c.corner);
        let x = art.right() + if small { 16.0 } else { pad };
        let wdt = card.right() - pad - x;
        let mut y = art.top();
        let over = if live && self.status.state != State::Stopped {
            tr("Now reading")
        } else if st.finished {
            tr("Finished")
        } else if st.position > 0.5 {
            tr("Continue reading")
        } else {
            tr("Not started")
        };
        w::overline(&p, &t, over, x, y + 7.0);
        y += 14.0 + 8.0;
        w::put(&p, w::line(&p, &title, serif(if small { 21.0 } else { 28.0 }), t.p.ink, wdt), x, y + 17.0);
        y += 34.0;
        w::put(&p, w::line(&p, &by, w::font(14.0), t.p.ink_muted, wdt), x, y + 10.0);
        y += 20.0 + 8.0;
        let chapter = if chapters > 1 { format!("{} · {ch_title}", fill("Chapter {n} of {total}", &[("n", &(c + 1)), ("total", &chapters)])) } else { ch_title.clone() };
        w::put(&p, w::line(&p, &chapter, serif(15.0), t.p.book_ink, wdt), x, y + 11.0);
        y += 22.0 + 12.0;
        let big = w::line(&p, &clock((dur - pos) / speed), w::mono(28.0), t.p.ink, wdt);
        let br = w::put(&p, big, x, y + 16.0);
        let note = format!("{} · {}", fill("left at {speed}||the time left at this reading speed", &[("speed", &fmt_speed(st.speed))]), fill("{time} left in chapter", &[("time", &brief((ch_start + ch_dur - pos) / speed))]));
        let mut text_end = y + 34.0;
        if small {
            w::put(&p, w::line(&p, &note, w::font(12.0), t.p.ink_muted, wdt), x, y + 42.0);
            text_end = y + 52.0;
        } else {
            w::put(&p, w::line(&p, &note, w::font(12.0), t.p.ink_muted, (wdt - br.width() - 8.0).max(40.0)), br.right() + 8.0, br.bottom() - 9.0);
        }

        // Seek: the chapter or the whole book.
        let sy = art.bottom().max(text_end) + 20.0 + 12.0;
        let (lo, hi) = if self.book_scope { (0.0, dur) } else { (ch_start, ch_start + ch_dur) };
        let left_t = w::line(&p, &clock(pos - lo), w::mono(12.0), t.p.ink_faint, 80.0);
        let lt_w = left_t.size().x.max(40.0);
        w::put(&p, left_t, card.left() + pad, sy);
        w::put_right(&p, w::line(&p, &clock(hi - lo), w::mono(12.0), t.p.ink_faint, 80.0), card.right() - pad, sy);
        let seek = Rect::from_min_max(pos2(card.left() + pad + lt_w + 12.0, sy - 12.0), pos2(card.right() - pad - lt_w - 12.0, sy + 12.0));
        self.book_seek_bar(ui, "bp", seek, b, lo, hi, pos);

        // Transport, then the seek scope and the bookmark button.
        let ty = sy + 12.0 + 16.0 + 24.0;
        let back = Rect::from_center_size(pos2(card.left() + pad + 24.0, ty), vec2(48.0, 48.0));
        let play = Rect::from_center_size(pos2(back.right() + 8.0 + 28.0, ty), vec2(56.0, 56.0));
        let fwd = Rect::from_center_size(pos2(play.right() + 8.0 + 24.0, ty), vec2(48.0, 48.0));
        if self.skip_button(ui, "bp-back", back, false, 24.0) {
            let s = self.skip_secs(false);
            if live { self.book_skip(-s) } else { self.book_seek(b, pos - s, false) }
        }
        if self.book_play_button(ui, "bp-play", play, playing).clicked() {
            if live && self.status.state != State::Stopped { self.player.toggle() } else { self.play_book(b, None, true) }
        }
        if self.skip_button(ui, "bp-fwd", fwd, true, 24.0) {
            let s = self.skip_secs(true);
            if live { self.book_skip(s) } else { self.book_seek(b, pos + s, false) }
        }
        let label = tr("Bookmark");
        let bw = w::line(&p, label, w::font_sb(14.0), t.p.ink, 200.0).size().x + 32.0 + 26.0;
        let bpos = pos2(card.right() - pad - bw, ty - 18.0);
        let bresp = if bpos.x > fwd.right() + 8.0 {
            w::button(ui, &mut self.icons, &t, "bp-mark", bpos, label, Some("bookmark-add"), false).0
        } else {
            let r = Rect::from_center_size(pos2(card.right() - pad - 18.0, ty), vec2(36.0, 36.0));
            w::icon_button(ui, &mut self.icons, &t, "bp-mark", r, "bookmark-add", 20.0, false)
        };
        if bresp.on_hover_text(tr("Add a bookmark here (B)")).clicked() {
            self.add_bookmark_at(b, pos);
        }
        let seg = Rect::from_min_size(pos2(bpos.x - 12.0 - 180.0, ty - 16.0), vec2(180.0, 32.0));
        if seg.left() > fwd.right() + 16.0
            && let Some(i) = w::segmented(ui, &t, "bp-scope", seg, &[tr("Chapter"), tr("Book")], usize::from(self.book_scope))
        {
            self.book_scope = i == 1;
        }

        // Speed and sleep.
        let oy = ty + 24.0 + 16.0 + 14.0;
        let lx = card.left() + pad;
        let name = |s: &mut Self, icon: &'static str, name: &str, cy: f32| {
            s.icons.paint(&ctx, &p, icon, Rect::from_center_size(pos2(lx + 8.0, cy), vec2(16.0, 16.0)), 16.0, t.p.ink_muted);
            w::put(&p, w::line(&p, name, w::font(12.0), t.p.ink_muted, 90.0), lx + 22.0, cy);
        };
        let widest = [tr("Speed"), tr("Sleep||sleep timer")].map(|n| w::line(&p, n, w::font(12.0), t.p.ink_muted, 90.0).size().x).into_iter().fold(0.0, f32::max);
        let chips_x = lx + if small { 64.0_f32 } else { 72.0 + 12.0 }.max(22.0 + widest + 6.0);
        let edge = card.right() - pad;
        name(self, "speed", tr("Speed"), oy);
        let mut labels: Vec<String> = SPEEDS.iter().map(|&s| fmt_speed(s)).collect();
        let sel = SPEEDS.iter().position(|&s| (s - st.speed).abs() < 0.001);
        if sel.is_none() {
            labels.push(fmt_speed(st.speed));
        }
        labels.push("−".into());
        labels.push("+".into());
        let sel = sel.or(Some(SPEEDS.len()));
        voice::about(ui.ctx(), tr("Speed"));
        let (hit, end) = self.chips(ui, "bp-speed", chips_x, oy, edge, &labels, sel);
        if let Some(i) = hit {
            let n = labels.len();
            let s = if i == n - 2 {
                st.speed - 0.05
            } else if i == n - 1 {
                st.speed + 0.05
            } else {
                SPEEDS.get(i).copied().unwrap_or(st.speed)
            };
            self.set_book_speed(b, s);
        }
        let labels: Vec<String> = SLEEPS.iter().map(|s| if s.0.is_empty() { fill("{m} m", &[("m", &s.1)]) } else { tr(s.0).to_string() }).collect();
        let sel = Some(self.sleep.as_ref().map_or(0, |s| s.choice));
        let sy = end.y + 36.0;
        name(self, "moon", tr("Sleep||sleep timer"), sy);
        voice::about(ui.ctx(), tr("Sleep||sleep timer"));
        let (hit, mut end) = self.chips(ui, "bp-sleep", chips_x, sy, edge, &labels, sel);
        if let Some(i) = hit {
            if i > 0 && !live {
                self.play_book(b, None, true);
            }
            self.set_sleep(i);
        }
        if let Some(sl) = &self.sleep
            && let SleepEnd::At(_) = sl.end
        {
            let hint = self.sleep_hint();
            let g = w::line(&p, &hint, w::font(12.0), t.p.book_ink, 240.0);
            if end.x + 12.0 + g.size().x > edge {
                end.y += 28.0;
            }
            w::put_right(&p, g, edge, end.y);
        }
        end.y + PLAYER_END - card.top()
    }

    /// The shelf under the player: continue listening, new, then finished (folded).
    fn shelf(&mut self, ui: &mut Ui, focus: usize) {
        let t = self.t;
        let n = self.lib.books.len();
        let mut reading: Vec<usize> = (0..n).filter(|&b| b != focus && self.started(b)).collect();
        reading.sort_by_key(|&b| std::cmp::Reverse(self.book_state(b).last));
        let fresh: Vec<usize> = (0..n).filter(|&b| b != focus && !self.started(b) && !self.book_state(b).finished).collect();
        let done: Vec<usize> = (0..n).filter(|&b| b != focus && self.book_state(b).finished).collect();
        for (name, list, fold) in [(tr("Continue listening"), reading, false), (tr("New||books not started"), fresh, false), (tr("Finished"), done, true)] {
            if list.is_empty() {
                continue;
            }
            let (hr, _) = ui.allocate_exact_size(vec2(ui.available_width(), SPACE_5 + 20.0), Sense::hover());
            let p = ui.painter().clone();
            let cy = hr.bottom() - 10.0;
            let band = Rect::from_min_size(pos2(hr.left(), cy - 12.0), vec2(hr.width().min(194.0), 24.0));
            w::fill(&p, band, &t, t.c.corner_sm, alpha(t.p.surface, 0.95));
            let o = w::overline(&p, &t, name, hr.left() + 9.0, cy);
            if fold {
                let label = format!("{}", list.len());
                let g = w::line(&p, &label, w::mono(11.0), t.p.ink_faint, 40.0);
                let gr = w::put(&p, g, o.right() + 8.0, cy);
                let trk = Rect::from_min_max(pos2(hr.left(), cy - 10.0), pos2(gr.right() + 28.0, cy + 10.0));
                let resp = ui.interact(trk, ui.scope_id().with("finished-fold"), Sense::click());
                voice::folds(&resp, self.finished_open);
                w::hover_cursor(ui, &resp);
                let icon = if self.finished_open { "chevron-down" } else { "chevron-right" };
                self.icons.paint(ui.ctx(), &p, icon, Rect::from_center_size(pos2(gr.right() + 14.0, cy), vec2(14.0, 14.0)), 14.0, t.p.ink_muted);
                if resp.clicked() {
                    self.finished_open = !self.finished_open;
                }
                if !self.finished_open {
                    continue;
                }
            }
            ui.allocate_exact_size(vec2(1.0, SPACE_3), Sense::hover());
            let wdt = ui.available_width();
            let gap = SPACE_3;
            let cols = (((wdt + gap) / (320.0 + gap)).floor() as usize).max(1);
            let cw = ((wdt - gap * (cols - 1) as f32) / cols as f32).min(440.0);
            for row in list.chunks(cols) {
                let (rr, _) = ui.allocate_exact_size(vec2(wdt, CARD_H + gap), Sense::hover());
                for (k, &b) in row.iter().enumerate() {
                    let r = Rect::from_min_size(pos2(rr.left() + k as f32 * (cw + gap), rr.top()), vec2(cw, CARD_H));
                    self.book_card(ui, r, b);
                }
            }
        }
        ui.allocate_exact_size(vec2(1.0, SPACE_5), Sense::hover());
    }

    /// `.og-book`.
    fn book_card(&mut self, ui: &mut Ui, r: Rect, b: usize) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        let resp = ui.interact(r, ui.scope_id().with(("book-card", b)), Sense::click());
        w::hover_cursor(ui, &resp);
        let p = ui.painter().clone();
        w::fill(&p, r, &t, t.c.corner, if resp.hovered() { t.p.surface_raised } else { t.p.surface });
        let pts = w::outline(r.shrink(0.5), t.c.corner, t.c.chamfer);
        let mut closed = pts.clone();
        closed.push(pts[0]);
        p.add(egui::Shape::line(closed, egui::Stroke::new(1.0, t.p.line)));
        let art = Rect::from_min_size(r.min + vec2(SPACE_3, SPACE_3), vec2(96.0, 96.0));
        self.paint_book_art(&ctx, &p, b, art, t.c.corner_sm);
        let st = self.book_state(b);
        let (title, by, dur, moved, key) = {
            let bk = &self.lib.books[b];
            (bk.title.to_string(), byline(&bk.author, &bk.narrator), bk.duration, bk.moved, bk.key)
        };
        let x = art.right() + SPACE_4;
        let wdt = r.right() - SPACE_3 - x;
        let top = art.top();
        let tg = w::line(&p, &title, serif(19.0), t.p.ink, wdt);
        let full = tg.elided;
        w::put(&p, tg, x, top + 12.0);
        w::put(&p, w::line(&p, &by, w::font(12.0), t.p.ink_muted, wdt), x, top + 24.0 + 2.0 + 8.0);
        let started = self.started(b);
        let pos = self.place(b);
        if started {
            let bar = Rect::from_min_size(pos2(x, top + 24.0 + 2.0 + 16.0 + 8.0), vec2(wdt, 4.0));
            p.rect_filled(bar, 2.0, t.p.surface_sunken);
            p.rect_stroke(bar, 2.0, egui::Stroke::new(1.0, t.p.line), egui::StrokeKind::Inside);
            let k = (pos / dur.max(1.0)).clamp(0.0, 1.0) as f32;
            p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * k, 4.0)), 2.0, t.p.book);
        }
        let fy = art.bottom() - 14.0;
        let mut act = None;
        if st.finished {
            self.icons.paint(&ctx, &p, "check", Rect::from_center_size(pos2(x + 8.0, fy), vec2(16.0, 16.0)), 16.0, t.p.ok);
            w::put(&p, w::line(&p, tr("Finished"), w::font_sb(12.0), t.p.ok, wdt), x + 20.0, fy);
        } else {
            let left = if started { fmt_left((dur - pos) / st.speed as f64) } else { format!("{} · {}", brief(dur), tr("New||a book not started")) };
            w::put(&p, w::line(&p, &left, w::font(12.0), t.p.ink_muted, wdt - 100.0), x, fy);
            let label = if started { tr("Resume") } else { tr("Start||a book") };
            if self.book_button(ui, &format!("card-go-{b}"), r.right() - SPACE_3, fy, 28.0, label, Some("play")).clicked() {
                act = Some(0);
            }
        }
        let resp = if full { resp.on_hover_text(title) } else { resp };
        if resp.clicked() && act.is_none() {
            act = Some(1);
        }
        egui::Popup::context_menu(&resp).show(|ui| {
            ui.set_min_width(200.0);
            if ui.button(if st.finished || started { tr("Play from the start") } else { tr("Start||a book") }).clicked() {
                act = Some(2);
            }
            if st.finished {
                if ui.button(tr("Mark as not finished")).clicked() {
                    act = Some(4);
                }
            } else if ui.button(tr("Mark as finished")).clicked() {
                act = Some(3);
            }
            if moved && ui.button(tr("Move back to the music")).clicked() {
                act = Some(5);
            }
        });
        match act {
            Some(0) => self.play_book(b, None, true),
            Some(1) => self.go(View::Book(b)),
            Some(2) => {
                self.play_book(b, Some(0.0), true);
                if pos > FAR {
                    self.toast(tr("Playing from the start"), Some(Undo::Seek(pos)));
                }
            }
            Some(3) => {
                if self.book_index() == Some(b) {
                    self.player.pause();
                }
                // The place stays, for "Mark as not finished".
                self.put_state(b, |s| s.finished = true);
            }
            Some(4) => self.put_state(b, |s| s.finished = false),
            Some(5) => self.set_book_album(&ctx, key, false),
            _ => {}
        }
    }

    /// `.og-chapters`: done ones checked, the current one book-toned with its time left and a
    /// progress line. Kept centred on the current chapter as it changes. Returns a chapter's start
    /// when one is clicked.
    pub(crate) fn chapter_list(&mut self, ui: &mut Ui, list: Rect, b: usize, pos: f64, salt: &str) -> Option<f64> {
        let t = self.t;
        let (n, cur, id) = {
            let bk = &self.lib.books[b];
            (bk.chapters.len(), bk.chapter_at(pos), bk.id.clone())
        };
        let mut jump: Option<f64> = None;
        let marks = ui.painter().clone();
        voice::list(&marks, tr("Chapters"), n, false);
        let want = (format!("{salt}:{id}"), cur);
        let scroll = self.chapters_shown.as_ref() != Some(&want);
        if scroll {
            self.chapters_shown = Some(want);
        }
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut area = egui::ScrollArea::vertical().id_salt(("chapters", salt, &id)).auto_shrink(false);
            if scroll {
                area = area.vertical_scroll_offset((cur as f32 * 40.0 + 20.0 - list.height() / 2.0).max(0.0));
            }
            area.show_rows(ui, 40.0, n, |ui, range| {
                for i in range {
                    let (rr, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
                    w::hover_cursor(ui, &resp);
                    let (title, start, dur) = {
                        let c = &self.lib.books[b].chapters[i];
                        (c.title.clone(), c.start, c.duration)
                    };
                    let p = ui.painter();
                    let is_cur = i == cur;
                    voice::row(&resp, i, Some(is_cur));
                    if is_cur {
                        voice::here(ui.ctx(), resp.id);
                        // What is left of it changes every second.
                        if self.book_index() == Some(b) {
                            voice::also(&resp, tr("Now reading"));
                        }
                        voice::hidden(p);
                    }
                    let done = i < cur;
                    if is_cur {
                        w::fill(p, rr, &t, t.c.corner_sm, t.p.book_soft);
                    } else if resp.hovered() {
                        w::fill(p, rr, &t, t.c.corner_sm, t.p.surface_raised);
                    }
                    let cy = rr.center().y;
                    let nx = rr.left() + SPACE_3;
                    if done {
                        self.icons.paint(ui.ctx(), p, "check", Rect::from_center_size(pos2(nx + 7.0, cy), vec2(14.0, 14.0)), 14.0, t.p.ink_faint);
                    } else {
                        voice::hidden(p);
                        w::put(p, w::line(p, &format!("{:02}", i + 1), w::mono(11.0), t.p.ink_faint, 28.0), nx, cy);
                        voice::close(p);
                    }
                    let time = if is_cur { fmt_left(start + dur - pos) } else { clock(dur) };
                    let tg = w::line(p, &time, w::mono(12.0), if done { t.p.ink_faint } else { t.p.ink_muted }, 120.0);
                    let tw = tg.size().x;
                    w::put_right(p, tg, rr.right() - SPACE_3, cy);
                    if is_cur {
                        voice::close(p);
                    }
                    let color = if is_cur { t.p.book_ink } else if done { t.p.ink_faint } else if resp.hovered() { t.p.ink } else { t.p.ink_muted };
                    let font = if is_cur { w::font_sb(14.0) } else { w::font(14.0) };
                    w::put(p, w::line(p, &title, font, color, rr.width() - SPACE_3 * 2.0 - 28.0 - 8.0 - tw - 8.0), nx + 28.0 + 8.0, cy);
                    if is_cur {
                        let bar = Rect::from_min_max(pos2(rr.left() + SPACE_3, rr.bottom() - 6.0), pos2(rr.right() - SPACE_3, rr.bottom() - 4.0));
                        p.rect_filled(bar, 1.0, t.p.line);
                        let k = ((pos - start) / dur.max(0.001)).clamp(0.0, 1.0) as f32;
                        p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * k, 2.0)), 1.0, t.p.book);
                    }
                    if resp.clicked() {
                        jump = Some(start);
                    }
                }
            });
        });
        voice::close(&marks);
        jump
    }

    /// `.og-panel`: the book's chapters, then its bookmarks.
    fn book_panel(&mut self, ui: &mut Ui, r: Rect, src: GlassSource, b: usize) {
        let t = self.t;
        let p = ui.painter().clone();
        w::glass(&p, src, r, &t, t.c.corner, false);
        let inner = r.shrink(SPACE_3);
        let pos = self.place(b);
        let (n, id) = {
            let bk = &self.lib.books[b];
            (bk.chapters.len(), bk.id.clone())
        };
        let head = |p: &egui::Painter, y: f32, name: &str| w::overline(p, &t, name, inner.left() + 4.0, y + 12.0);
        head(&p, inner.top(), tr("Chapters"));
        w::put_right(&p, w::line(&p, &n.to_string(), w::mono(12.0), t.p.ink_faint, 60.0), inner.right() - 4.0, inner.top() + 12.0);
        let marks: Vec<Bookmark> = self.bookmarks.iter().filter(|m| m.book == id).cloned().collect();
        let marks_h = if marks.is_empty() { 72.0 } else { (marks.len() as f32 * (MARK_H + 4.0)).min(3.0 * (MARK_H + 4.0)) };
        let list_h = (inner.height() - 24.0 - SPACE_2 - SPACE_3 - 32.0 - marks_h).max(120.0).min(n as f32 * 40.0);
        let list = Rect::from_min_size(pos2(inner.left(), inner.top() + 24.0 + SPACE_2), vec2(inner.width(), list_h));
        if let Some(s) = self.chapter_list(ui, list, b, pos, "panel") {
            self.book_seek(b, s, true);
        }

        // Bookmarks.
        let by = list.bottom() + SPACE_3;
        head(&p, by, tr("Bookmarks"));
        let ar = Rect::from_center_size(pos2(inner.right() - 14.0, by + 12.0), vec2(28.0, 28.0));
        if w::icon_button(ui, &mut self.icons, &t, "panel-mark-add", ar, "bookmark-add", 16.0, false).on_hover_text(tr("Add a bookmark (B)")).clicked() {
            self.add_bookmark_at(b, pos);
        }
        let body = Rect::from_min_max(pos2(inner.left(), by + 24.0 + SPACE_2), inner.max);
        if marks.is_empty() {
            let msg = tr("Press B while listening to keep your place.");
            w::put(&p, w::line(&p, msg, w::font(13.0), t.p.ink_muted, body.width() - 8.0), body.left() + 4.0, body.top() + 14.0);
            return;
        }
        let mut acts: Vec<(Bookmark, MarkAct)> = Vec::new();
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical().id_salt(("marks", &id)).auto_shrink(false).show(ui, |ui| {
                for m in &marks {
                    let (rr, _) = ui.allocate_exact_size(vec2(ui.available_width(), MARK_H + 4.0), Sense::hover());
                    let r = Rect::from_min_size(rr.min, vec2(rr.width(), MARK_H));
                    if let Some(a) = self.mark_item(ui, r, m, b) {
                        acts.push((m.clone(), a));
                    }
                }
            });
        });
        for (m, a) in acts {
            self.mark_act(b, &m, a);
        }
    }

    fn mark_act(&mut self, b: usize, m: &Bookmark, a: MarkAct) {
        match a {
            MarkAct::Jump => self.book_seek(b, m.time, true),
            MarkAct::Edit => self.mark_edit = Some((m.id, m.note.clone(), true)),
            MarkAct::Copy => {
                let done = crate::shell::copy(&clock(m.time));
                self.toast(if done { tr("Copied the time") } else { tr("That didn't work, as another program is using the clipboard. Try again in a moment.") }, None);
            }
            MarkAct::Delete => self.delete_bookmark(m.id),
        }
    }

    /// `.og-mark`: the rail, the time and chapter, the note (or its editor), when, and a menu.
    fn mark_item(&mut self, ui: &mut Ui, r: Rect, m: &Bookmark, b: usize) -> Option<MarkAct> {
        let t = self.t;
        let editing = self.mark_edit.as_ref().is_some_and(|e| e.0 == m.id);
        let resp = ui.interact(r, ui.scope_id().with(("mark", m.id)), Sense::click());
        let p = ui.painter().clone();
        if resp.hovered() || editing {
            w::fill(&p, r, &t, t.c.corner_sm, t.p.surface_raised);
        }
        if !editing {
            w::hover_cursor(ui, &resp);
        }
        let rail = Rect::from_min_max(pos2(r.left() + SPACE_3, r.top() + SPACE_3), pos2(r.left() + SPACE_3 + 4.0, r.bottom() - SPACE_3));
        p.rect_filled(rail, 2.0, t.p.book);
        let x = rail.right() + SPACE_3;
        let more = Rect::from_min_size(pos2(r.right() - 4.0 - 28.0, r.top() + 6.0), vec2(28.0, 28.0));
        let when_g = w::line(&p, &when(m.at), w::font(12.0), t.p.ink_faint, 100.0);
        let when_r = w::put_right(&p, when_g, more.left() - 2.0, r.top() + SPACE_3 + 8.0);
        let head_y = r.top() + SPACE_3 + 8.0;
        let tg = w::line(&p, &clock(m.time), w::mono(12.0), t.p.book_ink, 100.0);
        let trk = w::put(&p, tg, x, head_y);
        let chapter = {
            let bk = &self.lib.books[b];
            let c = bk.chapter_at(m.time);
            format!("{} · {}", fill("Ch. {n}", &[("n", &(c + 1))]), bk.chapters[c].title)
        };
        w::put(&p, w::line(&p, &chapter, w::font(12.0), t.p.ink_muted, (when_r.left() - trk.right() - 16.0).max(20.0)), trk.right() + SPACE_2, head_y);
        let note_y = head_y + 8.0 + 2.0 + 11.0 + 2.0;
        let note_w = r.right() - SPACE_3 - x;
        let mut out = None;
        if editing {
            let er = Rect::from_min_max(pos2(x - 4.0, note_y - 13.0), pos2(r.right() - SPACE_3, note_y + 13.0));
            p.rect_filled(er, theme::RADIUS_XS, t.p.surface_sunken);
            p.rect_stroke(er, theme::RADIUS_XS, egui::Stroke::new(1.0, t.p.focus), egui::StrokeKind::Inside);
            let eid = egui::Id::unique(("mark-note", m.id));
            let (_, mut text, focus) = self.mark_edit.clone().unwrap_or_default();
            let edit = egui::TextEdit::singleline(&mut text).id(eid).frame(egui::Frame::NONE).font(serif(15.0)).text_color(t.p.ink).hint_text(egui::RichText::new(tr("Add a note, then Enter")).color(t.p.ink_faint));
            let er_in = er.shrink2(vec2(4.0, 2.0));
            let resp = ui.put(er_in, edit);
            if focus {
                resp.request_focus();
            }
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if esc {
                self.mark_edit = None;
            } else if resp.lost_focus() {
                self.mark_edit = None;
                self.save_note(m.id, &text);
            } else {
                self.mark_edit = Some((m.id, text, false));
            }
        } else if m.note.is_empty() {
            w::put(&p, w::line(&p, tr("No note"), w::font(12.0), t.p.ink_faint, note_w), x, note_y);
        } else {
            let g = w::line(&p, &m.note, serif(15.0), t.p.ink, note_w);
            let full = g.elided;
            w::put(&p, g, x, note_y);
            if full && resp.hovered() {
                resp.clone().on_hover_text(m.note.clone());
            }
        }
        let mb = w::icon_button(ui, &mut self.icons, &t, &format!("mark-more-{}", m.id), more, "more", 16.0, false);
        egui::Popup::menu(&mb).show(|ui| {
            ui.set_min_width(180.0);
            if ui.button(tr("Edit note")).clicked() {
                out = Some(MarkAct::Edit);
            }
            if ui.button(tr("Copy time")).clicked() {
                out = Some(MarkAct::Copy);
            }
            if ui.button(tr("Delete")).clicked() {
                out = Some(MarkAct::Delete);
            }
        });
        if out.is_none() && !editing && resp.clicked() {
            out = Some(MarkAct::Jump);
        }
        if !editing {
            let _ = resp.on_hover_text(fill("Jump to {time}", &[("time", &clock(m.time))]));
        }
        out
    }

    // ---------- the Bookmarks page ----------

    pub(crate) fn bookmarks_page(&mut self, ui: &mut Ui, inner: Rect, src: GlassSource) {
        let t = self.t;
        let q = self.mark_search.trim().to_lowercase();
        // Bookmarks grouped by book, in shelf order, narrowed by the search.
        let mut groups: Vec<(usize, Vec<Bookmark>)> = Vec::new();
        for (b, bk) in self.lib.books.iter().enumerate() {
            let ms: Vec<Bookmark> = self
                .bookmarks
                .iter()
                .filter(|m| m.book == bk.id)
                .filter(|m| {
                    q.is_empty() || m.note.to_lowercase().contains(&q) || bk.title.to_lowercase().contains(&q) || bk.chapters[bk.chapter_at(m.time)].title.to_lowercase().contains(&q)
                })
                .cloned()
                .collect();
            if !ms.is_empty() {
                groups.push((b, ms));
            }
        }
        let total: usize = groups.iter().map(|g| g.1.len()).sum();
        let sub = format!("{} · {}", count("{n} bookmarks", total as u64, &[]), count("{n} books", groups.len() as u64, &[]));
        let bottom = self.header(ui, inner, tr("Audiobooks"), tr("Bookmarks"), &sub, false);
        let sr = Rect::from_min_size(pos2(inner.right() - 300.0, inner.top() + 24.0), vec2(300.0, 36.0));
        self.mark_search_field(ui, sr);
        let panel = Rect::from_min_max(pos2(inner.left(), bottom + SPACE_5), inner.max);
        w::glass(ui.painter(), src, panel, &t, t.c.corner, false);
        let body = panel.shrink(SPACE_3);
        if groups.is_empty() {
            let p = ui.painter();
            let msg = if q.is_empty() { tr("No bookmarks yet. Press B while a book plays to keep your place.") } else { tr("No bookmarks match.") };
            w::put(p, w::line(p, msg, w::font(14.0), t.p.ink_muted, body.width() - 24.0), body.left() + 12.0, body.top() + 24.0);
            return;
        }
        let mut acts: Vec<(usize, Bookmark, MarkAct)> = Vec::new();
        let mut open: Option<usize> = None;
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical().id_salt("all-marks").auto_shrink(false).show(ui, |ui| {
                for (b, ms) in &groups {
                    let (hr, hresp) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::click());
                    w::hover_cursor(ui, &hresp);
                    let p = ui.painter().clone();
                    let art = Rect::from_min_size(pos2(hr.left() + 8.0, hr.top() + 8.0), vec2(40.0, 40.0));
                    self.paint_book_art(ui.ctx(), &p, *b, art, theme::RADIUS_XS.min(t.c.corner.max(0.0)));
                    let (title, by) = {
                        let bk = &self.lib.books[*b];
                        (bk.title.to_string(), byline(&bk.author, &bk.narrator))
                    };
                    let trk = w::put(&p, w::line(&p, &title, serif(17.0), if hresp.hovered() { t.p.book_ink } else { t.p.ink }, hr.width() - 80.0), art.right() + 12.0, hr.top() + 20.0);
                    w::put(&p, w::line(&p, &by, w::font(12.0), t.p.ink_muted, hr.width() - 80.0), art.right() + 12.0, trk.bottom() + 10.0);
                    if hresp.clicked() {
                        open = Some(*b);
                    }
                    for m in ms {
                        let (rr, _) = ui.allocate_exact_size(vec2(ui.available_width(), MARK_H + 4.0), Sense::hover());
                        let r = Rect::from_min_size(pos2(rr.left() + 52.0, rr.top()), vec2((rr.width() - 52.0).min(640.0), MARK_H));
                        if let Some(a) = self.mark_item(ui, r, m, *b) {
                            acts.push((*b, m.clone(), a));
                        }
                    }
                    ui.allocate_exact_size(vec2(1.0, SPACE_3), Sense::hover());
                }
            });
        });
        for (b, m, a) in acts {
            self.mark_act(b, &m, a);
        }
        if let Some(b) = open {
            self.go(View::Book(b));
        }
    }

    fn mark_search_field(&mut self, ui: &mut Ui, sr: Rect) {
        let t = self.t;
        let p = ui.painter().clone();
        let id = egui::Id::unique("mark-search");
        let focused = ui.memory(|m| m.has_focus(id));
        p.rect_filled(sr, t.c.corner_sm, t.p.surface_sunken);
        p.rect_stroke(sr.shrink(0.5), t.c.corner_sm, egui::Stroke::new(if focused { 2.0 } else { 1.0 }, if focused { t.p.focus } else { t.p.line_strong }), egui::StrokeKind::Middle);
        self.icons.paint(ui.ctx(), &p, "search", Rect::from_center_size(pos2(sr.left() + 20.0, sr.center().y), vec2(16.0, 16.0)), 16.0, t.p.ink_faint);
        let edit = egui::TextEdit::singleline(&mut self.mark_search)
            .id(id)
            .hint_text(egui::RichText::new(tr("Search notes and chapters")).color(t.p.ink_faint))
            .frame(egui::Frame::NONE)
            .font(w::font(14.0))
            .text_color(t.p.ink);
        ui.put(Rect::from_min_max(pos2(sr.left() + 34.0, sr.top() + 8.0), pos2(sr.right() - 36.0, sr.bottom() - 8.0)), edit);
        if !self.mark_search.is_empty() {
            let cr = Rect::from_center_size(pos2(sr.right() - 18.0, sr.center().y), vec2(28.0, 28.0));
            if w::icon_button(ui, &mut self.icons, &t, "mark-search-clear", cr, "close", 14.0, false).clicked() {
                self.mark_search.clear();
            }
        }
    }

    // ---------- the player bar in book mode ----------

    /// Left third: the book, its author and chapter, and a bookmark button where the heart was.
    pub(crate) fn book_bar_left(&mut self, ui: &mut Ui, left: Rect, cy: f32, b: usize) {
        let t = self.t;
        let p = ui.painter().clone();
        let art = Rect::from_min_size(pos2(left.left(), cy - 20.0), vec2(40.0, 40.0));
        self.paint_book_art(ui.ctx(), &p, b, art, theme::RADIUS_XS.min(t.c.corner.max(0.0)));
        let ar = ui.interact(art, ui.scope_id().with("bar-book-art"), Sense::click());
        w::hover_cursor(ui, &ar);
        if ar.on_hover_text(tr("Go to the book")).clicked() {
            self.go(View::Book(b));
        }
        let pos = self.book_pos();
        let (title, sub) = {
            let bk = &self.lib.books[b];
            let c = bk.chapter_at(pos);
            let ch = format!("{} {}", fill("Ch. {n}", &[("n", &(c + 1))]), bk.chapters[c].title);
            (bk.title.to_string(), if bk.author.is_empty() { ch } else { format!("{} · {ch}", bk.author) })
        };
        let tx = art.right() + 12.0;
        let tw = left.right() - tx - 40.0;
        w::put(&p, w::line(&p, &title, serif(15.0), t.p.ink, tw), tx, cy - 9.0);
        w::put(&p, w::line(&p, &sub, w::font(12.0), t.p.ink_muted, tw), tx, cy + 10.0);
        let mr = Rect::from_center_size(pos2(left.right() - 16.0, cy), vec2(32.0, 32.0));
        if w::icon_button(ui, &mut self.icons, &t, "bar-mark", mr, "bookmark-add", 18.0, false).on_hover_text(tr("Add a bookmark (B)")).clicked() {
            self.add_bookmark();
        }
    }

    /// Sleep, back 30, play, forward 30 and speed around `c`; `big` is the Deck's size.
    pub(crate) fn book_transport(&mut self, ui: &mut Ui, c: Pos2, big: bool, b: usize) -> Rect {
        let t = self.t;
        let playing = self.status.state == State::Playing;
        let (play, step, small) = if big { (64.0, 44.0, 36.0) } else { (40.0, 36.0, 32.0) };
        let play_r = Rect::from_center_size(c, vec2(play, play));
        if self.book_play_button(ui, "bar-book-play", play_r, playing).clicked() {
            self.toggle();
        }
        let back = Rect::from_center_size(pos2(play_r.left() - 8.0 - step / 2.0, c.y), vec2(step, step));
        let fwd = Rect::from_center_size(pos2(play_r.right() + 8.0 + step / 2.0, c.y), vec2(step, step));
        let isz = if big { 24.0 } else { 22.0 };
        if self.skip_button(ui, "bar-back", back, false, isz) {
            self.book_skip(-self.skip_secs(false));
        }
        if self.skip_button(ui, "bar-fwd", fwd, true, isz) {
            self.book_skip(self.skip_secs(true));
        }
        let moon = Rect::from_center_size(pos2(back.left() - 8.0 - small / 2.0, c.y), vec2(small, small));
        let spd = Rect::from_center_size(pos2(fwd.right() + 8.0 + (small + 12.0) / 2.0, c.y), vec2(small + 12.0, small));
        let hint = self.sleep_hint();
        if w::icon_button(ui, &mut self.icons, &t, "bar-sleep", moon, "moon", 18.0, self.sleep.is_some()).on_hover_text(hint).clicked() {
            self.set_sleep(if self.sleep.is_some() { 0 } else { 2 });
        }
        let speed = self.book_state(b).speed;
        let resp = ui.interact(spd, ui.scope_id().with("bar-speed"), Sense::click());
        w::hover_cursor(ui, &resp);
        let p = ui.painter();
        if resp.hovered() {
            w::fill(p, spd, &t, t.c.corner_sm, t.p.surface_raised);
        }
        let on = (speed - 1.0).abs() > 0.001;
        let g = w::line(p, &fmt_speed(speed), w::mono(12.0), if on { t.p.book_ink } else if resp.hovered() { t.p.ink } else { t.p.ink_muted }, 60.0);
        let gw = g.size().x;
        w::put(p, g, spd.center().x - gw / 2.0, c.y);
        voice::name(&resp, &format!("{}: {}", tr("Speed"), fmt_speed(speed)));
        if resp.on_hover_text(tr("Speed")).clicked() {
            let next = SPEEDS.iter().copied().find(|&s| s > speed + 0.001).unwrap_or(SPEEDS[0]);
            self.set_book_speed(b, next);
        }
        Rect::from_min_max(moon.min, spd.max)
    }

    /// The bar's seek: the chapter, with its own times.
    pub(crate) fn book_bar_seek(&mut self, ui: &mut Ui, center: Rect, sy: f32, b: usize, id: &'static str) {
        let t = self.t;
        let p = ui.painter().clone();
        let pos = self.book_pos();
        let (lo, hi) = {
            let bk = &self.lib.books[b];
            let c = &bk.chapters[bk.chapter_at(pos)];
            (c.start, c.start + c.duration)
        };
        voice::silent(&p);
        let tl = w::line(&p, &clock(pos - lo), w::mono(12.0), t.p.ink_faint, 60.0);
        let tlw = tl.size().x.max(34.0);
        w::put_right(&p, tl, center.left() + tlw, sy);
        w::put(&p, w::line(&p, &clock(hi - lo), w::mono(12.0), t.p.ink_faint, 60.0), center.right() - tlw, sy);
        voice::close(&p);
        let seek = Rect::from_min_max(pos2(center.left() + tlw + 12.0, sy - 10.0), pos2(center.right() - tlw - 12.0, sy + 10.0));
        if seek.width() > 40.0 {
            self.book_seek_bar(ui, id, seek, b, lo, hi, pos);
        }
    }
}
