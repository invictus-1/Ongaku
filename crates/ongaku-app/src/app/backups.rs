//! Settings › Library › Backups: the library in use and its backups side by side, with their date and
//! what they hold. The listener chooses; nothing is merged or cleared.

use ongaku_words::{count, fill, key, tr};
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
use egui::{Rect, Sense, Ui, pos2, vec2};

use super::App;
use crate::store::{Holds, Kind, Shelf};
use crate::theme::{SPACE_2, SPACE_3};
use crate::ui as w;

#[derive(Default)]
pub(crate) struct Backups {
    /// As last read, and when.
    seen: Option<(Instant, Vec<Shelf>)>,
    job: Option<Receiver<Vec<Shelf>>>,
    /// The one "Use this one" was pressed for.
    asked: Option<Shelf>,
    /// The self-test's picture of the question.
    pub(crate) ask_first: bool,
    /// Bring the section into view.
    pub(crate) show: bool,
    /// That was asked for before the list was there.
    waited: bool,
}

const ABOUT: &str = key("Ongaku keeps copies of its library: likes, playlists, play counts and places in books. If something has gone missing, you can go back to one of them. Your music files are never touched.");

fn title(kind: Kind) -> &'static str {
    match kind {
        Kind::Now => tr("The library in use now"),
        Kind::Daily => tr("Daily backup"),
        Kind::Older => tr("Older backup"),
        Kind::Before => tr("In use before you went back to a backup"),
        Kind::Moved => tr("Before songs were found in another folder"),
        Kind::Emptied => tr("Set aside, as it had no listening in it"),
    }
}

fn holds(h: &Holds) -> String {
    [
        count("{n} songs", h.songs as u64, &[]),
        count("{n} plays", h.plays as u64, &[]),
        count("{n} likes", h.likes as u64, &[]),
        count("{n} playlists", h.playlists as u64, &[]),
    ]
    .join("  ·  ")
}

/// "12 December 2026, 14:05", from seconds since 1970 in local time.
fn date(local: i64) -> String {
    let (days, secs) = (local.div_euclid(86_400), local.rem_euclid(86_400));
    // Days since 1 March of the year 0, in spans of 400 years.
    let z = days + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, (mp + 2) % 12);
    let year = yoe + era * 400 + i64::from(month < 2);
    format!("{}, {:02}:{:02}", ongaku_words::date_long(year, month as usize, day), secs / 3600, secs % 3600 / 60)
}

impl App {
    /// Opens Settings where the backups are.
    pub(crate) fn show_backups(&mut self) {
        self.open_settings();
        self.prefs.section = super::prefs::LIBRARY;
        self.prefs.backups = Backups { show: true, ..Default::default() };
    }

    pub(super) fn prefs_backups(&mut self, ui: &mut Ui) {
        let t = self.t;
        let b = &mut self.prefs.backups;
        if let Some(list) = b.job.as_ref().and_then(|j| j.try_recv().ok()) {
            if b.ask_first {
                b.asked = list.iter().find(|s| s.kind == Kind::Daily).cloned();
            }
            (b.seen, b.job) = (Some((Instant::now(), list)), None);
            // Its rows are there now: the section moves into view with them.
            b.show |= b.waited;
        }
        // Counting a big library takes a moment, so another thread does it.
        if b.job.is_none() && b.seen.as_ref().is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(60)) {
            let (tx, rx) = crossbeam_channel::bounded(1);
            let ctx = ui.ctx().clone();
            let _ = std::thread::Builder::new().name("ongaku-backups".into()).spawn(move || {
                let _ = tx.send(crate::store::shelf(&crate::store::data_dir()));
                ctx.request_repaint();
            });
            b.job = Some(rx);
        }
        let top = ui.cursor().min;
        self.section_title(ui, tr("Backups"));
        self.backup_words(ui, tr(ABOUT), t.p.ink_muted);
        ui.add_space(SPACE_2);
        let Some((at, list)) = self.prefs.backups.seen.take() else {
            self.backup_words(ui, tr("Looking…"), t.p.ink_faint);
            self.prefs.backups.waited |= std::mem::take(&mut self.prefs.backups.show);
            return;
        };
        let local = super::books::local_offset();
        let now = super::books::now_secs();
        let days = list.iter().filter(|s| s.kind == Kind::Daily).map(|s| (now - s.at) / 86_400).max();
        if let Some(d) = days.filter(|&d| d >= 3) {
            self.backup_words(ui, &count("The last daily backup is {n} days old. Check that the disk isn't full.", d as u64, &[]), t.p.danger);
        }
        let mut chosen = None;
        for (i, s) in list.iter().enumerate() {
            let what = s.holds.as_ref().map_or(tr("It can't be read.").to_string(), holds);
            let asked = self.prefs.backups.asked.as_ref() == Some(s);
            let r = self.pref_row(ui, title(s.kind), &format!("{}\n{what}", date(s.at + local)), 150.0);
            if s.kind != Kind::Now && s.holds.is_some() && !asked {
                let width = w::button_width(ui.painter(), tr("Use this one"), false);
                let (resp, _) = w::button(ui, &mut self.icons, &t, &format!("backup-{i}"), pos2(r.right() - width, r.top()), tr("Use this one"), None, false);
                if resp.clicked() {
                    self.prefs.backups.asked = Some(s.clone());
                }
            }
            if asked {
                let marks = ui.painter().clone();
                ongaku_voice::open(&marks, egui::accesskit::Role::AlertDialog, tr("Use this one"));
                ui.add_space(SPACE_2);
                self.backup_words(ui, tr("Go back to this one? Ongaku closes and opens again with it. The library in use now is kept and stays in this list, so you can come back to it. What you liked, listened to or put in playlists since then is only in that one."), t.p.ink);
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
                let (yes, br) = w::button(ui, &mut self.icons, &t, "backup-yes", r.min, tr("Use it and restart"), None, true);
                let (no, _) = w::button(ui, &mut self.icons, &t, "backup-no", pos2(br.right() + SPACE_3, r.top()), tr("Cancel"), None, false);
                ongaku_voice::first(&no);
                ongaku_voice::close(&marks);
                if yes.clicked() {
                    chosen = Some(s.name.clone());
                }
                if no.clicked() || yes.clicked() {
                    self.prefs.backups.asked = None;
                }
            }
        }
        if list.len() < 2 {
            self.backup_words(ui, tr("There is no backup yet. Ongaku makes one every day."), t.p.ink_faint);
        }
        self.prefs.backups.seen = Some((at, list));
        if std::mem::take(&mut self.prefs.backups.show) {
            ui.scroll_to_rect(Rect::from_min_max(top, ui.cursor().min.max(top)), Some(egui::Align::Min));
        }
        if let Some(name) = chosen {
            self.use_backup(ui.ctx(), &name);
        }
    }

    /// Notes the choice and starts Ongaku again: only then is no part of it using the library.
    fn use_backup(&mut self, ctx: &egui::Context, name: &str) {
        let dir = crate::store::data_dir();
        self.save_settings();
        self.save_all();
        let started = crate::store::choose(&dir, name).and_then(|()| crate::single::make_way(|| crate::shell::start(&std::env::current_exe()?)));
        match started {
            Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => {
                crate::store::unchoose(&dir);
                self.toast(&fill("That didn't work, and nothing was changed: {error}", &[("error", &e)]), None);
            }
        }
    }

    fn backup_words(&self, ui: &mut Ui, text: &str, color: egui::Color32) {
        let g = ui.painter().layout(text.to_string(), w::font(13.0), color, ui.available_width().min(720.0));
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y + 6.0), Sense::hover());
        ui.painter().galley(r.min, g, color);
    }
}

#[test]
fn dates_are_right() {
    assert_eq!(date(0), "1 January 1970, 00:00");
    assert_eq!(date(951_782_400), "29 February 2000, 00:00");
    assert_eq!(date(1_797_964_545), "22 December 2026, 18:35");
    assert_eq!(date(1_798_761_599), "31 December 2026, 23:59");
    assert_eq!(date(1_798_761_600), "1 January 2027, 00:00");
}
