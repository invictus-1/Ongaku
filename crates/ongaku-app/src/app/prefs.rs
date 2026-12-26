//! Settings: Appearance, Playback, Equalizer, Audiobooks, Keys, Library, Updates and Problems. Every change applies
//! in the next frame and is saved at once; nothing needs a restart.

use ongaku_voice as voice;
use egui::accesskit::Role;
use ongaku_words::{decimal, fill, key, percent, sentences, tr};
use egui::{Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2};
use ongaku_engine::{EQ_RANGE, OutputConfig};

use super::{App, View};
use crate::keys::{self, Combo};
use crate::settings::{Glass, Glow, Rg, SceneMode, Settings, VizPick};
use crate::theme::{self, SPACE_2, SPACE_3, SPACE_4, SPACE_5, Theme, alpha};
use crate::ui::{self as w, GlassSource};

/// The Library section's place in the list below.
pub(crate) const LIBRARY: usize = 5;
pub(crate) const UPDATES: usize = 6;
pub(crate) const SECTIONS: [&str; 8] = [key("Appearance"), key("Playback"), key("Equalizer"), key("Audiobooks"), key("Keys"), key("Library"), key("Updates"), key("Problems")];

const EQ_PRESETS: [(&str, [f32; 10]); 4] = [
    (key("Flat||equalizer"), [0.0; 10]),
    (key("Bass"), [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    (key("Vocal||equalizer"), [-2.0, -1.0, 0.0, 2.0, 4.0, 4.0, 3.0, 1.0, 0.0, -1.0]),
    (key("Bright||equalizer"), [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 4.0, 5.0, 6.0]),
];
const EQ_LABELS: [&str; 10] = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
const ACCENTS: [u32; 8] = [0xff6b57, 0xf2a93b, 0xe6d14a, 0x5fd38a, 0x3fb8e8, 0x6c8cff, 0xb57bff, 0xff5fa8];
const SKIPS: [u32; 5] = [10, 15, 30, 45, 60];
const REWINDS: [u32; 6] = [0, 3, 5, 10, 15, 30];
const SIZES: [u32; 5] = [90, 100, 110, 120, 130];
const STARTS: [(&str, &str); 4] = [("last", key("Where I left off")), ("songs", key("Songs")), ("albums", key("Albums")), ("shelf", key("Audiobooks"))];

#[derive(Default)]
pub(crate) struct Prefs {
    pub section: usize,
    /// Opened with its key: a reader's keyboard goes to the chosen tab, or nothing would be said.
    pub arrived: bool,
    pub accent_text: String,
    pub accent_error: Option<String>,
    /// Recording keys for an action: its id, and whether it is the everywhere binding.
    pub capture: Option<(&'static str, bool)>,
    pub devices: Option<(std::time::Instant, Vec<ongaku_engine::OutputDevice>)>,
    /// What the last playlist import did.
    pub import: Option<super::importer::Report>,
    /// AIMP's playlists as last read, and when (read again every few seconds, not every frame).
    pub aimp: Option<(std::time::Instant, Vec<crate::import::Found>)>,
    pub problems: super::problem_page::ProblemPage,
    pub backups: super::backups::Backups,
}

/// "24-bit", "32-bit float": what the device is sent.
pub(super) fn bits(n: u64, float: bool) -> String {
    if float { fill("{n}-bit float", &[("n", &n)]) } else { fill("{n}-bit", &[("n", &n)]) }
}

/// Row heights.
const ROW: f32 = 68.0;

impl App {
    pub(crate) fn settings_page(&mut self, ui: &mut Ui, inner: Rect, src: GlassSource) {
        let t = self.t;
        let before = self.settings.clone();
        let bottom = self.header(ui, inner, "Ongaku", tr("Settings"), tr("Changes apply at once and are saved as you go."), false);
        let names = SECTIONS.map(tr);
        let widest = |size: f32| names.iter().map(|l| w::line(ui.painter(), l, w::font_sb(size), t.p.ink, f32::INFINITY).size().x).fold(1.0, f32::max);
        // Wider than usual where the names are long and the window has the room.
        let wide = ((widest(13.0) + 16.0) * SECTIONS.len() as f32).max(820.0).min(inner.width());
        let tabs = Rect::from_min_size(pos2(inner.left(), bottom + SPACE_3), vec2(wide, 36.0));
        // Eight tabs in one row, unless a name would be cut short even at the smallest size (a
        // small window with a large interface): then two rows of four.
        let rows: Vec<(Rect, std::ops::Range<usize>)> = if widest(11.0) <= tabs.width() / SECTIONS.len() as f32 - 6.0 {
            vec![(tabs, 0..SECTIONS.len())]
        } else {
            let half = SECTIONS.len() / 2;
            vec![(tabs, 0..half), (tabs.translate(vec2(0.0, tabs.height() + SPACE_2)), half..SECTIONS.len())]
        };
        let tabs = rows.last().map_or(tabs, |(r, _)| *r);
        let arrived = std::mem::take(&mut self.prefs.arrived) && voice::listening(ui.ctx());
        for (n, (r, range)) in rows.into_iter().enumerate() {
            let on = self.prefs.section.checked_sub(range.start).filter(|i| *i < range.len()).unwrap_or(usize::MAX);
            let id = format!("prefs-tabs-{n}");
            if arrived && on != usize::MAX {
                let tab = w::segment(ui, &id, on);
                ui.memory_mut(|m| m.request_focus(tab));
            }
            voice::about(ui.ctx(), tr("Settings"));
            if let Some(i) = w::segmented(ui, &t, &id, r, &names[range.clone()], on) {
                self.prefs.section = range.start + i;
                self.prefs.capture = None;
                self.prefs.problems = Default::default();
            }
        }
        let panel = Rect::from_min_max(pos2(inner.left(), tabs.bottom() + SPACE_4), inner.max);
        w::glass(ui.painter(), src, panel, &t, t.c.corner, true);
        let body = panel.shrink2(vec2(SPACE_5, SPACE_3));
        let section = self.prefs.section;
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            egui::ScrollArea::vertical().id_salt(("prefs", section)).auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.set_width(body.width() - 12.0);
                match section {
                    0 => self.prefs_look(ui),
                    1 => self.prefs_playback(ui),
                    2 => self.prefs_eq(ui),
                    3 => self.prefs_books(ui),
                    4 => self.prefs_keys(ui),
                    5 => self.prefs_library(ui),
                    6 => self.prefs_updates(ui),
                    _ => self.prefs_problems(ui),
                }
                // A row's name is only for what is in the row.
                voice::named(ui.ctx());
                ui.add_space(SPACE_4);
            });
        });
        if self.settings != before {
            self.apply_settings(ui.ctx(), &before);
        }
    }

    /// Puts a settings change into effect: the look, the output, the sound, the hotkeys.
    pub(crate) fn apply_settings(&mut self, ctx: &egui::Context, before: &Settings) {
        if self.settings.look != before.look || self.settings.theme != before.theme {
            self.restyle(ctx);
        }
        let s = &self.settings;
        if s.playback.device != before.playback.device || s.playback.exclusive != before.playback.exclusive {
            self.player.set_output(OutputConfig { device: s.playback.device.clone(), exclusive: s.playback.exclusive });
        }
        self.player.set_dsp(self.settings.dsp());
        if self.settings.playback.boost != before.playback.boost {
            // Turning the boost off brings a volume above 100% back down to it.
            self.set_volume(self.settings.volume);
        }
        if self.settings.language != before.language {
            self.speak(ctx);
        }
        if self.settings.keys != before.keys {
            self.update_global_keys(ctx);
        }
        self.save_settings();
    }

    /// Everything on screen in the language that was just chosen.
    fn speak(&mut self, ctx: &egui::Context) {
        let various = tr(crate::library::VARIOUS);
        ongaku_words::speak(ongaku_words::Lang::from_tag(&self.settings.language));
        theme::install_fonts(ctx);
        self.rev += 1;
        self.stats_view = None;
        self.wrapped = None;
        if let Some(t) = &mut self.thumbs {
            t.rename();
        }
        // The library holds one name of its own.
        if various != tr(crate::library::VARIOUS) && self.lib.albums.iter().any(|a| &*a.artist == various) {
            self.add_folders(ctx, Vec::new());
        }
    }

    fn language_row(&mut self, ui: &mut Ui) {
        use ongaku_words::Lang;
        // With its English name beside it, for whoever ended up in a language they can't read.
        let label = if ongaku_words::lang() == Lang::En { tr("Language").to_string() } else { format!("{} · Language", tr("Language")) };
        let names: Vec<String> = std::iter::once(tr("Same as Windows")).chain(Lang::ALL.iter().map(|l| l.name())).map(String::from).collect();
        let at = Lang::from_tag(&self.settings.language).and_then(|l| Lang::ALL.iter().position(|x| *x == l)).map_or(0, |i| i + 1);
        let r = self.pref_row(ui, &label, tr("The language Ongaku speaks. Names of songs, albums and themes stay as they are."), 220.0);
        if let Some(i) = self.dropdown(ui, "language", r, &names, at) {
            self.settings.language = i.checked_sub(1).map_or(String::new(), |i| Lang::ALL[i].tag().into());
        }
    }

    // ---------- building blocks ----------

    pub(super) fn section_title(&mut self, ui: &mut Ui, title: &str) {
        let t = self.t;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        w::overline(ui.painter(), &t, title, r.left(), r.bottom() - 10.0);
    }

    /// A setting: its name and what it does on the left, a separator under it. Returns the
    /// space on the right for the control, `control_w` wide.
    pub(super) fn pref_row(&mut self, ui: &mut Ui, label: &str, desc: &str, control_w: f32) -> Rect {
        self.pref_row_h(ui, label, desc, control_w, ROW)
    }

    fn pref_row_h(&mut self, ui: &mut Ui, label: &str, desc: &str, control_w: f32, h: f32) -> Rect {
        let t = self.t;
        // A control too wide to sit beside its label goes under it.
        let under = control_w + SPACE_5 + 160.0 > ui.available_width();
        let wide = ui.available_width();
        let text_w = if under { wide } else { wide - control_w - SPACE_5 }.clamp(160.0, 440.0);
        // Taller where a longer description needs it.
        let high = ui.painter().layout(desc.to_string(), w::font(12.0), t.p.ink_muted, text_w).size().y;
        let row = h.min(ROW).max(if desc.is_empty() { 0.0 } else { high + 36.0 });
        let h = h - h.min(ROW) + row;
        let (r, _) = ui.allocate_exact_size(vec2(wide, h + if under { 44.0 } else { 0.0 }), Sense::hover());
        let p = ui.painter();
        voice::about(ui.ctx(), label);
        let lg = w::line(p, label, w::font_sb(14.0), t.p.ink, text_w);
        let dg = p.layout(desc.to_string(), w::font(12.0), t.p.ink_muted, text_w);
        let total = lg.size().y + if desc.is_empty() { 0.0 } else { 4.0 + dg.size().y };
        let top = (r.top() + row / 2.0 - total / 2.0).max(r.top() + 6.0);
        p.galley(pos2(r.left(), top), lg.clone(), t.p.ink);
        if !desc.is_empty() {
            p.galley(pos2(r.left(), top + lg.size().y + 4.0), dg, t.p.ink_muted);
        }
        p.line_segment([pos2(r.left(), r.bottom() - 0.5), pos2(r.right(), r.bottom() - 0.5)], Stroke::new(1.0, alpha(t.p.line, 0.7)));
        if under {
            return Rect::from_min_size(pos2(r.left(), r.top() + row - 2.0), vec2(control_w.min(r.width()), 34.0));
        }
        Rect::from_min_size(pos2(r.right() - control_w, r.top() + row / 2.0 - 17.0), vec2(control_w, 34.0))
    }

    /// The room a button at the end of a row takes: what its label needs, so that it ends where the row does.
    pub(super) fn button_room(ui: &Ui, label: &str) -> f32 {
        w::button_width(ui.painter(), label, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn seg_row(&mut self, ui: &mut Ui, id: &str, label: &str, desc: &str, options: &[&str], value: usize, cell: f32) -> Option<usize> {
        let t = self.t;
        let widest = options.iter().map(|o| w::line(ui.painter(), o, w::font_sb(13.0), t.p.ink, f32::INFINITY).size().x).fold(0.0, f32::max);
        let r = self.pref_row(ui, label, desc, cell.max(widest + 12.0) * options.len() as f32);
        w::segmented(ui, &t, id, r, options, value)
    }

    pub(super) fn toggle_row(&mut self, ui: &mut Ui, id: &str, label: &str, desc: &str, on: bool) -> bool {
        let t = self.t;
        let r = self.pref_row(ui, label, desc, 48.0);
        w::toggle(ui, &t, id, Rect::from_min_size(pos2(r.right() - 40.0, r.top()), vec2(40.0, r.height())), on, t.p.accent, t.p.on_accent)
    }

    /// A drop-down of `options` placed in `r`; returns the index picked.
    fn dropdown(&mut self, ui: &mut Ui, id: &str, r: Rect, options: &[String], value: usize) -> Option<usize> {
        let mut pick = None;
        let name = voice::named(ui.ctx());
        // On the row, which has its height already: what follows stays below the row.
        let mut child = ui.new_child(UiBuilder::new().max_rect(r).id_salt(id));
        let ui = &mut child;
        {
            ui.spacing_mut().interact_size.y = r.height();
            let shown = egui::ComboBox::from_id_salt(id)
                .width(r.width())
                .selected_text(egui::RichText::new(options.get(value).cloned().unwrap_or_default()).font(w::font(13.0)))
                .show_ui(ui, |ui| {
                    for (i, o) in options.iter().enumerate() {
                        if ui.selectable_label(i == value, egui::RichText::new(o).font(w::font(13.0))).clicked() {
                            pick = Some(i);
                        }
                    }
                });
            voice::name(&shown.response, &name);
        }
        pick
    }

    // ---------- appearance ----------

    fn prefs_look(&mut self, ui: &mut Ui) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        self.language_row(ui);
        self.section_title(ui, tr("Theme"));
        // Every theme as a small card in its own colours.
        let themes: Vec<Theme> = self.themes.clone();
        let cols = ((ui.available_width() + SPACE_2) / (176.0 + SPACE_2)).floor().max(1.0) as usize;
        for (heading, range) in theme::sections(themes.len()) {
            if !heading.is_empty() {
                self.section_title(ui, tr(heading));
            }
            let rows = range.len().div_ceil(cols);
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * (52.0 + SPACE_2)), Sense::hover());
            for (n, i) in range.enumerate() {
                let th = &themes[i];
                let r = Rect::from_min_size(pos2(area.left() + (n % cols) as f32 * (176.0 + SPACE_2), area.top() + (n / cols) as f32 * (52.0 + SPACE_2)), vec2(176.0, 52.0));
                let resp = ui.interact(r, ui.scope_id().with(("theme-card", th.id)), Sense::click());
                voice::choice(&resp, th.index == self.base.index);
                // The sign in its corner is only drawn.
                voice::name(&resp, th.name);
                w::hover_cursor(ui, &resp);
                let p = ui.painter();
                p.rect_filled(r, t.c.corner_sm, th.p.surface);
                p.rect_filled(Rect::from_min_size(r.min + vec2(10.0, 12.0), vec2(4.0, 28.0)), 2.0, th.p.accent);
                p.rect_filled(Rect::from_min_size(r.min + vec2(16.0, 12.0), vec2(4.0, 28.0)), 2.0, th.p.book);
                let name = w::line(p, th.name, w::font_sb(13.0), th.p.ink, 120.0);
                w::put(p, name, r.left() + 30.0, r.center().y - 7.0);
                let sub = if th.index >= theme::THEME_COUNT { tr("Custom") } else if th.is_light() { tr("Light") } else { tr("Dark") };
                w::put(p, w::line(p, sub, w::font(11.0), th.p.ink_muted, 120.0), r.left() + 30.0, r.center().y + 9.0);
                w::put_right(p, w::line(p, &th.c.kanji.to_string(), w::font(18.0), alpha(th.p.ink, 0.5), 30.0), r.right() - 12.0, r.center().y);
                let current = th.index == self.base.index;
                let edge = if current { Stroke::new(2.0, t.p.focus) } else if resp.hovered() { Stroke::new(1.0, t.p.line_strong) } else { Stroke::new(1.0, th.p.line) };
                p.rect_stroke(r, t.c.corner_sm, edge, egui::StrokeKind::Inside);
                if resp.clicked() && !current {
                    self.settings.match_windows = false;
                    self.set_theme(&ctx, th.index);
                }
            }
        }
        ui.add_space(SPACE_2);
        if self.toggle_row(ui, "plain-background", tr("Plain background"), tr("The twelve main themes show only their colours, without the drawn scene. Extra themes keep theirs."), self.settings.look.plain_background) {
            self.settings.look.plain_background = !self.settings.look.plain_background;
        }
        if self.toggle_row(ui, "match-windows", tr("Match Windows"), tr("Follow Windows' light or dark mode with the two themes below."), self.settings.match_windows) {
            self.settings.match_windows = !self.settings.match_windows;
        }
        if self.settings.match_windows {
            let names: Vec<String> = self.themes.iter().map(|t| t.name.to_string()).collect();
            for (light, label) in [(true, tr("Light mode")), (false, tr("Dark mode"))] {
                let cur = if light { &self.settings.light_theme } else { &self.settings.dark_theme };
                let at = self.themes.iter().position(|t| t.id == cur.as_str()).unwrap_or(0);
                let r = self.pref_row_h(ui, label, "", 220.0, 52.0);
                if let Some(i) = self.dropdown(ui, if light { "light-theme" } else { "dark-theme" }, r, &names, at) {
                    let id = self.themes[i].id.to_string();
                    if light { self.settings.light_theme = id } else { self.settings.dark_theme = id }
                }
            }
        }
        if let Some(i) = self.seg_row(ui, "layout", tr("Layout"), tr("Modern: sidebar, view and player bar. Deck: art, playlist tabs and a big transport."), &[tr("Modern"), tr("Deck")], self.settings.deck as usize, 96.0) {
            self.settings.deck = i == 1;
        }

        self.section_title(ui, tr("Look||how it looks"));
        let vi = VizPick::ALL.iter().position(|v| *v == self.settings.look.visualizer).unwrap_or(0);
        if let Some(i) = self.seg_row(ui, "viz", tr("Visualizer"), tr("Each theme has its own; pick one for all of them, or none."), &VizPick::LABELS.map(tr), vi, 62.0) {
            self.settings.look.visualizer = VizPick::ALL[i];
        }
        if self.toggle_row(ui, "strip", tr("Visualizer strip"), tr("The full-width strip across the Deck."), self.settings.look.strip) {
            self.settings.look.strip = !self.settings.look.strip;
        }
        let gi = [Glow::On, Glow::Soft, Glow::Off].iter().position(|g| *g == self.settings.look.glow).unwrap_or(0);
        if let Some(i) = self.seg_row(ui, "glow", tr("Glow"), tr("The neon of Netrunner and Synthwave. Off is a little lighter on the graphics card."), &[tr("On||glow, equalizer"), tr("Soft||glow"), tr("Off")], gi, 72.0) {
            self.settings.look.glow = [Glow::On, Glow::Soft, Glow::Off][i];
        }
        let si = [SceneMode::Full, SceneMode::Still, SceneMode::Plain].iter().position(|g| *g == self.settings.look.scene).unwrap_or(0);
        if let Some(i) = self.seg_row(ui, "scene", tr("Scene"), tr("Full moves with the music. Still keeps the picture and drops the motion. Plain is the theme's colours only."), &[tr("Full"), tr("Still||scene"), tr("Plain||scene")], si, 72.0) {
            self.settings.look.scene = [SceneMode::Full, SceneMode::Still, SceneMode::Plain][i];
        }
        use crate::settings::Motion;
        let mi = [Motion::Full, Motion::Calm, Motion::Off].iter().position(|m| *m == self.settings.look.motion).unwrap_or(0);
        let note = if self.os_motion { tr("Full: each theme's own hovers, presses, page entrances and theme reveals. Calm: only fades and glides, over a still scene. Off: everything appears at once.") } else { tr("Windows' animation effects are off, so Ongaku stays still too.") };
        if let Some(i) = self.seg_row(ui, "motion", tr("Motion"), note, &[tr("Full"), tr("Calm"), tr("Off")], mi, 72.0) {
            self.settings.look.motion = [Motion::Full, Motion::Calm, Motion::Off][i];
        }
        if self.toggle_row(ui, "follow", tr("Scene follows the album"), tr("The scene's light takes the colour of the cover playing."), self.settings.look.follow_album) {
            self.settings.look.follow_album = !self.settings.look.follow_album;
        }
        let gl = [Glass::Clear, Glass::Frosted, Glass::Solid].iter().position(|g| *g == self.settings.look.glass).unwrap_or(1);
        if let Some(i) = self.seg_row(ui, "glass", tr("Glass"), tr("How much of the scene shows through the panels."), &[tr("Clear||glass"), tr("Frosted"), tr("Solid||glass")], gl, 80.0) {
            self.settings.look.glass = [Glass::Clear, Glass::Frosted, Glass::Solid][i];
        }
        self.accent_row(ui);
        if let Some(i) = self.seg_row(ui, "density", tr("Density"), tr("Row height in lists."), &[tr("Comfortable"), tr("Compact")], self.settings.look.compact as usize, 110.0) {
            self.settings.look.compact = i == 1;
        }
        let zi = SIZES.iter().position(|s| *s == self.settings.look.size).unwrap_or(1);
        let labels: Vec<String> = SIZES.iter().map(|s| percent(*s as f64)).collect();
        let labels: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        if let Some(i) = self.seg_row(ui, "size", tr("Interface size"), tr("Text and controls, all together."), &labels, zi, 62.0) {
            self.settings.look.size = SIZES[i];
        }

        self.section_title(ui, tr("Your themes"));
        self.custom_themes(ui);
    }

    fn accent_row(&mut self, ui: &mut Ui) {
        let t = self.t;
        let r = self.pref_row_h(ui, tr("Accent"), tr("Any colour that can carry text. Music takes it; audiobooks keep their own."), 8.0 * 30.0 + 110.0 + 64.0, if self.prefs.accent_error.is_some() { 96.0 } else { ROW });
        let mut x = r.left();
        let cy = r.center().y;
        let current = self.settings.look.accent.as_deref().and_then(theme::parse_hex);
        for (i, c) in ACCENTS.iter().enumerate() {
            let col = theme::rgb(*c);
            let cr = Rect::from_center_size(pos2(x + 12.0, cy), vec2(24.0, 24.0));
            let resp = ui.interact(cr, ui.scope_id().with(("accent", i)), Sense::click());
            voice::name(&resp, &format!("{} {}", tr("Accent"), theme::hex(col)));
            voice::choice(&resp, current.is_some_and(|a| a.to_opaque() == col));
            w::hover_cursor(ui, &resp);
            let p = ui.painter();
            p.circle_filled(cr.center(), 10.0, col);
            if current.is_some_and(|a| a.to_opaque() == col) {
                p.circle_stroke(cr.center(), 12.5, Stroke::new(2.0, t.p.focus));
            } else if resp.hovered() {
                p.circle_stroke(cr.center(), 12.5, Stroke::new(1.0, t.p.line_strong));
            }
            if resp.clicked() {
                self.prefs.accent_text = theme::hex(col);
                self.try_accent(col);
            }
            x += 30.0;
        }
        let er = Rect::from_min_size(pos2(x + 8.0, cy - 15.0), vec2(96.0, 30.0));
        {
            let p = ui.painter();
            p.rect_filled(er, t.c.corner_sm, t.p.surface_sunken);
            p.rect_stroke(er, t.c.corner_sm, Stroke::new(1.0, t.p.line_strong), egui::StrokeKind::Inside);
        }
        let aid = ui.make_persistent_id("accent-hex");
        if !ui.memory(|m| m.has_focus(aid)) && self.prefs.accent_error.is_none() {
            self.prefs.accent_text = self.settings.look.accent.clone().unwrap_or_else(|| theme::hex(self.base.p.accent));
        }
        let edit = egui::TextEdit::singleline(&mut self.prefs.accent_text).id(aid).frame(egui::Frame::NONE).font(w::mono(13.0)).text_color(t.p.ink).char_limit(9);
        let resp = ui.put(er.shrink2(vec2(8.0, 6.0)), edit);
        voice::name(&resp, &voice::named(ui.ctx()));
        // Only a colour that was typed: clicking in and out again picks nothing.
        let was = self.settings.look.accent.clone().unwrap_or_else(|| theme::hex(self.base.p.accent));
        if resp.lost_focus() && self.prefs.accent_text.trim().eq_ignore_ascii_case(&was) {
            self.prefs.accent_error = None;
        } else if resp.lost_focus() {
            match theme::parse_hex(&self.prefs.accent_text) {
                Some(c) => self.try_accent(c),
                None => self.prefs.accent_error = Some(fill("\"{text}\" isn't a colour: use #rrggbb.", &[("text", &self.prefs.accent_text.trim())])),
            }
        }
        let rr = Rect::from_min_size(pos2(er.right() + 8.0, cy - 15.0), vec2(56.0, 30.0));
        let resp = ui.interact(rr, ui.scope_id().with("accent-reset"), Sense::click());
        w::hover_cursor(ui, &resp);
        let p = ui.painter();
        let g = w::line(p, tr("Reset"), w::font_sb(13.0), if resp.hovered() { t.p.ink } else { t.p.accent_ink }, 60.0);
        w::put(p, g, rr.left() + 6.0, cy);
        if resp.clicked() {
            self.settings.look.accent = None;
            self.prefs.accent_error = None;
            self.prefs.accent_text = theme::hex(self.base.p.accent);
        }
        if let Some(e) = &self.prefs.accent_error {
            let g = p.layout(e.clone(), w::font(12.0), t.p.danger, 520.0);
            voice::loud(p, Role::Group, "");
            p.galley(pos2(r.left() - 220.0, cy + 22.0), g, t.p.danger);
            voice::close(p);
        }
    }

    fn try_accent(&mut self, c: egui::Color32) {
        match theme::with_accent(&self.base.p, c) {
            Ok(_) => {
                self.settings.look.accent = Some(theme::hex(c));
                self.prefs.accent_error = None;
            }
            Err(e) => self.prefs.accent_error = Some(e),
        }
    }

    fn custom_themes(&mut self, ui: &mut Ui) {
        let t = self.t;
        let dir = theme::themes_dir();
        let r = self.pref_row(ui, tr("Make your own"), tr("Duplicate the theme you're in, then edit its file: Ongaku reloads it as soon as you save."), 340.0);
        let name = fill("Duplicate {name}", &[("name", &self.base.name)]);
        let (resp, br) = w::button(ui, &mut self.icons, &t, "dup-theme", pos2(r.left(), r.top()), &name, Some("plus"), false);
        if resp.clicked()
            && let Some(d) = &dir
        {
            match theme::duplicate(&self.base, d) {
                Ok(path) => {
                    let file = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                    self.toast(&fill("Wrote {file}: edit it, save, and it appears here", &[("file", &file)]), None);
                    self.reload_themes(ui.ctx(), true);
                }
                Err(e) => {
                    ongaku_problems::not_written(&e);
                    self.toast(&fill("Couldn't write the theme: {error}", &[("error", &e)]), None);
                }
            }
        }
        let (resp, _) = w::button(ui, &mut self.icons, &t, "open-themes", pos2(br.right() + SPACE_2, r.top()), tr("Open folder"), Some("folder"), false);
        if resp.clicked()
            && let Some(d) = &dir
        {
            let _ = std::fs::create_dir_all(d);
            crate::shell::open(d);
        }
        let customs = self.customs.clone();
        if customs.is_empty() && self.theme_errors.is_empty() {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
            w::put(ui.painter(), w::line(ui.painter(), tr("No theme files yet."), w::font(13.0), t.p.ink_faint, r.width()), r.left(), r.center().y);
        }
        for c in &customs {
            let file = c.path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            let desc = if c.problems.is_empty() { format!("{file} · {}", tr("contrast checked")) } else { format!("{file} · {}", sentences(&c.problems.iter().map(String::as_str).collect::<Vec<_>>())) };
            let h = if c.problems.is_empty() { 56.0 } else { 56.0 + 16.0 * c.problems.len() as f32 };
            let r = self.pref_row_h(ui, c.theme.name, &desc, 96.0, h);
            let (resp, _) = w::button(ui, &mut self.icons, &t, &format!("use-{}", c.theme.id), pos2(r.left() + 16.0, r.top()), tr("Use||this theme"), None, false);
            if resp.clicked() {
                self.settings.match_windows = false;
                self.set_theme(ui.ctx(), c.theme.index);
            }
        }
        for e in self.theme_errors.clone() {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
            let p = ui.painter();
            w::put(p, w::line(p, &fill("Not loaded: {error}", &[("error", &e)]), w::font(12.0), t.p.danger, r.width()), r.left(), r.center().y);
        }
        self.prefs_mini(ui);
    }

    fn prefs_mini(&mut self, ui: &mut Ui) {
        self.section_title(ui, tr("Mini player"));
        if self.toggle_row(
            ui,
            "mini-top",
            tr("Stay on top"),
            tr("The mini player (Ctrl+M) floats over other windows. The pin on the bar switches this too."),
            self.settings.mini.on_top,
        ) {
            let on = !self.settings.mini.on_top;
            self.set_mini_on_top(ui.ctx(), on);
        }
        let solid = [100u8, 85, 70, 55];
        let si = solid.iter().position(|o| *o == self.settings.mini.opacity).unwrap_or(0);
        if let Some(i) = self.seg_row(
            ui,
            "mini-see",
            tr("See-through"),
            tr("How much shows through the mini player while the pointer is elsewhere. Point at it and it turns solid."),
            &[tr("Off"), &percent(15.0), &percent(30.0), &percent(45.0)],
            si,
            64.0,
        ) {
            self.settings.mini.opacity = solid[i];
        }
    }

    // ---------- playback ----------

    fn prefs_playback(&mut self, ui: &mut Ui) {
        let t = self.t;
        self.section_title(ui, tr("Output"));
        // Read again now and then: headphones come and go.
        if self.prefs.devices.as_ref().is_none_or(|d| d.0.elapsed().as_secs() >= 5) {
            self.prefs.devices = Some((std::time::Instant::now(), ongaku_engine::output_devices().unwrap_or_default()));
        }
        let devices = self.prefs.devices.as_ref().map(|d| d.1.clone()).unwrap_or_default();
        let mut names = vec![tr("Windows default").to_string()];
        names.extend(devices.iter().map(|d| d.name.clone()));
        let at = self.settings.playback.device.as_ref().and_then(|id| devices.iter().position(|d| &d.id == id)).map_or(0, |i| i + 1);
        let r = self.pref_row(ui, tr("Output device"), tr("Where the sound goes. Windows default follows the device Windows plays on."), 300.0);
        if let Some(i) = self.dropdown(ui, "device", r, &names, at) {
            self.settings.playback.device = if i == 0 { None } else { devices.get(i - 1).map(|d| d.id.clone()) };
        }
        if self.toggle_row(ui, "exclusive", tr("Exclusive mode"), tr("Ongaku has the device to itself and plays each song at its own rate and depth."), self.settings.playback.exclusive) {
            self.settings.playback.exclusive = !self.settings.playback.exclusive;
        }
        // What is actually playing, and what stands between it and bit-perfect.
        let mut line = match &self.output {
            Some(o) => format!(
                "{} kHz · {} · {}",
                decimal(o.rate as f64 / 1000.0, 1),
                bits(o.bits as u64, o.float),
                if o.exclusive { tr("exclusive||sound output") } else { tr("shared (Windows mixes)") }
            ),
            None => tr("Nothing has played yet.").to_string(),
        };
        if self.output.as_ref().is_some_and(|o| o.exclusive) {
            let mut why = Vec::new();
            if self.settings.volume < 0.999 {
                why.push(tr("the volume is under 100%"));
            } else if self.settings.volume > 1.001 {
                why.push(tr("the volume is above 100%"));
            }
            if self.settings.dsp().eq_active() {
                why.push(tr("the equalizer is on"));
            }
            if self.settings.playback.replay_gain != Rg::Off {
                why.push(tr("ReplayGain is on"));
            }
            line += " · ";
            line += &if why.is_empty() { tr("bit-perfect").to_string() } else { fill("not bit-perfect: {why}", &[("why", &why.join(tr(", ||between the parts of a list")))]) };
        }
        let r = self.pref_row_h(ui, tr("Now||what the output does"), &line, 0.0, 56.0);
        let _ = r;

        self.section_title(ui, tr("Crossfade"));
        let secs = [0.0, 2.0, 4.0, 6.0, 8.0, 12.0];
        let ci = secs.iter().position(|s| (*s - self.settings.playback.crossfade).abs() < 0.01).unwrap_or(0);
        if let Some(i) = self.seg_row(
            ui,
            "crossfade",
            tr("Crossfade"),
            tr("The end of one song fades into the start of the next. Skipping still cuts straight across, and audiobooks never fade."),
            &{ let s = |n: u32| fill("{s} s", &[("s", &n)]); [tr("Off").to_string(), s(2), s(4), s(6), s(8), s(12)] }.iter().map(String::as_str).collect::<Vec<_>>(),
            ci,
            56.0,
        ) {
            self.settings.playback.crossfade = secs[i];
        }
        if self.settings.playback.crossfade > 0.0
            && self.toggle_row(
                ui,
                "crossfade-albums",
                tr("Keep albums gapless"),
                tr("Songs from the same folder still meet sample for sample, so live albums and mixes flow as recorded."),
                self.settings.playback.crossfade_albums,
            )
        {
            self.settings.playback.crossfade_albums = !self.settings.playback.crossfade_albums;
        }

        self.section_title(ui, tr("Loudness"));
        let ri = [Rg::Off, Rg::Track, Rg::Album].iter().position(|g| *g == self.settings.playback.replay_gain).unwrap_or(0);
        if let Some(i) = self.seg_row(ui, "rg", "ReplayGain", tr("Evens out loudness from the tags in your files. Album keeps an album's quiet songs quiet. Never louder than the peak allows."), &[tr("Off"), tr("Track||ReplayGain"), tr("Album")], ri, 72.0) {
            self.settings.playback.replay_gain = [Rg::Off, Rg::Track, Rg::Album][i];
        }
        let pre = [-6.0, -3.0, 0.0, 3.0, 6.0];
        let pi = pre.iter().position(|p| (*p - self.settings.playback.preamp).abs() < 0.01).unwrap_or(2);
        if let Some(i) = self.seg_row(ui, "preamp", tr("Pre-amp"), tr("Added to songs that have ReplayGain tags."), &["−6\u{a0}dB", "−3\u{a0}dB", "0\u{a0}dB", "+3\u{a0}dB", "+6\u{a0}dB"], pi, 64.0) {
            self.settings.playback.preamp = pre[i];
        }
        if self.toggle_row(
            ui,
            "boost",
            tr("Volume boost"),
            tr("Lets the volume go up to 125% for quiet recordings. A limiter keeps the loud parts from clipping."),
            self.settings.playback.boost,
        ) {
            self.settings.playback.boost = !self.settings.playback.boost;
        }

        self.section_title(ui, tr("Lyrics"));
        if self.toggle_row(
            ui,
            "lyrics-online",
            tr("Find lyrics online"),
            tr("For songs without a .lrc file or lyrics in their tags, ask LRCLIB (lrclib.net) by title, artist, album and length. Answers are kept, so each song is asked about once."),
            self.settings.playback.lyrics_online,
        ) {
            self.settings.playback.lyrics_online = !self.settings.playback.lyrics_online;
        }
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
        let p = ui.painter();
        let note = if self.settings.playback.crossfade > 0.0 {
            tr("Songs that don't fade still play gaplessly: one ends on the exact sample where the next begins.")
        } else {
            tr("Songs play gaplessly: one ends on the exact sample where the next begins.")
        };
        w::put(p, w::line(p, note, w::font(12.0), t.p.ink_faint, r.width()), r.left(), r.center().y);
    }

    // ---------- equalizer ----------

    fn prefs_eq(&mut self, ui: &mut Ui) {
        let t = self.t;
        ui.add_space(SPACE_4);
        let wdt = ui.available_width().min(640.0);
        let (card, _) = ui.allocate_exact_size(vec2(wdt, 16.0 + 36.0 + 16.0 + 180.0 + 16.0), Sense::hover());
        let p = ui.painter().clone();
        w::fill(&p, card, &t, t.c.corner, t.p.surface);
        w::edge(&p, card, &t, t.c.corner, Stroke::new(1.0, t.p.line));
        let head = Rect::from_min_size(card.min + vec2(16.0, 16.0), vec2(card.width() - 32.0, 36.0));
        self.icons.paint(ui.ctx(), &p, "eq", Rect::from_center_size(pos2(head.left() + 9.0, head.center().y), vec2(18.0, 18.0)), 18.0, t.p.ink);
        w::put(&p, w::line(&p, tr("Equalizer"), w::font_sb(14.0), t.p.ink, 120.0), head.left() + 26.0, head.center().y);
        let on = self.settings.playback.eq;
        let bands = self.settings.playback.bands;
        let preset = EQ_PRESETS.iter().position(|(_, g)| g.iter().zip(&bands).all(|(a, b)| (a - b).abs() < 0.01)).unwrap_or(usize::MAX);
        let names: Vec<&str> = EQ_PRESETS.iter().map(|p| tr(p.0)).collect();
        let sr = Rect::from_min_size(pos2(head.left() + 130.0, head.top()), vec2((head.width() - 130.0 - 100.0).min(320.0), 36.0));
        voice::about(ui.ctx(), tr("Equalizer"));
        if let Some(i) = w::segmented(ui, &t, "eq-preset", sr, &names, preset) {
            self.settings.playback.bands = EQ_PRESETS[i].1;
            self.settings.playback.eq = true;
        }
        let trk = Rect::from_min_size(pos2(head.right() - 84.0, head.top()), vec2(44.0, 36.0));
        voice::about(ui.ctx(), tr("Equalizer"));
        if w::toggle(ui, &t, "eq-on", trk, on, t.p.accent, t.p.on_accent) {
            self.settings.playback.eq = !on;
        }
        // The switch and the bands say what these words do.
        voice::silent(&p);
        w::put(&p, w::line(&p, tr("On||glow, equalizer"), w::font(13.0), t.p.ink_muted, 40.0), trk.right() + 6.0, trk.center().y);

        // .og-eq-field: the scale, ten bands and the curve through them.
        let field = Rect::from_min_size(pos2(card.left() + 16.0, head.bottom() + 16.0), vec2(card.width() - 32.0, 180.0));
        p.rect_filled(field, t.c.corner_sm, t.p.surface_sunken);
        let inner = Rect::from_min_max(field.min + vec2(SPACE_2, SPACE_2), field.max - vec2(SPACE_2, 0.0));
        let slide_h = inner.height() - 24.0;
        let faint = if on { t.p.ink_faint } else { alpha(t.p.ink_faint, 0.5) };
        for (k, label) in ["+12", "0", "−12"].iter().enumerate() {
            let y = inner.top() + 7.0 + k as f32 * (slide_h - 14.0) / 2.0;
            w::put_right(&p, w::line(&p, label, w::mono(10.5), faint, 40.0), inner.left() + 40.0, y);
        }
        let band_w = (inner.width() - 48.0) / 10.0;
        let mut pts = Vec::new();
        for i in 0..10 {
            let cx = inner.left() + 48.0 + band_w * (i as f32 + 0.5);
            let sr = Rect::from_center_size(pos2(cx, inner.top() + slide_h / 2.0), vec2(20.0, slide_h));
            voice::about(ui.ctx(), &format!("{} Hz", EQ_LABELS[i]));
            if let Some(v) = w::vslider(ui, &t, &format!("eq-{i}"), sr, bands[i], EQ_RANGE, on) {
                self.settings.playback.bands[i] = v;
                self.settings.playback.eq = true;
            }
            w::put(&p, w::line(&p, EQ_LABELS[i], w::mono(10.5), faint, band_w), cx - w::line(&p, EQ_LABELS[i], w::mono(10.5), faint, band_w).size().x / 2.0, inner.bottom() - 12.0);
            let track_h = slide_h - 14.0;
            pts.push(pos2(cx, sr.center().y - bands[i] / EQ_RANGE * track_h / 2.0));
        }
        voice::close(&p);
        let curve: Vec<egui::Pos2> = smooth(&pts);
        p.add(egui::Shape::line(curve, Stroke::new(2.0, alpha(t.p.accent, if on { 0.6 } else { 0.3 }))));

        ui.add_space(SPACE_3);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        let p = ui.painter();
        let note = tr("Heard at once while you play. Boosts come with matching headroom, so nothing clips.");
        w::put(p, w::line(p, note, w::font(12.0), t.p.ink_faint, r.width()), r.left(), r.center().y);
    }

    // ---------- audiobooks ----------

    fn prefs_books(&mut self, ui: &mut Ui) {
        let _unplaced = ongaku_problems::unplaced();
        self.section_title(ui, tr("Listening"));
        let labels: Vec<String> = SKIPS.iter().map(|s| fill("{s} s", &[("s", s)])).collect();
        let labels: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        let bi = SKIPS.iter().position(|s| *s == self.settings.books.skip_back).unwrap_or(2);
        if let Some(i) = self.seg_row(ui, "skip-back", tr("Back button"), tr("How far back the button and the Previous media key go."), &labels, bi, 64.0) {
            self.settings.books.skip_back = SKIPS[i];
        }
        let fi = SKIPS.iter().position(|s| *s == self.settings.books.skip_forward).unwrap_or(2);
        if let Some(i) = self.seg_row(ui, "skip-fwd", tr("Forward button"), tr("How far forward the button and the Next media key go."), &labels, fi, 64.0) {
            self.settings.books.skip_forward = SKIPS[i];
        }
        let labels: Vec<String> = REWINDS.iter().map(|s| if *s == 0 { tr("Off").into() } else { fill("{s} s", &[("s", s)]) }).collect();
        let labels: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        let ri = REWINDS.iter().position(|s| *s == self.settings.books.rewind).unwrap_or(2);
        if let Some(i) = self.seg_row(ui, "rewind", tr("Rewind on resume"), tr("Resume a little before where you stopped, to catch the sentence again."), &labels, ri, 60.0) {
            self.settings.books.rewind = REWINDS[i];
        }
        let speeds = super::books::SPEEDS;
        let labels: Vec<String> = speeds.iter().map(|s| super::books::fmt_speed(*s)).collect();
        let labels: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        let si = speeds.iter().position(|s| (*s - self.settings.books.speed).abs() < 0.001).unwrap_or(1);
        if let Some(i) = self.seg_row(ui, "book-speed", tr("Starting speed"), tr("For a book you haven't started. Each book then keeps its own speed."), &labels, si, 60.0) {
            self.settings.books.speed = speeds[i];
        }
    }

    // ---------- keys ----------

    fn prefs_keys(&mut self, ui: &mut Ui) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        // Recording: the next keys pressed become the binding. Esc cancels, Backspace clears.
        if let Some((id, global)) = self.prefs.capture {
            let combo = ctx.input(Combo::from_input);
            if let Some(c) = combo {
                let map = if global { &mut self.settings.keys.global } else { &mut self.settings.keys.app };
                match c.key {
                    egui::Key::Escape if !c.ctrl && !c.alt && !c.shift => {}
                    egui::Key::Backspace | egui::Key::Delete if !c.ctrl && !c.alt && !c.shift => {
                        map.insert(id.to_string(), String::new());
                    }
                    _ if global && !c.ctrl && !c.alt => {
                        self.toast(tr("Hotkeys that work everywhere need Ctrl or Alt"), None);
                    }
                    _ => {
                        // One action per keys: take them from any other action that had them.
                        let label = c.label();
                        let defaults = keys::bindings(map, global);
                        for (other, b) in defaults {
                            if other != id && b == Some(c) {
                                map.insert(other.to_string(), String::new());
                            }
                        }
                        map.insert(id.to_string(), label);
                    }
                }
                self.prefs.capture = None;
                ctx.input_mut(|i| i.events.clear());
            }
        }
        self.section_title(ui, tr("Hotkeys"));
        if self.toggle_row(ui, "global-keys", tr("Work everywhere"), tr("The keys in the right column work while another app is in front. Media keys always do."), self.settings.keys.global_on) {
            self.settings.keys.global_on = !self.settings.keys.global_on;
        }
        let taken = self.global_keys.as_ref().map(|g| g.taken.lock().unwrap().clone()).unwrap_or_default();
        if self.settings.keys.global_on && !taken.is_empty() {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
            let p = ui.painter();
            let msg = {
                let all: Vec<String> = taken.iter().map(|k| ongaku_words::keys(k)).collect();
                if all.len() == 1 { fill("Another app already uses {keys}. Pick other keys for it.", &[("keys", &all[0])]) } else { fill("Other apps already use {keys}. Pick other keys for them.", &[("keys", &ongaku_words::list(&all))]) }
            };
            w::put(p, w::line(p, &msg, w::font(12.0), t.p.danger, r.width()), r.left(), r.center().y);
        }
        // The table.
        let (hr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
        let col = 168.0;
        let x2 = hr.right() - col;
        let x1 = x2 - SPACE_3 - col;
        {
            let p = ui.painter();
            w::overline(p, &t, tr("Action"), hr.left(), hr.center().y);
            w::overline(p, &t, tr("In Ongaku"), x1 + 4.0, hr.center().y);
            w::overline(p, &t, tr("Everywhere"), x2 + 4.0, hr.center().y);
        }
        let app = keys::bindings(&self.settings.keys.app, false);
        let everywhere = keys::bindings(&self.settings.keys.global, true);
        for (k, (id, label, _, _)) in keys::ACTIONS.iter().enumerate() {
            let label = tr(label);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
            {
                let p = ui.painter();
                w::put(p, w::line(p, label, w::font(14.0), t.p.ink, x1 - r.left() - SPACE_3), r.left(), r.center().y);
                p.line_segment([pos2(r.left(), r.bottom() - 0.5), pos2(r.right(), r.bottom() - 0.5)], Stroke::new(1.0, alpha(t.p.line, 0.7)));
            }
            for (global, x, combo) in [(false, x1, app[k].1), (true, x2, everywhere[k].1)] {
                let kr = Rect::from_min_size(pos2(x, r.center().y - 15.0), vec2(col, 30.0));
                let resp = ui.interact(kr, ui.scope_id().with(("key", *id, global)), Sense::click());
                w::hover_cursor(ui, &resp);
                let recording = self.prefs.capture == Some((*id, global));
                let p = ui.painter();
                let dim = global && !self.settings.keys.global_on;
                p.rect_filled(kr, t.c.corner_sm, if recording { t.p.accent_soft } else { t.p.surface_sunken });
                p.rect_stroke(kr, t.c.corner_sm, Stroke::new(if recording { 2.0 } else { 1.0 }, if recording { t.p.focus } else if resp.hovered() { t.p.line_strong } else { t.p.line }), egui::StrokeKind::Inside);
                let (text, color) = if recording {
                    (tr("Press keys…").to_string(), t.p.ink)
                } else {
                    match combo {
                        Some(c) => (ongaku_words::keys(&c.label()), if dim { t.p.ink_faint } else { t.p.ink }),
                        None => ("—".to_string(), t.p.ink_faint),
                    }
                };
                w::put(p, w::line(p, &text, w::mono(12.0), color, col - 16.0), kr.left() + 10.0, kr.center().y);
                voice::name(&resp, &format!("{label}, {}: {text}", if global { tr("Everywhere") } else { tr("In Ongaku") }));
                let resp = resp.on_hover_text(tr("Click, then press the keys. Backspace clears, Esc cancels."));
                if resp.clicked() {
                    self.prefs.capture = if recording { None } else { Some((*id, global)) };
                }
            }
        }
        ui.add_space(SPACE_3);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        let (resp, br) = w::button(ui, &mut self.icons, &t, "reset-keys", pos2(r.left(), r.top()), tr("Reset keys"), None, false);
        if resp.clicked() {
            self.settings.keys.app.clear();
            self.settings.keys.global.clear();
            self.prefs.capture = None;
        }
        let p = ui.painter();
        let note = tr("Also fixed: Ctrl+1 to 8 pick a theme, Esc and Alt+Left go back, arrows, Enter and Delete work in lists.");
        w::put(p, w::line(p, note, w::font(12.0), t.p.ink_faint, r.width() - br.width() - SPACE_4), br.right() + SPACE_4, br.center().y);
    }

    // ---------- library and start-up ----------

    fn prefs_library(&mut self, ui: &mut Ui) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        for book in [false, true] {
            self.section_title(ui, if book { tr("Audiobook folders") } else { tr("Music folders") });
            let roots: Vec<std::path::PathBuf> = if book { self.settings.book_roots.clone() } else { self.settings.roots.clone() };
            let roots: Vec<_> = roots.into_iter().filter(|r| r.as_os_str() != crate::library::FAKE_ROOT).collect();
            if roots.is_empty() {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
                let msg = if book { tr("None yet. Any .m4b is a book wherever it is.") } else { tr("None yet.") };
                w::put(ui.painter(), w::line(ui.painter(), msg, w::font(13.0), t.p.ink_faint, r.width()), r.left(), r.center().y);
            }
            let mut remove = None;
            for (i, root) in roots.iter().enumerate() {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
                {
                    let p = ui.painter();
                    self.icons.paint(ui.ctx(), p, if book { "book" } else { "folder" }, Rect::from_center_size(pos2(r.left() + 9.0, r.center().y), vec2(18.0, 18.0)), 18.0, if book { t.p.book_ink } else { t.p.ink_muted });
                    w::put(p, w::line(p, &root.display().to_string(), w::font(14.0), t.p.ink, r.width() - 120.0), r.left() + 30.0, r.center().y);
                    p.line_segment([pos2(r.left(), r.bottom() - 0.5), pos2(r.right(), r.bottom() - 0.5)], Stroke::new(1.0, alpha(t.p.line, 0.7)));
                }
                let xr = Rect::from_center_size(pos2(r.right() - 18.0, r.center().y), vec2(32.0, 32.0));
                if w::icon_button(ui, &mut self.icons, &t, &format!("rm-{book}-{i}"), xr, "close", 16.0, false).on_hover_text(tr("Stop reading this folder (nothing is deleted)")).clicked() {
                    remove = Some(root.clone());
                }
            }
            ui.add_space(SPACE_2);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
            let (resp, _) = w::button(ui, &mut self.icons, &t, &format!("add-{book}"), pos2(r.left(), r.top()), if book { tr("Add audiobook folder") } else { tr("Add music folder") }, Some("plus"), false);
            if resp.clicked()
                && let Some(dir) = rfd::FileDialog::new().set_title(if book { "Add an audiobook folder" } else { "Add a music folder" }).pick_folder()
            {
                if book { self.add_book_folder(&ctx, dir) } else { self.add_folders(&ctx, vec![dir]) }
            }
            if let Some(root) = remove {
                self.remove_folder(&ctx, &root, book);
            }
        }

        ui.add_space(SPACE_2);
        if self.toggle_row(
            ui,
            "watch",
            tr("Watch folders"),
            tr("Songs and books added, changed or removed in these folders show up on their own while Ongaku is open."),
            self.settings.watch_folders,
        ) {
            self.settings.watch_folders = !self.settings.watch_folders;
        }

        self.section_title(ui, tr("Windows"));
        let r = self.pref_row(ui, tr("Open music with Ongaku"), tr("Only you can choose default apps. This opens Windows' page for Ongaku."), Self::button_room(ui, tr("Default apps")) + 20.0);
        let (resp, _) = w::button(ui, &mut self.icons, &t, "default-apps", pos2(r.right() - Self::button_room(ui, tr("Default apps")), r.top()), tr("Default apps"), Some("note"), false);
        if resp.clicked() {
            crate::shell::open("ms-settings:defaultapps?registeredAppUser=Ongaku");
        }

        self.prefs_import(ui);
        self.prefs_backups(ui);

        self.section_title(ui, tr("Start-up"));
        let si = STARTS.iter().position(|s| s.0 == self.settings.startup.view).unwrap_or(0);
        let labels: Vec<&str> = STARTS.iter().map(|s| tr(s.1)).collect();
        if let Some(i) = self.seg_row(ui, "start-view", tr("Open on"), tr("The page Ongaku shows when it starts."), &labels, si, 116.0) {
            self.settings.startup.view = STARTS[i].0.to_string();
        }
        if self.toggle_row(ui, "resume", tr("Resume where you were"), tr("Bring back the queue or the book, paused at the same second."), self.settings.startup.resume) {
            self.settings.startup.resume = !self.settings.startup.resume;
        }
        if self.toggle_row(
            ui,
            "remember-window",
            tr("Remember the window"),
            tr("Open at the size and place you left it, maximized or full screen (F11) if it was."),
            self.settings.window.remember,
        ) {
            self.settings.window.remember = !self.settings.window.remember;
        }
        let r = self.pref_row(ui, tr("Settings file"), tr("Everything on this page, in one settings.json you can back up or edit."), Self::button_room(ui, tr("Open folder")) + 20.0);
        let (resp, _) = w::button(ui, &mut self.icons, &t, "open-settings-dir", pos2(r.right() - Self::button_room(ui, tr("Open folder")), r.top()), tr("Open folder"), Some("folder"), false);
        if resp.clicked()
            && let Some(d) = crate::settings::dir()
        {
            let _ = std::fs::create_dir_all(&d);
            crate::shell::open(d);
        }
    }

    /// Stops reading a music or audiobook folder. Its files stay where they are.
    fn remove_folder(&mut self, ctx: &egui::Context, root: &std::path::Path, book: bool) {
        if book {
            self.settings.book_roots.retain(|r| r != root);
            self.save_settings();
            self.reload_library(ctx);
        } else {
            let roots: Vec<_> = self.settings.roots.iter().filter(|r| r.as_path() != root).cloned().collect();
            self.settings.roots = roots.clone();
            self.save_settings();
            self.loader = Some(if roots.is_empty() { crate::library::load_without_folders(self.book_spec(), ctx.clone()) } else { crate::library::load(roots, self.book_spec(), ctx.clone()) });
            self.scanning = Some((0, 0));
        }
        self.toast(&fill("Stopped reading {folder}", &[("folder", &root.display())]), None);
    }

    /// Opens Settings at a section.
    pub(crate) fn open_settings(&mut self) {
        self.search.clear();
        if self.settings.deck {
            self.settings.deck = false;
        }
        self.go(View::Settings);
    }
}

/// A smooth line through `pts` (the design's cubic with horizontal handles).
fn smooth(pts: &[egui::Pos2]) -> Vec<egui::Pos2> {
    let mut out = Vec::new();
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let dx = (b.x - a.x) / 2.0;
        let (c1, c2) = (pos2(a.x + dx, a.y), pos2(b.x - dx, b.y));
        for k in 0..=12 {
            let s = k as f32 / 12.0;
            let u = 1.0 - s;
            let p = a.to_vec2() * (u * u * u) + c1.to_vec2() * (3.0 * u * u * s) + c2.to_vec2() * (3.0 * u * s * s) + b.to_vec2() * (s * s * s);
            out.push(p.to_pos2());
        }
    }
    out
}
