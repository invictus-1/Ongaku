//! The Modern layout: sidebar, the view, the player bar. Every library view is a header and a
//! list; albums are a grid.

use ongaku_voice as voice;
use ongaku_words::{count, fill, key, keys, percent, tr};
use std::sync::Arc;

use egui::accesskit::Role;
use egui::{Pos2, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use ongaku_engine::{OutputConfig, State};

use super::lists::{Columns, Row, Source};
use super::{App, Repeat, View};
use crate::library::{clock, minutes};
use crate::motion;
use crate::theme::{self, ART_MD, PLAYERBAR_H, SIDEBAR_W, SPACE_3, SPACE_5, Theme, alpha};
use crate::ui::{self as w, GlassSource};

impl App {
    pub(crate) fn modern(&mut self, ui: &mut Ui, win: Rect, src: GlassSource) -> Pos2 {
        let t = self.t;
        let painter = ui.painter().clone();
        let side = Rect::from_min_size(win.min, vec2(SIDEBAR_W, win.height() - PLAYERBAR_H));
        let bar = Rect::from_min_max(pos2(win.left(), win.bottom() - PLAYERBAR_H), win.max);
        let main = Rect::from_min_max(pos2(side.right(), win.top()), pos2(win.right(), bar.top()));
        // Straight corners where they meet the window's edge: cut ones show slivers of the scene.
        let mut flat = t;
        flat.c.chamfer = 0.0;
        w::glass(&painter, src, side, &flat, 0.0, false);
        painter.line_segment([pos2(side.right() - 0.5, side.top()), pos2(side.right() - 0.5, side.bottom())], egui::Stroke::new(1.0, t.p.line));
        w::glass(&painter, src, bar, &flat, 0.0, false);
        painter.line_segment([pos2(bar.left(), bar.top() + 0.5), pos2(bar.right(), bar.top() + 0.5)], egui::Stroke::new(1.0, t.p.line));
        voice::open(&painter, Role::Navigation, "Ongaku");
        self.sidebar(ui, side);
        voice::close(&painter);
        voice::open(&painter, Role::Main, "");
        self.main_view(ui, main, src);
        voice::close(&painter);
        voice::open(&painter, Role::Region, if self.book.is_some() { tr("Now reading") } else { tr("Now playing") });
        self.player_bar(ui, bar);
        voice::close(&painter);
        pos2(main.center().x, bar.top() - 32.0)
    }

    // ---------- sidebar ----------

    fn sidebar(&mut self, ui: &mut Ui, r: Rect) {
        let t = self.t;
        let p = ui.painter().clone();
        // The selection goes under the items, but is only known once they are laid out.
        let mark_slot = p.add(egui::Shape::Noop);
        self.nav_mark = None;
        let x = r.left() + 12.0;
        let wdt = r.width() - 24.0;
        let short = r.height() < 450.0;
        let mut y = r.top() + if short { 8.0 } else { 16.0 };
        let pitch = nav_pitch(r);

        // Brand: the mark, the wordmark in the theme's face, the kanji.
        let logo = self.art.logo(ui.ctx(), &t, &super::logo_svg(&t));
        w::image(&p, logo, Rect::from_min_size(pos2(x + 8.0, y + 1.0), vec2(26.0, 26.0)), 0.0);
        let word = w::display(&p, &t, "Ongaku", 22.0, x + 8.0 + 26.0 + 8.0, y - 1.0, 140.0, t.p.ink);
        let kanji = w::line(&p, "音楽", w::font(12.0), t.p.ink_muted, 60.0);
        w::put(&p, kanji, word.right() + 8.0, word.center().y + 3.0);
        y += 28.0 + if short { 8.0 } else { 24.0 };

        let sr = Rect::from_min_size(pos2(x, y), vec2(wdt, 36.0));
        if self.search_field(ui, sr, tr("Search"), &keys("Ctrl+K").replace('+', " ")) {
            if self.search.trim().is_empty() {
                if self.view == View::Search {
                    self.back();
                }
            } else if self.view != View::Search {
                self.go(View::Search);
            }
        }
        y += 36.0 + if short { 8.0 } else { 24.0 };

        voice::open(&p, Role::TabList, tr("Library"));
        w::overline(&p, &t, tr("Library"), x + 8.0, y + 7.0);
        y += 18.0;
        let items = [
            (tr("Songs"), "note", View::Songs, Some(self.lib.tracks.len())),
            (tr("Albums"), "disc", View::Albums, Some(self.lib.albums.len())),
            (tr("Artists"), "mic", View::Artists, Some(self.lib.artists.len())),
            (tr("Folders"), "folder", View::Folders(None), None),
            (tr("Playlists"), "playlist", View::Playlists, Some(self.playlists.len() + 1)),
            (tr("Stats"), "chart", View::Stats, None),
        ];
        for (label, icon, view, n) in items {
            let current = match (view, self.view) {
                (View::Stats, View::Wrapped(_)) => true,
                (View::Albums, View::Album(_)) | (View::Artists, View::Artist(_)) | (View::Folders(_), View::Folders(_)) => true,
                (View::Playlists, View::Playlist(_) | View::Liked) => true,
                (a, b) => a == b,
            };
            if self.nav_item(ui, r, y, label, icon, n, current, false) {
                self.search.clear();
                self.go(view);
            }
            y += pitch;
        }
        y += if short { 8.0 } else { 16.0 };
        w::overline(&p, &t, tr("Audiobooks"), x + 8.0, y + 7.0);
        y += 18.0;
        let marks = self.bookmarks.iter().filter(|m| self.lib.books.iter().any(|b| b.id == m.book)).count();
        for (label, icon, view, n) in [(tr("Shelf"), "book", View::Shelf, self.lib.books.len()), (tr("Bookmarks"), "bookmark", View::Bookmarks, marks)] {
            let current = match (view, self.view) {
                (View::Shelf, View::Book(_)) => true,
                (a, b) => a == b,
            };
            if self.nav_item(ui, r, y, label, icon, Some(n), current, true) {
                self.search.clear();
                self.go(view);
            }
            y += pitch;
        }

        // Reading the library: quietly, under the list.
        if let Some((done, total)) = self.scanning.filter(|_| self.loaded && y + 34.0 < r.bottom() - 16.0 - 3.0 * pitch) {
            y += 12.0;
            let msg = if total > 0 { count("Reading {done} of {n} files", total as u64, &[("done", &ongaku_words::number(done as u64))]) } else { tr("Looking for new music…").into() };
            w::put(&p, w::line(&p, &msg, w::font(12.0), t.p.ink_faint, wdt - 16.0), x + 8.0, y + 6.0);
            let bar = Rect::from_min_size(pos2(x + 8.0, y + 18.0), vec2(wdt - 16.0, 2.0));
            p.rect_filled(bar, 1.0, t.p.surface_sunken);
            let k = if total > 0 { done as f32 / total as f32 } else { 0.08 };
            p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * k, 2.0)), 1.0, t.p.accent);
        }

        let mut by = r.bottom() - 14.0 - pitch;
        // In a short window at a large size there isn't room for everything: Add folder and
        // Themes are left out rather than drawn over the audiobooks. Settings has both of them.
        let room = 1 + ((by - y) / pitch).max(0.0).floor() as usize;
        let waiting = self.update_waiting();
        if self.nav_item(ui, r, by, tr("Settings"), "tune", None, self.view == View::Settings, false) {
            self.open_settings();
            if waiting {
                // Straight to the update.
                self.prefs.section = super::prefs::UPDATES;
            }
        }
        if waiting && self.view != View::Settings {
            ui.painter().circle_filled(pos2(r.right() - 12.0 - 14.0, by + pitch / 2.0 - 1.0), 4.0, t.p.accent);
        }
        by -= pitch;
        if room >= 2
            && self.nav_item(ui, r, by, tr("Add folder"), "plus", None, false, false)
            && let Some(dir) = rfd::FileDialog::new().set_title(tr("Add a music folder")).pick_folder()
        {
            self.add_folders(ui.ctx(), vec![dir]);
        }
        by -= pitch;
        if room >= 3 && self.nav_item(ui, r, by, tr("Themes"), "palette", None, self.view == View::Themes, false) {
            self.go(View::Themes);
        }
        voice::close(&p);

        // One selection that glides to the new item instead of jumping.
        let ctx = ui.ctx().clone();
        let id = ui.make_persistent_id("nav-mark");
        let seen = motion::hover(&ctx, id.with("seen"), self.nav_mark.is_some());
        if let Some((mr, _)) = self.nav_mark {
            ctx.data_mut(|d| d.insert_temp(id.with("last"), mr));
        }
        let last: Option<Rect> = ctx.data(|d| d.get_temp(id.with("last")));
        if let Some(mr) = self.nav_mark.map(|m| m.0).or(last)
            && seen > 0.0
        {
            let book = self.nav_mark.is_some_and(|m| m.1);
            let y = motion::glide(&ctx, id.with("y"), mr.top(), 0.28);
            let mr = Rect::from_min_size(pos2(mr.left(), y), mr.size());
            let (soft, tone) = if book { (t.p.book_soft, t.p.book) } else { (t.p.accent_soft, t.p.accent) };
            let mut shapes = vec![w::fill_shape(mr, &t, t.c.corner_sm, alpha(soft, seen))];
            if t.c.chamfer > 0.0 || t.c.glow.is_some() {
                shapes.push(egui::Shape::rect_filled(Rect::from_min_size(mr.min, vec2(2.0, mr.height())), 0.0, alpha(tone, seen)));
            }
            p.set(mark_slot, egui::Shape::Vec(shapes));
        }
    }

    /// `.og-search`: returns true when the text changed.
    pub(crate) fn search_field(&mut self, ui: &mut Ui, sr: Rect, hint: &str, shortcut: &str) -> bool {
        let t = self.t;
        let p = ui.painter().clone();
        let focused = ui.memory(|m| m.has_focus(self.search_id));
        p.rect_filled(sr, t.c.corner_sm, t.p.surface_sunken);
        p.rect_stroke(sr.shrink(0.5), t.c.corner_sm, egui::Stroke::new(if focused { 2.0 } else { 1.0 }, if focused { t.p.focus } else { t.p.line_strong }), egui::StrokeKind::Middle);
        self.icons.paint(ui.ctx(), &p, "search", Rect::from_center_size(pos2(sr.left() + 20.0, sr.center().y), vec2(16.0, 16.0)), 16.0, t.p.ink_faint);
        let edit = egui::TextEdit::singleline(&mut self.search)
            .id(self.search_id)
            .hint_text(egui::RichText::new(hint).color(t.p.ink_faint))
            .frame(egui::Frame::NONE)
            .font(w::font(14.0))
            .text_color(t.p.ink);
        let er = Rect::from_min_max(pos2(sr.left() + 34.0, sr.top() + 8.0), pos2(sr.right() - 40.0, sr.bottom() - 8.0));
        let mut changed = ui.put(er, edit).changed();
        if self.search.is_empty() {
            let g = w::line(&p, shortcut, w::mono(11.0), t.p.ink_faint, 60.0);
            w::put_right(&p, g, sr.right() - 10.0, sr.center().y);
        } else {
            let cr = Rect::from_center_size(pos2(sr.right() - 18.0, sr.center().y), vec2(28.0, 28.0));
            if w::icon_button(ui, &mut self.icons, &t, "search-clear", cr, "close", 14.0, false).clicked() {
                self.search.clear();
                changed = true;
            }
        }
        changed
    }

    #[allow(clippy::too_many_arguments)]
    /// A sidebar item; `book` gives the current one the book tone.
    fn nav_item(&mut self, ui: &mut Ui, side: Rect, y: f32, label: &str, icon: &'static str, count: Option<usize>, current: bool, book: bool) -> bool {
        let t = self.t;
        let r = Rect::from_min_size(pos2(side.left() + 12.0, y), vec2(side.width() - 24.0, nav_pitch(side) - 2.0));
        let id = ui.scope_id().with(("nav", label));
        let resp = ui.interact(r, id, Sense::click());
        // Every one of them is a page but this.
        if icon != "plus" {
            voice::tab(&resp, current);
        }
        w::hover_cursor(ui, &resp);
        let h = motion::hover(ui.ctx(), id.with("h"), resp.hovered() && !current);
        let s = motion::press_scale(motion::press(ui.ctx(), id.with("p"), resp.is_pointer_button_down_on()) * 0.5);
        let p = ui.painter();
        let ink = if book { t.p.book_ink } else { t.p.accent_ink };
        if current {
            self.nav_mark = Some((r, book));
        } else if h > 0.0 {
            w::fill(p, r, &t, t.c.corner_sm, alpha(t.p.ink, 0.05 * h));
        }
        // The label leans in a touch on hover (not on the themes that cut or flicker).
        let nudge = if matches!(motion::feel(), motion::Feel::Smooth | motion::Feel::Slow | motion::Feel::Ink | motion::Feel::Bouncy) { 2.0 * h } else { 0.0 };
        let ic = if current { ink } else { theme::lerp_color(t.p.ink_muted, t.p.ink, h) };
        self.icons.paint_scaled(ui.ctx(), p, icon, Rect::from_center_size(pos2(r.left() + 8.0 + 9.0, r.center().y), vec2(18.0, 18.0)), 18.0, s, ic);
        let font = if current { w::font_sb(14.0) } else { w::font(14.0) };
        let g = w::line(p, label, font, if current { t.p.ink } else { theme::lerp_color(t.p.ink_muted, t.p.ink, h) }, r.width() - 80.0);
        w::put(p, g, r.left() + 8.0 + 18.0 + 12.0 + nudge, r.center().y);
        if let Some(n) = count {
            let g = w::line(p, &crate::library::grouped(n), w::mono(12.0), t.p.ink_faint, 60.0);
            w::put_right(p, g, r.right() - 8.0, r.center().y);
        }
        resp.clicked()
    }

    // ---------- views ----------

    /// Rows for a view, built once per library, likes, playlists or query change.
    pub(crate) fn rows_for(&mut self, key: &str, make: impl FnOnce(&App) -> Vec<Row>) -> Arc<Vec<Row>> {
        let rev = self.rev;
        if let Some((r, rows)) = self.rows_cache.get(key)
            && *r == rev
        {
            return rows.clone();
        }
        // Anything older than this revision is stale: drop it all so the cache stays small.
        self.rows_cache.retain(|_, (r, _)| *r == rev);
        let rows = Arc::new(make(self));
        self.rows_cache.insert(key.to_string(), (rev, rows.clone()));
        rows
    }

    /// The view, arriving the theme's way when it changes.
    fn main_view(&mut self, ui: &mut Ui, r: Rect, src: GlassSource) {
        let e = motion::entrance(ui.ctx(), &format!("{:?}", self.view));
        let (opacity, clip) = (ui.opacity(), ui.clip_rect());
        ui.multiply_opacity(e.opacity);
        // Lists and their hit targets must stay above the player after the entrance too.
        ui.set_clip_rect(clip.intersect(Rect::from_min_max(r.min, pos2(r.right(), r.top() + r.height() * e.reveal))));
        self.main_view_at(ui, r.translate(e.offset), src);
        ui.set_opacity(opacity);
        ui.set_clip_rect(clip);
        if e.reveal < 1.0 && e.reveal > 0.0 {
            // The scan line.
            let y = r.top() + r.height() * e.reveal;
            let glow = self.t.c.glow.unwrap_or(self.t.p.accent);
            ui.painter().rect_filled(Rect::from_min_max(pos2(r.left(), y - 1.5), pos2(r.right(), y + 0.5)), 0.0, alpha(glow, 0.8));
        }
    }

    fn main_view_at(&mut self, ui: &mut Ui, r: Rect, src: GlassSource) {
        let inner = r.shrink(if r.height() < 500.0 || r.width() < 670.0 { SPACE_3 } else { SPACE_5 });
        // Headings start below the theme's top art, with a gap (the album's glass panel has the
        // art behind it, so it stays where it is).
        let screen = ui.ctx().content_rect();
        let art = crate::scene::ceiling(&self.t, screen.height());
        let hero = matches!(self.view, View::Album(a) if a < self.lib.albums.len());
        // Protect headings drawn directly on the scene, including their right-hand tools.
        if !hero && src.tex.is_some() {
            let top = Rect::from_min_size(r.min, vec2(r.width(), inner.top() - r.top() + 128.0));
            let wash = alpha(self.t.p.bg, 0.91);
            crate::scene::vgradient(ui.painter(), top, &[(0.0, wash), (0.72, wash), (1.0, egui::Color32::TRANSPARENT)]);
        }
        let inner = if art > 0.0 && !hero { Rect::from_min_max(pos2(inner.left(), inner.top().max(screen.top() + art + 6.0)), inner.max) } else { inner };
        let book_view = matches!(self.view, View::Shelf | View::Book(_) | View::Bookmarks);
        if self.lib.tracks.is_empty() && !matches!(self.view, View::Themes | View::Settings | View::Stats | View::Wrapped(_)) && !(book_view && self.loaded) {
            if self.loaded || self.scanning.is_some() {
                self.empty_state(ui, inner, src);
            }
            return;
        }
        if self.view == View::Search {
            self.refresh_hits();
        }
        let t = self.t;
        match self.view {
            View::Songs => {
                let (sort, reversed) = (self.settings.sort.songs, self.settings.sort.songs_reversed);
                let rows = self.rows_for(&format!("songs:{sort:?}:{reversed}"), |a| a.song_order().into_iter().map(Row::Track).collect());
                let total: f64 = self.lib.tracks.iter().map(|t| t.duration).sum();
                let sub = format!("{} · {}", count("{n} songs", rows.len() as u64, &[]), minutes(total));
                let bottom = self.header_with(ui, inner, tr("Library"), tr("Songs"), &sub, true, 230.0);
                use crate::settings::SongSort;
                let cur = SongSort::ALL.iter().position(|&s| s == sort).unwrap_or(0);
                if let Some((i, rev)) = self.sort_chip(ui, "songs-sort", &SongSort::LABELS, &SongSort::WAYS, cur, reversed) {
                    self.settings.sort.songs = SongSort::ALL[i];
                    self.settings.sort.songs_reversed = rev;
                    self.save_settings();
                }
                let panel = Rect::from_min_max(pos2(inner.left(), bottom + SPACE_5), inner.max);
                self.track_panel(ui, panel, Some(src), "songs", rows, Source::Library, Columns::MODERN);
            }
            View::Album(a) if a < self.lib.albums.len() => {
                let hero = Rect::from_min_size(inner.min, vec2(inner.width(), 168.0 + 48.0));
                self.hero(ui, hero, src, a);
                let rows = self.rows_for(&format!("album:{a}"), |s| s.lib.albums[a].tracks.iter().map(|&i| Row::Track(i)).collect());
                let panel = Rect::from_min_max(pos2(inner.left(), hero.bottom() + SPACE_5), inner.max);
                self.track_panel(ui, panel, Some(src), "album", rows, Source::Library, Columns::NO_ALBUM);
            }
            View::Album(_) | View::Albums => {
                let bottom = self.header(ui, inner, tr("Library"), tr("Albums"), &count("{n} albums", self.lib.albums.len() as u64, &[]), false);
                use crate::settings::AlbumSort;
                let (sort, reversed) = (self.settings.sort.albums, self.settings.sort.albums_reversed);
                let cur = AlbumSort::ALL.iter().position(|&s| s == sort).unwrap_or(0);
                if let Some((i, rev)) = self.sort_chip(ui, "albums-sort", &AlbumSort::LABELS, &AlbumSort::WAYS, cur, reversed) {
                    self.settings.sort.albums = AlbumSort::ALL[i];
                    self.settings.sort.albums_reversed = rev;
                    self.save_settings();
                }
                let (sort, reversed) = (self.settings.sort.albums, self.settings.sort.albums_reversed);
                let rows = self.rows_for(&format!("albums:{sort:?}:{reversed}"), |a| a.album_order().into_iter().map(Row::Album).collect());
                let all: Vec<usize> = rows.iter().filter_map(|r| if let Row::Album(a) = r { Some(*a) } else { None }).collect();
                let body = Rect::from_min_max(pos2(inner.left(), bottom + 24.0), inner.max);
                self.album_grid(ui, body, "albums", &all);
            }
            View::Artists => {
                let rows = self.rows_for("artists", |a| (0..a.lib.artists.len()).map(Row::Artist).collect());
                let bottom = self.header(ui, inner, tr("Library"), tr("Artists"), &count("{n} artists", rows.len() as u64, &[]), false);
                let panel = Self::hug(Rect::from_min_max(pos2(inner.left(), bottom + SPACE_5), inner.max), rows.len(), 0.0);
                w::glass(ui.painter(), src, panel, &t, t.c.corner, false);
                self.rows(ui, panel.shrink(SPACE_3), "artists", rows, Source::Library, Columns::MODERN);
            }
            View::Artist(a) if a < self.lib.artists.len() => self.artist_page(ui, inner, src, a),
            View::Artist(_) => self.view = View::Artists,
            View::Folders(f) => self.folders(ui, inner, src, f),
            View::Playlists => self.playlists_page(ui, inner, src),
            View::Playlist(id) => self.playlist_page(ui, inner, src, Some(id)),
            View::Liked => self.playlist_page(ui, inner, src, None),
            View::Queue => {
                let rows = self.rows_for("queue", |a| a.queue.iter().map(|&i| Row::Track(i)).collect());
                let left: f64 = self.qpos.map_or(0.0, |q| self.queue.iter().skip(q).map(|&i| self.lib.tracks[i].duration).sum::<f64>() - self.status.position);
                let sub = format!("{} · {}", count("{n} songs", rows.len() as u64, &[]), fill("{time} left", &[("time", &minutes(left))]));
                let bottom = self.header(ui, inner, tr("Now playing"), tr("Queue"), &sub, true);
                let panel = Rect::from_min_max(pos2(inner.left(), bottom + SPACE_5), inner.max);
                self.track_panel(ui, panel, Some(src), "queue", rows, Source::Queue, Columns::MODERN);
            }
            View::Search => self.search_page(ui, inner, src),
            View::Themes => self.themes(ui, inner),
            View::Shelf => self.books_page(ui, inner, src, None),
            View::Book(b) => self.books_page(ui, inner, src, Some(b)),
            View::Bookmarks => self.bookmarks_page(ui, inner, src),
            View::Settings => self.settings_page(ui, inner, src),
            View::Stats => self.stats_page(ui, inner, src),
            View::Wrapped(year) => self.wrapped_page(ui, inner, src, year),
            View::Lyrics => self.lyrics_page(ui, inner, src),
        }
    }

    /// Overline, display title, subline, and the visualizer at the right. Returns the bottom.
    pub(crate) fn header(&mut self, ui: &mut Ui, r: Rect, over: &str, title: &str, sub: &str, viz: bool) -> f32 {
        self.header_with(ui, r, over, title, sub, viz, 0.0)
    }

    /// `header`, keeping `room` beside the subline for a button.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn header_with(&mut self, ui: &mut Ui, r: Rect, over: &str, title: &str, sub: &str, viz: bool, room: f32) -> f32 {
        let t = self.t;
        let p = ui.painter().clone();
        w::overline(&p, &t, over, r.left(), r.top() + 7.0);
        let trk = w::display(&p, &t, title, 30.0, r.left(), r.top() + 18.0, r.width() * 0.55, t.p.ink);
        self.header_sub = w::put(&p, w::line(&p, sub, w::font(12.0), t.p.ink_muted, r.width() * 0.55), r.left(), trk.bottom() + 12.0);
        let bottom = r.top() + 84.0;
        if viz {
            let vr = Rect::from_min_max(pos2((r.right() - 360.0).max(trk.right() + 24.0).max(self.header_sub.right() + room + 24.0), r.top() + 4.0), pos2(r.right(), bottom - 4.0));
            if vr.width() > 120.0 {
                self.spectrum.paint(&p, vr, &t);
            }
        }
        bottom
    }

    /// Beside the last header's subtitle: "Sort: Date added, newest first", which opens a menu of
    /// `labels`. Picking the sort already in use turns it around. Returns a new choice.
    pub(crate) fn sort_chip(&mut self, ui: &mut Ui, id: &str, labels: &[&'static str], ways: &[(&'static str, &'static str)], cur: usize, reversed: bool) -> Option<(usize, bool)> {
        let t = self.t;
        let p = ui.painter().clone();
        let sub = self.header_sub;
        let way = tr(if reversed { ways[cur].1 } else { ways[cur].0 });
        let g = w::line(&p, &fill("Sort: {by}, {way}", &[("by", &tr(labels[cur])), ("way", &way)]), w::font(12.0), t.p.ink_muted, 360.0);
        let r = Rect::from_min_size(pos2(sub.right() + 14.0, sub.center().y - 11.0), vec2(g.size().x + 20.0, 22.0));
        let resp = ui.interact(r, ui.scope_id().with(id), Sense::click());
        w::hover_cursor(ui, &resp);
        let hot = resp.hovered() || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
        w::fill(&p, r, &t, t.c.corner_sm, if hot { t.p.surface_raised } else { t.p.surface_sunken });
        w::edge(&p, r, &t, t.c.corner_sm, egui::Stroke::new(1.0, if hot { t.p.line_strong } else { t.p.line }));
        let color = if hot { t.p.ink } else { t.p.ink_muted };
        p.galley(pos2(r.left() + 10.0, r.center().y - g.size().y / 2.0), g, color);
        let mut pick = None;
        egui::Popup::menu(&resp).show(|ui| {
            ui.set_min_width(190.0);
            for (i, label) in labels.iter().enumerate() {
                if ui.selectable_label(i == cur, tr(label)).clicked() {
                    pick = Some((i, if i == cur { !reversed } else { false }));
                }
            }
            ui.separator();
            let other = tr(if reversed { ways[cur].0 } else { ways[cur].1 });
            if ui.button(fill("Reverse: {way}", &[("way", &other)])).clicked() {
                pick = Some((cur, !reversed));
            }
        });
        pick
    }

    /// Every song in the order Settings › sort asks for. Ties keep the library's own order:
    /// artist, then album, then track number.
    pub(crate) fn song_order(&self) -> Vec<usize> {
        use crate::settings::SongSort as S;
        use std::cmp::Reverse;
        let lib = &self.lib;
        let trk = &lib.tracks;
        let mut rank = vec![usize::MAX; trk.len()];
        let mut n = 0;
        for a in &lib.albums {
            for &i in &a.tracks {
                if let Some(r) = rank.get_mut(i) {
                    *r = n;
                    n += 1;
                }
            }
        }
        let mut v: Vec<usize> = (0..trk.len()).collect();
        v.sort_by_key(|&i| (rank[i], i));
        match self.settings.sort.songs {
            S::Artist => {}
            S::Title => v.sort_by_cached_key(|&i| crate::library::sort_name(&trk[i].title)),
            S::Album => v.sort_by_cached_key(|&i| lib.albums.get(trk[i].album_index).map_or_else(String::new, |a| crate::library::sort_name(&a.title))),
            S::Added => v.sort_by_key(|&i| Reverse(trk[i].added)),
            S::Modified => v.sort_by_key(|&i| Reverse(trk[i].mtime)),
            S::Plays => v.sort_by_key(|&i| Reverse(trk[i].plays)),
            S::Length => v.sort_by_key(|&i| Reverse((trk[i].duration * 1000.0) as i64)),
            S::Year => v.sort_by_key(|&i| Reverse(trk[i].year.unwrap_or(0))),
        }
        if self.settings.sort.songs_reversed {
            v.reverse();
        }
        v
    }

    /// Every album in the order Settings › sort asks for; ties keep artist order.
    pub(crate) fn album_order(&self) -> Vec<usize> {
        use crate::settings::AlbumSort as A;
        use std::cmp::Reverse;
        let lib = &self.lib;
        let mut v: Vec<usize> = (0..lib.albums.len()).collect();
        let tracks = |a: usize| lib.albums[a].tracks.iter().filter_map(|&i| lib.tracks.get(i));
        match self.settings.sort.albums {
            A::Artist => {}
            A::Title => v.sort_by_cached_key(|&a| crate::library::sort_name(&lib.albums[a].title)),
            A::Year => v.sort_by_key(|&a| Reverse(lib.albums[a].year.unwrap_or(0))),
            A::Added => v.sort_by_cached_key(|&a| Reverse(tracks(a).map(|t| t.added).max().unwrap_or(0))),
            A::Plays => v.sort_by_cached_key(|&a| Reverse(tracks(a).map(|t| t.plays as u64).sum::<u64>())),
            A::Length => v.sort_by_key(|&a| Reverse((lib.albums[a].duration * 1000.0) as i64)),
        }
        if self.settings.sort.albums_reversed {
            v.reverse();
        }
        v
    }

    fn empty_state(&mut self, ui: &mut Ui, inner: Rect, src: GlassSource) {
        let t = self.t;
        let card = Rect::from_center_size(inner.center(), vec2(460.0, 236.0));
        w::glass(ui.painter(), src, card, &t, t.c.corner, true);
        let p = ui.painter().clone();
        let x = card.left() + 32.0;
        w::overline(&p, &t, tr("Welcome"), x, card.top() + 40.0);
        if let Some((done, total)) = self.scanning {
            w::display(&p, &t, tr("Reading your music"), 30.0, x, card.top() + 52.0, card.width() - 64.0, t.p.ink);
            let msg = if total > 0 { count("{done} of {n} files", total as u64, &[("done", &ongaku_words::number(done as u64))]) } else { tr("Looking for files…").into() };
            w::put(&p, w::line(&p, &msg, w::font(14.0), t.p.ink_muted, 380.0), x, card.top() + 120.0);
            let bar = Rect::from_min_size(pos2(x, card.top() + 150.0), vec2(card.width() - 64.0, 4.0));
            p.rect_filled(bar, 2.0, t.p.surface_sunken);
            let k = if total > 0 { done as f32 / total as f32 } else { 0.05 };
            p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * k, 4.0)), 2.0, t.p.accent);
            return;
        }
        w::display(&p, &t, tr("Add your music"), 30.0, x, card.top() + 52.0, card.width() - 64.0, t.p.ink);
        w::put(&p, w::line(&p, tr("Choose a folder, or drop one on this window."), w::font(14.0), t.p.ink_muted, 400.0), x, card.top() + 118.0);
        let (resp, _) = w::button(ui, &mut self.icons, &t, "empty-add", pos2(x, card.top() + 152.0), tr("Choose folder"), Some("folder"), true);
        if resp.clicked()
            && let Some(dir) = rfd::FileDialog::new().set_title(tr("Add a music folder")).pick_folder()
        {
            self.add_folders(ui.ctx(), vec![dir]);
        }
    }

    /// How wide `actions` draws: Play always keeps its fill and label; `compact` turns only Shuffle into an icon.
    fn actions_width(ui: &Ui, compact: bool) -> f32 {
        let p = ui.painter();
        let shuffle = if compact { 36.0 } else { w::button_width(p, tr("Shuffle"), true) };
        w::button_width(p, tr("Play"), true) + 8.0 + shuffle + 8.0 + 36.0
    }

    /// The header's rect, narrowed so its title (55 % of the width) ends before actions starting at `x`.
    fn head_room(inner: Rect, x: f32) -> Rect {
        Rect::from_min_max(inner.min, pos2((inner.left() + (x - 12.0 - inner.left()) / 0.55).min(inner.right()), inner.bottom()))
    }

    /// Play and Shuffle for a list of tracks, then a "more" menu. Returns the right edge.
    fn actions(&mut self, ui: &mut Ui, id: &str, at: Pos2, tracks: &[usize], compact: bool) -> f32 {
        let t = self.t;
        // Play is the page's main action: filled and labelled at every size.
        let (play, pr) = w::button(ui, &mut self.icons, &t, &format!("{id}-play"), at, tr("Play"), Some("play"), true);
        let (shuf, sr) = if compact {
            let sr = Rect::from_min_size(pos2(pr.right() + 8.0, at.y), vec2(36.0, 36.0));
            (w::icon_button(ui, &mut self.icons, &t, &format!("{id}-shuffle"), sr, "shuffle", 18.0, false).on_hover_text(tr("Shuffle")), sr)
        } else {
            w::button(ui, &mut self.icons, &t, &format!("{id}-shuffle"), pos2(pr.right() + 8.0, at.y), tr("Shuffle"), Some("shuffle"), false)
        };
        let mr = Rect::from_min_size(pos2(sr.right() + 8.0, at.y), vec2(36.0, 36.0));
        let more = w::icon_button(ui, &mut self.icons, &t, &format!("{id}-more"), mr, "more", 18.0, false).on_hover_text(tr("More"));
        if play.clicked() {
            self.play_list_keep(tracks.to_vec(), 0);
        }
        if shuf.clicked() && !tracks.is_empty() {
            let was = self.shuffle;
            self.shuffle = true;
            let start = super::random(tracks.len());
            self.play_list(tracks.to_vec(), start);
            self.shuffle = was;
        }
        let playlists: Vec<(i64, String)> = self.playlists.iter().filter(|p| p.rules.is_none()).map(|p| (p.id, p.name.clone())).collect();
        let mut pick: Option<u8> = None;
        let mut to_playlist: Option<i64> = None;
        let album_key = match self.view {
            View::Album(a) if id == "hero" => self.lib.albums.get(a).map(|al| al.key),
            _ => None,
        };
        egui::Popup::menu(&more).show(|ui| {
            ui.set_min_width(200.0);
            if album_key.is_some() && ui.button(tr("This is an audiobook")).clicked() {
                pick = Some(3);
            }
            if ui.button(tr("Play next")).clicked() {
                pick = Some(0);
            }
            if ui.button(tr("Add to queue")).clicked() {
                pick = Some(1);
            }
            ui.menu_button(tr("Add to playlist"), |ui| {
                if ui.button(tr("New playlist")).clicked() {
                    pick = Some(2);
                    ui.close();
                }
                for (pid, name) in &playlists {
                    if ui.button(name).clicked() {
                        to_playlist = Some(*pid);
                        ui.close();
                    }
                }
            });
        });
        match pick {
            Some(0) => self.play_next(tracks.to_vec()),
            Some(1) => self.add_to_queue(tracks.to_vec()),
            Some(2) => {
                let id = self.new_playlist(tracks);
                self.go(View::Playlist(id));
                self.start_rename(id);
            }
            Some(3) => {
                if let Some(k) = album_key {
                    self.set_book_album(ui.ctx(), k, true);
                }
            }
            _ => {}
        }
        if let Some(pid) = to_playlist {
            self.add_to_playlist(pid, tracks);
        }
        mr.right()
    }

    /// `.og-hero`: the album's cover, title and actions, with the visualizer beside them.
    fn hero(&mut self, ui: &mut Ui, r: Rect, src: GlassSource, a: usize) {
        let t = self.t;
        glass_fade(ui.painter(), src, r, &t);
        let (title, artist, year, n, dur, tracks) = {
            let al = &self.lib.albums[a];
            (al.title.clone(), al.artist.clone(), al.year, al.tracks.len(), al.duration, al.tracks.clone())
        };
        let p = ui.painter().clone();
        let art = Rect::from_min_size(r.min + vec2(24.0, 24.0), vec2(168.0, 168.0));
        self.paint_art(ui.ctx(), &p, a, art, t.c.corner);
        let x = art.right() + 24.0;
        let text_w = (r.width() * 0.5).max(260.0).min(r.right() - x - 12.0);
        let year = year.map(|y| format!(" · {y}")).unwrap_or_default();
        let who = if artist.is_empty() { tr("Unknown artist").to_string() } else { artist.to_string() };
        let sub = format!("{who}{year} · {} · {}", count("{n} songs", n as u64, &[]), minutes(dur));
        let actions_y = art.bottom() - 36.0;
        let sub_y = actions_y - 8.0 - 10.0;
        let title_top = sub_y - 10.0 - 8.0 - 48.0;
        w::overline(&p, &t, tr("Album"), x, title_top - 8.0 - 7.0);
        let title_rect = w::display_fit(&p, &t, &title, 44.0, 28.0, x, title_top, text_w, t.p.ink);
        let sub_r = w::put(&p, w::line(&p, &sub, w::font(12.0), t.p.ink_muted, text_w), x, sub_y);
        // The artist's name opens their page.
        let who_w = w::line(&p, &who, w::font(12.0), t.p.ink_muted, text_w).size().x;
        let wr = Rect::from_min_size(sub_r.min, vec2(who_w, sub_r.height()));
        let wresp = ui.interact(wr, ui.scope_id().with("hero-artist"), Sense::click());
        voice::name(&wresp, &who);
        if wresp.hovered() {
            w::hover_cursor(ui, &wresp);
            p.line_segment([pos2(wr.left(), wr.bottom()), pos2(wr.right(), wr.bottom())], egui::Stroke::new(1.0, t.p.ink_muted));
        }
        if wresp.clicked()
            && let Some(ai) = self.lib.artist_by_name(&artist)
        {
            self.go(View::Artist(ai));
        }
        let right = self.actions(ui, "hero", pos2(x, actions_y), &tracks, r.right() - x < 410.0);
        if let Some(&first) = tracks.first() {
            let trk = &self.lib.tracks[first];
            w::badge(&p, &t, trk.codec, trk.detail().as_deref(), right + 12.0, actions_y + 18.0, trk.lossless());
        }
        let vx = (title_rect.right().max(right + 140.0) + 24.0).max(x + text_w * 0.6);
        let viz = Rect::from_min_max(pos2(vx, r.bottom() - 24.0 - 120.0), pos2(r.right() - 24.0, r.bottom() - 24.0));
        if viz.width() > 120.0 {
            self.spectrum.paint(&p, viz, &t);
        }
    }

    /// `.og-tiles`: album tiles in a virtualized grid.
    fn album_grid(&mut self, ui: &mut Ui, body: Rect, id: &str, albums: &[usize]) {
        let t = self.t;
        let tile = ART_MD;
        let gap = SPACE_5;
        let per_row = (((body.width() + gap) / (tile + gap)).floor() as usize).max(1);
        let n = albums.len();
        let rows = n.div_ceil(per_row);
        let row_h = tile + 8.0 + 20.0 + 16.0 + gap;
        let mut open: Option<usize> = None;
        let mut play: Option<usize> = None;
        let marks = ui.painter().clone();
        voice::list(&marks, tr("Albums"), n, false);
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical().id_salt(("grid", id)).auto_shrink(false).show_rows(ui, row_h, rows, |ui, range| {
                for row in range {
                    let (rr, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
                    for col in 0..per_row {
                        let k = row * per_row + col;
                        if k >= n {
                            break;
                        }
                        let a = albums[k];
                        let x = rr.left() + col as f32 * (tile + gap);
                        let arrive = motion::stagger(ui.ctx(), k);
                        let opacity = ui.opacity();
                        ui.multiply_opacity(arrive);
                        let act = self.album_tile(ui, a, pos2(x, rr.top() + 10.0 * (1.0 - arrive)), tile, &format!("{id}-{a}"), k);
                        ui.set_opacity(opacity);
                        if let Some(act) = act {
                            match act {
                                true => play = Some(a),
                                false => open = Some(a),
                            }
                        }
                    }
                }
            });
        });
        voice::close(&marks);
        if let Some(a) = play {
            let list = self.lib.albums[a].tracks.clone();
            self.play_list_keep(list, 0);
        } else if let Some(a) = open {
            self.go(View::Album(a));
        }
        let _ = t;
    }

    /// One `.og-tile`; Some(true) to play it, Some(false) to open it.
    fn album_tile(&mut self, ui: &mut Ui, a: usize, at: Pos2, tile: f32, id: &str, place: usize) -> Option<bool> {
        let t = self.t;
        let whole = Rect::from_min_size(at, vec2(tile, tile + 8.0 + 20.0 + 16.0));
        let tid = ui.scope_id().with(("tile", id));
        let resp = ui.interact(whole, tid, Sense::click());
        voice::row(&resp, place, None);
        w::hover_cursor(ui, &resp);
        // On hover the art lifts, zooms a little inside its frame and glows in its own colour.
        let lift = motion::hover(ui.ctx(), tid.with("lift"), resp.hovered());
        let art = Rect::from_min_size(at - vec2(0.0, 6.0 * lift), vec2(tile, tile));
        let p = ui.painter().clone();
        if lift > 0.0 {
            let al = &self.lib.albums[a];
            let glow = self.art.tint(al.key, &al.title, &t);
            for (grow, a) in [(14.0, 0.05), (8.0, 0.08), (3.0, 0.12)] {
                w::fill(&p, art.expand(grow).translate(vec2(0.0, 6.0)), &t, t.c.corner + grow, alpha(glow, a * lift));
            }
        }
        self.paint_art_zoom(ui.ctx(), &p, a, art, t.c.corner, 1.0 + 0.04 * lift);
        let mut out = None;
        if lift > 0.05 {
            // The play button springs up.
            let k = if motion::on() { motion::spring(lift) } else { 1.0 };
            let br = Rect::from_center_size(art.max - vec2(28.0, 28.0 - 6.0 * (1.0 - lift)), vec2(40.0, 40.0) * k.max(0.3));
            let play = w::play_button(ui, &mut self.icons, &t, &format!("tile-play-{id}"), br, false);
            voice::also(&play, &self.lib.albums[a].title);
            if play.clicked() {
                out = Some(true);
            }
        }
        let al = &self.lib.albums[a];
        let caption = Rect::from_min_size(pos2(at.x - 4.0, art.bottom() + 4.0), vec2(tile + 8.0, 44.0));
        w::fill(&p, caption, &t, t.c.corner_sm, alpha(t.p.surface, 0.95));
        let title = w::line(&p, &al.title, w::font_sb(14.0), t.p.ink, tile);
        let full = title.elided;
        w::put(&p, title, at.x, art.bottom() + 8.0 + 10.0);
        // On an artist's page the artist is already the heading: say when and how much instead.
        let sub = match (al.year, id.starts_with("ar")) {
            (Some(y), true) => format!("{y} · {}", count("{n} songs", al.tracks.len() as u64, &[])),
            (None, true) => count("{n} songs", al.tracks.len() as u64, &[]),
            (Some(y), false) => format!("{} · {y}", al.artist),
            (None, false) => al.artist.to_string(),
        };
        w::put(&p, w::line(&p, &sub, w::font(12.0), t.p.ink_muted, tile), at.x, art.bottom() + 8.0 + 20.0 + 8.0);
        let resp = if full { resp.on_hover_text(al.title.to_string()) } else { resp };
        if resp.clicked() && out.is_none() {
            out = Some(false);
        }
        out
    }

    fn artist_page(&mut self, ui: &mut Ui, inner: Rect, src: GlassSource, a: usize) {
        let (name, albums, tracks, dur) = {
            let ar = &self.lib.artists[a];
            (ar.name.clone(), ar.albums.clone(), ar.tracks.clone(), ar.duration)
        };
        let sub = format!("{} · {} · {}", count("{n} albums", albums.len() as u64, &[]), count("{n} songs", tracks.len() as u64, &[]), minutes(dur));
        let compact = inner.width() < 670.0;
        let x = inner.right() - if compact { Self::actions_width(ui, true) } else { Self::actions_width(ui, false).max(290.0) };
        let bottom = self.header(ui, Self::head_room(inner, x), tr("Artist"), &name, &sub, false);
        self.actions(ui, "artist", pos2(x, inner.top() + 30.0), &tracks, compact);
        // Their albums in one scrolling row.
        let tile = (inner.height() - 320.0).clamp(68.0, 136.0);
        let strip = Rect::from_min_size(pos2(inner.left(), bottom + 16.0), vec2(inner.width(), tile + 52.0));
        let mut act: Option<(usize, bool)> = None;
        let marks = ui.painter().clone();
        voice::list(&marks, tr("Albums"), albums.len(), false);
        ui.scope_builder(UiBuilder::new().max_rect(strip), |ui| {
            egui::ScrollArea::horizontal().id_salt(("artist-albums", a)).auto_shrink(false).show(ui, |ui| {
                let (rr, _) = ui.allocate_exact_size(vec2(albums.len() as f32 * (tile + SPACE_5), tile + 44.0), Sense::hover());
                for (k, &al) in albums.iter().enumerate() {
                    let x = rr.left() + k as f32 * (tile + SPACE_5);
                    if let Some(play) = self.album_tile(ui, al, pos2(x, rr.top()), tile, &format!("ar{a}-{al}"), k) {
                        act = Some((al, play));
                    }
                }
            });
        });
        voice::close(&marks);
        match act {
            Some((al, true)) => {
                let list = self.lib.albums[al].tracks.clone();
                self.play_list_keep(list, 0);
            }
            Some((al, false)) => self.go(View::Album(al)),
            None => {}
        }
        let rows = self.rows_for(&format!("artist:{a}"), |s| s.lib.artists[a].tracks.iter().map(|&i| Row::Track(i)).collect());
        let panel = Rect::from_min_max(pos2(inner.left(), strip.bottom() + 8.0), inner.max);
        self.track_panel(ui, panel, Some(src), "artist", rows, Source::Library, Columns::MODERN);
    }

    fn folders(&mut self, ui: &mut Ui, inner: Rect, src: GlassSource, f: Option<usize>) {
        let t = self.t;
        // One root (the usual case) is the Folders page itself, not a single row to click through.
        let sole = (self.lib.top.len() == 1).then(|| self.lib.top[0]);
        let f = f.filter(|&i| i < self.lib.folders.len() && Some(i) != sole);
        let (title, over, sub, parent) = match f {
            Some(i) => {
                let fo = &self.lib.folders[i];
                let mut trail = Vec::new();
                let mut up = fo.parent;
                while let Some(u) = up.filter(|&u| Some(u) != sole) {
                    trail.push(self.lib.folders[u].name.clone());
                    up = self.lib.folders[u].parent;
                }
                trail.push(tr("Folders").into());
                trail.reverse();
                let sub = if fo.children.is_empty() {
                    count("{n} songs", fo.total as u64, &[])
                } else {
                    format!("{} · {}", count("{n} folders", fo.children.len() as u64, &[]), count("{n} songs", fo.total as u64, &[]))
                };
                (fo.name.clone(), trail.join("  /  "), sub, Some(fo.parent.filter(|&p| Some(p) != sole)))
            }
            None => {
                let sub = match sole {
                    Some(r) => {
                        let fo = &self.lib.folders[r];
                        format!("{} · {}", count("{n} folders", fo.children.len() as u64, &[]), count("{n} songs", fo.total as u64, &[]))
                    }
                    None => count("{n} folders", self.lib.top.len() as u64, &[]),
                };
                (tr("Folders").to_string(), tr("Library").to_string(), sub, None)
            }
        };
        let compact = inner.width() < 740.0;
        let ur = Rect::from_min_size(pos2(inner.right() - 36.0, inner.top() + 24.0), vec2(36.0, 36.0));
        let x = ur.left() - 12.0 - if compact { Self::actions_width(ui, true) } else { Self::actions_width(ui, false).max(270.0) };
        let bottom = self.header(ui, if parent.is_some() { Self::head_room(inner, x) } else { inner }, &over, &title, &sub, false);
        if let Some(up) = parent {
            if w::icon_button(ui, &mut self.icons, &t, "folder-up", ur, "prev", 18.0, false).on_hover_text(tr("Up one folder")).clicked() {
                self.view = View::Folders(up);
            }
            let all = self.folder_tracks(f.unwrap_or(0));
            self.actions(ui, "folder", pos2(x, inner.top() + 24.0), &all, compact);
        }
        let key = format!("folder:{f:?}");
        let rows = self.rows_for(&key, |s| match f.or(sole) {
            Some(i) => {
                let fo = &s.lib.folders[i];
                fo.children.iter().map(|&c| Row::Folder(c)).chain(fo.tracks.iter().map(|&t| Row::Track(t))).collect()
            }
            None => s.lib.top.iter().map(|&c| Row::Folder(c)).collect(),
        });
        let panel = Rect::from_min_max(pos2(inner.left(), bottom + SPACE_5), inner.max);
        self.track_panel(ui, panel, Some(src), &key, rows, Source::Library, Columns::MODERN);
    }

    /// Every track under a folder, in folder order.
    pub(crate) fn folder_tracks(&self, f: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut stack = vec![f];
        while let Some(i) = stack.pop() {
            let fo = &self.lib.folders[i];
            out.extend(fo.tracks.iter().copied());
            stack.extend(fo.children.iter().rev().copied());
        }
        out
    }

    fn playlists_page(&mut self, ui: &mut Ui, inner: Rect, src: GlassSource) {
        let _unplaced = ongaku_problems::unplaced();
        let t = self.t;
        let rows = self.rows_for("playlists", |s| std::iter::once(Row::Playlist(-1)).chain(s.playlists.iter().map(|p| Row::Playlist(p.id))).collect());
        let bottom = self.header(ui, inner, tr("Library"), tr("Playlists"), &count("{n} playlists", rows.len() as u64, &[]), false);
        let (resp, nr) = w::button(ui, &mut self.icons, &t, "new-playlist", pos2(inner.right() - w::button_width(ui.painter(), tr("New playlist"), true).max(160.0), inner.top() + 24.0), tr("New playlist"), Some("plus"), false);
        if resp.clicked() {
            let id = self.new_playlist(&[]);
            self.go(View::Playlist(id));
            self.start_rename(id);
        }
        // Beside it, as wide as its label (w::button's padding and icon).
        let sw = w::line(ui.painter(), tr("New smart playlist"), w::font_sb(14.0), t.p.ink, 400.0).size().x + 32.0 + 26.0;
        let (smart, _) = w::button(ui, &mut self.icons, &t, "new-smart", pos2(nr.left() - 8.0 - sw, inner.top() + 24.0), tr("New smart playlist"), Some("tune"), false);
        self.smart_menu(&smart);
        let panel = Self::hug(Rect::from_min_max(pos2(inner.left(), bottom + SPACE_5), inner.max), rows.len(), 0.0);
        w::glass(ui.painter(), src, panel, &t, t.c.corner, false);
        self.rows(ui, panel.shrink(SPACE_3), "playlists", rows, Source::Library, Columns::MODERN);
    }

    /// A playlist's page, or Liked songs when `id` is None.
    fn playlist_page(&mut self, ui: &mut Ui, inner: Rect, src: GlassSource, id: Option<i64>) {
        let _unplaced = ongaku_problems::unplaced();
        let t = self.t;
        let rows = self.rows_for(&format!("list:{id:?}:{}", self.smart_gen), |s| {
            let list = match id {
                Some(i) => s.playlist_tracks(i),
                None => s.liked_tracks(),
            };
            list.into_iter().map(Row::Track).collect()
        });
        let tracks: Vec<usize> = rows.iter().filter_map(|r| if let Row::Track(t) = r { Some(*t) } else { None }).collect();
        let name = match id {
            Some(i) => match self.playlists.iter().find(|p| p.id == i) {
                Some(p) => p.name.clone(),
                None => {
                    self.view = View::Playlists;
                    return;
                }
            },
            None => tr("Liked songs").to_string(),
        };
        let smart = id.filter(|&i| self.is_smart(i));
        let dur: f64 = tracks.iter().map(|&i| self.lib.tracks[i].duration).sum();
        let sub = format!("{} · {}", count("{n} songs", tracks.len() as u64, &[]), minutes(dur));
        let over = if smart.is_some() { tr("Smart playlist") } else { tr("Playlist") };
        let renaming = id.is_some() && self.rename.as_ref().is_some_and(|r| Some(r.0) == id);
        // Play, Shuffle, more, rename and delete sit at the right; the name stops before them.
        let compact = inner.width() < 840.0;
        let x = inner.right() - if compact { Self::actions_width(ui, true) + 80.0 } else { (Self::actions_width(ui, false) + 80.0).max(370.0) };
        let bottom = if renaming {
            let p = ui.painter().clone();
            w::overline(&p, &t, over, inner.left(), inner.top() + 7.0);
            let er = Rect::from_min_size(pos2(inner.left(), inner.top() + 16.0), vec2((inner.width() * 0.5).min(x - 12.0 - inner.left()), 40.0));
            w::fill(&p, er.expand(4.0), &t, t.c.corner_sm, t.p.surface_sunken);
            let font = egui::FontId::new(30.0, t.display_family());
            let mut text = self.rename.as_ref().map(|r| r.1.clone()).unwrap_or_default();
            let edit = egui::TextEdit::singleline(&mut text).id(egui::Id::unique("rename")).frame(egui::Frame::NONE).font(font).text_color(t.p.ink);
            let resp = ui.put(er, edit);
            voice::name(&resp, tr("Rename"));
            if let Some(r) = &mut self.rename {
                r.1 = text;
            }
            if !resp.has_focus() && !resp.lost_focus() {
                resp.request_focus();
            }
            if resp.lost_focus() {
                self.finish_rename();
            }
            w::put(&p, w::line(&p, &sub, w::font(12.0), t.p.ink_muted, 400.0), inner.left(), er.bottom() + 16.0);
            inner.top() + 84.0
        } else {
            self.header(ui, Self::head_room(inner, x), over, &name, &sub, false)
        };
        // A smart playlist's rules sit between its name and its songs.
        let bottom = match smart {
            Some(i) => self.smart_rules(ui, inner, src, i, bottom + SPACE_5),
            None => bottom,
        };
        let right = self.actions(ui, "pl", pos2(x, inner.top() + 24.0), &tracks, compact);
        if let Some(pid) = id {
            let rr = Rect::from_min_size(pos2(right + 4.0, inner.top() + 24.0), vec2(36.0, 36.0));
            if w::icon_button(ui, &mut self.icons, &t, "pl-rename", rr, "pencil", 18.0, false).on_hover_text(tr("Rename")).clicked() {
                self.start_rename(pid);
            }
            let dr = rr.translate(vec2(40.0, 0.0));
            if w::icon_button(ui, &mut self.icons, &t, "pl-delete", dr, "close", 18.0, false).on_hover_text(tr("Delete playlist")).clicked() {
                self.delete_playlist(pid);
                return;
            }
        }
        let key = match id {
            Some(i) => format!("playlist:{i}"),
            None => "liked".into(),
        };
        let panel = Rect::from_min_max(pos2(inner.left(), bottom + SPACE_5), inner.max);
        if rows.is_empty() {
            let panel = Self::hug(panel, 1, 12.0);
            w::glass(ui.painter(), src, panel, &t, t.c.corner, false);
            let p = ui.painter();
            let msg = if smart.is_some() {
                tr("No songs match these rules yet.")
            } else if id.is_some() {
                tr("Right-click any song and choose Add to playlist.")
            } else {
                tr("Press the heart beside a song to keep it here.")
            };
            w::put(p, w::line(p, msg, w::font(14.0), t.p.ink_muted, panel.width() - 48.0), panel.left() + 24.0, panel.top() + 36.0);
            return;
        }
        // A smart playlist's order is its rules': no dragging, nothing to remove.
        let source = match id {
            Some(_) if smart.is_some() => Source::Library,
            Some(i) => Source::Playlist(i),
            None => Source::Liked,
        };
        self.track_panel(ui, panel, Some(src), &key, rows, source, Columns::MODERN);
    }

    pub(crate) fn refresh_hits(&mut self) {
        let q = self.search.trim().to_string();
        if self.hits_for.as_deref() != Some(q.as_str()) {
            self.hits = self.lib.index.search(&q);
            self.hits_for = Some(q);
            self.rev += 1;
            self.lists.state("search").sel = None;
        }
    }

    fn search_page(&mut self, ui: &mut Ui, inner: Rect, src: GlassSource) {
        let t = self.t;
        let q = self.search.trim().to_string();
        if q.is_empty() {
            self.view = View::Songs;
            return;
        }
        let (n_songs, artists, albums) = (self.hits.songs.len(), self.hits.artists.clone(), self.hits.albums.clone());
        let sub = format!("{} · {} · {}", count("{n} songs", n_songs as u64, &[]), count("{n} albums", albums.len() as u64, &[]), count("{n} artists", artists.len() as u64, &[]));
        let mut y = self.header(ui, inner, tr("Search"), &format!("“{q}”"), &sub, false);
        let p = ui.painter().clone();
        if n_songs + albums.len() + artists.len() == 0 {
            let panel = Rect::from_min_max(pos2(inner.left(), y + SPACE_5), pos2(inner.right(), y + SPACE_5 + 96.0));
            w::glass(&p, src, panel, &t, t.c.corner, false);
            w::put(&p, w::line(&p, &fill("Nothing matches “{text}”. Try fewer words.", &[("text", &q)]), w::font(14.0), t.p.ink_muted, panel.width() - 48.0), panel.left() + 24.0, panel.center().y);
            return;
        }
        let short = n_songs > 0 && inner.height() < 510.0;
        if !artists.is_empty() {
            y += if short { 4.0 } else { 16.0 };
            w::scene_label(&p, &t, tr("Artists"), inner.left(), y + 6.0, 0.0);
            y += 20.0;
            let mut x = inner.left();
            for &a in artists.iter().take(12) {
                let name = self.lib.artists[a].name.clone();
                let g = w::line(&p, &name, w::font_sb(13.0), t.p.ink, 220.0);
                let cr = Rect::from_min_size(pos2(x, y), vec2(g.size().x + 24.0 + 22.0, 32.0));
                if cr.right() > inner.right() {
                    break;
                }
                let resp = ui.interact(cr, ui.scope_id().with(("chip", a)), Sense::click());
                w::hover_cursor(ui, &resp);
                w::fill(&p, cr, &t, if t.c.corner > 0.0 { 16.0 } else { 0.0 }, if resp.hovered() { t.p.surface_raised } else { t.p.surface });
                w::edge(&p, cr, &t, if t.c.corner > 0.0 { 16.0 } else { 0.0 }, egui::Stroke::new(1.0, t.p.line_strong));
                self.icons.paint(ui.ctx(), &p, "mic", Rect::from_center_size(pos2(cr.left() + 20.0, cr.center().y), vec2(14.0, 14.0)), 14.0, t.p.ink_muted);
                w::put(&p, g, cr.left() + 32.0, cr.center().y);
                if resp.clicked() {
                    self.go(View::Artist(a));
                }
                x = cr.right() + 8.0;
            }
            y += 32.0;
        }
        if !albums.is_empty() {
            y += if short { 6.0 } else { 16.0 };
            w::scene_label(&p, &t, tr("Albums"), inner.left(), y + 6.0, 0.0);
            y += 20.0;
            let tile = if short { (inner.height() - 335.0).clamp(48.0, 112.0) } else { 112.0 };
            let fit = (((inner.width() + SPACE_3) / (tile + SPACE_3)).floor() as usize).max(1);
            let mut act = None;
            voice::list(&p, tr("Albums"), albums.len().min(fit), false);
            for (k, &a) in albums.iter().take(fit).enumerate() {
                let x = inner.left() + k as f32 * (tile + SPACE_3);
                if let Some(play) = self.album_tile(ui, a, pos2(x, y), tile, &format!("s{a}"), k) {
                    act = Some((a, play));
                }
            }
            voice::close(&p);
            match act {
                Some((a, true)) => {
                    let list = self.lib.albums[a].tracks.clone();
                    self.play_list_keep(list, 0);
                }
                Some((a, false)) => self.go(View::Album(a)),
                None => {}
            }
            y += tile + 44.0;
        }
        if n_songs > 0 {
            let rows = self.rows_for(&format!("search:{q}"), |s| s.hits.songs.iter().map(|&i| Row::Track(i)).collect());
            let gap = if short { 6.0 } else { 16.0 };
            let panel = Rect::from_min_max(pos2(inner.left(), y + gap), inner.max);
            self.track_panel(ui, panel, Some(src), "search", rows, Source::Library, Columns::MODERN);
        }
    }

    /// Theme picker (each card in its own theme's colours and face) and the layout switch.
    fn themes(&mut self, ui: &mut Ui, inner: Rect) {
        let t = self.t;
        let p = ui.painter().clone();
        w::overline(&p, &t, tr("Appearance"), inner.left(), inner.top() + 7.0);
        let title = w::display(&p, &t, tr("Themes"), 30.0, inner.left(), inner.top() + 18.0, inner.width(), t.p.ink);
        // Layout: Modern or Deck.
        let seg = Rect::from_min_size(pos2(inner.right() - 220.0, inner.top() + 22.0), vec2(220.0, 36.0));
        w::overline(&p, &t, tr("Layout"), seg.left(), seg.top() - 10.0);
        voice::about(ui.ctx(), tr("Layout"));
        if let Some(i) = w::segmented(ui, &t, "layout", seg, &[tr("Modern"), tr("Deck")], usize::from(self.settings.deck)) {
            self.settings.deck = i == 1;
            self.save_settings();
        }
        let gap = SPACE_3;
        let body = Rect::from_min_max(pos2(inner.left(), title.bottom() + 24.0), inner.max);
        let mut pick = None;
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            egui::ScrollArea::vertical().id_salt("themes").auto_shrink(false).show(ui, |ui| {
                let all = self.themes.clone();
                let per_row = ((inner.width() + gap) / (206.0 + gap)).floor().clamp(1.0, 5.0) as usize;
                // Low enough that the next section's heading shows in a window of the usual size.
                let ch = 182.0;
                let cw = (ui.available_width() - 2.0 - gap * (per_row - 1) as f32) / per_row as f32;
                for (heading, range) in theme::sections(all.len()) {
                    if !heading.is_empty() {
                        let (hr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
                        w::scene_label(ui.painter(), &t, tr(heading), hr.left() + 1.0, hr.bottom() - 18.0, 194.0);
                    }
                    let rows = range.len().div_ceil(per_row) as f32;
                    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows * (ch + gap)), Sense::hover());
                    for (n, i) in range.enumerate() {
                        let th = all[i];
                        let (row, col) = (n / per_row, n % per_row);
                        let r = Rect::from_min_size(pos2(area.left() + 1.0 + col as f32 * (cw + gap), area.top() + 1.0 + row as f32 * (ch + gap)), vec2(cw, ch));
                        let resp = ui.interact(r, ui.scope_id().with(("theme", i)), Sense::click());
                        voice::choice(&resp, th.index == self.base.index);
                        w::hover_cursor(ui, &resp);
                        let p = ui.painter();
                        if !p.clip_rect().intersects(r) {
                            voice::name(&resp, th.name);
                            continue;
                        }
                        let hover = motion::hover(ui.ctx(), resp.id.with("art"), resp.hovered());
                        w::fill(p, r, &th, th.c.corner, th.p.surface);
                        let picture = Rect::from_min_max(r.min + vec2(9.0, 9.0), pos2(r.right() - 9.0, r.top() + 100.0));
                        crate::scene::scene_card(p, picture, &th, hover);
                        if resp.hovered() && motion::full() && self.settings.look.scene_for(&th) == crate::settings::SceneMode::Full {
                            let clip = p.with_clip_rect(p.clip_rect().intersect(picture));
                            crate::scene::paint_live(&clip, picture, &th, self.time, true, false);
                        }
                        let x = r.left() + 14.0;
                        let y = picture.bottom() + 8.0;
                        w::display(p, &th, th.name, 17.0, x, y, r.width() - 58.0, th.p.ink);
                        let sub = w::line(p, THEME_NOTES.get(i).map_or(tr("Your theme"), |n| tr(n)), w::font(12.0), th.p.ink_muted, r.width() - 28.0);
                        w::put(p, sub, x, y + 34.0);
                        // The mini transport keeps both media colours visible. Its progress follows hover.
                        let cy = r.bottom() - 17.0;
                        p.circle_filled(pos2(x + 8.0, cy), 8.0, th.p.accent);
                        self.icons.paint(ui.ctx(), p, "play", Rect::from_center_size(pos2(x + 8.5, cy), vec2(9.0, 9.0)), 9.0, th.p.on_accent);
                        let track = Rect::from_min_max(pos2(x + 24.0, cy - 2.0), pos2(r.right() - 36.0, cy + 2.0));
                        p.rect_filled(track, 2.0, th.p.line);
                        p.rect_filled(Rect::from_min_size(track.min, vec2(track.width() * (0.36 + 0.32 * hover), 4.0)), 2.0, th.p.accent);
                        p.circle_filled(pos2(r.right() - 20.0, cy), 4.0, th.p.book);
                        if th.index == self.base.index {
                            self.icons.paint(ui.ctx(), p, "check", Rect::from_center_size(pos2(r.right() - 22.0, y + 11.0), vec2(16.0, 16.0)), 16.0, th.p.accent_ink);
                        }
                        let edge = if th.index == self.base.index { egui::Stroke::new(2.0, t.p.focus) } else if resp.hovered() { egui::Stroke::new(1.0, t.p.line_strong) } else { egui::Stroke::new(1.0, t.p.line) };
                        let pts = w::outline(r, th.c.corner, th.c.chamfer);
                        let mut closed = pts.clone();
                        closed.push(pts[0]);
                        p.add(egui::Shape::line(closed, edge));
                        let resp = if i < 10 { resp.on_hover_text(keys(&format!("Ctrl+{}", (i + 1) % 10)).replace('+', " ")) } else { resp };
                        if resp.clicked() {
                            pick = Some(i);
                        }
                    }
                }
            });
        });
        if let Some(i) = pick {
            self.settings.match_windows = false;
            self.set_theme(ui.ctx(), i);
        }
    }

    // ---------- player bar ----------

    fn player_bar(&mut self, ui: &mut Ui, r: Rect) {
        let t = self.t;
        let p = ui.painter().clone();
        let inner = Rect::from_min_max(pos2(r.left() + 16.0, r.top()), pos2(r.right() - 16.0, r.bottom()));
        let compact = inner.width() < 820.0;
        let gap = if compact { 10.0 } else { 24.0 };
        let unit = (inner.width() - 2.0 * gap) / 4.0;
        let (lw, cw) = if compact { (210.0, inner.width() - 2.0 * gap - 420.0) } else { (unit.max(220.0), (2.0 * unit).max(320.0)) };
        let left = Rect::from_min_size(inner.min, vec2(lw, r.height()));
        let center = Rect::from_min_size(pos2(left.right() + gap, r.top()), vec2(cw, r.height()));
        let right = Rect::from_min_max(pos2(center.right() + gap, r.top()), inner.max);
        let cy = r.center().y;

        let book = self.book_index();
        if let Some(b) = book {
            self.book_bar_left(ui, left, cy, b);
        } else if let Some(cur) = self.current() {
            let (title, artist, album, ai, path) = {
                let trk = &self.lib.tracks[cur];
                (trk.title.clone(), trk.artist.clone(), trk.album.clone(), trk.album_index, trk.path.clone())
            };
            let art = Rect::from_min_size(pos2(left.left(), cy - 20.0), vec2(40.0, 40.0));
            // A new track swaps in: art and title rise into place, the title the theme's way.
            let (k, seed) = self.swap_in(ui.ctx(), "bar", cur);
            let e = motion::ease_out(k);
            let mut ap = p.clone();
            ap.multiply_opacity(e);
            self.paint_art(ui.ctx(), &ap, ai, w::scaled(art, 0.9 + 0.1 * e), theme::RADIUS_XS.min(t.c.corner.max(0.0)));
            let coming = motion::fx_text(&title, (k * 1.6).min(1.0), seed);
            voice::meant(ui.ctx(), &coming, &title, false);
            let title = coming;
            let p = &ap;
            let cy = cy + 6.0 * (1.0 - e);
            let ar = ui.interact(art, ui.scope_id().with("bar-art"), Sense::click());
            w::hover_cursor(ui, &ar);
            if ar.on_hover_text(tr("Go to album")).clicked() {
                self.go(View::Album(ai));
            }
            let tx = art.right() + 12.0;
            let tw = left.right() - tx - 76.0;
            w::put(p, w::line(p, &title, w::font_sb(14.0), t.p.ink, tw), tx, cy - 9.0);
            let sub = if artist.is_empty() { album.to_string() } else { format!("{artist} · {album}") };
            w::put(p, w::line(p, &sub, w::font(12.0), t.p.ink_muted, tw), tx, cy + 10.0);
            let liked = self.liked.contains(&path);
            let lr = Rect::from_center_size(pos2(left.right() - 16.0, cy), vec2(32.0, 32.0));
            if w::icon_button(ui, &mut self.icons, &t, "bar-like", lr, if liked { "heart-filled" } else { "heart" }, 18.0, liked).clicked() {
                self.toggle_like(&path);
            }
            // Lyrics, beside the heart: a dot when the song has some, so they're never a secret.
            self.lyrics_poll(ui.ctx());
            let yr = lr.translate(vec2(-36.0, 0.0));
            let has = self.has_lyrics();
            let key = crate::keys::bindings(&self.settings.keys.app, false).into_iter().find(|b| b.0 == "lyrics").and_then(|b| b.1).map(|c| c.label());
            let tip = match (has, key) {
                (true, Some(k)) => fill("Lyrics ({key})", &[("key", &keys(&k))]),
                (true, None) => tr("Lyrics").to_string(),
                (false, Some(k)) => fill("Lyrics ({key}): none found for this song yet", &[("key", &keys(&k))]),
                (false, None) => tr("Lyrics: none found for this song yet").to_string(),
            };
            let on = self.view == View::Lyrics;
            if w::icon_button(ui, &mut self.icons, &t, "bar-lyrics", yr, "lyrics", 18.0, on).on_hover_text(tip).clicked() {
                self.toggle_lyrics();
            }
            if has && !on {
                ui.painter().circle_filled(pos2(yr.right() - 6.0, yr.top() + 7.0), 3.5, t.p.accent);
            }
        }

        self.transport(ui, pos2(center.center().x, r.top() + 8.0 + 20.0), false);

        let sy = r.bottom() - 8.0 - 10.0;
        if let Some(b) = book {
            self.book_bar_seek(ui, center, sy, b, "bar");
        } else {
            let dur = self.status.duration.unwrap_or(0.0);
            let pos = self.seek_drag.map(|f| f as f64 * dur).unwrap_or(self.status.position);
            // The bar says both, and they change every second.
            voice::silent(&p);
            let tl = w::line(&p, &clock(pos), w::mono(12.0), t.p.ink_faint, 60.0);
            let tlw = tl.size().x.max(34.0);
            w::put_right(&p, tl, center.left() + tlw, sy);
            let tr_ = w::line(&p, &clock(dur), w::mono(12.0), t.p.ink_faint, 60.0);
            w::put(&p, tr_, center.right() - tlw, sy);
            voice::close(&p);
            let seek = Rect::from_min_max(pos2(center.left() + tlw + 12.0, sy - 10.0), pos2(center.right() - tlw - 12.0, sy + 10.0));
            self.seek_bar(ui, seek, pos, dur);
        }

        // Right: format, queue, output mode, volume.
        let volume_width = (right.width() - 72.0).clamp(88.0, 150.0);
        let vol = Rect::from_min_max(pos2(right.right() - volume_width, cy - 16.0), pos2(right.right(), cy + 16.0));
        self.volume(ui, vol);
        let ex = Rect::from_min_size(pos2(vol.left() - 4.0 - 32.0, cy - 16.0), vec2(32.0, 32.0));
        self.output_button(ui, ex);
        let qr = ex.translate(vec2(-36.0, 0.0));
        if let Some(b) = book {
            // Chapters instead of the queue.
            let here = self.view == View::Book(b) || (self.view == View::Shelf);
            if w::icon_button(ui, &mut self.icons, &t, "bar-chapters", qr, "list", 18.0, here).on_hover_text(tr("Chapters")).clicked() {
                if here {
                    self.back();
                } else {
                    self.go(View::Book(b));
                }
            }
            return;
        }
        if w::icon_button(ui, &mut self.icons, &t, "bar-queue", qr, "queue", 18.0, self.view == View::Queue).on_hover_text(tr("Queue")).clicked() {
            if self.view == View::Queue {
                self.back();
            } else {
                self.go(View::Queue);
            }
        }
        if let Some(cur) = self.current() {
            let trk = &self.lib.tracks[cur];
            let detail = trk.detail();
            let g = w::badge(&p, &t, trk.codec, detail.as_deref(), -1000.0, -1000.0, trk.lossless());
            let bx = qr.left() - 8.0 - g.width();
            if bx > right.left() {
                w::badge(&p, &t, trk.codec, detail.as_deref(), bx, cy, trk.lossless());
            }
        }
    }

    /// Shuffle, previous, play, next, repeat around `c`; `big` is the Deck's size.
    pub(crate) fn transport(&mut self, ui: &mut Ui, c: Pos2, big: bool) -> Rect {
        if let Some(b) = self.book_index() {
            return self.book_transport(ui, c, big, b);
        }
        let t = self.t;
        let playing = self.status.state == State::Playing;
        let (play, step, small) = if big { (64.0, 44.0, 36.0) } else { (40.0, 36.0, 32.0) };
        let play_r = Rect::from_center_size(c, vec2(play, play));
        if w::play_button(ui, &mut self.icons, &t, "bar-play", play_r, playing).clicked() {
            self.toggle();
        }
        let prev = Rect::from_center_size(pos2(play_r.left() - 8.0 - step / 2.0, c.y), vec2(step, step));
        let next = Rect::from_center_size(pos2(play_r.right() + 8.0 + step / 2.0, c.y), vec2(step, step));
        let isz = if big { 22.0 } else { 20.0 };
        if big {
            for r in [prev, next] {
                outline_box(ui.painter(), r, &t);
            }
        }
        if w::icon_button(ui, &mut self.icons, &t, "bar-prev", prev, "prev", isz, false).clicked() {
            self.previous_song();
        }
        if w::icon_button(ui, &mut self.icons, &t, "bar-next", next, "next", isz, false).clicked() {
            self.next_song();
        }
        let shuf = Rect::from_center_size(pos2(prev.left() - 8.0 - small / 2.0, c.y), vec2(small, small));
        let rep = Rect::from_center_size(pos2(next.right() + 8.0 + small / 2.0, c.y), vec2(small, small));
        if big {
            for r in [shuf, rep] {
                outline_box(ui.painter(), r, &t);
            }
        }
        if w::icon_button(ui, &mut self.icons, &t, "bar-shuffle", shuf, "shuffle", 18.0, self.shuffle).on_hover_text(tr("Shuffle")).clicked() {
            self.set_shuffle(!self.shuffle);
        }
        let rep_icon = if self.repeat == Repeat::One { "repeat-one" } else { "repeat" };
        let again = w::icon_button(ui, &mut self.icons, &t, "bar-repeat", rep, rep_icon, 18.0, self.repeat != Repeat::Off).on_hover_text(tr("Repeat"));
        voice::also(&again, match self.repeat {
            Repeat::Off => tr("Off"),
            Repeat::All => tr("All songs"),
            Repeat::One => tr("One song||what repeats"),
        });
        if again.clicked() {
            self.repeat = match self.repeat {
                Repeat::Off => Repeat::All,
                Repeat::All => Repeat::One,
                Repeat::One => Repeat::Off,
            };
            self.save_modes();
        }
        Rect::from_min_max(shuf.min, rep.max)
    }

    pub(crate) fn volume(&mut self, ui: &mut Ui, vol: Rect) {
        let t = self.t;
        let v = self.settings.volume;
        let vicon = if v == 0.0 { "mute" } else if v < 0.5 { "volume-low" } else { "volume" };
        let vb = Rect::from_min_size(pos2(vol.left(), vol.center().y - 16.0), vec2(32.0, 32.0));
        if w::icon_button(ui, &mut self.icons, &t, "bar-mute", vb, vicon, 18.0, false).clicked() {
            if v > 0.0 {
                self.unmute = v;
            }
            self.set_volume(if v > 0.0 { 0.0 } else { self.unmute });
            self.save_settings();
        }
        let sr = Rect::from_min_max(pos2(vb.right() + 4.0, vol.top()), vol.max);
        let top = self.max_volume();
        let (resp, nv) = w::slider(ui, &t, "bar-volume", sr, v / top, false);
        let said = voice::Slide { name: tr("Volume"), say: &|v| percent((v * 100.0).round()), value: f64::from(v), range: (0.0, f64::from(top)), step: 0.05, moving: false };
        if let Some(to) = voice::slide(&resp, &said) {
            self.set_volume((to * 100.0).round() as f32 / 100.0);
            self.save_settings();
        }
        if let Some(nv) = nv {
            // Snap to 100% when dragging past it with the boost on, so it's easy to land on.
            let nv = nv * top;
            self.set_volume(if top > 1.0 && (nv - 1.0).abs() < 0.02 { 1.0 } else { nv });
        }
        if top > 1.0 {
            // The boost: a notch at 100%, and the part past it in the theme's peak colour.
            let p = ui.painter();
            let track = Rect::from_center_size(sr.center(), vec2(sr.width(), 4.0));
            let x100 = track.left() + track.width() / top;
            let v = self.settings.volume;
            if v > 1.0 {
                let x = track.left() + track.width() * v / top;
                p.rect_filled(Rect::from_min_max(pos2(x100, track.top()), pos2(x, track.bottom())), 2.0, t.p.viz_peak);
            }
            p.line_segment([pos2(x100, track.top() - 3.0), pos2(x100, track.bottom() + 3.0)], egui::Stroke::new(1.5, t.p.ink_faint));
        }
        // The wheel over the slider: 2% a notch.
        if resp.hovered() {
            let dy: f32 = ui.input(|i| {
                i.raw
                    .events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::MouseWheel { unit, delta, .. } => Some(match unit {
                            egui::MouseWheelUnit::Point => delta.y / 50.0,
                            _ => delta.y,
                        }),
                        _ => None,
                    })
                    .sum()
            });
            if dy != 0.0 {
                let notches = dy.abs().max(1.0).round() * dy.signum();
                self.set_volume(((self.settings.volume * 50.0).round() + notches) / 50.0);
                self.save_settings();
            }
        }
        if resp.drag_stopped() || resp.clicked() {
            self.save_settings();
        }
        // The level above the knob while the slider is in use.
        if resp.hovered() || resp.dragged() {
            let v = self.settings.volume;
            let track = Rect::from_center_size(sr.center(), vec2(sr.width(), 4.0));
            let x = track.left() + track.width() * v / top;
            let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, ui.make_persistent_id("volume-level")));
            let galley = p.layout_no_wrap(format!("{:.0}%", v * 100.0), w::mono(12.0), if v > 1.0 { t.p.viz_peak } else { t.p.ink });
            let size = galley.size() + vec2(14.0, 8.0);
            let bx = (x - size.x / 2.0).clamp(sr.left() - 8.0, ui.ctx().content_rect().right() - size.x - 4.0);
            let r = Rect::from_min_size(pos2(bx, track.top() - 14.0 - size.y), size);
            w::fill(&p, r, &t, t.c.corner_sm, t.p.surface_raised);
            w::edge(&p, r, &t, t.c.corner_sm, egui::Stroke::new(1.0, t.p.line_strong));
            p.galley(r.center() - galley.size() / 2.0, galley, t.p.ink);
        }
    }

    pub(crate) fn output_button(&mut self, ui: &mut Ui, ex: Rect) {
        let t = self.t;
        let exclusive = self.settings.playback.exclusive;
        let er = w::icon_button(ui, &mut self.icons, &t, "bar-exclusive", ex, "headphones", 18.0, exclusive);
        let click = if exclusive { tr("Click for shared mode") } else { tr("Click for exclusive mode") };
        let tip = match &self.output {
            Some(o) => format!(
                "{} · {} · {} Hz · {}\n{click}",
                o.device,
                if o.exclusive { tr("exclusive (bit-perfect)") } else { tr("shared||sound output") },
                o.rate,
                super::prefs::bits(o.bits as u64, o.float),
            ),
            None => click.to_string(),
        };
        if er.on_hover_text(tip).clicked() {
            self.settings.playback.exclusive = !exclusive;
            self.player.set_output(OutputConfig { device: self.player.output().device, exclusive: self.settings.playback.exclusive });
            self.save_settings();
        }
    }

    /// The seek bar: the track's waveform, played part in the accent. Drag or click to seek.
    pub(crate) fn seek_bar(&mut self, ui: &mut Ui, r: Rect, pos: f64, dur: f64) {
        let t = self.t;
        let resp = ui.interact(r, ui.scope_id().with("seek"), Sense::click_and_drag());
        if let Some(to) = seek_slide(&resp, pos, dur) {
            self.player.seek(to);
            self.last_timeline = None;
        }
        w::hover_cursor(ui, &resp);
        let p = ui.painter();
        let k = if dur > 0.0 { (pos / dur).clamp(0.0, 1.0) as f32 } else { 0.0 };
        let split = r.left() + r.width() * k;
        let active = resp.hovered() || resp.dragged();
        match &self.wave.peaks {
            Some(peaks) if dur > 0.0 => {
                let step = 3.0;
                let n = (r.width() / step).floor() as usize;
                for i in 0..n {
                    let x = r.left() + i as f32 * step;
                    let a = (i * peaks.len()) / n.max(1);
                    let b = (((i + 1) * peaks.len()) / n.max(1)).max(a + 1).min(peaks.len());
                    let v = peaks[a..b].iter().fold(0f32, |m, &x| m.max(x));
                    let h = (v * r.height()).max(2.0);
                    let c = if x + 1.0 < split { t.p.accent } else if active { t.p.line_strong } else { alpha(t.p.line_strong, 0.8) };
                    p.rect_filled(Rect::from_center_size(pos2(x + 1.0, r.center().y), vec2(2.0, h)), 1.0, c);
                }
            }
            _ => {
                let track = Rect::from_center_size(r.center(), vec2(r.width(), 4.0));
                p.rect_filled(track, 2.0, t.p.surface_sunken);
                p.rect_stroke(track, 2.0, egui::Stroke::new(1.0, t.p.line), egui::StrokeKind::Inside);
                p.rect_filled(Rect::from_min_max(track.min, pos2(split, track.bottom())), 2.0, t.p.accent);
            }
        }
        if active && dur > 0.0 {
            p.line_segment([pos2(split, r.top() - 2.0), pos2(split, r.bottom() + 2.0)], egui::Stroke::new(2.0, t.p.ink));
            if let Some(hp) = resp.hover_pos() {
                let f = ((hp.x - r.left()) / r.width()).clamp(0.0, 1.0);
                let tip = w::line(p, &clock(f as f64 * dur), w::mono(11.0), t.p.ink, 80.0);
                let trk = Rect::from_center_size(pos2(hp.x, r.top() - 14.0), tip.size() + vec2(12.0, 4.0));
                p.rect_filled(trk, theme::RADIUS_XS, t.p.surface_raised);
                w::put(p, tip, trk.left() + 6.0, trk.center().y);
            }
        }
        if dur > 0.0 {
            let at = resp.interact_pointer_pos().map(|pp| ((pp.x - r.left()) / r.width()).clamp(0.0, 1.0));
            if resp.dragged() {
                self.seek_drag = at;
            }
            if resp.drag_stopped() || resp.clicked() {
                if let Some(f) = at.or(self.seek_drag) {
                    self.player.seek(f as f64 * dur);
                    self.last_timeline = None;
                }
                self.seek_drag = None;
            }
        }
    }
}

/// The place in a song or a chapter as a slider. Where to go, if the arrow keys or a reader moved it.
pub(crate) fn seek_slide(resp: &egui::Response, pos: f64, dur: f64) -> Option<f64> {
    let say = |at: f64| format!("{} / {}", clock(at), clock(dur));
    let said = voice::Slide { name: tr("Position||in a song"), say: &say, value: pos.clamp(0.0, dur.max(0.0)), range: (0.0, dur.max(0.0)), step: 5.0, moving: true };
    voice::slide(resp, &said).filter(|_| dur > 0.0)
}

/// From one sidebar item to the next: closer together when the window is low, so all 11 fit.
fn nav_pitch(side: Rect) -> f32 {
    ((side.height() - 200.0) / 11.0).clamp(28.0, 36.0)
}

/// `.og-deck-transport .og-iconbtn { border: 1px solid var(--line-strong) }`.
fn outline_box(p: &egui::Painter, r: Rect, t: &Theme) {
    w::edge(p, r, t, t.c.corner_sm, egui::Stroke::new(1.0, t.p.line_strong));
}

pub(crate) const THEME_NOTES: [&str; theme::THEME_COUNT] = [
    key("Signal lights after midnight"),
    key("Ink, paper and an indigo LP"),
    key("A phosphor display warming up"),
    key("A sunlit strip of analogue tape"),
    key("Lasers in a concrete hall"),
    key("Coffee and a jazz record"),
    key("Rain below the red signal"),
    key("A drive along the neon coast"),
    key("Snow outside, firelight within"),
    key("A cat asleep above the city"),
    key("A lantern-lit ramen counter"),
    key("Passing lights on the way home"),
    key("Pixel lanterns over the canal"),
    key("A pixel summer in rural Japan"),
    key("Pixel rooftops at 1 AM"),
    key("A pixel station above the rings"),
    key("Foam, sails and a red sun"),
    key("Morning among the camellias"),
];

/// `.og-hero` glass: solid on the left, fading out over the right half.
pub(crate) fn glass_fade(painter: &egui::Painter, src: GlassSource, r: Rect, t: &Theme) {
    // The left corners in the theme's shape: for each x, how far the top and bottom edges sit in.
    let (rad, cut) = (t.c.corner, t.c.chamfer);
    let mut stops: Vec<(f32, f32, f32, f32)> = Vec::new();
    if cut > 0.0 {
        stops.extend([(0.0, 1.0, cut, 0.0), (cut / r.width(), 1.0, 0.0, 0.0)]);
    } else if rad >= 0.5 {
        stops.extend((0..=8).map(|i| {
            let a = (i as f32 / 8.0 * 90.0).to_radians();
            let d = rad * (1.0 - a.sin());
            (rad * (1.0 - a.cos()) / r.width(), 1.0, d, d)
        }));
    } else {
        stops.push((0.0, 1.0, 0.0, 0.0));
    }
    stops.extend([(0.55, 1.0, 0.0, 0.0), (1.0, 0.0, 0.0, 0.0)]);
    let strip = |tex: Option<(egui::TextureId, egui::Vec2)>, color: egui::Color32| {
        let mut m = match tex {
            Some((id, _)) => egui::Mesh::with_texture(id),
            None => egui::Mesh::default(),
        };
        for (i, (f, a, top, bottom)) in stops.iter().enumerate() {
            let x = r.left() + r.width() * f;
            let c = color.gamma_multiply(*a);
            for y in [r.top() + top, r.bottom() - bottom] {
                let uv = match tex {
                    Some((_, size)) => pos2((x - src.window.left()) / size.x, (y - src.window.top()) / size.y),
                    None => egui::epaint::WHITE_UV,
                };
                m.vertices.push(egui::epaint::Vertex { pos: pos2(x, y), uv, color: c });
            }
            if i > 0 {
                let b = (i as u32 - 1) * 2;
                m.add_triangle(b, b + 1, b + 2);
                m.add_triangle(b + 1, b + 3, b + 2);
            }
        }
        painter.add(egui::Shape::mesh(m));
    };
    if src.tex.is_some() {
        strip(src.tex, egui::Color32::WHITE);
    }
    strip(None, t.glass_fill());
}
