//! Settings › Updates: this version, a check against GitHub's releases (at start once a day if
//! wanted, or by hand), and a newer release downloaded and put in place, then a restart.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use crossbeam_channel::Receiver;
use egui::{Rect, Sense, Stroke, Ui, pos2, vec2};

use super::App;
use crate::theme::{SPACE_2, SPACE_3, SPACE_4};
use crate::ui as w;
use crate::update::{self, Release};

/// A start-up check happens at most this often.
const DAILY: i64 = 20 * 3600;

#[derive(Default)]
pub(crate) struct Updates {
    checking: Option<Receiver<Result<Option<Release>, String>>>,
    /// The last answer, when it came, and whether nobody asked for it (the start-up check).
    pub(crate) result: Option<(Result<Option<Release>, String>, Instant)>,
    quiet: bool,
    download: Option<Download>,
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
                let _ = s.set("update-checked", &now().to_string());
            }
        }
    }

    /// Once a frame: the start-up check when it's due, and answers from the workers.
    pub(crate) fn updates_poll(&mut self, ctx: &egui::Context) {
        if self.perf.frames == 30 && !self.testing {
            update::tidy();
            update::note_installed();
            // A settings file that didn't fully read: say so, once.
            if let Some(n) = crate::settings::load_note() {
                self.toast(&n, None);
            }
        }
        if self.perf.frames == 30 && !self.testing && self.settings.startup.check_updates {
            let last = self.store.as_ref().and_then(|s| s.get("update-checked")).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            if now() - last > DAILY {
                self.check_updates(ctx, true);
            }
        }
        if let Some(rx) = &self.updates.checking
            && let Ok(r) = rx.try_recv()
        {
            self.updates.checking = None;
            if self.updates.quiet
                && let Ok(Some(rel)) = &r
                && rel.newer()
            {
                self.toast(&format!("Ongaku {} is out. Settings › Updates has it.", rel.label()), None);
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
        if self.updates.download.as_ref().is_some_and(|d| d.done.is_none()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn start_download(&mut self, ctx: &egui::Context, rel: &Release) {
        let Some(a) = rel.asset.clone() else { return };
        let keep = a.clone();
        let got = Arc::new(AtomicU64::new(0));
        let (tx, rx) = crossbeam_channel::bounded(1);
        let (g, ctx) = (got.clone(), ctx.clone());
        let _ = std::thread::Builder::new().name("ongaku-download".into()).spawn(move || {
            let r = update::destination(&a).and_then(|dest| update::download(&a, &dest, &g).map(|_| dest));
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        let asset = keep;
        self.updates.download = Some(Download { size: asset.size, asset, got, rx, done: None });
    }

    /// Puts the new version in place (or runs its setup) and starts it; this one closes.
    fn finish_update(&mut self, ctx: &egui::Context, file: PathBuf, installer: bool) {
        self.listen_write();
        self.save_book();
        self.save_session();
        self.save_settings();
        let start = if installer {
            file
        } else {
            let Ok(exe) = std::env::current_exe() else { return };
            if let Err(e) = update::swap(&file, &exe) {
                if let Some(d) = &mut self.updates.download {
                    d.done = Some(Err(e));
                }
                return;
            }
            exe
        };
        match std::process::Command::new(&start).spawn() {
            Ok(_) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => {
                if let Some(d) = &mut self.updates.download {
                    d.done = Some(Err(format!("couldn't start it: {e}")));
                }
            }
        }
    }

    pub(crate) fn prefs_updates(&mut self, ui: &mut Ui) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        self.section_title(ui, "This version");
        let (a, b, c) = update::current();
        let status = match (&self.updates.checking, &self.updates.result) {
            (Some(_), _) => "Asking GitHub…".to_string(),
            (_, None) => "Not checked yet.".to_string(),
            (_, Some((Err(e), _))) => format!("Couldn't check: {e}."),
            (_, Some((Ok(None), _))) => "No releases on GitHub yet.".to_string(),
            (_, Some((Ok(Some(r)), _))) if r.newer() => format!("Ongaku {} is out.", r.label()),
            (_, Some((Ok(Some(_)), _))) => "Ongaku is up to date.".to_string(),
        };
        let r = self.pref_row(ui, &format!("Ongaku {a}.{b}.{c}"), &status, 150.0);
        let busy = self.updates.checking.is_some();
        let (resp, _) = w::button(ui, &mut self.icons, &t, "check-updates", pos2(r.right() - 136.0, r.top()), if busy { "Checking…" } else { "Check now" }, Some("chevron-right"), false);
        if resp.clicked() && !busy {
            self.check_updates(&ctx, false);
        }
        if self.toggle_row(
            ui,
            "check-updates-start",
            "Check when Ongaku starts",
            "Once a day, ask GitHub for the newest release and say if there is one. Nothing about you or your music is sent.",
            self.settings.startup.check_updates,
        ) {
            self.settings.startup.check_updates = !self.settings.startup.check_updates;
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
        p.rect_stroke(card, t.c.corner, Stroke::new(1.0, t.p.line_strong), egui::StrokeKind::Inside);
        let x = card.left() + 20.0;
        let mut y = card.top() + 20.0;
        let title = w::display(&p, &t, &format!("Ongaku {}", rel.label()), 26.0, x, y, wdt - 40.0, t.p.accent_ink);
        y = title.bottom() + 8.0;
        let when = if rel.date.is_empty() { rel.name.clone() } else { format!("{} · released {}", rel.name, super::stats::nice_date(&rel.date)) };
        w::put(&p, w::line(&p, &when, w::font(12.0), t.p.ink_faint, wdt - 40.0), x, y + 7.0);
        y += 22.0 + SPACE_3;
        for g in galleys {
            let h = g.size().y.max(8.0);
            p.galley(pos2(x, y), g, t.p.ink_muted);
            y += h + 4.0;
        }
        if notes.len() > shown.len() {
            w::put(&p, w::line(&p, "…and more on GitHub.", w::font(12.0), t.p.ink_faint, 300.0), x, y + 8.0);
            y += 22.0;
        }
        y += SPACE_3;
        let at = pos2(x, y);
        let page = rel.page.clone();
        let gh_x = match (&rel.asset, self.updates.download.as_ref().map(|d| (d.done.clone(), d.got.load(Ordering::Relaxed), d.size))) {
            (None, _) => {
                w::put(&p, w::line(&p, "This release has nothing for Ongaku to install.", w::font(13.0), t.p.ink_muted, 360.0), x, y + 18.0);
                x + 370.0
            }
            (Some(a), None) => {
                let label = if a.installer { "Download and install" } else { "Download and update" };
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
                w::put(&p, w::line(&p, &format!("{:.1} of {:.1} MB", mb(got), mb(size.max(a.size))), w::mono(12.0), t.p.ink_muted, 200.0), bar.right() + 12.0, bar.center().y);
                bar.right() + 160.0
            }
            (Some(a), Some((Some(Ok(file)), _, _))) => {
                let label = if a.installer { "Run the installer" } else { "Restart to finish" };
                let (go, gr) = w::button(ui, &mut self.icons, &t, "update-restart", at, label, Some("check"), true);
                if go.clicked() {
                    let installer = self.updates.download.as_ref().map_or(a.installer, |d| d.asset.installer);
                    self.finish_update(&ctx, file, installer);
                }
                gr.right() + SPACE_2
            }
            (Some(_), Some((Some(Err(e)), _, _))) => {
                let (again, gr) = w::button(ui, &mut self.icons, &t, "update-again", at, "Try again", Some("chevron-down"), false);
                if again.clicked() {
                    self.start_download(&ctx, &rel);
                }
                w::put(&p, w::line(&p, &e, w::font(12.0), t.p.danger, wdt - 340.0), gr.right() + 140.0 + SPACE_2, y + 18.0);
                gr.right() + SPACE_2
            }
        };
        if !page.is_empty() {
            let (gh, _) = w::button(ui, &mut self.icons, &t, "update-page", pos2(gh_x, y), "See on GitHub", None, false);
            if gh.clicked() && page.starts_with("https://github.com/") {
                let _ = std::process::Command::new("explorer").arg(&page).spawn();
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
            asset: Some(update::Asset { name: "Ongaku.exe".into(), url: String::new(), size: 24 << 20, sha256: None, installer: false }),
        };
        self.updates.result = Some((Ok(Some(rel)), Instant::now()));
    }
}
