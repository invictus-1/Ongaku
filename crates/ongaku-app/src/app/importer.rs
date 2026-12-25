//! Settings › Library › Import: AIMP's playlists, or any playlist file, become Ongaku
//! playlists. Playlists keep file paths, so songs outside the library are kept and show up as
//! soon as their folders are added, which the report offers in one click.

use ongaku_words::{count, fill, tr};
use std::collections::HashSet;
use std::path::PathBuf;

use egui::{Sense, Ui, pos2, vec2};

use super::{App, Undo};
use crate::import::{self, Found};
use crate::store::Playlist;
use crate::ui as w;

/// What the last import did.
#[derive(Clone, Debug, Default)]
pub(crate) struct Report {
    pub from: String,
    pub added: usize,
    pub updated: usize,
    pub same: usize,
    pub songs: usize,
    /// Songs no longer where the other player had them.
    pub gone: usize,
    /// Songs on other computers: not looked at, as a playlist from a stranger could name theirs.
    pub remote: usize,
    /// Songs that exist but sit outside the folders Ongaku reads, and the folders to add.
    pub outside: usize,
    pub folders: Vec<PathBuf>,
    /// The songs outside the library are looked for on a worker (a sleeping drive takes a while):
    /// those still there, and how many are gone.
    looking: Option<crossbeam_channel::Receiver<(Vec<PathBuf>, usize)>>,
}

impl Report {
    /// Takes what the worker found, if it has or with `wait`.
    pub(crate) fn look(&mut self, wait: bool) {
        let Some(rx) = &self.looking else { return };
        let got = if wait { rx.recv().ok() } else { rx.try_recv().ok() };
        if let Some((outside, gone)) = got {
            self.gone = gone;
            self.outside = outside.len();
            self.folders = import::folders_for(&outside);
            self.looking = None;
        }
    }
}

/// The store key listing the ids of playlists an import made, so importing again updates them.
const IMPORTED: &str = "imported-playlists";

impl App {
    /// Makes or updates an Ongaku playlist for each one found. A playlist this import made
    /// before is brought up to date; one of the listener's own with the same name is left
    /// alone, and the import gets " (AIMP)" added to its name instead. Songs the listener added to
    /// an imported playlist stay in it.
    pub(crate) fn import_playlists(&mut self, found: Vec<Found>, from: &str) -> Report {
        let mut ours: Vec<i64> = self.store.as_ref().and_then(|s| s.get(IMPORTED)).and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default();
        let mut r = Report { from: from.to_string(), ..Default::default() };
        let mut elsewhere: Vec<PathBuf> = Vec::new();
        let mut changed = Vec::new();
        // Two lists with one name in a single import (two "playlist.m3u") both come over.
        let mut used: HashSet<String> = HashSet::new();
        // As it stands in brackets behind the name.
        let from = if from == "AIMP" { from } else { tr("imported||behind a playlist's name, in brackets") };
        for mut f in found {
            let base = f.name.clone();
            let mut n = 2;
            while !used.insert(f.name.clone()) {
                f.name = format!("{base} ({n})");
                n += 1;
            }
            let mut seen = HashSet::new();
            let items: Vec<PathBuf> = f.items.into_iter().filter(|p| seen.insert(p.clone())).collect();
            r.songs += items.len();
            for p in &items {
                if self.lib.find(p).is_some() {
                    continue;
                }
                let known = || self.settings.roots.iter().chain(&self.settings.book_roots).any(|f| crate::library::within(p, f));
                if import::on_network(p) && !known() {
                    r.remote += 1;
                } else {
                    elsewhere.push(p.clone());
                }
            }
            let named = |s: &App, n: &str| s.playlists.iter().position(|p| p.rules.is_none() && p.name == n);
            let mut name = f.name.clone();
            let mut at = named(self, &name);
            let mut n = 1;
            while let Some(i) = at
                && !ours.contains(&self.playlists[i].id)
                && self.playlists[i].items != items
            {
                name = if n == 1 { format!("{} ({from})", f.name) } else { format!("{} ({from} {n})", f.name) };
                n += 1;
                at = named(self, &name);
            }
            // What the last import put there; anything else in the playlist is the listener's.
            let record = |s: &App, id: i64, items: &[PathBuf]| {
                if let Some(db) = &s.store {
                    db.set(&format!("imported:{id}"), &items.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("\n"));
                }
            };
            let fresh = items.clone();
            let mut items = items;
            if let Some(i) = at
                && let Some(last) = self.store.as_ref().and_then(|s| s.get(&format!("imported:{}", self.playlists[i].id)))
            {
                let last: HashSet<&str> = last.lines().collect();
                let own: Vec<PathBuf> = self.playlists[i].items.iter().filter(|p| !seen.contains(*p) && !last.contains(&*p.to_string_lossy())).cloned().collect();
                items.extend(own);
            }
            match at {
                Some(i) if self.playlists[i].items == items => r.same += 1,
                Some(i) => {
                    let id = self.playlists[i].id;
                    changed.push((id, std::mem::replace(&mut self.playlists[i].items, items)));
                    record(self, id, &fresh);
                    self.save_playlist(id);
                    if !ours.contains(&id) {
                        ours.push(id);
                    }
                    r.updated += 1;
                }
                None => {
                    let id = self.push_playlist(Playlist { name, items, ..Default::default() });
                    record(self, id, &fresh);
                    ours.push(id);
                    r.added += 1;
                }
            }
        }
        if let Some(s) = &self.store {
            s.set(IMPORTED, &serde_json::to_string(&ours).unwrap_or_default());
        }
        elsewhere.sort();
        elsewhere.dedup();
        if !elsewhere.is_empty() {
            let (tx, rx) = crossbeam_channel::bounded(1);
            let ctx = self.ctx.clone();
            let _ = std::thread::Builder::new().name("ongaku-import".into()).spawn(move || {
                let all = elsewhere.len();
                let here: Vec<PathBuf> = elsewhere.into_iter().filter(|p| p.is_file()).collect();
                let gone = all - here.len();
                let _ = tx.send((here, gone));
                ctx.request_repaint();
            });
            r.looking = Some(rx);
        }
        self.smart_gen += 1;
        if !changed.is_empty() {
            self.toast(&count("{n} playlists brought up to date", changed.len() as u64, &[]), Some(Undo::Lists(changed)));
        }
        r
    }

    /// A deleted playlist is no longer one an import made (its id may be given to a new one).
    pub(crate) fn forget_imported(&self, id: i64) {
        let Some(s) = &self.store else { return };
        let mut ours: Vec<i64> = s.get(IMPORTED).and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default();
        if ours.contains(&id) {
            ours.retain(|&o| o != id);
            s.set(IMPORTED, &serde_json::to_string(&ours).unwrap_or_default());
        }
    }

    /// The Import section of Settings › Library.
    pub(super) fn prefs_import(&mut self, ui: &mut Ui) {
        let t = self.t;
        self.section_title(ui, tr("Import"));
        let stale = self.prefs.aimp.as_ref().is_none_or(|(at, _)| at.elapsed().as_secs() >= 60);
        if stale {
            let found = import::aimp_dir().as_deref().map(import::aimp_playlists).unwrap_or_default();
            self.prefs.aimp = Some((std::time::Instant::now(), found));
        }
        let found = self.prefs.aimp.as_ref().map(|(_, f)| f.clone()).unwrap_or_default();
        let desc = if found.is_empty() {
            tr("No AIMP playlists were found on this PC. A playlist file works too (below).").to_string()
        } else {
            let songs: usize = found.iter().map(|f| f.items.len()).sum();
            fill(
                "In AIMP: {playlists}, {songs}. They come over as Ongaku playlists, and importing again brings them up to date.",
                &[("playlists", &count("{n} playlists", found.len() as u64, &[])), ("songs", &count("{n} songs", songs as u64, &[]))],
            )
        };
        let r = self.pref_row(ui, tr("Playlists from AIMP"), &desc, Self::button_room(ui, tr("Import"), 120.0) + 10.0);
        if !found.is_empty() {
            let (resp, _) = w::button(ui, &mut self.icons, &t, "import-aimp", pos2(r.right() - Self::button_room(ui, tr("Import"), 120.0), r.top()), tr("Import"), Some("playlist"), true);
            if resp.clicked() {
                let rep = self.import_playlists(found, "AIMP");
                self.prefs.import = Some(rep);
            }
        }
        let r = self.pref_row(ui, tr("A playlist file"), tr("An .m3u or .m3u8 from any player, or an AIMP .aimppl4."), Self::button_room(ui, tr("Choose…"), 120.0) + 10.0);
        let (resp, _) = w::button(ui, &mut self.icons, &t, "import-file", pos2(r.right() - Self::button_room(ui, tr("Choose…"), 120.0), r.top()), tr("Choose…"), Some("folder"), false);
        if resp.clicked()
            && let Some(files) = rfd::FileDialog::new().set_title(tr("Import playlists")).add_filter(tr("Playlists"), &["m3u", "m3u8", "aimppl4"]).pick_files()
        {
            let found: Vec<Found> = files.iter().filter_map(|f| import::read_file(f)).filter(|f| !f.items.is_empty()).collect();
            let rep = self.import_playlists(found, "imported");
            self.prefs.import = Some(rep);
        }
        if let Some(r) = &mut self.prefs.import {
            r.look(false);
        }
        let Some(rep) = self.prefs.import.clone() else { return };
        // The report: what came over, and what's needed for the rest to show up.
        let mut lines = vec![match (rep.added, rep.updated, rep.same) {
            (0, 0, 0) => tr("Nothing to import.").to_string(),
            (a, u, s) => {
                let mut parts = Vec::new();
                if a > 0 {
                    parts.push(count("{n} playlists added", a as u64, &[]));
                }
                if u > 0 {
                    parts.push(count("{n} brought up to date", u as u64, &[]));
                }
                if s > 0 {
                    parts.push(count("{n} already the same", s as u64, &[]));
                }
                {
                    let parts = parts.join(tr(", ||between the parts of a list"));
                    if rep.from == "AIMP" { fill("From AIMP: {what}.", &[("what", &parts)]) } else { fill("Imported: {what}.", &[("what", &parts)]) }
                }
            }
        }];
        if rep.looking.is_some() {
            lines.push(tr("Looking for songs outside your folders…").to_string());
        }
        if rep.remote > 0 {
            lines.push(count("{n} songs are on other computers. Add their folder to hear them.", rep.remote as u64, &[]));
        }
        if rep.gone > 0 {
            lines.push(count("{n} songs are no longer where they were, and are left out until they're back.", rep.gone as u64, &[]));
        }
        if rep.outside > 0 {
            lines.push(count("{n} songs are in folders Ongaku doesn't read yet:", rep.outside as u64, &[]));
        }
        let shown = rep.folders.len().min(6);
        let h = 20.0 * (lines.len() + shown + usize::from(rep.folders.len() > shown)) as f32 + if rep.folders.is_empty() { 16.0 } else { 64.0 };
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
        let p = ui.painter();
        w::fill(p, r, &t, t.c.corner_sm, t.p.surface_raised);
        let mut y = r.top() + 18.0;
        for (i, l) in lines.iter().enumerate() {
            w::put(p, w::line(p, l, if i == 0 { w::font_sb(13.0) } else { w::font(13.0) }, if i == 0 { t.p.ink } else { t.p.ink_muted }, r.width() - 32.0), r.left() + 16.0, y);
            y += 20.0;
        }
        for f in rep.folders.iter().take(shown) {
            w::put(p, w::line(p, &f.display().to_string(), w::mono(12.0), t.p.ink, r.width() - 48.0), r.left() + 32.0, y);
            y += 20.0;
        }
        if rep.folders.len() > shown {
            w::put(p, w::line(p, &count("and {n} more", (rep.folders.len() - shown) as u64, &[]), w::font(12.0), t.p.ink_faint, r.width() - 48.0), r.left() + 32.0, y);
            y += 20.0;
        }
        if !rep.folders.is_empty() {
            let label = if rep.folders.len() == 1 { tr("Add this folder").to_string() } else { count("Add these {n} folders", rep.folders.len() as u64, &[]) };
            let (resp, _) = w::button(ui, &mut self.icons, &t, "import-add", pos2(r.left() + 16.0, y), &label, Some("plus"), true);
            if resp.clicked() {
                let ctx = ui.ctx().clone();
                let folders = rep.folders.clone();
                self.add_folders(&ctx, folders);
                if let Some(r) = &mut self.prefs.import {
                    r.folders.clear();
                    r.outside = 0;
                }
                self.toast(tr("Adding the folders: the songs show up in the playlists as they're read"), None);
            }
        }
    }
}
