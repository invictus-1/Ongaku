//! Wrapped: a year of listening, told a slide at a time. The figures come from the store on a
//! worker thread; the slides step on with ← and →, a click, or the dots along the top, and the
//! last one is a card that can be saved as a picture or turned into a playlist.

use ongaku_voice as voice;
use ongaku_words::{count, decimal, fill, key, month, month_short, number, percent, sentences, tr, weekday};
use std::collections::HashMap;
use std::path::PathBuf;

use crossbeam_channel::Receiver;
use egui::{CornerRadius, Painter, Rect, Sense, Ui, pos2, vec2};

use super::stats::{nice_date, span, streaks};
use super::{App, View};
use crate::motion;
use crate::store::Recap;
use crate::theme::{Theme, alpha};
use crate::ui::{self as w, GlassSource};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Slide {
    Intro,
    Time,
    Song,
    Songs,
    Artists,
    Albums,
    Months,
    Persona,
    Books,
    Summary,
    Empty,
}

impl Slide {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Slide::Intro => "intro",
            Slide::Time => "time",
            Slide::Song => "song",
            Slide::Songs => "songs",
            Slide::Artists => "artists",
            Slide::Albums => "albums",
            Slide::Months => "months",
            Slide::Persona => "persona",
            Slide::Books => "books",
            Slide::Summary => "summary",
            Slide::Empty => "empty",
        }
    }
}

/// The year's figures, tied to the library.
pub(crate) struct WrappedView {
    /// The year asked for (0: this year) and the year shown.
    asked: i32,
    year: i32,
    r: Recap,
    /// Most played first: (track, plays, seconds). Up to 25, for the playlist.
    top_songs: Vec<(usize, u32, f64)>,
    /// (credited artist, seconds).
    top_artists: Vec<(String, f64)>,
    /// (album, seconds).
    top_albums: Vec<(usize, f64)>,
    artists: usize,
    songs: usize,
    streak: u32,
    first: Option<usize>,
    /// The book heard most, and for how long.
    book: Option<(usize, f64)>,
    persona: (String, String),
    slides: Vec<Slide>,
}

/// What the page is waiting for.
pub(crate) struct WrappedJob {
    asked: i32,
    rx: Receiver<Option<Recap>>,
}

/// How far into its entrance one element of a slide is: each starts a little after the last.
fn reveal(k: f32, i: usize) -> f32 {
    motion::ease_out(((k * 1.25 - 0.08 * i as f32) / 0.45).clamp(0.0, 1.0))
}

/// The largest display size, from `size` down to `min`, at which `text` fits in `max_w`.
fn fit(p: &Painter, t: &Theme, text: &str, size: f32, min: f32, max_w: f32) -> f32 {
    let mut s = size;
    while s > min {
        let g = w::spaced(p, &t.display_text(text), egui::FontId::new(s, t.display_family_for(p.ctx(), &t.display_text(text))), t.p.ink, t.c.track * s, f32::INFINITY);
        if g.size().x <= max_w {
            break;
        }
        s = (s - 4.0).max(min);
    }
    s
}

/// A painter drawing at `a` of full strength.
fn faded(p: &Painter, a: f32) -> Painter {
    let mut q = p.clone();
    q.multiply_opacity(a);
    q
}

/// Hours, or minutes under two hours: "212 hours", "84 minutes".
fn hours(secs: f64) -> String {
    let h = secs / 3600.0;
    if h >= 2.0 { count("{n} hours", h.round() as u64, &[]) } else { count("{n} minutes", (secs / 60.0).round() as u64, &[]) }
}

/// What kind of listener the year shows, as a title and a line about it.
fn persona(r: &Recap, top_artist: Option<&(String, f64)>, top_song: Option<(&str, u32)>, artists: usize) -> (String, String) {
    let total: f64 = r.hours.iter().sum();
    if total <= 0.0 {
        return (tr("Just getting started").into(), tr("Play a few albums and this fills in.").into());
    }
    let share = |hs: &[usize]| hs.iter().map(|&h| r.hours[h]).sum::<f64>() / total;
    let late = share(&[22, 23, 0, 1, 2, 3]);
    let early = share(&[5, 6, 7, 8]);
    let weekend = (r.weekdays[0] + r.weekdays[6]) / total;
    let pct = |x: f64| percent(100.0 * x);
    if late >= 0.3 {
        return (tr("Night owl").into(), fill("{share} of your listening happened after 10 pm.", &[("share", &pct(late))]));
    }
    if early >= 0.25 {
        return (tr("Early riser").into(), fill("{share} of your listening happened before 9 am.", &[("share", &pct(early))]));
    }
    if let Some((name, secs)) = top_artist
        && secs / total >= 0.25
    {
        return (tr("Devoted").into(), fill("{share} of your time went to {name}.", &[("share", &pct(secs / total)), ("name", &name)]));
    }
    if let Some((title, n)) = top_song
        && n >= 25
    {
        return (tr("On repeat").into(), count("You played {title} {n} times.", n as u64, &[("title", &title)]));
    }
    if artists >= 40 {
        return (tr("Explorer||someone who finds new artists").into(), count("{n} different artists made it into your year.", artists as u64, &[]));
    }
    if weekend >= 0.4 {
        return (tr("Weekend listener").into(), fill("{share} of your listening fell on Saturdays and Sundays.", &[("share", &pct(weekend))]));
    }
    let peak = (0..24).max_by(|&a, &b| r.hours[a].total_cmp(&r.hours[b])).unwrap_or(12);
    (tr("All-day listener").into(), fill("Your music ran through the whole day, peaking around {time}.", &[("time", &format!("{peak}:00"))]))
}

/// "Other years": one chip per year with music; returns the one clicked.
fn years(ui: &Ui, t: &Theme, v: &WrappedView, at: egui::Pos2) -> Option<i32> {
    let p = ui.painter();
    let (mut x, y) = (at.x, at.y);
    w::overline(p, t, tr("Other years"), x, y);
    x += 110.0;
    let mut pick = None;
    for &yr in v.r.years.iter().take(6) {
        let here = yr == v.year;
        let g = w::line(p, &yr.to_string(), w::mono(13.0), if here { t.p.on_accent } else { t.p.ink }, 80.0);
        let r = Rect::from_min_size(pos2(x, y - 14.0), vec2(g.size().x + 24.0, 28.0));
        let hit = ui.interact(r, ui.scope_id().with(("wrapped-year", yr)), Sense::click());
        voice::choice(&hit, here);
        w::hover_cursor(ui, &hit);
        w::fill(p, r, t, t.c.corner_sm, if here { t.p.accent } else if hit.hovered() { t.p.surface_raised } else { t.p.surface_sunken });
        w::put(p, g, r.left() + 12.0, r.center().y);
        if hit.clicked() && !here {
            pick = Some(yr);
        }
        x = r.right() + 8.0;
    }
    pick
}

/// Where the Pictures folder is.
#[cfg(windows)]
fn pictures_dir() -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Pictures, KNOWN_FOLDER_FLAG, SHGetKnownFolderPath};
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Pictures, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const std::ffi::c_void));
        s.map(PathBuf::from)
    }
}

#[cfg(not(windows))]
fn pictures_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Pictures"))
}

impl App {
    /// The local year, from the clock and the time zone.
    pub(crate) fn this_year(&self) -> i32 {
        self.store.as_ref().and_then(|s| s.this_year().ok()).unwrap_or(2026)
    }

    fn ask_wrapped(&mut self, ctx: &egui::Context, asked: i32) {
        if self.wrapped_job.as_ref().is_some_and(|j| j.asked == asked) || self.store.is_none() {
            return;
        }
        self.listen_write();
        let (tx, rx) = crossbeam_channel::bounded(1);
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new().name("ongaku-wrapped".into()).spawn(move || {
            let r = crate::store::Store::open()
                .and_then(|db| {
                    let year = if asked == 0 { db.this_year()? } else { asked };
                    db.recap(year)
                })
                .map_err(|e| log::warn!("wrapped: {e:#}"))
                .ok();
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        if spawned.is_ok() {
            self.wrapped_job = Some(WrappedJob { asked, rx });
        }
    }

    fn build_wrapped(&self, asked: i32, r: Recap) -> WrappedView {
        let tracks = &self.lib.tracks;
        let mut by: HashMap<usize, (f64, u32)> = HashMap::new();
        for (p, x) in &r.secs {
            if let Some(i) = self.lib.find(p) {
                by.entry(i).or_default().0 += x;
            }
        }
        for (p, c) in &r.plays_by_path {
            if let Some(i) = self.lib.find(p) {
                by.entry(i).or_default().1 = *c;
            }
        }
        let mut songs: Vec<(usize, u32, f64)> = by.iter().filter(|(_, e)| e.1 > 0 || e.0 >= 30.0).map(|(&i, e)| (i, e.1, e.0)).collect();
        songs.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.total_cmp(&a.2)).then(a.0.cmp(&b.0)));
        let heard = songs.len();
        let mut artists: HashMap<String, f64> = HashMap::new();
        let mut albums: HashMap<usize, f64> = HashMap::new();
        for &(i, _, secs) in &songs {
            *artists.entry(tracks[i].credited().to_string()).or_default() += secs;
            *albums.entry(tracks[i].album_index).or_default() += secs;
        }
        let mut top_artists: Vec<(String, f64)> = artists.into_iter().filter(|(k, _)| !k.is_empty()).collect();
        top_artists.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let n_artists = top_artists.len();
        top_artists.truncate(5);
        let mut top_albums: Vec<(usize, f64)> = albums.into_iter().filter(|(a, _)| *a < self.lib.albums.len()).collect();
        top_albums.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        top_albums.truncate(5);
        songs.truncate(25);
        let streak = streaks(&r.days, "").1;
        let first = r.first.as_ref().and_then(|(p, _)| self.lib.find(p));
        let files: HashMap<&std::path::Path, usize> = self.lib.books.iter().enumerate().flat_map(|(b, bk)| bk.files.iter().map(move |f| (f.path.as_path(), b))).collect();
        let mut per_book: HashMap<usize, f64> = HashMap::new();
        for (p, secs) in &r.book_files {
            if let Some(&b) = files.get(p.as_path()) {
                *per_book.entry(b).or_default() += secs;
            }
        }
        let book = per_book.into_iter().max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)));
        let persona = persona(&r, top_artists.first(), songs.first().map(|s| (&*tracks[s.0].title, s.1)), n_artists);
        let slides = if r.music < 60.0 {
            vec![Slide::Empty]
        } else {
            let mut v = vec![Slide::Intro, Slide::Time];
            if !songs.is_empty() {
                v.push(Slide::Song);
            }
            if songs.len() >= 2 {
                v.push(Slide::Songs);
            }
            if !top_artists.is_empty() {
                v.push(Slide::Artists);
            }
            if !top_albums.is_empty() {
                v.push(Slide::Albums);
            }
            v.extend([Slide::Months, Slide::Persona]);
            if r.book_secs >= 600.0 {
                v.push(Slide::Books);
            }
            v.push(Slide::Summary);
            v
        };
        WrappedView { asked, year: r.year, top_songs: songs, top_artists, top_albums, artists: n_artists, songs: heard, streak, first, book, persona, slides, r }
    }

    /// ← and → on the Wrapped page.
    pub(crate) fn wrapped_step(&mut self, d: i32) {
        let n = self.wrapped.as_ref().map_or(1, |v| v.slides.len());
        self.wrapped_slide = (self.wrapped_slide.min(n - 1) as i32 + d).clamp(0, n as i32 - 1) as usize;
    }

    pub(crate) fn wrapped_page(&mut self, ui: &mut Ui, inner: Rect, src: GlassSource, asked: i32) {
        let ctx = ui.ctx().clone();
        if let Some(j) = &self.wrapped_job
            && let Ok(r) = j.rx.try_recv()
        {
            let asked = j.asked;
            self.wrapped_job = None;
            self.wrapped_failed = r.is_none();
            if let Some(r) = r {
                self.wrapped = Some(self.build_wrapped(asked, r));
                self.wrapped_slide = 0;
            }
        }
        if let Some(rx) = &self.wrapped_saved
            && let Ok(res) = rx.try_recv()
        {
            self.wrapped_saved = None;
            match res {
                Ok(name) => self.toast(&fill("Saved to Pictures as {name}", &[("name", &name)]), None),
                Err(e) => self.toast(&fill("Couldn't save the picture: {why}", &[("why", &tr(e))]), None),
            }
        }
        if !self.wrapped_failed && self.wrapped.as_ref().is_none_or(|v| v.asked != asked) {
            self.ask_wrapped(&ctx, asked);
        }
        let t = self.t;
        let p = ui.painter().clone();
        w::glass(&p, src, inner, &t, t.c.corner, true);
        let Some(v) = self.wrapped.take().filter(|v| v.asked == asked) else {
            let year = if asked == 0 { self.this_year() } else { asked };
            let note = if self.wrapped_job.is_some() { fill("Adding up {year}…", &[("year", &year)]) } else { tr("Wrapped couldn't read your listening. Go back to Stats and try again.").into() };
            w::display(&p, &t, &note, 28.0, inner.left() + 56.0, inner.center().y - 20.0, inner.width() - 112.0, t.p.ink_muted);
            return;
        };
        if let Some(name) = self.wrapped_goto.take() {
            self.wrapped_shown = Some(std::time::Instant::now());
            self.wrapped_slide = match name {
                "last" => v.slides.len() - 1,
                n => v.slides.iter().position(|s| s.name() == n).unwrap_or(0),
            };
        }
        let n = v.slides.len();
        let at = self.wrapped_slide.min(n - 1);
        self.wrapped_slide = at;
        let slide = v.slides[at];

        // The slide's entrance, from the frame it changes.
        let id = ui.make_persistent_id("wrapped");
        if motion::changed(&ctx, id.with("slide"), &(v.year, at)) || motion::changed(&ctx, id.with("view"), &self.view) {
            motion::fire(&ctx, id.with("in"));
        }
        let k = if motion::on() { motion::moment(&ctx, id.with("in"), 1.1).unwrap_or(1.0) } else { 1.0 };

        // Soft colour behind the words, drifting to new places as the slides change.
        let clip = p.with_clip_rect(inner.shrink(1.0));
        let spots = [
            [(0.82, 0.22, 0.30), (0.12, 0.85, 0.22)],
            [(0.18, 0.25, 0.28), (0.88, 0.80, 0.24)],
            [(0.70, 0.75, 0.32), (0.20, 0.15, 0.20)],
        ];
        let set = spots[at % spots.len()];
        let colours = [t.p.accent, if slide == Slide::Books { t.p.book } else { t.p.viz_mid }];
        for (i, &(fx, fy, fr)) in set.iter().enumerate() {
            let cx = motion::glide(&ctx, id.with(("sx", i)), inner.left() + inner.width() * fx, 0.9);
            let cy = motion::glide(&ctx, id.with(("sy", i)), inner.top() + inner.height() * fy, 0.9);
            let rad = inner.height().min(inner.width()) * fr;
            for (j, a) in [(1.0, 0.05), (0.72, 0.06), (0.45, 0.07)] {
                clip.circle_filled(pos2(cx, cy), rad * j, alpha(colours[i], a));
            }
        }

        // Clicking the right of the card goes on, the left goes back. Buttons drawn later win.
        // Only for the mouse: the keyboard has the arrow keys, a reader the bars along the top.
        let card = ui.interact(inner, id.with("card"), Sense::CLICK);
        if card.clicked()
            && let Some(pos) = card.interact_pointer_pos()
        {
            self.wrapped_step(if pos.x < inner.left() + inner.width() * 0.3 { -1 } else { 1 });
        }

        // Along the top: the title, a dot per slide, and the way out.
        let top = inner.top() + 30.0;
        w::overline(&p, &t, &format!("Ongaku Wrapped · {}", v.year), inner.left() + 32.0, top);
        let close = Rect::from_center_size(pos2(inner.right() - 32.0, top), vec2(32.0, 32.0));
        if w::icon_button(ui, &mut self.icons, &t, "wrapped-close", close, "close", 18.0, false).clicked() {
            self.go(View::Stats);
        }
        let bar = Rect::from_min_max(pos2(inner.left() + 32.0, top + 22.0), pos2(inner.right() - 32.0, top + 25.0));
        let gap = 6.0;
        let seg = (bar.width() - gap * (n as f32 - 1.0)) / n as f32;
        for i in 0..n {
            let r = Rect::from_min_size(pos2(bar.left() + i as f32 * (seg + gap), bar.top()), vec2(seg, bar.height()));
            let hit = ui.interact(r.expand2(vec2(0.0, 8.0)), id.with(("dot", i)), Sense::click());
            voice::name(&hit, &format!("{} / {n}", i + 1));
            voice::choice(&hit, i == at);
            w::hover_cursor(ui, &hit);
            if hit.clicked() {
                self.wrapped_slide = i;
            }
            p.rect_filled(r, 2.0, alpha(t.p.ink, if hit.hovered() { 0.3 } else { 0.16 }));
            let fill = if i < at { 1.0 } else if i == at { motion::ease_out(k) } else { 0.0 };
            if fill > 0.0 {
                p.rect_filled(Rect::from_min_size(r.min, vec2(r.width() * fill, r.height())), 2.0, t.p.accent);
            }
        }

        // Along the bottom: how to move on, and where we are.
        let foot = inner.bottom() - 28.0;
        let hint = if at + 1 < n { tr("← → or click to move on") } else { tr("← to look back") };
        w::put(&p, w::line(&p, hint, w::font(12.0), t.p.ink_faint, 300.0), inner.left() + 32.0, foot);
        w::put_right(&p, w::line(&p, &format!("{} / {n}", at + 1), w::mono(12.0), t.p.ink_faint, 100.0), inner.right() - 32.0, foot);

        let c = Rect::from_min_max(pos2(inner.left() + 64.0, inner.top() + 84.0), pos2(inner.right() - 64.0, inner.bottom() - 64.0));
        let mut act: Option<Act> = None;
        match slide {
            Slide::Empty => {
                let e = faded(&p, reveal(k, 0));
                w::overline(&e, &t, tr("Not much to wrap yet"), c.left(), c.top() + 40.0);
                w::display(&e, &t, &v.year.to_string(), 120.0, c.left(), c.top() + 64.0, c.width(), t.p.accent_ink);
                let e = faded(&p, reveal(k, 1));
                w::put(&e, w::line(&e, &fill("Ongaku hasn't heard enough music in {year} to look back on.", &[("year", &v.year)]), w::font(20.0), t.p.ink, c.width()), c.left(), c.top() + 230.0);
                w::put(&e, w::line(&e, tr("Play some favourites and come back: every song counts from its first 30 seconds."), w::font(15.0), t.p.ink_muted, c.width()), c.left(), c.top() + 264.0);
                if v.r.years.iter().any(|&y| y != v.year) {
                    act = years(ui, &t, &v, pos2(c.left(), (c.top() + 320.0).min(c.bottom() - 18.0))).map(Act::Year);
                }
            }
            Slide::Intro => {
                let e = faded(&p, reveal(k, 0));
                w::overline(&e, &t, tr("Your year in music"), c.left(), c.top() + 30.0);
                let size = (c.height() * 0.42).clamp(96.0, 260.0);
                let y = c.top() + 50.0 + 24.0 * (1.0 - reveal(k, 0));
                w::display(&e, &t, &v.year.to_string(), size, c.left() - size * 0.04, y, c.width(), t.p.accent_ink);
                let base = y + size * 1.2 + 16.0;
                let e = faded(&p, reveal(k, 2));
                w::put(&e, w::line(&e, &count("{time} of music across {n} days.", v.r.days.len() as u64, &[("time", &hours(v.r.music))]), w::font_sb(26.0), t.p.ink, c.width()), c.left(), base);
                let e = faded(&p, reveal(k, 3));
                let line = format!("{} · {} · {}", count("{n} plays", v.r.plays, &[]), count("{n} songs", v.songs as u64, &[]), count("{n} artists", v.artists as u64, &[]));
                w::put(&e, w::line(&e, &line, w::font(17.0), t.p.ink_muted, c.width()), c.left(), base + 40.0);
                // Other years with music.
                if v.r.years.len() > 1 {
                    act = years(ui, &t, &v, pos2(c.left(), (base + 96.0).min(c.bottom() - 18.0))).map(Act::Year);
                }
            }
            Slide::Time => {
                let e = faded(&p, reveal(k, 0));
                w::overline(&e, &t, tr("Time well spent"), c.left(), c.top() + 30.0);
                let count_up = motion::ease_out(((k - 0.05) / 0.8).clamp(0.0, 1.0));
                let mins = (v.r.music / 60.0 * count_up as f64).round() as u64;
                let size = (c.height() * 0.3).clamp(80.0, 190.0);
                w::display(&e, &t, &number(mins), size, c.left() - size * 0.03, c.top() + 56.0, c.width(), t.p.accent_ink);
                let y = c.top() + 56.0 + size * 1.2 + 10.0;
                w::put(&e, w::line(&e, tr("minutes of music||under a big number"), w::font_sb(26.0), t.p.ink, c.width()), c.left(), y);
                let e = faded(&p, reveal(k, 2));
                let days = v.r.music / 86_400.0;
                let feel = if days >= 1.0 { fill("That's {days} days, back to back.", &[("days", &decimal(days, 1))]) } else { fill("That's {time} back to back.", &[("time", &span(v.r.music))]) };
                w::put(&e, w::line(&e, &feel, w::font(19.0), t.p.ink_muted, c.width()), c.left(), y + 46.0);
                let e = faded(&p, reveal(k, 3));
                let mut facts = vec![(count("{n} days", v.r.days.len() as u64, &[]), tr("with music||under a number of days").to_string()), (count("{n} days", v.streak as u64, &[]), tr("longest run in a row||under a number of days").into())];
                if v.r.last_year > 60.0 {
                    let change = 100.0 * (v.r.music - v.r.last_year) / v.r.last_year;
                    let text = if change >= 0.0 { format!("+{}", percent(change)) } else { percent(change) };
                    facts.push((text, fill("compared with {year}", &[("year", &(v.year - 1))])));
                }
                let fw = (c.width() / 3.0).min(300.0);
                for (i, (big, small)) in facts.iter().enumerate() {
                    let x = c.left() + i as f32 * fw;
                    let fy = (y + 120.0).min(c.bottom() - 50.0);
                    w::display(&e, &t, big, 34.0, x, fy, fw - 24.0, t.p.ink);
                    w::put(&e, w::line(&e, small, w::font(13.0), t.p.ink_muted, fw - 24.0), x, fy + 54.0);
                }
            }
            Slide::Song => {
                let (i, plays, secs) = v.top_songs[0];
                let side = (c.height() * 0.86).min(c.width() * 0.42).max(120.0);
                let grow = 0.9 + 0.1 * reveal(k, 0);
                let art = Rect::from_center_size(pos2(c.left() + side / 2.0, c.center().y), vec2(side, side) * grow);
                let e = faded(&p, reveal(k, 0));
                self.paint_art_zoom(&ctx, &e, self.lib.tracks[i].album_index, art, t.c.corner, 1.0);
                let x = c.left() + side + 56.0;
                let tw = c.right() - x;
                let e = faded(&p, reveal(k, 1));
                w::overline(&e, &t, tr("Your song of the year"), x, c.center().y - 120.0);
                let trk = &self.lib.tracks[i];
                let size = fit(&e, &t, &trk.title, 64.0, 34.0, tw);
                let r = w::display(&e, &t, &trk.title, size, x, c.center().y - 100.0, tw, t.p.ink);
                let e = faded(&p, reveal(k, 2));
                w::put(&e, w::line(&e, trk.credited(), w::font(22.0), t.p.ink_muted, tw), x, r.bottom() + 20.0);
                w::put(&e, w::line(&e, &format!("{} · {}", count("{n} plays", plays as u64, &[]), span(secs)), w::mono(15.0), t.p.accent_ink, tw), x, r.bottom() + 56.0);
                let (b, _) = w::button(ui, &mut self.icons, &t, "wrapped-play-song", pos2(x, r.bottom() + 88.0), tr("Play it"), Some("play"), true);
                if b.clicked() {
                    act = Some(Act::Play(vec![i], 0));
                }
            }
            Slide::Songs => {
                let e = faded(&p, reveal(k, 0));
                w::overline(&e, &t, tr("Your top songs"), c.left(), c.top() + 30.0);
                let rows = v.top_songs.len().min(5);
                let rh = ((c.height() - 70.0) / 5.0).min(104.0);
                let list: Vec<usize> = v.top_songs.iter().map(|s| s.0).collect();
                for (n, &(i, plays, _)) in v.top_songs.iter().take(rows).enumerate() {
                    let a = reveal(k, n + 1);
                    let row = Rect::from_min_size(pos2(c.left() - 12.0 + 30.0 * (1.0 - a), c.top() + 60.0 + n as f32 * rh), vec2(c.width() + 24.0, rh - 8.0));
                    let hit = ui.interact(row, id.with(("song", n)), Sense::click());
                    w::hover_cursor(ui, &hit);
                    let e = faded(&p, a);
                    if hit.hovered() {
                        w::fill(&e, row, &t, t.c.corner, alpha(t.p.ink, 0.06));
                    }
                    if hit.clicked() {
                        act = Some(Act::Play(list.clone(), n));
                    }
                    let cy = row.center().y;
                    w::display(&e, &t, &(n + 1).to_string(), 40.0, row.left() + 12.0, cy - 24.0, 60.0, if n == 0 { t.p.accent_ink } else { t.p.ink_faint });
                    let side = (rh - 20.0).min(76.0);
                    let art = Rect::from_center_size(pos2(row.left() + 84.0 + side / 2.0, cy), vec2(side, side));
                    self.paint_art_zoom(&ctx, &e, self.lib.tracks[i].album_index, art, t.c.corner_sm, 1.0);
                    let tx = art.right() + 20.0;
                    let tail = w::line(&e, &count("{n} plays", plays as u64, &[]), w::mono(14.0), t.p.ink_muted, 200.0);
                    let tail_w = tail.size().x;
                    w::put_right(&e, tail, row.right() - 16.0, cy);
                    let trk = &self.lib.tracks[i];
                    let tw = row.right() - tx - tail_w - 40.0;
                    w::put(&e, w::line(&e, &trk.title, w::font_sb(20.0), t.p.ink, tw), tx, cy - 11.0);
                    w::put(&e, w::line(&e, trk.credited(), w::font(15.0), t.p.ink_muted, tw), tx, cy + 13.0);
                }
            }
            Slide::Artists => {
                let (name, secs) = &v.top_artists[0];
                let total = v.r.music.max(1.0);
                let e = faded(&p, reveal(k, 0));
                w::overline(&e, &t, tr("Your artist of the year"), c.left(), c.top() + 30.0);
                let size = fit(&e, &t, name, (c.height() * 0.16).clamp(48.0, 96.0), 36.0, c.width());
                let r = w::display(&e, &t, name, size, c.left(), c.top() + 50.0, c.width(), t.p.accent_ink);
                let e = faded(&p, reveal(k, 1));
                let line = format!("{} · {}", fill("{time} together", &[("time", &span(*secs))]), fill("{share} of your listening", &[("share", &percent(100.0 * secs / total))]));
                w::put(&e, w::line(&e, &line, w::font(19.0), t.p.ink_muted, c.width()), c.left(), r.bottom() + 18.0);
                // The rest of the five, as bars against the first.
                let top = secs.max(1.0);
                let y0 = r.bottom() + 70.0;
                let step = ((c.bottom() - y0 - 40.0) / 4.0).clamp(36.0, 64.0);
                for (n, (name, secs)) in v.top_artists.iter().enumerate().skip(1) {
                    let a = reveal(k, n + 1);
                    let e = faded(&p, a);
                    let y = y0 + (n - 1) as f32 * step;
                    w::put(&e, w::line(&e, &format!("{}  {name}", n + 1), w::font_sb(18.0), t.p.ink, c.width() * 0.6), c.left(), y);
                    w::put_right(&e, w::line(&e, &span(*secs), w::mono(13.0), t.p.ink_muted, 160.0), c.right(), y);
                    let track = Rect::from_min_size(pos2(c.left(), y + 16.0), vec2(c.width(), 5.0));
                    e.rect_filled(track, 2.5, t.p.surface_sunken);
                    let fill = (c.width() * (*secs / top) as f32 * a).max(5.0);
                    e.rect_filled(Rect::from_min_size(track.min, vec2(fill, 5.0)), 2.5, t.p.accent);
                }
                let e = faded(&p, reveal(k, 6));
                w::put(&e, w::line(&e, &count("{n} artists in all this year.", v.artists as u64, &[]), w::font(14.0), t.p.ink_faint, c.width()), c.left(), c.bottom() - 6.0);
            }
            Slide::Albums => {
                let e = faded(&p, reveal(k, 0));
                w::overline(&e, &t, tr("Albums on repeat"), c.left(), c.top() + 30.0);
                let m = v.top_albums.len().max(1);
                let gap = 24.0;
                let side = ((c.width() - gap * (m as f32 - 1.0)) / m as f32).min(c.height() - 170.0).max(80.0);
                let row_w = side * m as f32 + gap * (m as f32 - 1.0);
                let x0 = c.left() + (c.width() - row_w).max(0.0) / 2.0;
                let y = c.top() + 70.0 + ((c.height() - 70.0 - side - 90.0) / 2.0).max(0.0);
                for (n, &(a, secs)) in v.top_albums.iter().enumerate() {
                    let r = reveal(k, n + 1);
                    let e = faded(&p, r);
                    let art = Rect::from_min_size(pos2(x0 + n as f32 * (side + gap), y + 24.0 * (1.0 - r)), vec2(side, side));
                    let hit = ui.interact(art, id.with(("album", n)), Sense::click());
                    voice::name(&hit, &self.lib.albums[a].title);
                    w::hover_cursor(ui, &hit);
                    let zoom = 1.0 + 0.04 * motion::hover(&ctx, id.with(("albumh", n)), hit.hovered());
                    self.paint_art_zoom(&ctx, &e, a, art, t.c.corner, zoom);
                    if hit.clicked() {
                        act = Some(Act::Go(View::Album(a)));
                    }
                    let al = &self.lib.albums[a];
                    w::put(&e, w::line(&e, &format!("{}. {}", n + 1, al.title), w::font_sb(16.0), t.p.ink, side), art.left(), art.bottom() + 22.0);
                    w::put(&e, w::line(&e, &al.artist, w::font(13.0), t.p.ink_muted, side), art.left(), art.bottom() + 44.0);
                    w::put(&e, w::line(&e, &span(secs), w::mono(12.0), t.p.ink_faint, side), art.left(), art.bottom() + 64.0);
                }
            }
            Slide::Months => {
                let best = (0..12).max_by(|&a, &b| v.r.months[a].total_cmp(&v.r.months[b])).unwrap_or(0);
                let e = faded(&p, reveal(k, 0));
                w::overline(&e, &t, tr("Month by month"), c.left(), c.top() + 30.0);
                let head = fill("{month} was your month", &[("month", &month(best))]);
                let r = w::display(&e, &t, &head, fit(&e, &t, &head, 52.0, 32.0, c.width()), c.left(), c.top() + 50.0, c.width(), t.p.ink);
                let e = faded(&p, reveal(k, 1));
                let mut line = fill("{time} of music in that month.", &[("time", &span(v.r.months[best]))]);
                if let Some((d, secs)) = &v.r.top_day {
                    line = sentences(&[&line, &fill("Your biggest day was {date}, with {time}.", &[("date", &nice_date(d)), ("time", &span(*secs))])]);
                }
                w::put(&e, w::line(&e, &line, w::font(18.0), t.p.ink_muted, c.width()), c.left(), r.bottom() + 16.0);
                let plot = Rect::from_min_max(pos2(c.left(), r.bottom() + 60.0), pos2(c.right(), c.bottom() - 28.0));
                let labels: Vec<String> = (0..12).map(month_short).collect();
                bars(ui, &p, &t, plot, &v.r.months, &labels, Some(best), k, id.with("months"), |i, x| format!("{} · {}", month(i), span(x)));
            }
            Slide::Persona => {
                let e = faded(&p, reveal(k, 0));
                w::overline(&e, &t, tr("Your listening personality"), c.left(), c.top() + 30.0);
                let size = fit(&e, &t, &v.persona.0, (c.height() * 0.17).clamp(52.0, 110.0), 40.0, c.width());
                let r = w::display(&e, &t, &v.persona.0, size, c.left(), c.top() + 50.0, c.width(), t.p.accent_ink);
                let e = faded(&p, reveal(k, 1));
                w::put(&e, w::line(&e, &v.persona.1, w::font(20.0), t.p.ink, c.width()), c.left(), r.bottom() + 18.0);
                let fav = (0..7).max_by(|&a, &b| v.r.weekdays[a].total_cmp(&v.r.weekdays[b])).unwrap_or(0);
                w::put(&e, w::line(&e, &fill("Your favourite day to listen: {day}.", &[("day", &weekday(fav))]), w::font(16.0), t.p.ink_muted, c.width()), c.left(), r.bottom() + 50.0);
                let plot = Rect::from_min_max(pos2(c.left(), r.bottom() + 96.0), pos2(c.right(), c.bottom() - 28.0));
                let labels: Vec<String> = (0..24).map(|h| if h % 6 == 0 { format!("{h}:00") } else { String::new() }).collect();
                let peak = (0..24).max_by(|&a, &b| v.r.hours[a].total_cmp(&v.r.hours[b]));
                bars(ui, &p, &t, plot, &v.r.hours, &labels, peak, k, id.with("hours"), |h, x| format!("{} · {}", fill("{from} to {to}||times of the day", &[("from", &format!("{h}:00")), ("to", &format!("{}:00", (h + 1) % 24))]), span(x)));
            }
            Slide::Books => {
                let e = faded(&p, reveal(k, 0));
                w::overline(&e, &t, tr("Between the songs"), c.left(), c.top() + 30.0);
                let size = (c.height() * 0.3).clamp(80.0, 180.0);
                let count_up = motion::ease_out(((k - 0.05) / 0.8).clamp(0.0, 1.0)) as f64;
                let h = v.r.book_secs / 3600.0 * count_up;
                let big = number(if v.r.book_secs >= 7200.0 { h } else { h * 60.0 }.round() as u64);
                w::display(&e, &t, &big, size, c.left() - size * 0.03, c.top() + 56.0, c.width(), t.p.book_ink);
                let unit = if v.r.book_secs >= 7200.0 { tr("hours of audiobooks||under a big number") } else { tr("minutes of audiobooks||under a big number") };
                let e = faded(&p, reveal(k, 1));
                let y = c.top() + 56.0 + size * 1.2 + 10.0;
                w::put(&e, w::line(&e, unit, w::font_sb(26.0), t.p.ink, c.width()), c.left(), y);
                // The book most of it went to.
                if let Some((b, heard)) = v.book {
                    let e = faded(&p, reveal(k, 3));
                    let side = (c.bottom() - y - 80.0).clamp(80.0, 220.0);
                    let art = Rect::from_min_size(pos2(c.left(), y + 50.0), vec2(side, side));
                    self.paint_book_art(&ctx, &e, b, art, t.c.corner_sm);
                    let bk = &self.lib.books[b];
                    let x = art.right() + 28.0;
                    let tw = c.right() - x;
                    w::overline(&e, &t, tr("Most of it with||over the audiobook heard most"), x, art.top() + 14.0);
                    w::put(&e, w::line(&e, &bk.title, w::font_sb(24.0), t.p.ink, tw), x, art.top() + 46.0);
                    w::put(&e, w::line(&e, &bk.author, w::font(16.0), t.p.ink_muted, tw), x, art.top() + 76.0);
                    w::put(&e, w::line(&e, &span(heard), w::mono(14.0), t.p.book_ink, tw), x, art.top() + 104.0);
                }
            }
            Slide::Summary => {
                // The card: what you'd show a friend. Saved as a picture just as drawn.
                let ch = (c.height() + 30.0).min(720.0);
                let cw = (ch * 0.78).min(c.width() * 0.55);
                let card = Rect::from_min_size(pos2(c.left(), c.center().y - ch / 2.0), vec2(cw, ch));
                let a = reveal(k, 0);
                let e = faded(&p, a);
                let card = card.translate(vec2(0.0, 20.0 * (1.0 - a)));
                // Solid, so the saved picture has nothing of the page behind it.
                e.rect_filled(card, t.c.corner, t.p.surface.to_opaque());
                e.rect_stroke(card, t.c.corner, egui::Stroke::new(1.0, t.p.line), egui::StrokeKind::Inside);
                let pc = e.with_clip_rect(card);
                pc.circle_filled(pos2(card.right() - cw * 0.1, card.top() + ch * 0.12), cw * 0.42, alpha(t.p.accent, 0.16));
                pc.circle_filled(pos2(card.left() + cw * 0.05, card.bottom() - ch * 0.05), cw * 0.3, alpha(t.p.viz_mid, 0.12));
                let pad = 28.0;
                let x = card.left() + pad;
                let iw = cw - pad * 2.0;
                w::overline(&e, &t, "Ongaku Wrapped", x, card.top() + 32.0);
                // Everything closer together in a low window.
                let low = ch < 540.0;
                w::display(&e, &t, &v.year.to_string(), if low { 40.0 } else { 68.0 }, x, card.top() + 46.0, iw, t.p.accent_ink);
                let art_side = if low { 88.0 } else { (ch * 0.3).min(iw * 0.5) };
                let art = Rect::from_min_size(pos2(x, card.top() + if low { 106.0 } else { 140.0 }), vec2(art_side, art_side));
                if let Some(&(i, _, _)) = v.top_songs.first() {
                    self.paint_art_zoom(&ctx, &e, self.lib.tracks[i].album_index, art, t.c.corner_sm, 1.0);
                }
                let fx = art.right() + 20.0;
                let fw = card.right() - pad - fx;
                w::overline(&e, &t, tr("Minutes"), fx, art.top() + 12.0);
                w::display(&e, &t, &number((v.r.music / 60.0).round() as u64), if low { 24.0 } else { 34.0 }, fx, art.top() + if low { 18.0 } else { 24.0 }, fw, t.p.ink);
                let py = art.top() + if low { 58.0 } else { 96.0 };
                w::overline(&e, &t, tr("Personality"), fx, py);
                w::put(&e, w::line(&e, &v.persona.0, w::font_sb(18.0), t.p.ink, fw), fx, py + if low { 20.0 } else { 24.0 });
                let cols = [(tr("Top songs"), v.top_songs.iter().take(5).map(|s| self.lib.tracks[s.0].title.to_string()).collect::<Vec<_>>()), (tr("Top artists"), v.top_artists.iter().map(|a| a.0.clone()).collect())];
                let colw = (iw - 16.0) / 2.0;
                let ly = art.bottom() + if low { 22.0 } else { 36.0 };
                let lh = ((card.bottom() - 70.0 - ly) / 5.0).clamp(18.0, 30.0);
                for (n, (head, items)) in cols.iter().enumerate() {
                    let cx = x + n as f32 * (colw + 16.0);
                    w::overline(&e, &t, head, cx, ly);
                    for (j, item) in items.iter().take(5).enumerate() {
                        w::put(&e, w::line(&e, &format!("{}  {item}", j + 1), w::font(14.0), t.p.ink, colw), cx, ly + 26.0 + j as f32 * lh);
                    }
                }
                let foot = format!("{} · {} · {}", count("{n} days", v.r.days.len() as u64, &[]), count("{n} songs", v.songs as u64, &[]), count("{n} artists", v.artists as u64, &[]));
                w::put(&e, w::line(&e, &foot, w::mono(12.0), t.p.ink_muted, iw), x, card.bottom() - 26.0);
                self.wrapped_card = card;

                // Beside it: what to do with the year.
                let bx = card.right() + 48.0;
                let e = faded(&p, reveal(k, 2));
                w::overline(&e, &t, tr("Keep it"), bx, card.top() + 32.0);
                w::put(&e, w::line(&e, tr("That was your year."), w::font_sb(if c.right() - bx < 260.0 { 20.0 } else { 24.0 }), t.p.ink, c.right() - bx), bx, card.top() + 66.0);
                if let (Some(f), Some((_, d))) = (v.first, v.r.first.as_ref()) {
                    let line = fill("It began on {date} with {title}.", &[("date", &nice_date(d)), ("title", &self.lib.tracks[f].title)]);
                    let mut job = egui::text::LayoutJob::simple(line, w::font(15.0), t.p.ink_muted, (c.right() - bx).max(80.0));
                    job.wrap.max_rows = 2;
                    e.galley(pos2(bx, card.top() + 86.0), e.layout_job(job), t.p.ink_muted);
                }
                let mut y = card.top() + 140.0;
                let (b, r) = w::button(ui, &mut self.icons, &t, "wrapped-save", pos2(bx, y), tr("Save as picture"), Some("check"), true);
                if b.clicked() {
                    act = Some(Act::Save);
                }
                y = r.bottom() + 12.0;
                if !v.top_songs.is_empty() {
                    let label = count("Play your top {n}||songs", v.top_songs.len() as u64, &[]);
                    let (b, r) = w::button(ui, &mut self.icons, &t, "wrapped-play", pos2(bx, y), &label, Some("play"), false);
                    if b.clicked() {
                        act = Some(Act::Play(v.top_songs.iter().map(|s| s.0).collect(), 0));
                    }
                    y = r.bottom() + 12.0;
                    let (b, _) = w::button(ui, &mut self.icons, &t, "wrapped-list", pos2(bx, y), tr("Make it a playlist"), Some("playlist"), false);
                    if b.clicked() {
                        act = Some(Act::Playlist(v.top_songs.iter().map(|s| s.0).collect(), v.year));
                    }
                }
            }
        }
        let year = v.year;
        self.wrapped = Some(v);
        match act {
            Some(Act::Play(list, at)) => self.play_list(list, at),
            Some(Act::Go(view)) => self.go(view),
            Some(Act::Year(y)) => {
                self.view = View::Wrapped(y);
                self.wrapped_slide = 0;
            }
            Some(Act::Playlist(list, y)) => {
                let id = self.new_playlist(&list);
                let name = fill("Top songs of {year}", &[("year", &y)]);
                if let Some(p) = self.playlists.iter_mut().find(|p| p.id == id) {
                    p.name = name.clone();
                }
                self.save_playlist(id);
                self.toast(&fill("Made the playlist {name}", &[("name", &name)]), None);
            }
            Some(Act::Save) => self.save_wrapped_picture(&ctx, year),
            None => {}
        }
    }

    /// Takes the next frame, cuts the card out of it, and writes it to Pictures.
    fn save_wrapped_picture(&mut self, ctx: &egui::Context, year: i32) {
        let Some(dir) = pictures_dir() else {
            self.toast(tr("Couldn't find the Pictures folder."), None);
            return;
        };
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.wrapped_saved = Some(rx);
        let card = self.wrapped_card;
        let ppp = ctx.pixels_per_point();
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
            let (dir, tx) = (dir.clone(), tx.clone());
            std::thread::spawn(move || {
                let [iw, ih] = img.size;
                let x0 = ((card.left() * ppp).round().max(0.0) as usize).min(iw);
                let y0 = ((card.top() * ppp).round().max(0.0) as usize).min(ih);
                let x1 = ((card.right() * ppp).round().max(0.0) as usize).min(iw);
                let y1 = ((card.bottom() * ppp).round().max(0.0) as usize).min(ih);
                let (wd, ht) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
                let mut px = Vec::with_capacity(wd * ht * 4);
                for y in y0..y1 {
                    for x in x0..x1 {
                        px.extend_from_slice(&img.pixels[y * iw + x].to_array());
                    }
                }
                let res = (|| {
                    let buf = image::RgbaImage::from_raw(wd as u32, ht as u32, px).ok_or(key("the card was off screen"))?;
                    let _ = std::fs::create_dir_all(&dir);
                    let mut name = format!("Ongaku Wrapped {year}.png");
                    let mut n = 2;
                    while dir.join(&name).exists() {
                        name = format!("Ongaku Wrapped {year} ({n}).png");
                        n += 1;
                    }
                    buf.save(dir.join(&name)).map_err(|e| {
                        if let image::ImageError::IoError(e) = &e {
                            ongaku_problems::not_written(e);
                        }
                        key("the file couldn't be written")
                    })?;
                    Ok::<_, &str>(name)
                })();
                let _ = tx.send(res);
            });
        })));
        ctx.request_repaint();
    }
}

/// What a click on a slide asks for, done once the slide is drawn.
enum Act {
    Play(Vec<usize>, usize),
    Go(View),
    Year(i32),
    Playlist(Vec<usize>, i32),
    Save,
}

/// Bars rising one after another, the best one in the accent and the rest quieter, with a
/// note on hover.
#[allow(clippy::too_many_arguments)]
fn bars(ui: &Ui, p: &Painter, t: &Theme, plot: Rect, values: &[f64], labels: &[String], best: Option<usize>, k: f32, id: egui::Id, tip: impl Fn(usize, f64) -> String) {
    let max = values.iter().copied().fold(0.0, f64::max);
    p.line_segment([pos2(plot.left(), plot.bottom() + 0.5), pos2(plot.right(), plot.bottom() + 0.5)], egui::Stroke::new(1.0, t.p.line));
    let n = values.len().max(1) as f32;
    let slot = plot.width() / n;
    let bw = (slot * 0.62).clamp(3.0, 56.0);
    for (i, &v) in values.iter().enumerate() {
        let cx = plot.left() + (i as f32 + 0.5) * slot;
        let col = Rect::from_min_max(pos2(cx - slot / 2.0, plot.top()), pos2(cx + slot / 2.0, plot.bottom() + 24.0));
        let resp = ui.interact(col, id.with(i), Sense::hover());
        let grow = motion::ease_out(((k * 1.3 - 0.2 - 0.025 * i as f32) / 0.5).clamp(0.0, 1.0));
        if max > 0.0 && v > 0.0 {
            let h = (plot.height() * (v / max) as f32 * grow).max(3.0);
            let bar = Rect::from_min_max(pos2(cx - bw / 2.0, plot.bottom() - h), pos2(cx + bw / 2.0, plot.bottom()));
            let rad = (bw / 2.0).min(6.0) as u8;
            let color = if Some(i) == best || resp.hovered() { t.p.accent } else { alpha(t.p.accent, 0.45) };
            p.rect_filled(bar, CornerRadius { nw: rad, ne: rad, sw: 0, se: 0 }, color);
        }
        if resp.hovered() {
            resp.on_hover_text(tip(i, v));
        }
        if let Some(l) = labels.get(i).filter(|l| !l.is_empty()) {
            let g = w::line(p, l, w::mono(12.0), if Some(i) == best { t.p.ink } else { t.p.ink_faint }, slot.max(48.0));
            let gw = g.size().x;
            w::put(p, g, cx - gw / 2.0, plot.bottom() + 15.0);
        }
    }
}
