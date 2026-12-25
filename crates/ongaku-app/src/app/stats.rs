//! Listening stats: what Ongaku writes down while something plays, and the page that shows it.
//!
//! Listening is kept a minute or less at a time (what played, from when, for how long), so
//! time can be totalled by hour, day, month and year in local time. A song counts as played
//! once it has been heard for 30 seconds (half of a shorter one); seeking past it doesn't count.

use ongaku_voice as voice;
use egui::accesskit::Role;
use ongaku_words::{count, fill, month, month_short, percent, tr, weekday, weekday_short};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{CornerRadius, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use ongaku_engine::State;

use super::App;
use crate::store::Stats;
use crate::theme::{SPACE_4, alpha};
use crate::ui::{self as w, GlassSource};

/// What is being heard now.
pub(crate) struct Listen {
    serial: u64,
    path: PathBuf,
    track: Option<usize>,
    book: bool,
    /// The part not yet written down: from when, and how many seconds.
    seg_start: i64,
    seg_secs: f64,
    /// Seconds heard in this play.
    heard: f64,
    counted: bool,
    last: Instant,
}

impl Listen {
    /// The part not yet written down, as `Store::add_listen` takes it.
    pub(crate) fn unsaved(&self) -> (PathBuf, bool, i64, f64) {
        (self.path.clone(), self.book, self.seg_start, self.seg_secs)
    }
}

/// The page's figures, worked out from the store and the library.
pub(crate) struct StatsView {
    at: Instant,
    s: Stats,
    /// (track, plays, seconds).
    top_songs: Vec<(usize, u32, f64)>,
    /// (name, seconds, plays).
    top_artists: Vec<(String, f64, u32)>,
    /// (album, seconds, plays).
    top_albums: Vec<(usize, f64, u32)>,
    /// Liked songs not played for two months: (track, last played).
    forgotten: Vec<(usize, i64)>,
    /// The current run of days with music, and the longest.
    streak: (u32, u32),
}

fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// "3 h 12 m", "12 m", "40 s".
pub(crate) fn span(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    if s >= 3600 {
        let (h, m) = (s / 3600, s % 3600 / 60);
        if m == 0 || h >= 100 { fill("{h} h", &[("h", &ongaku_words::number(h))]) } else { fill("{h} h {m} m", &[("h", &h), ("m", &m)]) }
    } else if s >= 60 {
        fill("{m} m", &[("m", &(s / 60))])
    } else {
        fill("{s} s", &[("s", &s)])
    }
}

/// Days since 1970 for "YYYY-MM-DD".
fn day_number(d: &str) -> Option<i64> {
    let y: i64 = d.get(0..4)?.parse().ok()?;
    let m: i64 = d.get(5..7)?.parse().ok()?;
    let dd: i64 = d.get(8..10)?.parse().ok()?;
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + dd - 1;
    Some(era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468)
}

/// The current run of days with music (still alive if the last was yesterday) and the longest.
pub(super) fn streaks(days: &[String], today: &str) -> (u32, u32) {
    let nums: Vec<i64> = days.iter().filter_map(|d| day_number(d)).collect();
    let (mut run, mut longest, mut prev) = (0u32, 0u32, None);
    for &n in &nums {
        run = if prev == Some(n - 1) { run + 1 } else { 1 };
        longest = longest.max(run);
        prev = Some(n);
    }
    let t = day_number(today).unwrap_or(0);
    let current = match nums.last() {
        Some(&l) if l == t || l == t - 1 => run,
        _ => 0,
    };
    (current, longest)
}

/// "2026-12-04" as "4 Dec 2026".
pub(super) fn nice_date(d: &str) -> String {
    let m: usize = d.get(5..7).and_then(|m| m.parse().ok()).unwrap_or(1);
    let day: u32 = d.get(8..10).and_then(|x| x.parse().ok()).unwrap_or(1);
    ongaku_words::date(d.get(0..4).unwrap_or(""), (m + 11) % 12, day)
}

impl App {
    // ---------- keeping count ----------

    /// Every frame: adds the time something has been playing, writes it down a minute at a time,
    /// and counts a play once a song has been heard long enough.
    pub(crate) fn listen_tick(&mut self) {
        let playing = self.status.state == State::Playing;
        let now = Instant::now();
        let serial = self.play_serial;
        if let Some(l) = &mut self.listen {
            let dt = now.duration_since(l.last).as_secs_f64().min(5.0);
            l.last = now;
            if playing && l.serial == serial {
                if l.seg_secs == 0.0 {
                    l.seg_start = unix_now() - dt as i64;
                }
                l.seg_secs += dt;
                l.heard += dt;
            }
        }
        let ended = self.listen.as_ref().is_some_and(|l| l.serial != serial);
        if self.listen.as_ref().is_some_and(|l| ended || (!playing && l.seg_secs > 0.0) || l.seg_secs >= 60.0) {
            self.listen_write();
        }
        if ended {
            self.listen = None;
        }
        self.listen_count();
        if playing && self.listen.is_none() {
            let what = match (&self.book, self.book_index()) {
                (Some(nb), Some(b)) => {
                    let file = self.status.track.unwrap_or(nb.file);
                    self.lib.books[b].files.get(file).map(|f| (f.path.clone(), None, true))
                }
                _ => self.current().and_then(|i| self.lib.tracks.get(i)).map(|t| (t.path.clone(), self.current(), false)),
            };
            if let Some((path, track, book)) = what {
                self.listen = Some(Listen { serial, path, track, book, seg_start: unix_now(), seg_secs: 0.0, heard: 0.0, counted: false, last: now });
            }
        }
    }

    /// Writes down the listening since the last write (also on exit).
    pub(crate) fn listen_write(&mut self) {
        let Some(l) = &mut self.listen else { return };
        if l.seg_secs >= 1.0
            && let Some(s) = &self.store
        {
            s.add_listen(&l.path, l.book, l.seg_start, l.seg_secs);
        }
        l.seg_secs = 0.0;
        // Written: not again if Windows shuts down now.
        if let Ok(mut g) = crate::store::GOING.lock()
            && let Some(g) = g.as_mut()
        {
            g.listen = None;
        }
    }

    fn listen_count(&mut self) {
        let Some(l) = &mut self.listen else { return };
        if l.counted || l.book {
            return;
        }
        // The library may have been read again since the song started.
        let i = match l.track.filter(|&i| self.lib.tracks.get(i).is_some_and(|t| t.path == l.path)) {
            Some(i) => i,
            None => match self.lib.find(&l.path) {
                Some(i) => {
                    l.track = Some(i);
                    i
                }
                None => {
                    l.counted = true;
                    return;
                }
            },
        };
        if l.heard >= (self.lib.tracks[i].duration * 0.5).clamp(1.0, 30.0) {
            l.counted = true;
            if let Some(s) = &self.store {
                s.add_play(&l.path);
            }
            self.lib.tracks[i].plays += 1;
            self.lib.tracks[i].last = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
            self.smart_gen += 1;
            self.stats_view = None;
        }
    }

    // ---------- the page ----------

    /// Asks a worker thread for the figures (the queries take tens of milliseconds on a long
    /// history); the page keeps showing the last ones until they arrive.
    fn ask_stats(&mut self, ctx: &egui::Context) {
        if self.stats_job.is_some() || self.store.is_none() {
            return;
        }
        self.listen_write();
        let (tx, rx) = crossbeam_channel::bounded(1);
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new().name("ongaku-stats".into()).spawn(move || {
            let s = crate::store::Store::open().and_then(|db| db.stats()).map_err(|e| log::warn!("stats: {e:#}")).ok();
            let _ = tx.send(s);
            ctx.request_repaint();
        });
        if spawned.is_ok() {
            self.stats_job = Some(rx);
        }
    }

    /// Ties the figures to the library: only songs with any listening are looked at.
    fn build_stats(&self, s: Stats) -> StatsView {
        let tracks = &self.lib.tracks;
        let mut by: HashMap<usize, (f64, u32, i64)> = HashMap::new();
        for (p, x) in &s.secs {
            if let Some(i) = self.lib.find(p) {
                by.entry(i).or_default().0 += x;
            }
        }
        for (p, c, l) in &s.plays_by_path {
            if let Some(i) = self.lib.find(p) {
                let e = by.entry(i).or_default();
                e.1 = *c;
                e.2 = *l;
            }
        }
        let secs = |i: usize| by.get(&i).map_or(0.0, |e| e.0);
        let plays = |i: usize| by.get(&i).map_or(0, |e| e.1);
        let last = |i: usize| by.get(&i).map_or(0, |e| e.2);
        let mut songs: Vec<usize> = by.keys().copied().filter(|&i| plays(i) > 0 || secs(i) >= 30.0).collect();
        songs.sort_unstable();
        songs.sort_by(|&a, &b| plays(b).cmp(&plays(a)).then(secs(b).total_cmp(&secs(a))));
        let top_songs = songs.iter().take(10).map(|&i| (i, plays(i), secs(i))).collect();
        let mut artists: HashMap<String, (f64, u32)> = HashMap::new();
        let mut albums: HashMap<usize, (f64, u32)> = HashMap::new();
        for &i in &songs {
            let a = artists.entry(tracks[i].credited().to_string()).or_default();
            a.0 += secs(i);
            a.1 += plays(i);
            let b = albums.entry(tracks[i].album_index).or_default();
            b.0 += secs(i);
            b.1 += plays(i);
        }
        let mut top_artists: Vec<(String, f64, u32)> = artists.into_iter().filter(|(k, _)| !k.is_empty()).map(|(k, (s, p))| (k, s, p)).collect();
        top_artists.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.2.cmp(&a.2)));
        top_artists.truncate(5);
        let mut top_albums: Vec<(usize, f64, u32)> = albums.into_iter().filter(|(a, _)| *a < self.lib.albums.len()).map(|(k, (s, p))| (k, s, p)).collect();
        top_albums.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.2.cmp(&a.2)));
        top_albums.truncate(5);
        let cutoff = s.now - 60 * 86_400;
        let mut forgotten: Vec<(usize, i64)> = self.liked.iter().filter_map(|p| self.lib.find(p)).filter(|&i| plays(i) > 0 && last(i) < cutoff).map(|i| (i, last(i))).collect();
        forgotten.sort_by_key(|f| std::cmp::Reverse(plays(f.0)));
        forgotten.truncate(6);
        let streak = streaks(&s.days, &s.today);
        StatsView { at: Instant::now(), s, top_songs, top_artists, top_albums, forgotten, streak }
    }

    pub(crate) fn stats_page(&mut self, ui: &mut Ui, inner: Rect, src: GlassSource) {
        if let Some(rx) = &self.stats_job
            && let Ok(s) = rx.try_recv()
        {
            self.stats_job = None;
            if let Some(s) = s {
                self.stats_view = Some(self.build_stats(s));
            }
        }
        if self.stats_view.as_ref().is_none_or(|v| v.at.elapsed() > Duration::from_secs(15)) {
            self.ask_stats(&ui.ctx().clone());
        }
        ui.ctx().request_repaint_after(Duration::from_secs(15));
        let t = self.t;
        let Some(v) = self.stats_view.take() else {
            let note = if self.stats_job.is_some() { tr("Adding up your listening…") } else { tr("Stats need the library store, which couldn't be opened.") };
            self.header(ui, inner, tr("Library"), tr("Stats"), note, false);
            return;
        };
        let s = &v.s;
        let sub = match &s.since {
            Some(d) => format!("{} · {}", fill("Listening since {date}", &[("date", &nice_date(d))]), count("{n} plays", s.plays[4], &[])),
            None => tr("Ongaku starts counting with the next song you play.").to_string(),
        };
        let bottom = self.header_with(ui, inner, tr("Library"), tr("Stats"), &sub, true, 220.0);
        // Wrapped, for the year so far, once there is something to look back on.
        // In January, and until this year has some music in it, that is last year's.
        let before = s.music[4] - s.music[3] >= 60.0;
        let last = before && (s.music[3] < 60.0 || s.today.get(5..7) == Some("01"));
        if s.music[3] >= 60.0 || last {
            let year = s.today.get(..4).and_then(|y| y.parse::<i32>().ok()).unwrap_or_else(|| self.this_year()) - i32::from(last);
            let sub = self.header_sub;
            let (b, _) = w::button(ui, &mut self.icons, &t, "open-wrapped", pos2(sub.right() + 16.0, sub.center().y - 18.0), &fill("Your {year} Wrapped", &[("year", &year)]), Some("chart"), true);
            if b.clicked() {
                self.wrapped_slide = 0;
                self.wrapped = None;
                self.wrapped_failed = false;
                self.go(super::View::Wrapped(if last { year } else { 0 }));
            }
        }
        let body = Rect::from_min_max(pos2(inner.left(), bottom + SPACE_4), inner.max);
        let gap = 12.0;
        let list_rows = v.top_songs.len().max(5) as f32;
        let lists_h = 56.0 + list_rows * 40.0 + 12.0;
        let forgotten_h = if v.forgotten.is_empty() { 0.0 } else { 24.0 + 56.0 + v.forgotten.len().div_ceil(2) as f32 * 44.0 + 12.0 };
        // Six facts in a row, or two rows of three.
        let facts_in = if inner.width() < 900.0 { 3 } else { 6usize };
        let facts_h = if facts_in == 3 { 104.0 * 2.0 + gap } else { 104.0 };
        let height = 112.0 + 24.0 + lists_h + 24.0 + 220.0 + 24.0 + 200.0 + 24.0 + facts_h + forgotten_h + 16.0;
        let mut play: Option<(Vec<usize>, usize)> = None;
        let ctx = ui.ctx().clone();
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            let mut area = egui::ScrollArea::vertical().id_salt("stats-scroll").auto_shrink([false, false]);
            if let Some(o) = self.stats_scroll.take() {
                area = area.vertical_scroll_offset(o.min(height));
            }
            area.show(ui, |ui| {
                let wd = ui.available_width() - 4.0;
                let (area, _) = ui.allocate_exact_size(vec2(wd, height), Sense::hover());
                let p = ui.painter().clone();
                let mut y = area.top();
                let x0 = area.left();

                // The five periods.
                let tw = (wd - 4.0 * gap) / 5.0;
                for (i, label) in [tr("This hour"), tr("Today"), tr("This month"), tr("This year"), tr("All time")].iter().enumerate() {
                    let r = Rect::from_min_size(pos2(x0 + i as f32 * (tw + gap), y), vec2(tw, 112.0));
                    voice::open(&p, Role::Group, label);
                    w::glass(&p, src, r, &t, t.c.corner, true);
                    w::overline(&p, &t, label, r.left() + 16.0, r.top() + 22.0);
                    w::display_fit(&p, &t, &span(s.music[i]), 28.0, 16.0, r.left() + 16.0, r.top() + 38.0, tw - 32.0, if i == 4 { t.p.accent_ink } else { t.p.ink });
                    let plays = count("{n} plays", s.plays[i], &[]);
                    let g = [12.0, 11.0, 10.0].map(|size| w::line(&p, &plays, w::font(size), t.p.ink_muted, tw - 32.0));
                    let g = g.iter().find(|g| !g.elided).unwrap_or(&g[2]).clone();
                    w::put(&p, g, r.left() + 16.0, r.bottom() - 18.0);
                    voice::close(&p);
                }
                y += 112.0 + 24.0;

                // Most played songs, then the artists and albums heard longest.
                let lw = (wd * 0.56).floor();
                let left = Rect::from_min_size(pos2(x0, y), vec2(lw, lists_h));
                voice::open(&p, Role::Group, tr("Most played"));
                w::glass(&p, src, left, &t, t.c.corner, true);
                w::overline(&p, &t, tr("Most played"), left.left() + 16.0, left.top() + 24.0);
                if v.top_songs.is_empty() {
                    w::put(&p, w::line(&p, tr("Songs you play show up here."), w::font(13.0), t.p.ink_faint, lw - 32.0), left.left() + 16.0, left.top() + 64.0);
                }
                let list: Vec<usize> = v.top_songs.iter().map(|x| x.0).collect();
                for (k, &(i, n, secs)) in v.top_songs.iter().enumerate() {
                    let row = Rect::from_min_size(pos2(left.left() + 8.0, left.top() + 44.0 + k as f32 * 40.0), vec2(lw - 16.0, 40.0));
                    let resp = ui.interact(row, ui.make_persistent_id(("stats-song", k)), Sense::click());
                    w::hover_cursor(ui, &resp);
                    if resp.hovered() {
                        w::fill(&p, row, &t, t.c.corner_sm, alpha(t.p.ink, 0.06));
                    }
                    if resp.double_clicked() || resp.clicked() {
                        play = Some((list.clone(), k));
                    }
                    let cy = row.center().y;
                    let rank = w::line(&p, &format!("{}", k + 1), w::mono(12.0), t.p.ink_faint, 30.0);
                    w::put_right(&p, rank, row.left() + 28.0, cy);
                    let trk = &self.lib.tracks[i];
                    let tail = format!("{} · {}", count("{n} plays", n as u64, &[]), span(secs));
                    let tg = w::line(&p, &tail, w::mono(12.0), t.p.ink_muted, (row.width() * 0.5).max(200.0));
                    // In a small window the time alone, rather than a line that breaks off.
                    let tg = if tg.elided { w::line(&p, &span(secs), w::mono(12.0), t.p.ink_muted, 200.0) } else { tg };
                    let tail_w = tg.size().x;
                    w::put_right(&p, tg, row.right() - 12.0, cy);
                    let text_w = row.width() - 48.0 - tail_w - 24.0;
                    w::put(&p, w::line(&p, &trk.title, w::font_sb(14.0), t.p.ink, text_w), row.left() + 44.0, cy - 8.0);
                    w::put(&p, w::line(&p, trk.credited(), w::font(12.0), t.p.ink_muted, text_w), row.left() + 44.0, cy + 9.0);
                }
                voice::close(&p);
                let rw = wd - lw - gap;
                let half = (lists_h - gap) / 2.0;
                for (n, title) in [tr("Top artists"), tr("Top albums")].iter().enumerate() {
                    let r = Rect::from_min_size(pos2(x0 + lw + gap, y + n as f32 * (half + gap)), vec2(rw, half));
                    voice::open(&p, Role::Group, title);
                    w::glass(&p, src, r, &t, t.c.corner, true);
                    w::overline(&p, &t, title, r.left() + 16.0, r.top() + 24.0);
                    let rows: Vec<(String, f64)> = if n == 0 {
                        v.top_artists.iter().map(|a| (a.0.clone(), a.1)).collect()
                    } else {
                        v.top_albums.iter().map(|a| (self.lib.albums[a.0].title.to_string(), a.1)).collect()
                    };
                    if rows.is_empty() {
                        w::put(&p, w::line(&p, tr("Nothing yet."), w::font(13.0), t.p.ink_faint, rw - 32.0), r.left() + 16.0, r.top() + 62.0);
                    }
                    let top = rows.first().map_or(1.0, |x| x.1.max(1.0));
                    let step = ((half - 52.0) / 5.0).min(40.0);
                    for (k, (name, secs)) in rows.iter().enumerate() {
                        let cy = r.top() + 46.0 + (k as f32 + 0.5) * step;
                        let vg = w::line(&p, &span(*secs), w::mono(12.0), t.p.ink_muted, 120.0);
                        let vw = vg.size().x;
                        w::put_right(&p, vg, r.right() - 16.0, cy - 5.0);
                        w::put(&p, w::line(&p, name, w::font(13.0), t.p.ink, rw - 48.0 - vw), r.left() + 16.0, cy - 5.0);
                        // How long, as a thin bar against the top one.
                        let bar_w = rw - 32.0;
                        let track = Rect::from_min_size(pos2(r.left() + 16.0, cy + 8.0), vec2(bar_w, 4.0));
                        p.rect_filled(track, 2.0, t.p.surface_sunken);
                        p.rect_filled(Rect::from_min_size(track.min, vec2((bar_w * (*secs / top) as f32).max(4.0), 4.0)), 2.0, t.p.accent);
                    }
                    voice::close(&p);
                }
                y += lists_h + 24.0;

                // When: by hour of the day, and by day of the week (Monday first).
                let cw = (wd * 0.6).floor();
                let hours: Vec<(String, String, f64)> = (0..24)
                    .map(|h| {
                        let lab = if h % 6 == 0 { format!("{h}:00") } else { String::new() };
                        (lab, format!("{} · {}", fill("{from} to {to}||times of the day", &[("from", &format!("{h}:00")), ("to", &format!("{}:00", (h + 1) % 24))]), span(s.by_hour[h])), s.by_hour[h])
                    })
                    .collect();
                bar_chart(ui, &p, &t, src, Rect::from_min_size(pos2(x0, y), vec2(cw, 220.0)), tr("When you listen"), &hours, "stats-hours");
                let days: Vec<(String, String, f64)> = [1, 2, 3, 4, 5, 6, 0].iter().map(|&d| (weekday_short(d).to_string(), format!("{} · {}", weekday(d), span(s.by_weekday[d])), s.by_weekday[d])).collect();
                bar_chart(ui, &p, &t, src, Rect::from_min_size(pos2(x0 + cw + gap, y), vec2(wd - cw - gap, 220.0)), tr("Days of the week"), &days, "stats-days");
                y += 220.0 + 24.0;

                let months: Vec<(String, String, f64)> = s
                    .months
                    .iter()
                    .map(|(k, secs)| {
                        let m: usize = k.get(5..7).and_then(|m| m.parse().ok()).unwrap_or(1);
                        let m = (m + 11) % 12;
                        (month_short(m), format!("{} · {}", fill("{month} {year}||December 2026", &[("month", &month(m)), ("year", &&k[..4])]), span(*secs)), *secs)
                    })
                    .collect();
                bar_chart(ui, &p, &t, src, Rect::from_min_size(pos2(x0, y), vec2(wd, 200.0)), tr("The last twelve months"), &months, "stats-months");
                y += 200.0 + 24.0;

                // A few facts.
                let total: f64 = s.by_hour.iter().sum();
                let fav_hour = (0..24).max_by(|&a, &b| s.by_hour[a].total_cmp(&s.by_hour[b])).unwrap_or(0);
                let fav_day = (0..7).max_by(|&a, &b| s.by_weekday[a].total_cmp(&s.by_weekday[b])).unwrap_or(0);
                let late: f64 = [22, 23, 0, 1, 2, 3].iter().map(|&h| s.by_hour[h]).sum();
                let has = total > 0.0;
                let facts: [(&str, String, String); 6] = [
                    (tr("Streak||days in a row with music"), count("{n} days", v.streak.0 as u64, &[]), count("Longest: {n} days", v.streak.1 as u64, &[])),
                    (tr("Days with music"), ongaku_words::number(s.days.len() as u64), s.since.as_deref().map_or(tr("None yet||days with music").into(), |d| fill("since {date}", &[("date", &nice_date(d))]))),
                    (tr("Favourite hour"), if has { format!("{fav_hour}:00") } else { "–".into() }, if has { fill("{time} in that hour", &[("time", &span(s.by_hour[fav_hour]))]) } else { String::new() }),
                    (tr("Favourite day"), if has { weekday(fav_day).to_string() } else { "–".into() }, if has { span(s.by_weekday[fav_day]) } else { String::new() }),
                    (tr("After dark"), if has { percent(100.0 * late / total) } else { "–".into() }, tr("from 10 pm to 4 am").into()),
                    (tr("Audiobooks"), span(s.book_secs), count("{n} books finished", s.books_finished as u64, &[])),
                ];
                let fw = (wd - (facts_in - 1) as f32 * gap) / facts_in as f32;
                for (i, (label, value, note)) in facts.iter().enumerate() {
                    let r = Rect::from_min_size(pos2(x0 + (i % facts_in) as f32 * (fw + gap), y + (i / facts_in) as f32 * (104.0 + gap)), vec2(fw, 104.0));
                    voice::open(&p, Role::Group, label);
                    w::glass(&p, src, r, &t, t.c.corner, true);
                    w::overline(&p, &t, label, r.left() + 16.0, r.top() + 22.0);
                    let color = if i == 5 { t.p.book_ink } else { t.p.ink };
                    w::display_fit(&p, &t, value, 22.0, 14.0, r.left() + 16.0, r.top() + 36.0, fw - 32.0, color);
                    let g = w::line(&p, note, w::font(12.0), t.p.ink_muted, fw - 32.0);
                    if g.elided {
                        // Too long for one line: two, from the bottom up.
                        let g = p.layout(note.clone(), w::font(11.0), t.p.ink_muted, fw - 32.0);
                        p.galley(pos2(r.left() + 16.0, r.bottom() - 9.0 - g.size().y), g, t.p.ink_muted);
                    } else {
                        w::put(&p, g, r.left() + 16.0, r.bottom() - 18.0);
                    }
                    voice::close(&p);
                }
                y += facts_h;

                // Loved, not lately: liked songs that haven't played for two months.
                if !v.forgotten.is_empty() {
                    y += 24.0;
                    let r = Rect::from_min_size(pos2(x0, y), vec2(wd, forgotten_h - 24.0));
                    w::glass(&p, src, r, &t, t.c.corner, true);
                    w::overline(&p, &t, tr("Loved, not lately"), r.left() + 16.0, r.top() + 24.0);
                    let list: Vec<usize> = v.forgotten.iter().map(|x| x.0).collect();
                    let colw = (wd - 32.0) / 2.0;
                    for (k, &(i, last)) in v.forgotten.iter().enumerate() {
                        let row = Rect::from_min_size(pos2(r.left() + 16.0 + (k % 2) as f32 * colw, r.top() + 48.0 + (k / 2) as f32 * 44.0), vec2(colw - 8.0, 44.0));
                        let resp = ui.interact(row, ui.make_persistent_id(("stats-forgotten", k)), Sense::click());
                        w::hover_cursor(ui, &resp);
                        if resp.hovered() {
                            w::fill(&p, row, &t, t.c.corner_sm, alpha(t.p.ink, 0.06));
                        }
                        if resp.clicked() {
                            play = Some((list.clone(), k));
                        }
                        let trk = &self.lib.tracks[i];
                        let ago = ((s.now - last) / 86_400 / 30).max(2);
                        let tail = w::line(&p, &count("{n} months ago", ago as u64, &[]), w::mono(12.0), t.p.ink_faint, 160.0);
                        let tail_w = tail.size().x;
                        w::put_right(&p, tail, row.right() - 8.0, row.center().y);
                        let text_w = row.width() - tail_w - 32.0;
                        w::put(&p, w::line(&p, &trk.title, w::font_sb(14.0), t.p.ink, text_w), row.left() + 8.0, row.center().y - 8.0);
                        w::put(&p, w::line(&p, trk.credited(), w::font(12.0), t.p.ink_muted, text_w), row.left() + 8.0, row.center().y + 9.0);
                    }
                }
                let _ = &ctx;
            });
        });
        self.stats_view = Some(v);
        if let Some((list, k)) = play {
            self.play_list(list, k);
        }
    }
}

/// A glass card with one series of bars: `(axis label, hover text, value)`. One colour (the
/// theme's accent), thin bars with rounded tops on a quiet baseline, a hover note on each.
#[allow(clippy::too_many_arguments)]
fn bar_chart(ui: &Ui, p: &egui::Painter, t: &crate::theme::Theme, src: GlassSource, r: Rect, title: &str, bars: &[(String, String, f64)], id: &str) {
    voice::open(p, Role::Group, title);
    w::glass(p, src, r, t, t.c.corner, true);
    w::overline(p, t, title, r.left() + 16.0, r.top() + 24.0);
    let plot = Rect::from_min_max(pos2(r.left() + 16.0, r.top() + 48.0), pos2(r.right() - 16.0, r.bottom() - 30.0));
    let max = bars.iter().map(|b| b.2).fold(0.0, f64::max);
    p.line_segment([pos2(plot.left(), plot.bottom() + 0.5), pos2(plot.right(), plot.bottom() + 0.5)], egui::Stroke::new(1.0, t.p.line));
    if max <= 0.0 {
        w::put(p, w::line(p, tr("Nothing yet."), w::font(13.0), t.p.ink_faint, plot.width()), plot.left(), plot.center().y);
    }
    let n = bars.len().max(1) as f32;
    let slot = plot.width() / n;
    let bw = (slot - 2.0).clamp(2.0, 28.0);
    voice::silent(p);
    for (i, (label, tip, v)) in bars.iter().enumerate() {
        let cx = plot.left() + (i as f32 + 0.5) * slot;
        let col = Rect::from_min_max(pos2(cx - slot / 2.0, plot.top()), pos2(cx + slot / 2.0, plot.bottom() + 24.0));
        let resp = ui.interact(col, ui.make_persistent_id((id, i)), Sense::hover());
        let hot = resp.hovered();
        if max > 0.0 && *v > 0.0 {
            let h = (plot.height() * (*v / max) as f32).max(3.0);
            let bar = Rect::from_min_max(pos2(cx - bw / 2.0, plot.bottom() - h), pos2(cx + bw / 2.0, plot.bottom()));
            let rad = (bw / 2.0).min(4.0) as u8;
            p.rect_filled(bar, CornerRadius { nw: rad, ne: rad, sw: 0, se: 0 }, if hot { t.p.accent_ink } else { t.p.accent });
        }
        voice::say(p, col, tip, false);
        if hot {
            resp.on_hover_text(tip);
        }
        if !label.is_empty() {
            let g = w::line(p, label, w::mono(11.0), if hot { t.p.ink } else { t.p.ink_faint }, slot.max(40.0));
            let gw = g.size().x;
            w::put(p, g, (cx - gw / 2.0).max(plot.left() - 4.0), plot.bottom() + 14.0);
        }
    }
    voice::close(p);
    voice::close(p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_spans_and_streaks() {
        assert_eq!(day_number("1970-01-01"), Some(0));
        assert_eq!(day_number("2000-03-01"), Some(11_017));
        assert_eq!(day_number("2026-12-04").unwrap() - day_number("2026-11-30").unwrap(), 4);
        assert_eq!(span(40.0), "40 s");
        assert_eq!(span(720.0), "12 m");
        assert_eq!(span(3.0 * 3600.0 + 12.0 * 60.0), "3 h 12 m");
        let d = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // Three days running up to yesterday still count; a gap ends the run.
        assert_eq!(streaks(&d(&["2026-11-20", "2026-11-21", "2026-12-01", "2026-12-02", "2026-12-03"]), "2026-12-04"), (3, 3));
        assert_eq!(streaks(&d(&["2026-11-20", "2026-11-21", "2026-11-22", "2026-11-23", "2026-12-02"]), "2026-12-04"), (0, 4));
        assert_eq!(streaks(&[], "2026-12-04"), (0, 0));
        assert_eq!(nice_date("2026-12-04"), "4 Dec 2026");
    }
}
