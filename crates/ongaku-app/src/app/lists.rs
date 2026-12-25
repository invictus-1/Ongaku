//! The one list every view uses (`.og-tracks`): fixed rows, virtualized, with album and folder
//! rows mixed in where a view wants them, keyboard selection, the row menu and, in playlists,
//! drag to reorder.

use ongaku_voice as voice;
use ongaku_words::{count, key, tr};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use egui::{Rect, Sense, Ui, UiBuilder, pos2, vec2};
use ongaku_engine::State;

use super::{App, View};
use crate::library::{clock};
use crate::theme::{ROW_H, ROW_H_COMPACT, alpha};
use crate::ui::{self as w, GlassSource};

static COMPACT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Shorter rows (Settings › Appearance › Density).
pub(crate) fn set_compact(on: bool) {
    COMPACT.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The height of a list row.
pub(crate) fn row_h() -> f32 {
    if COMPACT.load(std::sync::atomic::Ordering::Relaxed) { ROW_H_COMPACT } else { ROW_H }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Row {
    Track(usize),
    /// A group heading: the album the following tracks come from.
    Album(usize),
    Folder(usize),
    Artist(usize),
    /// A playlist; -1 is Liked songs.
    Playlist(i64),
}

/// Where a list's tracks come from, which decides what playing and removing mean.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Source {
    /// Any library list: playing a row plays the list from there.
    Library,
    /// The queue itself: playing a row jumps to it.
    Queue,
    /// The queue narrowed by a search.
    QueuePart,
    Playlist(i64),
    Liked,
}

#[derive(Clone, Copy)]
pub(crate) struct Columns {
    pub num: f32,
    pub album: bool,
    pub time: f32,
}

impl Columns {
    pub const MODERN: Columns = Columns { num: 40.0, album: true, time: 56.0 };
    pub const NO_ALBUM: Columns = Columns { num: 40.0, album: false, time: 56.0 };
    /// `.og-deck-list`: 32 | 3fr | 2fr | 72 | 48 | 32, the album column hidden.
    pub const DECK: Columns = Columns { num: 32.0, album: false, time: 48.0 };
}

#[derive(Default)]
pub(crate) struct ListState {
    pub sel: Option<usize>,
    /// Rows shown last frame, and the height they were shown in.
    range: (usize, usize),
    height: f32,
    scroll_to: Option<f32>,
}

#[derive(Default)]
pub(crate) struct Lists {
    pub states: HashMap<String, ListState>,
    /// The list the keyboard moves in: the one drawn last in the main view.
    pub active: Option<(String, Arc<Vec<Row>>, Source)>,
}

impl ListState {
    /// Rows in a page, for Page Up and Page Down.
    pub fn page(&self) -> isize {
        ((self.height / row_h()).floor() as isize - 1).max(1)
    }
}

impl Lists {
    pub fn state(&mut self, id: &str) -> &mut ListState {
        self.states.entry(id.to_string()).or_default()
    }

    /// Moves the selection by `delta` rows (clamped) and scrolls it into view.
    pub fn step(&mut self, delta: isize) -> Option<(Row, Source)> {
        let (id, rows, source) = self.active.as_ref()?;
        if rows.is_empty() {
            return None;
        }
        let n = rows.len();
        let st = self.states.entry(id.clone()).or_default();
        let cur = st.sel.map_or(if delta > 0 { -1 } else { n as isize }, |s| s as isize);
        let next = (cur + delta).clamp(0, n as isize - 1) as usize;
        st.sel = Some(next);
        let (first, last) = st.range;
        let visible = ((st.height / row_h()).floor() as usize).max(1);
        if next < first + 1 || next + 1 >= last {
            let top = if next < first + 1 { next } else { (next + 1).saturating_sub(visible) };
            st.scroll_to = Some(top as f32 * row_h());
        }
        Some((rows[next], *source))
    }

    pub fn selected(&self) -> Option<(usize, Row, Source)> {
        let (id, rows, source) = self.active.as_ref()?;
        let s = self.states.get(id)?.sel?;
        Some((s, *rows.get(s)?, *source))
    }
}

/// What a click or the menu asked for; applied after the list is drawn.
pub(crate) enum Act {
    Play(usize),
    Select(usize),
    Like(PathBuf),
    OpenFolder(usize),
    PlayAlbum(usize),
    PlayNext(Vec<usize>),
    AddToQueue(Vec<usize>),
    AddToPlaylist(i64, Vec<usize>),
    NewPlaylist(Vec<usize>),
    Go(View),
    GoArtist(crate::library::Text),
    Reveal(PathBuf),
    Remove(usize),
    Move(usize, usize),
}

impl App {
    /// The panel for `n` rows under `head`: it ends with the last row, so the scene has the rest
    /// of the window, or fills `r` when the list is longer.
    pub(crate) fn hug(r: Rect, n: usize, head: f32) -> Rect {
        let h = 2.0 * crate::theme::SPACE_3 + head + n as f32 * row_h();
        Rect::from_min_size(r.min, vec2(r.width(), h.min(r.height())))
    }

    /// The list in a glass panel with its column header.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn track_panel(&mut self, ui: &mut Ui, r: Rect, src: Option<GlassSource>, id: &str, rows: Arc<Vec<Row>>, source: Source, cols: Columns) {
        let t = self.t;
        // Column headings only mean something over songs.
        let headed = rows.iter().any(|r| matches!(r, Row::Track(_)));
        let mut r = r;
        if let Some(src) = src {
            r = Self::hug(r, rows.len(), if headed { 36.0 } else { 0.0 });
            w::glass(ui.painter(), src, r, &t, t.c.corner, false);
        }
        let inner = r.shrink(crate::theme::SPACE_3);
        let xs = column_xs(inner, cols);
        let p = ui.painter().clone();
        if !headed {
            self.rows(ui, inner, id, rows, source, cols);
            return;
        }
        let head = Rect::from_min_size(inner.min, vec2(inner.width(), 32.0));
        let labels = ["#", tr("Title||of a song"), tr("Artist"), tr("Album"), tr("Format"), tr("Time||how long a song is"), ""];
        // In Songs, a heading sorts by its column; a second click turns the order around.
        use crate::settings::SongSort;
        let sorts = [None, Some(SongSort::Title), Some(SongSort::Artist), Some(SongSort::Album), None, Some(SongSort::Length), None];
        for (i, label) in labels.iter().enumerate() {
            let (x, wd) = xs[i];
            if wd <= 0.0 || label.is_empty() {
                continue;
            }
            let mut color = t.p.ink_faint;
            if id == "songs"
                && let Some(s) = sorts[i]
            {
                let cell = Rect::from_min_size(pos2(x - 4.0, head.top()), vec2(wd + 8.0, head.height()));
                let resp = ui.interact(cell, ui.scope_id().with(("sort-head", i)), Sense::click());
                w::hover_cursor(ui, &resp);
                let on = self.settings.sort.songs == s;
                voice::name(&resp, label);
                voice::pressed(&resp, on);
                if on || resp.hovered() {
                    color = if on { t.p.ink } else { t.p.ink_muted };
                }
                if resp.clicked() {
                    self.settings.sort.songs_reversed = on && !self.settings.sort.songs_reversed;
                    self.settings.sort.songs = s;
                    self.save_settings();
                }
            }
            let big = label.to_uppercase();
            voice::meant(ui.ctx(), &big, label, false);
            let g = w::spaced(&p, &big, w::font_sb(11.0), color, 0.88, wd);
            if i == 5 {
                w::put_right(&p, g, x + wd, head.center().y);
            } else if i == 0 {
                w::put(&p, g, x + 8.0, head.center().y);
            } else {
                w::put(&p, g, x, head.center().y);
            }
        }
        p.line_segment([pos2(head.left(), head.bottom() - 0.5), pos2(head.right(), head.bottom() - 0.5)], egui::Stroke::new(1.0, t.p.line));
        let body = Rect::from_min_max(pos2(inner.left(), head.bottom() + 4.0), inner.max);
        self.rows(ui, body, id, rows, source, cols);
    }

    /// The rows alone, virtualized inside `body`.
    pub(crate) fn rows(&mut self, ui: &mut Ui, body: Rect, id: &str, rows: Arc<Vec<Row>>, source: Source, cols: Columns) {
        let t = self.t;
        let xs = column_xs(Rect::from_min_max(pos2(body.left(), body.top()), pos2(body.right(), body.bottom())), cols);
        let playing = self.status.state == State::Playing;
        let current = self.current();
        let qpos = self.qpos;
        let time = self.time;
        let reorder = matches!(source, Source::Playlist(_));
        let mut acts: Vec<Act> = Vec::new();
        let (sel, scroll_to) = {
            let st = self.lists.state(id);
            (st.sel, st.scroll_to.take())
        };
        let playlists: Vec<(i64, String)> = self.playlists.iter().filter(|p| p.rules.is_none()).map(|p| (p.id, p.name.clone())).collect();
        let drag_id = egui::Id::unique(("row-drag", id));
        let dragging: Option<usize> = ui.ctx().data(|d| d.get_temp(drag_id));
        let mut drop_at: Option<usize> = None;
        let mut range = (0, 0);
        let marks = ui.painter().clone();
        voice::list(&marks, tr(list_name(&rows)), rows.len(), false);
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut area = egui::ScrollArea::vertical().id_salt(("rows", id)).auto_shrink(false);
            if let Some(off) = scroll_to {
                area = area.vertical_scroll_offset(off);
            }
            area.show_rows(ui, row_h(), rows.len(), |ui, vis| {
                range = (vis.start, vis.end);
                let (first, opacity) = (vis.start, ui.opacity());
                // Headings so far, for the numbers.
                let mut heads = rows[..vis.start].iter().filter(|r| !matches!(r, Row::Track(_))).count();
                for row in vis {
                    heads += usize::from(!matches!(rows[row], Row::Track(_)));
                    let (rr, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h()), if reorder { Sense::click_and_drag() } else { Sense::click() });
                    // Rows arrive one after another with the page; hover highlights fade.
                    ui.set_opacity(opacity * crate::motion::stagger(ui.ctx(), row - first));
                    let hk = crate::motion::hover(ui.ctx(), ui.scope_id().with(("row-h", row)), resp.hovered());
                    let dx = rr.left() - body.left();
                    let x = |i: usize| xs[i].0 + dx;
                    let cy = rr.center().y;
                    let hovered = resp.hovered();
                    let songs = matches!(rows[row], Row::Track(_));
                    voice::row(&resp, row, songs.then_some(sel == Some(row)));
                    if sel == Some(row) {
                        voice::here(ui.ctx(), resp.id);
                    }
                    // A reader has no double click: its first press chooses a song, as a click does, the next one plays it.
                    let again = voice::asked(&resp) && (sel == Some(row) || !songs);
                    match rows[row] {
                        Row::Album(a) => {
                            let al = &self.lib.albums[a];
                            let p = ui.painter();
                            let g = w::line(p, &al.title, w::font_sb(13.0), t.p.ink, rr.width() * 0.6);
                            let trk = w::put(p, g, x(0) + 8.0, cy + 2.0);
                            let sub = w::line(p, &al.artist, w::font(12.0), t.p.ink_muted, rr.width() * 0.3);
                            w::put(p, sub, trk.right() + 8.0, cy + 2.0);
                            w::put_right(p, w::line(p, &clock(al.duration), w::mono(12.0), t.p.ink_faint, 80.0), x(5) + xs[5].1, cy + 2.0);
                            p.line_segment([pos2(rr.left(), rr.bottom() - 4.0), pos2(rr.right(), rr.bottom() - 4.0)], egui::Stroke::new(1.0, t.p.line));
                            if resp.double_clicked() || again {
                                acts.push(Act::PlayAlbum(a));
                            }
                        }
                        Row::Folder(f) => {
                            let fo = &self.lib.folders[f];
                            if sel == Some(row) {
                                w::fill(ui.painter(), rr, &t, t.c.corner_sm, t.p.accent_soft);
                            } else if hk > 0.0 {
                                w::fill(ui.painter(), rr, &t, t.c.corner_sm, alpha(t.p.surface_raised, 0.9 * hk));
                            }
                            w::hover_cursor(ui, &resp);
                            self.icons.paint(ui.ctx(), ui.painter(), "folder", Rect::from_center_size(pos2(x(0) + 16.0, cy), vec2(18.0, 18.0)), 18.0, t.p.ink_muted);
                            let p = ui.painter();
                            w::put(p, w::line(p, &fo.name, w::font_sb(14.0), t.p.ink, xs[1].1 + xs[2].1), x(1), cy);
                            w::put_right(p, w::line(p, &count("{n} songs", fo.total as u64, &[]), w::font(12.0), t.p.ink_faint, 160.0), x(5) + xs[5].1, cy);
                            if resp.clicked() {
                                acts.push(Act::OpenFolder(f));
                            }
                            let path = fo.path.clone();
                            voice::menu(&resp).show(|ui| {
                                if ui.button(tr("Show in Explorer")).clicked() {
                                    acts.push(Act::Reveal(path.clone()));
                                    ui.close();
                                }
                            });
                        }
                        Row::Artist(a) => {
                            if sel == Some(row) {
                                w::fill(ui.painter(), rr, &t, t.c.corner_sm, t.p.accent_soft);
                            } else if hk > 0.0 {
                                w::fill(ui.painter(), rr, &t, t.c.corner_sm, alpha(t.p.surface_raised, 0.9 * hk));
                            }
                            w::hover_cursor(ui, &resp);
                            let (name, first_album, n_albums, n_songs) = {
                                let ar = &self.lib.artists[a];
                                (ar.name.clone(), ar.albums.first().copied(), ar.albums.len(), ar.tracks.len())
                            };
                            let av = Rect::from_center_size(pos2(x(0) + 16.0, cy), vec2(28.0, 28.0));
                            match first_album {
                                Some(al) => self.paint_art(ui.ctx(), &ui.painter().clone(), al, av, if t.c.corner > 0.0 { 14.0 } else { 0.0 }),
                                None => self.icons.paint(ui.ctx(), ui.painter(), "mic", av, 18.0, t.p.ink_muted),
                            }
                            let p = ui.painter();
                            w::put(p, w::line(p, &name, w::font_sb(14.0), t.p.ink, xs[1].1 + xs[2].1), x(1), cy);
                            let sub = if n_albums > 0 { format!("{} · {}", count("{n} albums", n_albums as u64, &[]), count("{n} songs", n_songs as u64, &[])) } else { count("{n} songs", n_songs as u64, &[]) };
                            w::put_right(p, w::line(p, &sub, w::font(12.0), t.p.ink_faint, 240.0), x(5) + xs[5].1, cy);
                            if resp.clicked() {
                                acts.push(Act::Go(View::Artist(a)));
                            }
                        }
                        Row::Playlist(pid) => {
                            if sel == Some(row) {
                                w::fill(ui.painter(), rr, &t, t.c.corner_sm, t.p.accent_soft);
                            } else if hk > 0.0 {
                                w::fill(ui.painter(), rr, &t, t.c.corner_sm, alpha(t.p.surface_raised, 0.9 * hk));
                            }
                            w::hover_cursor(ui, &resp);
                            let (name, n, icon) = if pid < 0 {
                                (tr("Liked songs").to_string(), self.liked_order.len(), "heart-filled")
                            } else {
                                let pl = self.playlists.iter().find(|p| p.id == pid);
                                let smart = pl.is_some_and(|p| p.rules.is_some());
                                let n = if smart { self.smart_tracks(pid).len() } else { pl.map_or(0, |p| p.items.len()) };
                                (pl.map(|p| p.name.clone()).unwrap_or_default(), n, if smart { "tune" } else { "playlist" })
                            };
                            self.icons.paint(ui.ctx(), ui.painter(), icon, Rect::from_center_size(pos2(x(0) + 16.0, cy), vec2(18.0, 18.0)), 18.0, if pid < 0 { t.p.accent_ink } else { t.p.ink_muted });
                            let p = ui.painter();
                            w::put(p, w::line(p, &name, w::font_sb(14.0), t.p.ink, xs[1].1 + xs[2].1), x(1), cy);
                            w::put_right(p, w::line(p, &count("{n} songs", n as u64, &[]), w::font(12.0), t.p.ink_faint, 160.0), x(5) + xs[5].1, cy);
                            if resp.clicked() {
                                acts.push(Act::Go(if pid < 0 { View::Liked } else { View::Playlist(pid) }));
                            }
                        }
                        Row::Track(ti) => {
                            let trk = &self.lib.tracks[ti];
                            let is_cur = match source {
                                Source::Queue => qpos == Some(row),
                                _ => current == Some(ti),
                            };
                            let p = ui.painter();
                            if is_cur || sel == Some(row) {
                                w::fill(p, rr, &t, t.c.corner_sm, t.p.accent_soft);
                            } else if hk > 0.0 {
                                w::fill(p, rr, &t, t.c.corner_sm, alpha(t.p.surface_raised, 0.9 * hk));
                            }
                            if source == Source::Queue && qpos.is_some_and(|q| row < q) && !hovered {
                                // Already played: quieter.
                                p.rect_filled(rr, 0.0, alpha(t.p.bg, 0.25));
                            }
                            let num = Rect::from_min_size(pos2(x(0), rr.top()), vec2(xs[0].1, row_h()));
                            if hovered && dragging.is_none() {
                                let r = ui.interact(Rect::from_center_size(num.center(), vec2(32.0, 32.0)), ui.scope_id().with(("rowplay", id, row)), Sense::click());
                                voice::name(&r, if is_cur && playing { tr("Pause") } else { tr("Play") });
                                self.icons.paint(ui.ctx(), ui.painter(), if is_cur && playing { "pause" } else { "play" }, r.rect, 16.0, if r.hovered() { t.p.ink } else { t.p.ink_muted });
                                if r.clicked() {
                                    acts.push(Act::Play(row));
                                }
                            } else if is_cur {
                                w::live(ui.painter(), &t, num.center(), time, playing);
                            } else {
                                let n = if matches!(source, Source::Library) && matches!(self.view, View::Album(_)) && trk.number > 0 { trk.number as usize } else { row + 1 - heads };
                                let g = w::line(ui.painter(), &n.to_string(), w::mono(12.0), t.p.ink_faint, xs[0].1);
                                // A reader says itself which one it is.
                                voice::hidden(ui.painter());
                                w::put(ui.painter(), g, num.left() + 8.0, cy);
                                voice::close(ui.painter());
                            }
                            if is_cur {
                                voice::also(&resp, tr("Now playing"));
                            }
                            let p = ui.painter();
                            let title_c = if is_cur { t.p.accent_ink } else { t.p.ink };
                            w::put(p, w::line(p, &trk.title, w::font_sb(14.0), title_c, xs[1].1), x(1), cy);
                            w::put(p, w::line(p, &trk.artist, w::font(14.0), t.p.ink_muted, xs[2].1), x(2), cy);
                            if cols.album {
                                w::put(p, w::line(p, &trk.album, w::font(14.0), t.p.ink_muted, xs[3].1), x(3), cy);
                            }
                            w::badge(p, &t, trk.codec, trk.detail().as_deref(), x(4), cy, trk.lossless());
                            w::put_right(p, w::line(p, &clock(trk.duration), w::mono(12.0), t.p.ink_faint, xs[5].1), x(5) + xs[5].1, cy);
                            let liked = self.liked.contains(&trk.path);
                            if (hovered || liked) && dragging.is_none() {
                                let lr = Rect::from_center_size(pos2(x(6) + 16.0, cy), vec2(32.0, 32.0));
                                let r = ui.interact(lr, ui.scope_id().with(("like", id, row)), Sense::click());
                                voice::name(&r, tr("Liked||songs you like"));
                                voice::pressed(&r, liked);
                                let c = if liked { t.p.accent_ink } else if r.hovered() { t.p.ink } else { t.p.ink_muted };
                                self.icons.paint(ui.ctx(), ui.painter(), if liked { "heart-filled" } else { "heart" }, lr, 16.0, c);
                                if r.clicked() {
                                    acts.push(Act::Like(trk.path.clone()));
                                }
                            }
                            if reorder {
                                if resp.drag_started() {
                                    ui.ctx().data_mut(|d| d.insert_temp(drag_id, row));
                                }
                                if let Some(from) = dragging
                                    && let Some(pp) = ui.ctx().pointer_hover_pos()
                                    && rr.y_range().contains(pp.y)
                                {
                                    let to = if pp.y > cy { row + 1 } else { row };
                                    let y = if to > row { rr.bottom() } else { rr.top() };
                                    if to != from && to != from + 1 {
                                        ui.painter().line_segment([pos2(rr.left(), y), pos2(rr.right(), y)], egui::Stroke::new(2.0, t.p.accent));
                                    }
                                    drop_at = Some(to);
                                }
                            }
                            if resp.double_clicked() || again {
                                acts.push(Act::Play(row));
                            } else if resp.clicked() {
                                acts.push(Act::Select(row));
                            }
                            let (path, album, artist) = (trk.path.clone(), trk.album_index, trk.credited().clone());
                            voice::menu(&resp).show(|ui| row_menu(ui, ti, row, source, &path, album, &artist, &playlists, &mut acts));
                        }
                    }
                }
                ui.set_opacity(opacity);
            });
        });
        voice::close(&marks);
        // A drag that ends anywhere ends; over a row it moves the item.
        if let Some(from) = dragging
            && ui.ctx().input(|i| i.pointer.any_released())
        {
            ui.ctx().data_mut(|d| d.remove::<usize>(drag_id));
            if let Some(to) = drop_at
                && to != from
                && to != from + 1
            {
                acts.push(Act::Move(from, to));
            }
        }
        {
            let st = self.lists.state(id);
            st.range = range;
            st.height = body.height();
        }
        self.lists.active = Some((id.to_string(), rows.clone(), source));
        for a in acts {
            self.act(a, &rows, source, id);
        }
    }

    pub(crate) fn act(&mut self, a: Act, rows: &[Row], source: Source, id: &str) {
        match a {
            Act::Play(row) => self.play_row(rows, row, source),
            Act::Select(row) => self.lists.state(id).sel = Some(row),
            Act::Like(path) => self.toggle_like(&path),
            Act::OpenFolder(f) => self.go(View::Folders(Some(f))),
            Act::PlayAlbum(a) => {
                let list = self.lib.albums[a].tracks.clone();
                self.play_list(list, 0);
            }
            Act::PlayNext(t) => self.play_next(t),
            Act::AddToQueue(t) => self.add_to_queue(t),
            Act::AddToPlaylist(pid, t) => self.add_to_playlist(pid, &t),
            Act::NewPlaylist(t) => {
                let pid = self.new_playlist(&t);
                self.go(View::Playlist(pid));
                self.start_rename(pid);
            }
            Act::Go(v) => self.go(v),
            Act::GoArtist(name) => {
                if let Some(a) = self.lib.artist_by_name(&name) {
                    self.go(View::Artist(a));
                }
            }
            Act::Reveal(p) => reveal(&p),
            Act::Remove(row) => self.remove_row(rows, row, source),
            Act::Move(from, to) => {
                if let Source::Playlist(pid) = source
                    && let Some(item) = self.playlist_item(pid, from)
                {
                    let before = self.playlist_item(pid, to).unwrap_or(usize::MAX);
                    self.move_in_playlist(pid, item, before);
                    let at = if to > from { to - 1 } else { to };
                    self.lists.state(id).sel = Some(at);
                }
            }
        }
    }

    /// Plays from `row`: the queue jumps; any other list becomes the queue.
    pub(crate) fn play_row(&mut self, rows: &[Row], row: usize, source: Source) {
        let ti = match rows.get(row).copied() {
            Some(Row::Track(ti)) => ti,
            Some(Row::Folder(f)) => return self.go(View::Folders(Some(f))),
            Some(Row::Artist(a)) => return self.go(View::Artist(a)),
            Some(Row::Playlist(p)) => return self.go(if p < 0 { View::Liked } else { View::Playlist(p) }),
            Some(Row::Album(a)) => {
                let list = self.lib.albums[a].tracks.clone();
                return self.play_list(list, 0);
            }
            None => return,
        };
        if matches!(source, Source::Queue | Source::QueuePart) {
            let Some(at) = self.queue_at(rows, row, source) else { return };
            if self.qpos == Some(at) {
                self.toggle();
            } else {
                self.player.jump(at);
                self.player.play();
                self.jumped();
            }
            return;
        }
        if self.current() == Some(ti) && self.status.state != State::Stopped {
            self.player.toggle();
            return;
        }
        let tracks: Vec<usize> = rows.iter().filter_map(|r| if let Row::Track(t) = r { Some(*t) } else { None }).collect();
        let start = rows[..row].iter().filter(|r| matches!(r, Row::Track(_))).count();
        self.play_list(tracks, start);
    }

    /// Where in the queue `row` is. Narrowed, every copy of a song is shown or none are, so the
    /// second one on screen is the second one in the queue.
    fn queue_at(&self, rows: &[Row], row: usize, source: Source) -> Option<usize> {
        if source == Source::Queue {
            return Some(row);
        }
        let Some(&Row::Track(ti)) = rows.get(row) else { return None };
        let nth = rows[..row].iter().filter(|r| **r == Row::Track(ti)).count();
        self.queue.iter().enumerate().filter(|(_, q)| **q == ti).nth(nth).map(|(i, _)| i)
    }

    fn remove_row(&mut self, rows: &[Row], row: usize, source: Source) {
        match source {
            Source::Playlist(pid) => {
                if let Some(item) = self.playlist_item(pid, row) {
                    self.remove_from_playlist(pid, item);
                }
            }
            Source::Queue | Source::QueuePart => {
                if let Some(at) = self.queue_at(rows, row, source) {
                    self.remove_from_queue(at);
                }
            }
            Source::Liked => {
                if let Some(Row::Track(ti)) = rows.get(row) {
                    let path = self.lib.tracks[*ti].path.clone();
                    self.toggle_like(&path);
                }
            }
            Source::Library => {}
        }
    }
}

/// What a list holds, for a reader.
fn list_name(rows: &[Row]) -> &'static str {
    match rows.iter().find(|r| !matches!(r, Row::Album(_))).or(rows.first()) {
        Some(Row::Album(_)) => key("Albums"),
        Some(Row::Folder(_)) => key("Folders"),
        Some(Row::Artist(_)) => key("Artists"),
        Some(Row::Playlist(_)) => key("Playlists"),
        Some(Row::Track(_)) | None => key("Songs"),
    }
}

#[allow(clippy::too_many_arguments)]
fn row_menu(ui: &mut Ui, ti: usize, row: usize, source: Source, path: &std::path::Path, album: usize, artist: &str, playlists: &[(i64, String)], acts: &mut Vec<Act>) {
    ui.set_min_width(200.0);
    if ui.button(tr("Play")).clicked() {
        acts.push(Act::Play(row));
        ui.close();
    }
    if !matches!(source, Source::Queue | Source::QueuePart) {
        if ui.button(tr("Play next")).clicked() {
            acts.push(Act::PlayNext(vec![ti]));
            ui.close();
        }
        if ui.button(tr("Add to queue")).clicked() {
            acts.push(Act::AddToQueue(vec![ti]));
            ui.close();
        }
    }
    ui.menu_button(tr("Add to playlist"), |ui| {
        ui.set_min_width(180.0);
        if ui.button(tr("New playlist")).clicked() {
            acts.push(Act::NewPlaylist(vec![ti]));
            ui.close();
        }
        if !playlists.is_empty() {
            ui.separator();
        }
        for (pid, name) in playlists {
            if Source::Playlist(*pid) != source && ui.button(name).clicked() {
                acts.push(Act::AddToPlaylist(*pid, vec![ti]));
                ui.close();
            }
        }
    });
    ui.separator();
    if ui.button(tr("Go to album")).clicked() {
        acts.push(Act::Go(View::Album(album)));
        ui.close();
    }
    if !artist.is_empty() && ui.button(tr("Go to artist")).clicked() {
        acts.push(Act::GoArtist(artist.into()));
        ui.close();
    }
    if ui.button(tr("Show in Explorer")).clicked() {
        acts.push(Act::Reveal(path.to_path_buf()));
        ui.close();
    }
    let remove = match source {
        Source::Playlist(_) => Some(tr("Remove from playlist")),
        Source::Queue | Source::QueuePart => Some(tr("Remove from queue")),
        Source::Liked => Some(tr("Remove from liked songs")),
        Source::Library => None,
    };
    if let Some(label) = remove {
        ui.separator();
        if ui.button(label).clicked() {
            acts.push(Act::Remove(row));
            ui.close();
        }
    }
}

/// Opens Explorer with the file selected (or the folder open).
pub(crate) fn reveal(path: &std::path::Path) {
    if path.is_dir() {
        crate::shell::open(path);
    } else {
        crate::shell::open(format!("/select,{}", path.display()));
    }
}

/// Column positions and widths: # | title 3fr | artist 2fr | album 2fr | format 72 | time | like 32.
fn column_xs(inner: Rect, c: Columns) -> [(f32, f32); 7] {
    let gap = 12.0;
    let pad = 12.0;
    let fixed = c.num + 72.0 + c.time + 32.0 + 6.0 * gap + 2.0 * pad;
    let unit = ((inner.width() - fixed) / if c.album { 7.0 } else { 5.0 }).max(10.0);
    let widths = [c.num, 3.0 * unit, 2.0 * unit, if c.album { 2.0 * unit } else { 0.0 }, 72.0, c.time, 32.0];
    let mut out = [(0.0, 0.0); 7];
    let mut x = inner.left() + pad;
    for (i, wd) in widths.iter().enumerate() {
        out[i] = (x, *wd);
        if *wd > 0.0 {
            x += wd + gap;
        }
    }
    out
}
