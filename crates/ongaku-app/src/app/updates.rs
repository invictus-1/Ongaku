//! Updates: a check against GitHub's releases (twice a day while Ongaku is open, if wanted, or by
//! hand in Settings › Updates), a card offering a newer release (Update now, Later, Skip this
//! version), and the release downloaded and put in place, then a restart.

use ongaku_words::{decimal, fill, key, tr};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
use egui::{Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use ongaku_problems::{Detail, Problem, note};

use super::App;
use crate::theme::{SPACE_2, SPACE_3, SPACE_4};
use crate::ui as w;

/// Said once when SQLite finds damage deeper inside a library that opened.
const DEEPER: &str = key("Part of Ongaku's library, or its backup, is damaged, so some likes, playlists or book places may be missing. Your music and book files themselves are fine. Settings › Problems has more.");
use crate::update::{self, Release};

/// A check by itself happens at most this often (twice a day).
const EVERY: i64 = 12 * 3600;
/// "Later" keeps the card away this long for that version.
const LATER: i64 = 20 * 3600;
/// How often an open Ongaku looks at whether a check is due.
const LOOK: Duration = Duration::from_secs(10 * 60);
const CARD_W: f32 = 380.0;

#[derive(Default)]
pub(crate) struct Updates {
    checking: Option<Receiver<Result<Option<Release>, String>>>,
    /// The last answer, when it came, and whether nobody asked for it (the start-up check).
    pub(crate) result: Option<(Result<Option<Release>, String>, Instant)>,
    quiet: bool,
    download: Option<Download>,
    /// The card offering the newer release, and since when it shows.
    pub(crate) card: Option<Instant>,
    /// Update now: install and restart as soon as the download is in.
    auto: bool,
    /// The version the listener chose to skip ("0.3.2").
    skipped: Option<String>,
    /// When to see again whether a check is due.
    next_look: Option<Instant>,
}

struct Download {
    /// What's being downloaded: a later check can show a different release.
    asset: update::Asset,
    got: Arc<AtomicU64>,
    size: u64,
    rx: Receiver<Result<PathBuf, String>>,
    /// The file, once it's in, or what went wrong.
    done: Option<Result<PathBuf, String>>,
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl App {
    /// Starts a check on a worker thread; `quiet` ones only speak up when there's news.
    pub(crate) fn check_updates(&mut self, ctx: &egui::Context, quiet: bool) {
        if self.updates.checking.is_some() {
            return;
        }
        let (tx, rx) = crossbeam_channel::bounded(1);
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new().name("ongaku-update".into()).spawn(move || {
            let _ = tx.send(update::latest());
            ctx.request_repaint();
        });
        if spawned.is_ok() {
            self.updates.checking = Some(rx);
            self.updates.quiet = quiet;
            if let Some(s) = &self.store {
                s.set("update-checked", &now().to_string());
            }
        }
    }

    /// Once a frame: a check when one is due, and answers from the workers.
    pub(crate) fn updates_poll(&mut self, ctx: &egui::Context) {
        // A still window draws nothing until the mouse moves: keep going until what's below runs.
        if self.perf.frames < 30 && !self.testing {
            ctx.request_repaint();
        }
        if self.perf.frames == 30 && !self.testing {
            update::tidy();
            update::note_installed();
            self.updates.skipped = self.store.as_ref().and_then(|s| s.get("update-skip"));
            // A settings file that didn't fully read, or a library that was repaired: say so, once.
            if let Some(n) = crate::settings::load_note() {
                let old = crate::store::set_aside_library().filter(|p| p.is_file());
                self.toast(&n, old.map(super::Undo::ShowOld));
            }
        }
        // A damaged part of the library: how much of it couldn't be read, once all of it was tried.
        if self.perf.frames > 30 && self.loaded && self.toast.is_none() && self.unread.any() {
            let words = std::mem::take(&mut self.unread).words();
            crate::store::damage_news();
            self.toast(&words, Some(super::Undo::Backups));
        }
        // Damage SQLite found later, deeper inside a library that opened: once, when nothing else is
        // being said.
        if self.perf.frames > 30 && !self.testing && self.toast.is_none() && !self.unread.any() && crate::store::damage_news() {
            self.toast(tr(DEEPER), Some(super::Undo::Backups));
        }
        // At start, then every ten minutes: a quiet check once the last is twelve hours old, so
        // an Ongaku left open for days still hears of a new release.
        if self.perf.frames >= 30 && !self.testing && self.settings.startup.check_updates {
            if self.updates.next_look.is_none_or(|n| Instant::now() >= n) {
                let last = self.store.as_ref().and_then(|s| s.get("update-checked")).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
                if now() - last > EVERY {
                    self.check_updates(ctx, true);
                }
                self.updates.next_look = Some(Instant::now() + LOOK);
            }
            if let Some(n) = self.updates.next_look {
                ctx.request_repaint_after(n.saturating_duration_since(Instant::now()));
            }
        }
        if let Some(rx) = &self.updates.checking
            && let Ok(r) = rx.try_recv()
        {
            self.updates.checking = None;
            if self.updates.quiet
                && let Ok(Some(rel)) = &r
                && self.offer(rel)
            {
                self.updates.card = Some(Instant::now());
            }
            // A download of another release than the one now shown is dropped.
            if let (Some(d), Ok(Some(rel))) = (&self.updates.download, &r)
                && rel.asset.as_ref().map(|a| &a.url) != Some(&d.asset.url)
            {
                self.updates.download = None;
            }
            self.updates.result = Some((r, Instant::now()));
        }
        if let Some(d) = &mut self.updates.download
            && d.done.is_none()
            && let Ok(r) = d.rx.try_recv()
        {
            d.done = Some(r);
        }
        // Update now: in place and restarted once it's in.
        if self.updates.auto
            && let Some(d) = &self.updates.download
            && let Some(done) = &d.done
        {
            self.updates.auto = false;
            if let Ok(file) = done {
                let file = file.clone();
                self.finish_update(ctx, file);
            }
        }
        if self.updates.download.as_ref().is_some_and(|d| d.done.is_none()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    /// Whether the card should offer `rel`: newer, something to install, not skipped, and not
    /// put off with Later in the last 20 hours.
    fn offer(&self, rel: &Release) -> bool {
        if !rel.newer() || rel.asset.is_none() {
            return false;
        }
        let label = rel.label();
        if self.updates.skipped.as_deref() == Some(label.as_str()) {
            return false;
        }
        let later = self.store.as_ref().and_then(|s| s.get("update-later"));
        let put_off = later.as_deref().and_then(|v| v.split_once(' ')).is_some_and(|(v, until)| v == label && until.parse::<i64>().is_ok_and(|u| now() < u));
        !put_off
    }

    /// A newer release is known and not skipped: Settings wears a dot.
    pub(crate) fn update_waiting(&self) -> bool {
        match &self.updates.result {
            Some((Ok(Some(r)), _)) => r.newer() && self.updates.skipped.as_deref() != Some(r.label().as_str()),
            _ => false,
        }
    }

    /// The card offering a newer release, at the bottom right above the player (`anchor` is
    /// where toasts sit). It stays until it's answered.
    pub(crate) fn update_card(&mut self, ui: &mut Ui, win: Rect, anchor: Pos2) {
        let Some(since) = self.updates.card else { return };
        let rel = match &self.updates.result {
            Some((Ok(Some(r)), _)) if r.newer() => r.clone(),
            _ => {
                self.updates.card = None;
                return;
            }
        };
        let Some(asset) = rel.asset.clone() else { return };
        let t = self.t;
        let ctx = ui.ctx().clone();
        let label = rel.label();
        let pad = 20.0;
        let inner_w = CARD_W - 2.0 * pad;
        let p0 = ui.painter().clone();
        // The first few points of the notes.
        let notes: Vec<String> = update::plain_notes(&rel.notes).into_iter().filter(|l| l.starts_with('•')).collect();
        let shown: Vec<_> = notes.iter().take(4).map(|l| p0.layout(l.clone(), w::font(13.0), t.p.ink_muted, inner_w)).collect();
        let more = notes.len() > shown.len();
        let notes_h: f32 = shown.iter().map(|g| g.size().y + 4.0).sum::<f32>() + if more { 20.0 } else { 0.0 };
        let state = self.updates.download.as_ref().map(|d| (d.done.clone(), d.got.load(Ordering::Relaxed), d.size));
        // "Skip this version" is a quiet link beside the buttons, or under them where the words are longer.
        let skip_w = w::line(&p0, tr("Skip this version"), w::font(12.0), t.p.ink_faint, inner_w).size().x;
        let skip_under = w::button_width(&p0, tr("Update now"), true) + SPACE_2 + w::button_width(&p0, tr("Later"), false) + 8.0 + skip_w > inner_w;
        // A line under the buttons while downloading, or for what went wrong.
        let under = match &state {
            None if skip_under => 26.0,
            Some((None, _, _)) | Some((Some(Err(_)), _, _)) => 26.0,
            _ => 0.0,
        };
        let h = pad + 14.0 + 8.0 + 30.0 + 6.0 + 16.0 + if shown.is_empty() { 0.0 } else { 12.0 + notes_h } + 16.0 + 36.0 + under + pad;
        // In from below, eased; at once with motion off.
        let k = if crate::motion::on() { (since.elapsed().as_secs_f32() / 0.45).min(1.0) } else { 1.0 };
        if k < 1.0 {
            ctx.request_repaint();
        }
        let e = crate::motion::ease_out(k);
        let bottom = (anchor.y + 16.0).min(win.bottom() - 16.0);
        let card = Rect::from_min_size(pos2(win.right() - 24.0 - CARD_W, bottom - h + 24.0 * (1.0 - e)), vec2(CARD_W, h));
        let mut p = p0.clone();
        p.multiply_opacity(e);
        // The card takes the pointer: nothing underneath reacts through it.
        let _ = ui.interact(card, ui.scope_id().with("update-card"), Sense::CLICK | Sense::DRAG);
        ongaku_voice::cover(&p0, card);
        ongaku_voice::status(&p0, "update", card, tr("Update available"));
        ongaku_voice::open(&p0, egui::accesskit::Role::Dialog, tr("Update available"));
        p.add(egui::Shape::rect_filled(card.translate(vec2(0.0, 6.0)).expand(2.0), t.c.corner, crate::theme::alpha(egui::Color32::BLACK, 0.18)));
        w::fill(&p, card, &t, t.c.corner, t.p.surface_raised);
        w::edge(&p, card, &t, t.c.corner, Stroke::new(1.0, t.p.line_strong));
        let x = card.left() + pad;
        let mut y = card.top() + pad;
        w::overline(&p, &t, tr("Update available"), x, y + 7.0);
        let close = Rect::from_center_size(pos2(card.right() - pad - 8.0, y + 7.0), vec2(28.0, 28.0));
        let mut later = w::icon_button(ui, &mut self.icons, &t, "update-card-close", close, "close", 14.0, false).on_hover_text(tr("Later")).clicked();
        y += 14.0 + 8.0;
        let title = w::display(&p, &t, &format!("Ongaku {label}"), 24.0, x, y, inner_w, t.p.accent_ink);
        y = title.bottom() + 6.0;
        let (a, b, c) = update::current();
        let when = {
            let have = fill("You have {version}", &[("version", &format!("{a}.{b}.{c}"))]);
            if rel.date.is_empty() { have } else { format!("{have} · {}", fill("released {date}", &[("date", &super::stats::nice_date(&rel.date))])) }
        };
        w::put(&p, w::line(&p, &when, w::font(12.0), t.p.ink_faint, inner_w), x, y + 8.0);
        y += 16.0;
        if !shown.is_empty() {
            y += 12.0;
            for g in shown {
                let gh = g.size().y;
                p.galley(pos2(x, y), g, t.p.ink_muted);
                y += gh + 4.0;
            }
            if more {
                w::put(&p, w::line(&p, tr("…and more in Settings › Updates"), w::font(12.0), t.p.ink_faint, inner_w), x, y + 8.0);
                y += 20.0;
            }
        }
        y += 16.0;
        let mut skip = false;
        match state {
            None => {
                let (go, gr) = w::button(ui, &mut self.icons, &t, "update-card-go", pos2(x, y), tr("Update now"), Some("check"), true);
                if go.on_hover_text(tr("Downloads it, then restarts Ongaku")).clicked() {
                    self.updates.auto = true;
                    self.start_download(&ctx, &rel);
                }
                let (l, _) = w::button(ui, &mut self.icons, &t, "update-card-later", pos2(gr.right() + SPACE_2, y), tr("Later"), None, false);
                later |= l.clicked();
                let sg = w::line(&p, tr("Skip this version"), w::font(12.0), t.p.ink_faint, inner_w);
                let at = if skip_under { pos2(x, y + 36.0 + 18.0) } else { pos2(card.right() - pad - sg.size().x, y + 18.0) };
                let sr = Rect::from_min_size(at - vec2(0.0, sg.size().y / 2.0), sg.size()).expand(4.0);
                let resp = ui.interact(sr, ui.scope_id().with("update-card-skip"), Sense::click());
                w::hover_cursor(ui, &resp);
                let col = if resp.hovered() { t.p.ink } else { t.p.ink_faint };
                w::put(&p, w::line(&p, tr("Skip this version"), w::font(12.0), col, inner_w), sr.left() + 4.0, sr.center().y);
                skip = resp.on_hover_text(tr("No card for this version; Settings › Updates still has it")).clicked();
            }
            Some((None, got, size)) => {
                let bar = Rect::from_min_size(pos2(x, y + 14.0), vec2(inner_w - 120.0, 8.0));
                w::fill(&p, bar, &t, 4.0, t.p.surface_sunken);
                let k = if size > 0 { (got as f32 / size as f32).clamp(0.0, 1.0) } else { 0.0 };
                w::fill(&p, Rect::from_min_size(bar.min, vec2(bar.width() * k, bar.height())), &t, 4.0, t.p.accent);
                let mb = |b: u64| b as f64 / 1_048_576.0;
                w::put(&p, w::line(&p, &fill("{done} of {total} MB", &[("done", &decimal(mb(got), 1)), ("total", &decimal(mb(size.max(asset.size)), 1))]), w::mono(12.0), t.p.ink_muted, 120.0), bar.right() + 12.0, bar.center().y);
                let what = if self.updates.auto { tr("Downloading, then Ongaku restarts") } else { tr("Downloading") };
                w::put(&p, w::line(&p, what, w::font(12.0), t.p.ink_faint, inner_w), x, y + 36.0 + 12.0);
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            Some((Some(Ok(file)), _, _)) => {
                // In, but not on its way (downloaded from Settings): finish here too.
                let label = tr("Restart to finish");
                let (go, gr) = w::button(ui, &mut self.icons, &t, "update-card-restart", pos2(x, y), label, Some("check"), true);
                if go.clicked() {
                    self.finish_update(&ctx, file);
                }
                let (l, _) = w::button(ui, &mut self.icons, &t, "update-card-later", pos2(gr.right() + SPACE_2, y), tr("Later"), None, false);
                later |= l.clicked();
            }
            Some((Some(Err(e)), _, _)) => {
                let (again, gr) = w::button(ui, &mut self.icons, &t, "update-card-again", pos2(x, y), tr("Try again"), Some("chevron-down"), true);
                if again.clicked() {
                    self.updates.auto = true;
                    self.start_download(&ctx, &rel);
                }
                let (l, _) = w::button(ui, &mut self.icons, &t, "update-card-later", pos2(gr.right() + SPACE_2, y), tr("Later"), None, false);
                later |= l.clicked();
                w::put(&p, w::line(&p, &fill("Couldn't update: {why}", &[("why", &e)]), w::font(12.0), t.p.danger, inner_w), x, y + 36.0 + 14.0);
            }
        }
        ongaku_voice::close(&p0);
        if later {
            if let Some(s) = &self.store {
                s.set("update-later", &format!("{label} {}", now() + LATER));
            }
            self.updates.card = None;
            self.updates.auto = false;
        }
        if skip {
            if let Some(s) = &self.store {
                s.set("update-skip", &label);
            }
            self.updates.skipped = Some(label);
            self.updates.card = None;
        }
    }

    fn start_download(&mut self, ctx: &egui::Context, rel: &Release) {
        let Some(a) = rel.asset.clone() else { return };
        let (keep, version) = (a.clone(), rel.label());
        let got = Arc::new(AtomicU64::new(0));
        let (tx, rx) = crossbeam_channel::bounded(1);
        let (g, ctx) = (got.clone(), ctx.clone());
        let _ = std::thread::Builder::new().name("ongaku-download".into()).spawn(move || {
            let r = update::destination().and_then(|dest| update::download(&a, &version, &dest, &g).map(|_| dest));
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        let asset = keep;
        self.updates.download = Some(Download { size: asset.size, asset, got, rx, done: None });
    }

    /// Puts the new version in place and starts it; this one closes.
    fn finish_update(&mut self, ctx: &egui::Context, file: PathBuf) {
        self.save_settings();
        self.save_all();
        let (Ok(start), Some(d)) = (std::env::current_exe(), &mut self.updates.download) else { return };
        // It may have waited a while for the click: still the file that was checked?
        let placed = if update::checked(&file, &d.asset).is_some() {
            update::swap(&file, &start)
        } else {
            note(Problem::UpdateDamaged, Detail::None);
            Err(tr("the download changed after it was checked, so it wasn't used").into())
        };
        if let Err(e) = placed {
            d.done = Some(Err(e));
            return;
        }
        // A rename needs the first handle released. Recheck the installed path and keep
        // this second handle until Windows has opened the new program.
        let Some(_held) = update::checked(&start, &d.asset) else {
            note(Problem::UpdateDamaged, Detail::None);
            let restored = std::fs::rename(start.with_extension("exe.old"), &start).is_ok();
            let why = if restored { tr("The update could not be verified. The old version is back.") }
                else { tr("The update could not be verified or rolled back. Leave Ongaku open and reinstall from the release page.") };
            d.done = Some(Err(why.into()));
            return;
        };
        match crate::single::make_way(|| crate::shell::start(&start)) {
            Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => {
                if let Some(d) = &mut self.updates.download {
                    d.done = Some(Err(fill("couldn't start it: {error}", &[("error", &e)])));
                }
            }
        }
    }

    pub(crate) fn prefs_updates(&mut self, ui: &mut Ui) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        self.section_title(ui, tr("This version"));
        let (a, b, c) = update::current();
        let status = match (&self.updates.checking, &self.updates.result) {
            (Some(_), _) => tr("Asking GitHub…").to_string(),
            (_, None) => tr("Not checked yet.").to_string(),
            (_, Some((Err(e), _))) => fill("Couldn't check: {why}.", &[("why", &e)]),
            (_, Some((Ok(None), _))) => tr("No releases on GitHub yet.").to_string(),
            (_, Some((Ok(Some(r)), _))) if r.newer() => fill("Ongaku {version} is out.", &[("version", &r.label())]),
            (_, Some((Ok(Some(_)), _))) => tr("Ongaku is up to date.").to_string(),
        };
        let busy = self.updates.checking.is_some();
        let check = if busy { tr("Checking…") } else { tr("Check now") };
        let room = Self::button_room(ui, check);
        let r = self.pref_row(ui, &format!("Ongaku {a}.{b}.{c}"), &status, room + 14.0);
        let (resp, _) = w::button(ui, &mut self.icons, &t, "check-updates", pos2(r.right() - room, r.top()), check, Some("chevron-right"), false);
        if resp.clicked() && !busy {
            self.check_updates(&ctx, false);
        }
        if self.toggle_row(
            ui,
            "check-updates-start",
            tr("Check for updates"),
            tr("Twice a day while Ongaku is open, ask GitHub for the newest release, and offer it if there is one. Nothing about you or your music is sent."),
            self.settings.startup.check_updates,
        ) {
            self.settings.startup.check_updates = !self.settings.startup.check_updates;
        }
        let about = tr("Free under the GPLv3 with extra terms, from github.com/invictus-1/Ongaku. If you paid someone for it, the money didn't go to the people who made it.");
        let r = self.pref_row(ui, tr("Licences"), about, Self::button_room(ui, tr("Open licences")) + 14.0);
        let (resp, _) = w::button(ui, &mut self.icons, &t, "licences", pos2(r.right() - Self::button_room(ui, tr("Open licences")), r.top()), tr("Open licences"), Some("folder"), false);
        if resp.clicked() {
            let dir = crate::store::data_dir().join("licenses");
            match crate::licences::write(&dir) {
                Ok(()) => crate::shell::open(dir),
                Err(e) => {
                    ongaku_problems::not_written(&e);
                    self.toast(&fill("Couldn't write the licences: {error}", &[("error", &e)]), None);
                }
            }
        }
        let rel = match &self.updates.result {
            Some((Ok(Some(r)), _)) if r.newer() => r.clone(),
            _ => return,
        };
        // The new release: its notes, then download, install and restart.
        ui.add_space(SPACE_4);
        let notes = update::plain_notes(&rel.notes);
        let shown: Vec<&String> = notes.iter().take(14).collect();
        let wdt = ui.available_width().min(720.0);
        let p = ui.painter().clone();
        let galleys: Vec<_> = shown.iter().map(|l| p.layout(l.to_string(), w::font(13.0), t.p.ink_muted, wdt - 40.0)).collect();
        let notes_h: f32 = galleys.iter().map(|g| g.size().y.max(8.0) + 4.0).sum::<f32>() + if notes.len() > shown.len() { 22.0 } else { 0.0 };
        let (card, _) = ui.allocate_exact_size(vec2(wdt, 20.0 + 36.0 + 22.0 + SPACE_3 + notes_h + SPACE_3 + 44.0 + 20.0), Sense::hover());
        w::fill(&p, card, &t, t.c.corner, t.p.surface);
        w::edge(&p, card, &t, t.c.corner, Stroke::new(1.0, t.p.line_strong));
        let x = card.left() + 20.0;
        let mut y = card.top() + 20.0;
        let title = w::display(&p, &t, &format!("Ongaku {}", rel.label()), 26.0, x, y, wdt - 40.0, t.p.accent_ink);
        y = title.bottom() + 8.0;
        let when = if rel.date.is_empty() { rel.name.clone() } else { format!("{} · {}", rel.name, fill("released {date}", &[("date", &super::stats::nice_date(&rel.date))])) };
        w::put(&p, w::line(&p, &when, w::font(12.0), t.p.ink_faint, wdt - 40.0), x, y + 7.0);
        y += 22.0 + SPACE_3;
        for g in galleys {
            let h = g.size().y.max(8.0);
            p.galley(pos2(x, y), g, t.p.ink_muted);
            y += h + 4.0;
        }
        if notes.len() > shown.len() {
            w::put(&p, w::line(&p, tr("…and more on GitHub."), w::font(12.0), t.p.ink_faint, 300.0), x, y + 8.0);
            y += 22.0;
        }
        y += SPACE_3;
        let at = pos2(x, y);
        let page = rel.page.clone();
        let gh_x = match (&rel.asset, self.updates.download.as_ref().map(|d| (d.done.clone(), d.got.load(Ordering::Relaxed), d.size))) {
            (None, _) => {
                w::put(&p, w::line(&p, tr("This release has nothing for Ongaku to install."), w::font(13.0), t.p.ink_muted, 360.0), x, y + 18.0);
                x + 370.0
            }
            (Some(_), None) => {
                let label = tr("Download and update");
                let (go, gr) = w::button(ui, &mut self.icons, &t, "update-go", at, label, Some("chevron-down"), true);
                if go.clicked() {
                    self.start_download(&ctx, &rel);
                }
                gr.right() + SPACE_2
            }
            (Some(a), Some((None, got, size))) => {
                // Downloading: a bar and how far along.
                let bar = Rect::from_min_size(pos2(x, y + 14.0), vec2(260.0, 8.0));
                w::fill(&p, bar, &t, 4.0, t.p.surface_sunken);
                let k = if size > 0 { (got as f32 / size as f32).clamp(0.0, 1.0) } else { 0.0 };
                w::fill(&p, Rect::from_min_size(bar.min, vec2(bar.width() * k, bar.height())), &t, 4.0, t.p.accent);
                let mb = |b: u64| b as f64 / 1_048_576.0;
                w::put(&p, w::line(&p, &fill("{done} of {total} MB", &[("done", &decimal(mb(got), 1)), ("total", &decimal(mb(size.max(a.size)), 1))]), w::mono(12.0), t.p.ink_muted, 200.0), bar.right() + 12.0, bar.center().y);
                bar.right() + 160.0
            }
            (Some(_), Some((Some(Ok(file)), _, _))) => {
                let label = tr("Restart to finish");
                let (go, gr) = w::button(ui, &mut self.icons, &t, "update-restart", at, label, Some("check"), true);
                if go.clicked() {
                    self.finish_update(&ctx, file);
                }
                gr.right() + SPACE_2
            }
            (Some(_), Some((Some(Err(e)), _, _))) => {
                let (again, gr) = w::button(ui, &mut self.icons, &t, "update-again", at, tr("Try again"), Some("chevron-down"), false);
                if again.clicked() {
                    self.start_download(&ctx, &rel);
                }
                w::put(&p, w::line(&p, &e, w::font(12.0), t.p.danger, wdt - 340.0), gr.right() + 140.0 + SPACE_2, y + 18.0);
                gr.right() + SPACE_2
            }
        };
        if !page.is_empty() {
            let (gh, _) = w::button(ui, &mut self.icons, &t, "update-page", pos2(gh_x, y), tr("See on GitHub"), None, false);
            if gh.clicked() && page.starts_with("https://github.com/") {
                crate::shell::open(&page);
            }
        }
    }

    /// The self-test's stand-in for an answer from GitHub (invented notes; no request is made).
    pub(crate) fn fake_update(&mut self) {
        let (a, b, _) = update::current();
        let rel = Release {
            tag: format!("v{a}.{}.0", b + 1),
            version: (a, b + 1, 0),
            name: format!("Ongaku {a}.{}", b + 1),
            notes: "## New\n- Lyrics in the Deck, from .lrc files and tags\n- Smart playlists that fill themselves\n- Wrapped: your year in music\n\n## Fixed\n- The volume pill no longer flickers on hover".into(),
            date: "2026-12-05".into(),
            page: String::new(),
            asset: Some(update::Asset { name: "Ongaku.exe".into(), url: String::new(), size: 24 << 20, sha256: String::new() }),
        };
        self.updates.result = Some((Ok(Some(rel)), Instant::now()));
    }
}
