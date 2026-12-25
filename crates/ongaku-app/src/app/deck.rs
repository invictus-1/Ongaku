//! The Deck layout (`.og-deck`): art and now-playing on the left, the playlist with album groups
//! in the middle, playlist tabs on the right, a full-width visualizer strip, then big transport
//! buttons and the waveform seek bar. The scene's horizon sits above the strip.

use ongaku_voice as voice;
use ongaku_words::{count, fill, tr};
use std::sync::Arc;

use egui::accesskit::Role;
use egui::{Pos2, Rect, Sense, Ui, pos2, vec2};

use super::lists::{Columns, Row, Source};
use super::{App, Tab};
use crate::library::{clock, minutes};
use crate::motion;
use crate::theme::{SPACE_2, SPACE_3, SPACE_4, Theme, alpha};
use crate::ui::{self as w, GlassSource};

const NOW_W: f32 = 300.0;
const TABS_W: f32 = 200.0;
const STRIP_H: f32 = 72.0;
const TRANSPORT_H: f32 = 80.0;
const ART: f32 = 252.0;

impl App {
    pub(crate) fn deck(&mut self, ui: &mut Ui, win: Rect, src: GlassSource) -> Pos2 {
        let inner = win.shrink(SPACE_4);
        let transport = Rect::from_min_max(pos2(inner.left(), inner.bottom() - TRANSPORT_H), inner.max);
        let strip_h = if self.settings.look.strip { STRIP_H + SPACE_4 } else { 0.0 };
        let strip = Rect::from_min_max(pos2(inner.left(), transport.top() - strip_h), pos2(inner.right(), transport.top() - SPACE_4));
        let top = Rect::from_min_max(inner.min, pos2(inner.right(), transport.top() - strip_h - SPACE_4));
        // A narrow window takes from the sides before the list.
        let k = ((inner.width() - 928.0) / 252.0).clamp(0.0, 1.0);
        let now = Rect::from_min_size(top.min, vec2(NOW_W - 70.0 * (1.0 - k), top.height()));
        let tabs = Rect::from_min_max(pos2(top.right() - TABS_W + 50.0 * (1.0 - k), top.top()), top.max);
        let list = Rect::from_min_max(pos2(now.right() + SPACE_4, top.top()), pos2(tabs.left() - SPACE_4, top.bottom()));

        let p = ui.painter().clone();
        voice::open(&p, Role::Region, if self.book.is_some() { tr("Now reading") } else { tr("Now playing") });
        self.deck_now(ui, now, src);
        voice::close(&p);
        voice::open(&p, Role::Main, "");
        self.deck_list(ui, list, src);
        voice::close(&p);
        voice::open(&p, Role::TabList, tr("Playlists"));
        self.deck_tabs(ui, tabs, src);
        voice::close(&p);
        let t = self.t;
        if self.settings.look.strip {
            // A soft dark (or light) band, so the bars show over busy pictures.
            let band = Rect::from_min_max(pos2(win.left(), strip.top() - SPACE_4), pos2(win.right(), strip.bottom() + SPACE_4));
            let c = alpha(t.p.bg, 0.6);
            crate::scene::vgradient(ui.painter(), band, &[(0.0, alpha(t.p.bg, 0.0)), (0.4, c), (0.85, c), (1.0, alpha(t.p.bg, 0.0))]);
            self.strip.paint(ui.painter(), strip, &t);
        }
        self.deck_transport(ui, transport, src);
        pos2(list.center().x, strip.top() - 24.0)
    }

    /// `.og-deck-now`: the logo, the art, the title in the theme's face, artist, album, format, volume.
    fn deck_now(&mut self, ui: &mut Ui, r: Rect, src: GlassSource) {
        let t = self.t;
        let pad = SPACE_3;
        let side = ART.min(r.width() - 2.0 * pad);
        let height = pad + 28.0 + SPACE_3 + side + SPACE_3 + 28.0 + SPACE_3 + 3.0 * 24.0 + SPACE_3 + 32.0 + pad;
        // The art gives way in a low window; the volume stays inside the panel.
        let side = (side - (height - r.height()).max(0.0)).max(64.0);
        let panel = Rect::from_min_size(r.min, vec2(r.width(), height.min(r.height())));
        w::glass(ui.painter(), src, panel, &t, t.c.corner, false);
        let p = ui.painter().clone();
        let x = panel.left() + pad;
        let mut y = panel.top() + pad;
        let logo = self.art.logo(ui.ctx(), &t, &super::logo_svg(&t));
        w::image(&p, logo, Rect::from_min_size(pos2(x, y + 2.0), vec2(24.0, 24.0)), 0.0);
        let word = w::display(&p, &t, "Ongaku", 20.0, x + 32.0, y, 140.0, t.p.ink);
        w::put(&p, w::line(&p, "音楽", w::font(12.0), t.p.ink_muted, 60.0), word.right() + 8.0, word.center().y + 2.0);
        y += 28.0 + SPACE_3;
        let art = Rect::from_min_size(pos2(x, y), vec2(side, side));
        let cur = self.current();
        let book = self.book_index();
        match cur {
            _ if book.is_some() => {
                let b = book.unwrap_or(0);
                self.paint_book_art(ui.ctx(), &p, b, art, t.c.corner);
                let resp = ui.interact(art, ui.scope_id().with("deck-art"), Sense::click());
                w::hover_cursor(ui, &resp);
                if resp.on_hover_text(tr("Go to the book")).clicked() {
                    self.settings.deck = false;
                    self.go(super::View::Book(b));
                    self.save_settings();
                }
            }
            Some(c) => {
                let a = self.lib.tracks[c].album_index;
                let e = motion::ease_out(self.swap_in(ui.ctx(), "deck-art", c).0);
                let mut ap = p.clone();
                ap.multiply_opacity(e);
                self.paint_art(ui.ctx(), &ap, a, w::scaled(art, 0.94 + 0.06 * e), t.c.corner);
                let resp = ui.interact(art, ui.scope_id().with("deck-art"), Sense::click());
                w::hover_cursor(ui, &resp);
                if resp.on_hover_text(tr("Go to album")).clicked() {
                    self.settings.deck = false;
                    self.go(super::View::Album(a));
                    self.save_settings();
                }
            }
            None => {
                if let Some(tex) = self.art.placeholder("Ongaku", &t) {
                    w::image(&p, tex, art, t.c.corner);
                }
            }
        }
        y = art.bottom() + SPACE_3;
        let width = panel.width() - 2.0 * pad;
        let (title, artist, album, codec, detail, lossless) = match cur {
            _ if book.is_some() => {
                let _unplaced = ongaku_problems::unplaced();
                let bk = &self.lib.books[book.unwrap_or(0)];
                let c = bk.chapter_at(self.book_pos());
                (bk.title.to_string(), bk.author.to_string(), format!("{} {}", fill("Ch. {n}", &[("n", &(c + 1))]), bk.chapters[c].title), "", None, false)
            }
            Some(c) => {
                let trk = &self.lib.tracks[c];
                (trk.title.to_string(), trk.artist.to_string(), trk.album.to_string(), trk.codec, trk.detail(), trk.lossless())
            }
            None => (tr("Nothing playing").into(), String::new(), String::new(), "", None, false),
        };
        // The title swaps in with the theme's face, in accent ink.
        let (k, seed) = self.swap_in(ui.ctx(), "deck-title", cur.unwrap_or(usize::MAX));
        let shown = motion::fx_text(&title, (k * 1.6).min(1.0), seed);
        voice::meant(ui.ctx(), &shown, &title, false);
        let mut tp = p.clone();
        tp.multiply_opacity(motion::ease_out(k));
        let trk = w::display(&tp, &t, &shown, 22.0, x, y + 6.0 * (1.0 - motion::ease_out(k)), width, t.p.accent_ink);
        let trk = Rect::from_min_size(pos2(trk.left(), y), trk.size());
        y = trk.bottom() + SPACE_3;
        let second = if book.is_some() { "book" } else { "disc" };
        for (icon, text) in [("mic", artist.as_str()), (second, album.as_str())] {
            if !text.is_empty() {
                self.icons.paint(ui.ctx(), &p, icon, Rect::from_center_size(pos2(x + 8.0, y + 10.0), vec2(16.0, 16.0)), 16.0, t.p.ink_muted);
                w::put(&p, w::line(&p, text, w::font(14.0), t.p.ink_muted, width - 28.0), x + 24.0, y + 10.0);
            }
            y += 24.0;
        }
        if !codec.is_empty() {
            let b = w::badge(&p, &t, codec, detail.as_deref(), x, y + 10.0, lossless);
            let ch = self.status.format.map(|f| f.channels).unwrap_or(2);
            let label = match ch {
                1 => tr("Mono").to_string(),
                2 => tr("Stereo").to_string(),
                n => count("{n} channels", n as u64, &[]),
            };
            w::put(&p, w::line(&p, &label, w::font(14.0), t.p.ink_muted, 120.0), b.right() + SPACE_2, y + 10.0);
        }
        y += 24.0 + SPACE_3;
        self.volume(ui, Rect::from_min_size(pos2(x, y), vec2(width, 32.0)));
    }

    /// The tab's tracks: the queue, every song (grouped by album), liked songs or a playlist,
    /// narrowed by the quick search.
    fn deck_rows(&mut self) -> (Arc<Vec<Row>>, Source, String) {
        let filter = self.deck_filter.trim().to_string();
        // Smart playlists pick again when plays or rules change, which `rev` doesn't follow.
        let key = format!("deck:{:?}:{filter}:{}", self.tab, self.smart_gen);
        let source = match self.tab {
            Tab::Queue => Source::Queue,
            Tab::Songs | Tab::Lyrics => Source::Library,
            Tab::Liked => Source::Liked,
            Tab::Playlist(id) if self.is_smart(id) => Source::Library,
            Tab::Playlist(id) => Source::Playlist(id),
        };
        let tab = self.tab;
        let rows = self.rows_for(&key, move |s| {
            let keep: Option<std::collections::HashSet<usize>> = (!filter.is_empty()).then(|| s.lib.index.search(&filter).songs.into_iter().collect());
            let pass = |i: &usize| keep.as_ref().is_none_or(|k| k.contains(i));
            if tab == Tab::Songs {
                // Album groups: a heading row before each album's songs.
                let mut out = Vec::with_capacity(s.lib.tracks.len() + s.lib.albums.len());
                for (ai, al) in s.lib.albums.iter().enumerate() {
                    let mut first = true;
                    for &ti in al.tracks.iter().filter(|i| pass(i)) {
                        if first {
                            out.push(Row::Album(ai));
                            first = false;
                        }
                        out.push(Row::Track(ti));
                    }
                }
                out
            } else {
                let base = match tab {
                    Tab::Queue => s.queue.clone(),
                    Tab::Liked => s.liked_tracks(),
                    Tab::Playlist(id) => s.playlist_tracks(id),
                    Tab::Songs | Tab::Lyrics => Vec::new(),
                };
                base.iter().filter(|i| pass(i)).map(|&i| Row::Track(i)).collect()
            }
        });
        // A narrowed list no longer lines up with the queue or the playlist's order.
        let source = match source {
            s if self.deck_filter.trim().is_empty() => s,
            Source::Queue => Source::QueuePart,
            _ => Source::Library,
        };
        (rows, source, key)
    }

    /// `.og-deck-list`: quick search and the count, then the list. Solid, not glass.
    fn deck_list(&mut self, ui: &mut Ui, r: Rect, src: GlassSource) {
        let t = self.t;
        let p = ui.painter().clone();
        let pts = w::outline(r, t.c.corner, t.c.chamfer);
        p.add(egui::Shape::convex_polygon(pts.clone(), t.p.surface, egui::Stroke::NONE));
        let mut closed = pts;
        closed.push(closed[0]);
        p.add(egui::Shape::line(closed, egui::Stroke::new(1.0, t.p.line)));
        let inner = r.shrink(SPACE_3);
        if self.tab == Tab::Queue
            && let Some(b) = self.book_index()
        {
            let pos = self.book_pos();
            let _unplaced = ongaku_problems::unplaced();
            let (n, dur) = (self.lib.books[b].chapters.len(), self.lib.books[b].duration);
            w::overline(&p, &t, tr("Chapters"), inner.left() + 4.0, inner.top() + 18.0);
            let total = format!("{} · {}", count("{n} chapters", n as u64, &[]), clock(dur));
            w::put_right(&p, w::line(&p, &total, w::mono(12.0), t.p.ink_faint, 240.0), inner.right(), inner.top() + 18.0);
            let body = Rect::from_min_max(pos2(inner.left(), inner.top() + 36.0 + SPACE_2), inner.max);
            if let Some(s) = self.chapter_list(ui, body, b, pos, "deck") {
                self.book_seek(b, s, true);
            }
            return;
        }
        if self.tab == Tab::Lyrics {
            return self.deck_lyrics(ui, inner);
        }
        if self.lib.tracks.is_empty() {
            if self.loaded || self.scanning.is_some() {
                self.empty_state_deck(ui, inner);
            }
            return;
        }
        let (rows, source, _key) = self.deck_rows();
        let fr = Rect::from_min_size(inner.min, vec2((inner.width() * 0.5).clamp(200.0, 360.0), 36.0));
        self.filter_field(ui, fr);
        let tracks: Vec<usize> = rows.iter().filter_map(|r| if let Row::Track(t) = r { Some(*t) } else { None }).collect();
        let dur: f64 = tracks.iter().map(|&i| self.lib.tracks[i].duration).sum();
        let total = format!("{} · {}", count("{n} songs", tracks.len() as u64, &[]), clock(dur));
        w::put_right(&p, w::line(&p, &total, w::mono(12.0), t.p.ink_faint, 240.0), inner.right(), fr.center().y);
        let body = Rect::from_min_max(pos2(inner.left(), fr.bottom() + SPACE_2), inner.max);
        if rows.is_empty() {
            let msg = match (self.tab, self.deck_filter.is_empty()) {
                (_, false) => tr("Nothing here matches."),
                (Tab::Queue, _) => tr("Nothing queued. Double-click a song in All songs to start."),
                (Tab::Liked, _) => tr("Press the heart beside a song to keep it here."),
                (Tab::Playlist(id), _) if self.is_smart(id) => tr("No songs match these rules yet."),
                _ => tr("Right-click any song and choose Add to playlist."),
            };
            w::put(&p, w::line(&p, msg, w::font(14.0), t.p.ink_muted, body.width()), body.left() + 12.0, body.top() + 28.0);
            return;
        }
        let id = format!("deck-{:?}", self.tab);
        let _ = src;
        self.track_panel(ui, body, None, &id, rows, source, Columns::DECK);
    }

    fn filter_field(&mut self, ui: &mut Ui, sr: Rect) {
        let t = self.t;
        let p = ui.painter().clone();
        let id = egui::Id::unique("deck-filter");
        let focused = ui.memory(|m| m.has_focus(id));
        p.rect_filled(sr, t.c.corner_sm, t.p.surface_sunken);
        p.rect_stroke(sr.shrink(0.5), t.c.corner_sm, egui::Stroke::new(if focused { 2.0 } else { 1.0 }, if focused { t.p.focus } else { t.p.line_strong }), egui::StrokeKind::Middle);
        self.icons.paint(ui.ctx(), &p, "search", Rect::from_center_size(pos2(sr.left() + 20.0, sr.center().y), vec2(16.0, 16.0)), 16.0, t.p.ink_faint);
        let edit = egui::TextEdit::singleline(&mut self.deck_filter)
            .id(id)
            .hint_text(egui::RichText::new(tr("Quick search")).color(t.p.ink_faint))
            .frame(egui::Frame::NONE)
            .font(w::font(14.0))
            .text_color(t.p.ink);
        let er = Rect::from_min_max(pos2(sr.left() + 34.0, sr.top() + 8.0), pos2(sr.right() - 36.0, sr.bottom() - 8.0));
        ui.put(er, edit);
        if !self.deck_filter.is_empty() {
            let cr = Rect::from_center_size(pos2(sr.right() - 18.0, sr.center().y), vec2(28.0, 28.0));
            if w::icon_button(ui, &mut self.icons, &t, "deck-filter-clear", cr, "close", 14.0, false).clicked() {
                self.deck_filter.clear();
            }
        }
    }

    fn empty_state_deck(&mut self, ui: &mut Ui, inner: Rect) {
        let t = self.t;
        let p = ui.painter().clone();
        let x = inner.left() + 24.0;
        let y = inner.top() + 24.0;
        if let Some((done, total)) = self.scanning {
            w::display(&p, &t, tr("Reading your music"), 30.0, x, y, inner.width() - 48.0, t.p.ink);
            let msg = if total > 0 { count("{done} of {n} files", total as u64, &[("done", &ongaku_words::number(done as u64))]) } else { tr("Looking for files…").into() };
            w::put(&p, w::line(&p, &msg, w::font(14.0), t.p.ink_muted, 380.0), x, y + 64.0);
            return;
        }
        w::display(&p, &t, tr("Add your music"), 30.0, x, y, inner.width() - 48.0, t.p.ink);
        w::put(&p, w::line(&p, tr("Choose a folder, or drop one on this window."), w::font(14.0), t.p.ink_muted, 400.0), x, y + 64.0);
        let (resp, _) = w::button(ui, &mut self.icons, &t, "deck-empty-add", pos2(x, y + 92.0), tr("Choose folder"), Some("folder"), true);
        if resp.clicked()
            && let Some(dir) = rfd::FileDialog::new().set_title(tr("Add a music folder")).pick_folder()
        {
            self.add_folders(ui.ctx(), vec![dir]);
        }
    }

    /// `.og-deck-tabs`: the queue, all songs, liked songs and every playlist.
    fn deck_tabs(&mut self, ui: &mut Ui, r: Rect, src: GlassSource) {
        let t = self.t;
        let first = if self.book.is_some() { tr("Now reading") } else { tr("Now playing") };
        let mut tabs: Vec<(Tab, String)> = vec![(Tab::Queue, first.into()), (Tab::Lyrics, tr("Lyrics").into()), (Tab::Songs, tr("All songs").into()), (Tab::Liked, tr("Liked songs").into())];
        tabs.extend(self.playlists.iter().map(|p| (Tab::Playlist(p.id), p.name.clone())));
        let step = 36.0 + SPACE_2;
        let list = Rect::from_min_size(r.min, vec2(r.width(), (tabs.len() as f32 * step).min(r.height() - 44.0)));
        let mut pick = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
            egui::ScrollArea::vertical().id_salt("deck-tabs").auto_shrink(false).show(ui, |ui| {
                let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), tabs.len() as f32 * step), Sense::hover());
                let mut y = area.top();
                for (tab, name) in &tabs {
                    let br = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), 36.0));
                    let resp = ui.interact(br, ui.scope_id().with(("deck-tab", format!("{tab:?}"))), Sense::click());
                    voice::tab(&resp, self.tab == *tab);
                    w::hover_cursor(ui, &resp);
                    tab_button(ui.painter(), src, br, &t, name, self.tab == *tab, resp.hovered());
                    if resp.clicked() {
                        pick = Some(*tab);
                    }
                    y += step;
                }
            });
        });
        // New playlist, under the tabs.
        let nr = Rect::from_min_size(pos2(r.left(), list.bottom()), vec2(r.width(), 36.0));
        let resp = ui.interact(nr, ui.scope_id().with("deck-new"), Sense::click());
        w::hover_cursor(ui, &resp);
        let p = ui.painter();
        // On glass like the tabs, or the scene would run through its words.
        w::glass(p, src, nr, &t, t.c.corner_sm, false);
        if resp.hovered() {
            w::fill(p, nr, &t, t.c.corner_sm, alpha(t.p.ink, 0.06));
        }
        self.icons.paint(ui.ctx(), p, "plus", Rect::from_center_size(pos2(nr.left() + 18.0, nr.center().y), vec2(16.0, 16.0)), 16.0, t.p.ink_muted);
        w::put(p, w::line(p, tr("New playlist"), w::font(14.0), t.p.ink_muted, nr.width() - 40.0), nr.left() + 36.0, nr.center().y);
        if resp.clicked() {
            let id = self.new_playlist(&[]);
            pick = Some(Tab::Playlist(id));
        }
        if let Some(tab) = pick {
            self.tab = tab;
            self.deck_filter.clear();
        }
    }

    /// `.og-deck-transport`: shuffle, repeat, previous, play, next, the waveform, then output and
    /// the theme menu.
    fn deck_transport(&mut self, ui: &mut Ui, r: Rect, src: GlassSource) {
        let t = self.t;
        w::glass(ui.painter(), src, r, &t, t.c.corner, false);
        let cy = r.center().y;
        let x0 = r.left() + SPACE_3;
        // Shuffle and repeat, then the big three: laid out as `transport` does, from the left.
        let span = 36.0 + 8.0 + 44.0 + 8.0 + 64.0 + 8.0 + 44.0 + 8.0 + 36.0;
        let used = self.transport(ui, pos2(x0 + span / 2.0, cy), true);
        let right_w = 2.0 * 36.0 + SPACE_2;
        let menu = Rect::from_min_size(pos2(r.right() - SPACE_3 - 36.0, cy - 18.0), vec2(36.0, 36.0));
        let out = menu.translate(vec2(-36.0 - SPACE_2, 0.0));
        let wave = Rect::from_min_max(pos2(used.right() + SPACE_4, cy - 22.0), pos2(r.right() - SPACE_3 - right_w - SPACE_4, cy + 22.0));
        if let Some(b) = self.book_index() {
            self.book_bar_seek(ui, wave, cy, b, "deck");
        } else {
            let dur = self.status.duration.unwrap_or(0.0);
            let pos = self.seek_drag.map(|f| f as f64 * dur).unwrap_or(self.status.position);
            let p = ui.painter().clone();
            voice::silent(&p);
            let tl = w::line(&p, &clock(pos), w::mono(12.0), t.p.ink_faint, 60.0);
            let tw = tl.size().x.max(34.0);
            w::put(&p, tl, wave.left(), cy);
            w::put_right(&p, w::line(&p, &clock(dur), w::mono(12.0), t.p.ink_faint, 60.0), wave.right(), cy);
            voice::close(&p);
            let seek = Rect::from_min_max(pos2(wave.left() + tw + 12.0, wave.top()), pos2(wave.right() - tw - 12.0, wave.bottom()));
            if seek.width() > 60.0 {
                self.seek_bar(ui, seek, pos, dur);
            }
        }
        self.output_button(ui, out);
        let resp = w::icon_button(ui, &mut self.icons, &t, "deck-themes", menu, "palette", 18.0, false).on_hover_text(tr("Themes and layout"));
        let mut pick: Option<usize> = None;
        let mut modern = false;
        let mut settings = false;
        egui::Popup::menu(&resp).show(|ui| {
            ui.set_min_width(200.0);
            // The list scrolls when the window is too low for it.
            let room = (ui.ctx().content_rect().height() - 260.0).max(160.0);
            egui::ScrollArea::vertical().max_height(room).show(ui, |ui| {
                for (heading, range) in crate::theme::sections(self.themes.len()) {
                    if !heading.is_empty() {
                        ui.separator();
                        ui.label(egui::RichText::new(tr(heading)).font(w::font_sb(11.0)).color(t.p.ink_muted));
                    }
                    for th in &self.themes[range] {
                        let label = if th.index == self.base.index { format!("✓  {}", th.name) } else { format!("    {}", th.name) };
                        if ui.button(label).clicked() {
                            pick = Some(th.index);
                        }
                    }
                }
            });
            ui.separator();
            if ui.button(tr("Modern layout")).clicked() {
                modern = true;
            }
            if ui.button(tr("Settings…")).clicked() {
                settings = true;
            }
        });
        if let Some(i) = pick {
            self.settings.match_windows = false;
            self.set_theme(ui.ctx(), i);
        }
        if modern {
            self.settings.deck = false;
            self.save_settings();
        }
        if settings {
            self.open_settings();
            self.save_settings();
        }
        let _ = minutes;
    }
}

/// `.og-deck-tab`: glass, the current one filled with `viz-mid` and the theme's glow.
fn tab_button(p: &egui::Painter, src: GlassSource, r: Rect, t: &Theme, label: &str, current: bool, hovered: bool) {
    if current {
        if let Some(g) = t.c.glow {
            w::fill(p, r.expand(3.0), t, t.c.corner_sm + 3.0, alpha(g, 0.3));
        }
        w::fill(p, r, t, t.c.corner_sm, t.p.viz_mid);
    } else {
        w::glass(p, src, r, t, t.c.corner_sm, false);
        if hovered {
            w::fill(p, r, t, t.c.corner_sm, t.p.surface_raised);
        }
        w::edge(p, r, t, t.c.corner_sm, egui::Stroke::new(1.0, t.p.line_strong));
    }
    let on = |c: &egui::Color32| crate::theme::contrast(*c, t.p.viz_mid);
    let c = if !current {
        t.p.ink
    } else if on(&t.p.bg) >= 4.5 {
        t.p.bg
    } else {
        [t.p.bg, t.p.ink, egui::Color32::WHITE, egui::Color32::BLACK].into_iter().max_by(|a, b| on(a).total_cmp(&on(b))).unwrap_or(t.p.bg)
    };
    w::put(p, w::line(p, label, w::font_sb(14.0), c, r.width() - 24.0), r.left() + SPACE_3, r.center().y);
}
