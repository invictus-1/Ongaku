//! Lyrics: the Lyrics page (the bar's lyrics button, or L) and the Deck's Lyrics tab. Timed
//! lyrics follow the song (the line being sung lit, the rest scrolling past; click a line to go
//! there); plain ones are text to scroll. They're looked for on a worker thread when the song
//! changes, so the bar's button can show when a song has them.

use ongaku_words::tr;
use std::path::PathBuf;
use std::time::Instant;

use crossbeam_channel::Receiver;
use egui::{Align2, Rect, Sense, Ui, pos2, vec2};

use super::{App, Tab, View};
use crate::lyrics::{self, Found, From, Lyrics};
use crate::theme::{SPACE_2, SPACE_5, alpha};
use crate::ui::{self as w, GlassSource};

/// LRCLIB's "none" is asked again after this long, in case the song was added since.
const RETRY_NONE: i64 = 14 * 86_400;

#[derive(Default)]
pub(crate) struct LyricsView {
    /// The song (and whether online was on) the lyrics below are for.
    for_song: Option<(PathBuf, bool)>,
    found: Option<Found>,
    job: Option<Receiver<Found>>,
    /// Where the lines are scrolled to (pixels from the first line's top), and when the
    /// listener last scrolled by hand (following the song waits a moment after).
    y: f32,
    user: Option<Instant>,
}

/// Finds a song's lyrics: beside it, inside it, then (when asked to) LRCLIB, through the kept
/// answers first.
fn find(path: PathBuf, ask: lyrics::Ask, online: bool) -> Found {
    if let Some(l) = lyrics::local(&path) {
        return Found::Lyrics(l);
    }
    let Ok(store) = crate::store::Store::open() else { return Found::None };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let kept = store.lyrics(&path);
    match &kept {
        Some((kind, text, _)) if kind == "found" => {
            if let Some(l) = lyrics::parse(text, From::Online) {
                return Found::Lyrics(l);
            }
        }
        Some((kind, _, _)) if kind == "instrumental" => return Found::Instrumental,
        Some((_, _, at)) if now - at < RETRY_NONE => return Found::None,
        _ => {}
    }
    if !online || ask.title.trim().is_empty() {
        return Found::None;
    }
    match lyrics::online(&ask) {
        Ok(found) => {
            let (kind, text) = match &found {
                Found::Lyrics(l) => ("found", to_lrc(l)),
                Found::Instrumental => ("instrumental", String::new()),
                Found::None | Found::Unreached => ("none", String::new()),
            };
            let _ = store.set_lyrics(&path, kind, &text);
            found
        }
        Err(e) => {
            log::warn!("lyrics: {e}");
            Found::Unreached
        }
    }
}

/// Lyrics back to LRC text, for keeping.
fn to_lrc(l: &Lyrics) -> String {
    l.lines
        .iter()
        .map(|x| {
            if l.synced {
                let cs = (x.at * 100.0).round() as i64;
                format!("[{:02}:{:02}.{:02}]{}\n", cs / 6000, cs / 100 % 60, cs % 100, x.text)
            } else {
                x.text.clone() + "\n"
            }
        })
        .collect()
}

impl App {
    /// Looks for the playing song's lyrics when it changes (and when online lookup is turned on).
    pub(crate) fn lyrics_poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.lyrics.job
            && let Ok(f) = rx.try_recv()
        {
            self.lyrics.found = Some(f);
            self.lyrics.job = None;
            self.lyrics.y = 0.0;
            self.lyrics.user = None;
        }
        let Some(c) = self.current() else { return };
        let trk = &self.lib.tracks[c];
        let online = self.settings.playback.lyrics_online;
        let want = (trk.path.clone(), online);
        if self.lyrics.for_song.as_ref() == Some(&want) {
            return;
        }
        // Turning online on asks again only for a song that had none.
        let same_song = self.lyrics.for_song.as_ref().is_some_and(|f| f.0 == want.0);
        self.lyrics.for_song = Some(want);
        if same_song && !matches!(self.lyrics.found, Some(Found::None | Found::Unreached)) {
            return;
        }
        if !same_song {
            self.lyrics.found = None;
        }
        let ask = lyrics::Ask { title: trk.title.to_string(), artist: trk.artist.to_string(), album: trk.album.to_string(), duration: trk.duration };
        let path = trk.path.clone();
        let (tx, rx) = crossbeam_channel::bounded(1);
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new().name("ongaku-lyrics".into()).spawn(move || {
            let _ = tx.send(ongaku_problems::caught(|| find(path, ask, online)).unwrap_or(Found::None));
            ctx.request_repaint();
        });
        if spawned.is_ok() {
            self.lyrics.job = Some(rx);
        }
    }

    /// True when the playing song has lyrics to show.
    pub(crate) fn has_lyrics(&self) -> bool {
        self.book_index().is_none() && matches!(self.lyrics.found, Some(Found::Lyrics(_)))
    }

    /// Opens the lyrics, or closes them if they're showing: the Lyrics page, or the Deck's tab.
    pub(crate) fn toggle_lyrics(&mut self) {
        if self.settings.deck {
            self.tab = if self.tab == Tab::Lyrics { Tab::Queue } else { Tab::Lyrics };
        } else if self.view == View::Lyrics {
            self.back();
        } else {
            self.go(View::Lyrics);
        }
    }

    /// Where the lyrics came from, for a small label.
    fn lyrics_label(&self) -> Option<String> {
        let Some(Found::Lyrics(l)) = &self.lyrics.found else { return None };
        let from = match l.from {
            From::File => tr("from the .lrc file"),
            From::Tag => tr("from the song's tags"),
            From::Online => tr("from LRCLIB"),
        };
        Some(if l.synced { from.to_string() } else { format!("{from} · {}", tr("not timed||lyrics without times")) })
    }

    /// The Lyrics tab, in the Deck's list panel (`inner` is inside its padding).
    pub(crate) fn deck_lyrics(&mut self, ui: &mut Ui, inner: Rect) {
        let t = self.t;
        let p = ui.painter().clone();
        self.lyrics_poll(ui.ctx());
        w::overline(&p, &t, tr("Lyrics"), inner.left() + 4.0, inner.top() + 18.0);
        if let Some(label) = self.lyrics_label() {
            w::put_right(&p, w::line(&p, &label, w::mono(12.0), t.p.ink_faint, 260.0), inner.right() - 4.0, inner.top() + 18.0);
        }
        let body = Rect::from_min_max(pos2(inner.left(), inner.top() + 36.0 + SPACE_2), inner.max);
        self.lyrics_body(ui, body, false);
    }

    /// The Lyrics page: the song's cover beside its lyrics, big enough to sing along to.
    pub(crate) fn lyrics_page(&mut self, ui: &mut Ui, inner: Rect, src: GlassSource) {
        let t = self.t;
        let p = ui.painter().clone();
        self.lyrics_poll(ui.ctx());
        let cur = if self.book_index().is_some() { None } else { self.current() };
        let (title, sub) = match cur {
            Some(c) => {
                let trk = &self.lib.tracks[c];
                (trk.title.to_string(), format!("{} · {}", trk.artist, trk.album))
            }
            None => (tr("Lyrics").to_string(), tr("Sing along to the song that's playing").to_string()),
        };
        let bottom = self.header(ui, inner, tr("Lyrics"), &title, &sub, false);
        if let Some(label) = self.lyrics_label() {
            w::put_right(&p, w::line(&p, &label, w::mono(12.0), t.p.ink_faint, 300.0), inner.right(), inner.top() + 7.0);
        }
        let panel = Rect::from_min_max(pos2(inner.left(), bottom + SPACE_5), inner.max);
        w::glass(ui.painter(), src, panel, &t, t.c.corner, false);
        let mut body = panel.shrink(SPACE_5);
        // The cover at the left when there's room for it and the lines both.
        if let Some(c) = cur
            && body.width() >= 820.0
        {
            let side = (body.width() * 0.3).min(body.height() * 0.62).min(320.0);
            let art = Rect::from_min_size(pos2(body.left(), body.top() + (body.height() - side) * 0.4), vec2(side, side));
            let a = self.lib.tracks[c].album_index;
            self.paint_art(ui.ctx(), &p, a, art, t.c.corner);
            let resp = ui.interact(art, ui.scope_id().with("lyrics-art"), Sense::click());
            w::hover_cursor(ui, &resp);
            if resp.on_hover_text(tr("Go to album")).clicked() {
                self.go(View::Album(a));
            }
            body.min.x = art.right() + SPACE_5;
        }
        self.lyrics_body(ui, body, true);
    }

    /// The lyrics, or what to do when there are none, in `body`; `big` for the Lyrics page.
    fn lyrics_body(&mut self, ui: &mut Ui, body: Rect, big: bool) {
        let t = self.t;
        let p = ui.painter().clone();
        let say = |head: &str, more: &str| -> Rect {
            let (hs, ms) = if big { (22.0, 14.0) } else { (16.0, 13.0) };
            let wrap = (body.width() - 24.0).min(560.0);
            let hg = p.layout(head.to_string(), w::font_sb(hs), t.p.ink, wrap);
            let mg = (!more.is_empty()).then(|| p.layout(more.to_string(), w::font(ms), t.p.ink_muted, wrap));
            let h = hg.size().y + mg.as_ref().map_or(0.0, |g| 10.0 + g.size().y);
            // Big: in the middle of the panel; small: at the top left, as the Deck's tabs are.
            let (x, top) = if big { (body.center().x - wrap / 2.0, body.top() + body.height() * 0.4 - h / 2.0) } else { (body.left() + 12.0, body.top() + 18.0) };
            let r = Rect::from_min_size(pos2(x, top), vec2(wrap, h));
            let hx = if big { body.center().x - hg.size().x / 2.0 } else { x };
            let hb = top + hg.size().y;
            p.galley(pos2(hx, top), hg, t.p.ink);
            if let Some(g) = mg {
                let mx = if big { body.center().x - g.size().x / 2.0 } else { x };
                p.galley(pos2(mx, hb + 10.0), g, t.p.ink_muted);
            }
            r
        };
        if self.book_index().is_some() {
            say(tr("Audiobooks don't have lyrics."), "");
            return;
        }
        if self.current().is_none() {
            say(tr("Play a song to see its lyrics here."), "");
            return;
        }
        let found = match &self.lyrics.found {
            None => {
                say(tr("Looking for lyrics…"), "");
                return;
            }
            Some(Found::Unreached) => {
                say(tr("No lyrics for this song yet."), tr("LRCLIB couldn't be reached. Ongaku asks again the next time the song plays."));
                return;
            }
            Some(Found::None) => {
                let online = self.settings.playback.lyrics_online;
                let more = if online {
                    tr("LRCLIB doesn't have this one. Put a .lrc file with the song's name beside it (Song.flac → Song.lrc) and it shows here.")
                } else {
                    tr("Put a .lrc file with the song's name beside it (Song.flac → Song.lrc), or let Ongaku look for lyrics online at LRCLIB.")
                };
                let r = say(tr("No lyrics for this song."), more);
                if !online {
                    let label = tr("Find lyrics online");
                    let bw = 16.0 * 2.0 + w::line(&p, label, w::font_sb(14.0), t.p.ink, 400.0).size().x + 26.0;
                    let x = if big { body.center().x - bw / 2.0 } else { r.left() };
                    if w::button(ui, &mut self.icons, &t, "lyrics-online", pos2(x, r.bottom() + 18.0), label, Some("search"), true).0.clicked() {
                        self.settings.playback.lyrics_online = true;
                        self.save_settings();
                    }
                }
                return;
            }
            Some(Found::Instrumental) => {
                if big {
                    let g = w::line(&p, tr("Instrumental"), w::font_sb(30.0), t.p.ink_muted, body.width());
                    w::put(&p, g.clone(), body.center().x - g.size().x / 2.0, body.top() + body.height() * 0.4);
                } else {
                    w::display(&p, &t, tr("Instrumental"), 30.0, body.left() + 12.0, body.top() + 24.0, body.width() - 24.0, t.p.ink_muted);
                }
                return;
            }
            Some(Found::Lyrics(l)) => l.clone(),
        };
        self.lyrics_lines(ui, body, &found, big);
    }

    fn lyrics_lines(&mut self, ui: &mut Ui, body: Rect, l: &Lyrics, big: bool) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        let p = ui.painter().with_clip_rect(body);
        let pos = self.status.position;
        let cur = l.at(pos);
        let wrap = (body.width() - 48.0).max(120.0);
        let gap = match (l.synced, big) {
            (true, true) => 24.0,
            (true, false) => 16.0,
            (false, true) => 12.0,
            (false, false) => 8.0,
        };
        // Lay every line out once, to know where each one sits.
        let (now, other, plain) = if big { (36.0, 27.0, 22.0) } else { (24.0, 20.0, 16.0) };
        let font = |i: usize| if l.synced { w::font_sb(if Some(i) == cur { now } else { other }) } else { w::font(plain) };
        let mut tops = Vec::with_capacity(l.lines.len());
        let mut galleys = Vec::with_capacity(l.lines.len());
        let mut y = 0.0;
        for (i, line) in l.lines.iter().enumerate() {
            let text = if line.text.is_empty() && l.synced { "♪".to_string() } else { line.text.clone() };
            let f = font(i);
            let f = egui::FontId::new(f.size, crate::theme::family_for(f.family, &text));
            let g = p.layout(text, f, t.p.ink, wrap);
            tops.push(y);
            y += g.size().y.max(if l.synced { other * 1.4 } else { plain * 1.1 }) + gap;
            galleys.push(g);
        }
        let total = y;
        // By hand: the wheel scrolls, and following the song waits three seconds after.
        let resp = ui.interact(body, ui.scope_id().with("lyrics"), Sense::hover());
        let wheel = if resp.hovered() { ui.input(|i| i.smooth_scroll_delta.y) } else { 0.0 };
        let max = (total - body.height() * 0.5).max(0.0);
        if wheel != 0.0 {
            self.lyrics.y = (self.lyrics.y - wheel).clamp(-body.height() * 0.3, max);
            self.lyrics.user = Some(Instant::now());
        }
        let following = l.synced && self.lyrics.user.is_none_or(|u| u.elapsed().as_secs_f32() > 3.0);
        if following {
            // The line being sung sits two fifths of the way down.
            let target = match cur {
                Some(i) => tops[i] + galleys[i].size().y / 2.0 - body.height() * 0.4,
                None => -body.height() * 0.4 + 14.0,
            };
            self.lyrics.y = crate::motion::glide(&ctx, ui.scope_id().with("lyrics-y"), target, 0.45);
            self.lyrics.user = None;
        } else {
            // Keep the glide where the hand left it, so following again starts from here.
            let _ = crate::motion::glide(&ctx, ui.scope_id().with("lyrics-y"), self.lyrics.y, 0.0);
        }
        let mut seek = None;
        for (i, g) in galleys.into_iter().enumerate() {
            let top = body.top() + tops[i] - self.lyrics.y;
            let h = g.size().y;
            if top + h < body.top() - 40.0 || top > body.bottom() + 40.0 {
                continue;
            }
            let x = body.center().x - g.size().x / 2.0;
            let r = Rect::from_min_size(pos2(x, top), g.size());
            // Lines fade towards the panel's edges.
            let edge = ((r.center().y - body.top()).min(body.bottom() - r.center().y) / 60.0).clamp(0.0, 1.0);
            let color = if !l.synced {
                t.p.ink
            } else if Some(i) == cur {
                t.p.accent_ink
            } else {
                let lr = ui.interact(r.expand2(vec2(12.0, 4.0)).intersect(body), ui.scope_id().with(("lyric", i)), Sense::click());
                w::hover_cursor(ui, &lr);
                if lr.clicked() {
                    seek = Some(l.lines[i].at);
                }
                let rest = if cur.is_some_and(|c| i < c) { t.p.ink_faint } else { t.p.ink_muted };
                if lr.hovered() { t.p.ink } else { rest }
            };
            p.galley_with_override_text_color(r.min, g, alpha(color, edge));
        }
        if l.synced && cur.is_none() && l.lines.first().is_some_and(|f| f.at > 3.0) {
            // Before the first line: a countdown of dots.
            let left = l.lines[0].at - pos;
            let dots = "• ".repeat(((left / 1.5).ceil() as usize).clamp(1, 3));
            p.text(pos2(body.center().x, body.top() + body.height() * 0.4 - 40.0), Align2::CENTER_CENTER, dots.trim_end(), w::font_sb(20.0), alpha(t.p.ink_muted, 0.6));
        }
        if let Some(at) = seek {
            self.player.seek(at + 0.01);
            self.lyrics.user = None;
        }
    }
}
