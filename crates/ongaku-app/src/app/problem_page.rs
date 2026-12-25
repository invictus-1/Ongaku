//! Settings › Problems: what went wrong lately, as a list for people and as a report to copy. Both hold
//! only Ongaku's own words and a few numbers; see `ongaku_problems`.

use ongaku_words::{count, fill, key, tr};
use std::time::{Duration, Instant};

use egui::{Rect, Sense, Stroke, Ui, pos2, vec2};
use ongaku_problems::{Keeper, Shown};

use super::App;
use crate::theme::{SPACE_2, SPACE_3, SPACE_4, Theme};
use crate::ui as w;

#[derive(Default)]
pub(crate) struct ProblemPage {
    seen: Option<Seen>,
    /// What the last click did, until the list changes.
    said: &'static str,
}

/// What the log said a moment ago.
struct Seen {
    at: Instant,
    on: bool,
    list: Vec<Shown>,
    report: String,
}

const ABOUT: &str = key("When something goes wrong, Ongaku writes down what, when, and in which part of the app, so it's easier to fix. It never writes down songs, artists, books, folders, or anything you typed. Most problems are written down only once in a few days, however often they happen. The list stays on this PC, and entries older than 30 days are removed.");
const NOT_COPIED: &str = key("That didn't work, as another program is using the clipboard. Wait a moment and try again.");
const STUCK: &str = key("That didn't work, so nothing has changed. Another program may be using the file with the list. Wait a moment and try again.");

impl App {
    /// The last run ended without closing: says so once, after anything more pressing.
    pub(crate) fn ended_badly_notice(&mut self) {
        if self.ended_badly && self.perf.frames > 60 && self.toast.is_none() {
            self.ended_badly = false;
            self.toast(tr("Ongaku ended without closing last time. Settings, Problems has a list of what went wrong."), None);
        }
    }

    pub(super) fn prefs_problems(&mut self, ui: &mut Ui) {
        let t = self.t;
        let page = &mut self.prefs.problems;
        if page.seen.as_ref().is_none_or(|s| s.at.elapsed() > Duration::from_secs(2)) {
            let (list, report) = (ongaku_problems::list(), ongaku_problems::report());
            // "Copied" and "Deleted" are about what was on the screen then.
            if page.seen.as_ref().is_some_and(|s| s.report != report) {
                page.said = "";
            }
            page.seen = Some(Seen { at: Instant::now(), on: ongaku_problems::is_on(), list, report });
        }
        ui.ctx().request_repaint_after(Duration::from_secs(2));
        let Some(seen) = self.prefs.problems.seen.take() else { return };
        let said = self.prefs.problems.said;

        self.section_title(ui, tr("Problems"));
        words(ui, &t, tr(ABOUT), 13.0, t.p.ink_muted);
        ui.add_space(SPACE_3);
        let why = match ongaku_problems::keeper() {
            Keeper::Here => None,
            Keeper::Another => Some(tr("This Ongaku writes nothing down, as another one was still open when it started. Close both and open Ongaku again.")),
            Keeper::Administrator => Some(tr("This Ongaku writes nothing down, as it runs as administrator.")),
            Keeper::Nobody => Some(tr("This Ongaku writes nothing down, as it can't write to its own folder.")),
        };
        if let Some(why) = why {
            words(ui, &t, why, 14.0, t.p.ink);
            self.prefs.problems.seen = Some(seen);
            return;
        }
        if seen.list.is_empty() {
            words(ui, &t, if seen.on { tr("Nothing has gone wrong lately.") } else { tr("Recording is off.") }, 14.0, t.p.ink);
        }
        for e in &seen.list {
            entry(ui, &t, e);
        }
        let mut again = false;
        if !seen.list.is_empty() {
            self.section_title(ui, tr("Report"));
            words(ui, &t, tr("This is all that gets copied. Ongaku never sends it: paste it wherever you ask for help."), 13.0, t.p.ink_muted);
            ui.add_space(SPACE_2);
            card(ui, &t, &[(seen.report.trim_end(), 12.0, false, t.p.ink)]);
        }
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        let mut x = r.left();
        if !seen.list.is_empty() {
            let (copy, br) = w::button(ui, &mut self.icons, &t, "copy-report", pos2(x, r.top()), tr("Copy report"), None, true);
            if copy.clicked() {
                self.prefs.problems.said = if crate::shell::copy(&seen.report) { key("Copied.") } else { NOT_COPIED };
            }
            let (clear, br) = w::button(ui, &mut self.icons, &t, "clear-problems", pos2(br.right() + SPACE_2, r.top()), tr("Delete all"), None, false);
            if clear.clicked() {
                self.prefs.problems.said = if ongaku_problems::clear() { key("Deleted.") } else { STUCK };
                again = true;
            }
            x = br.right() + SPACE_4;
        }
        let failed = said == STUCK || said == NOT_COPIED;
        if !said.is_empty() && !failed {
            w::put(ui.painter(), w::line(ui.painter(), tr(said), w::font_sb(13.0), t.p.ink, 160.0), x, r.top() + 18.0);
        }
        if failed {
            words(ui, &t, tr(said), 13.0, t.p.danger);
        }
        self.section_title(ui, tr("Recording"));
        if self.toggle_row(ui, "keep-problems", tr("Keep a list of problems"), tr("Turning it off also deletes the list."), seen.on) {
            let done = ongaku_problems::set_on(!seen.on);
            self.prefs.problems.said = match (done, seen.on) {
                (false, _) => STUCK,
                (true, true) if !seen.list.is_empty() => key("Deleted."),
                _ => "",
            };
            again = true;
        }
        // After a click the log is asked again, in the next frame.
        if !again {
            self.prefs.problems.seen = Some(seen);
        } else {
            ui.ctx().request_repaint();
        }
    }
}

/// A paragraph over the whole width, no wider than reads well.
fn words(ui: &mut Ui, t: &Theme, text: &str, size: f32, color: egui::Color32) {
    let g = ui.painter().layout(text.to_string(), w::font(size), color, ui.available_width().min(720.0));
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y + 4.0), Sense::hover());
    ui.painter().galley(r.min, g, t.p.ink);
}

/// Lines of text (size, bold, colour) in a box as high as they need.
fn card(ui: &mut Ui, t: &Theme, lines: &[(&str, f32, bool, egui::Color32)]) {
    let width = ui.available_width().min(720.0);
    let pad = 14.0;
    let p = ui.painter().clone();
    let lines: Vec<_> = lines.iter().map(|(text, size, bold, color)| p.layout(text.to_string(), if *bold { w::font_sb(*size) } else { w::font(*size) }, *color, width - 2.0 * pad)).collect();
    let high = lines.iter().map(|g| g.size().y + 3.0).sum::<f32>() - 3.0 + 2.0 * pad;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), high + SPACE_2), Sense::hover());
    let r = Rect::from_min_size(r.min, vec2(width, high));
    w::fill(&p, r, t, t.c.corner_sm, t.p.surface);
    w::edge(&p, r, t, t.c.corner_sm, Stroke::new(1.0, t.p.line));
    let mut y = r.top() + pad;
    for g in lines {
        let h = g.size().y;
        p.galley(pos2(r.left() + pad, y), g, t.p.ink);
        y += h + 3.0;
    }
}

fn entry(ui: &mut Ui, t: &Theme, e: &Shown) {
    let when = if e.times > 1 { format!("{}  ·  {}", e.when, count("{n} times", e.times as u64, &[])) } else { e.when.clone() };
    let detail = if e.detail.is_empty() { String::new() } else { format!("{}  ·  ", e.detail) };
    let small = format!("{}  ·  {detail}{}  ·  Ongaku {}", fill("code {n}", &[("n", &e.code)]), e.spot, e.version);
    card(ui, t, &[(tr(e.place), 14.0, true, t.p.ink), (&when, 12.0, false, t.p.ink_faint), (tr(e.what), 13.0, false, t.p.ink), (tr(e.fix), 13.0, false, t.p.ink_muted), (&small, 12.0, false, t.p.ink_faint)]);
}
