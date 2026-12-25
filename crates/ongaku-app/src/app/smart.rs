//! A smart playlist's rules on its page: a strip that reads them as a sentence, and the editor
//! it opens into. Every change is saved at once and the list below picks again.

use ongaku_voice as voice;
use ongaku_words::{count, fill, tr};
use egui::{Rect, Response, Sense, Ui, pos2, vec2};

use super::App;
use crate::smart::{self, Field, Kind, Rule, Smart, Sort};
use crate::theme::Theme;
use crate::ui::{self as w, GlassSource};

const ROW: f32 = 44.0;

/// A small dropdown: the current choice and a chevron; clicking lists the choices. Returns the
/// one picked.
#[allow(clippy::too_many_arguments)]
fn chip(ui: &mut Ui, icons: &mut crate::icons::Icons, t: &Theme, id: egui::Id, at: egui::Pos2, min_w: f32, label: &str, choices: &[&str], cur: usize) -> (Option<usize>, Rect) {
    let p = ui.painter().clone();
    let g = w::line(&p, label, w::font(13.0), t.p.ink, 260.0);
    let r = Rect::from_min_size(at, vec2((g.size().x + 44.0).max(min_w), 32.0));
    let resp = ui.interact(r, id, Sense::click());
    let name = voice::named(ui.ctx());
    voice::chooser(&resp, if name.is_empty() { label } else { &name }, label);
    w::hover_cursor(ui, &resp);
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    let hot = resp.hovered() || open;
    w::fill(&p, r, t, t.c.corner_sm, if hot { t.p.surface_raised } else { t.p.surface_sunken });
    w::edge(&p, r, t, t.c.corner_sm, egui::Stroke::new(1.0, if hot { t.p.line_strong } else { t.p.line }));
    p.galley(pos2(r.left() + 12.0, r.center().y - g.size().y / 2.0), g, t.p.ink);
    icons.paint(ui.ctx(), &p, "chevron-down", Rect::from_center_size(pos2(r.right() - 16.0, r.center().y), vec2(14.0, 14.0)), 14.0, t.p.ink_muted);
    let mut pick = None;
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(r.width().max(150.0));
        for (i, c) in choices.iter().enumerate() {
            if ui.selectable_label(i == cur, *c).clicked() {
                pick = Some(i);
            }
        }
    });
    (pick, r)
}

/// What a click in the rules does, applied once drawing is done.
enum Edit {
    All(bool),
    Field(usize, Field),
    Op(usize, usize),
    Value(usize, String),
    Remove(usize),
    Add,
    Sort(Sort),
    Limit(u32),
    Mix,
}

impl App {
    /// The rules strip (or editor) for smart playlist `id`, from `top`; returns its bottom.
    pub(crate) fn smart_rules(&mut self, ui: &mut Ui, inner: Rect, src: GlassSource, id: i64, top: f32) -> f32 {
        let t = self.t;
        let Some(rules) = self.playlists.iter().find(|p| p.id == id).and_then(|p| p.rules.clone()) else { return top };
        let editing = self.smart_edit == Some(id);
        let mut edits: Vec<Edit> = Vec::new();
        let sid = ui.scope_id().with(("smart", id));
        let bottom = if !editing {
            // The rules in a sentence, and the way in.
            let r = Rect::from_min_size(pos2(inner.left(), top), vec2(inner.width(), 52.0));
            w::glass(ui.painter(), src, r, &t, t.c.corner, false);
            let p = ui.painter().clone();
            self.icons.paint(ui.ctx(), &p, "tune", Rect::from_center_size(pos2(r.left() + 26.0, r.center().y), vec2(18.0, 18.0)), 18.0, t.p.accent_ink);
            let (b, br) = w::button(ui, &mut self.icons, &t, "smart-edit", pos2(r.right() - (w::button_width(&p, tr("Edit rules"), true) + 16.0).max(150.0), r.center().y - 18.0), tr("Edit rules"), Some("pencil"), false);
            let mut right = br.left();
            if rules.sort == Sort::Random {
                let mr = Rect::from_min_size(pos2(br.left() - 44.0, r.center().y - 18.0), vec2(36.0, 36.0));
                if w::icon_button(ui, &mut self.icons, &t, "smart-mix", mr, "shuffle", 18.0, false).on_hover_text(tr("Deal a new mix")).clicked() {
                    edits.push(Edit::Mix);
                }
                right = mr.left();
            }
            w::put(&p, w::line(&p, &rules.describe(), w::font(13.0), t.p.ink_muted, right - r.left() - 64.0), r.left() + 48.0, r.center().y);
            if b.clicked() {
                self.smart_edit = Some(id);
            }
            r.bottom()
        } else {
            // The order and the limit take their own line when there's no room beside Done.
            let wide = |s: &str| w::line(ui.painter(), s, w::font(13.0), t.p.ink, 260.0).size().x;
            let limit = if rules.limit == 0 { tr("No limit").to_string() } else { count("Up to {n} songs", rules.limit as u64, &[]) };
            let left = wide(tr("Songs that match||then all or any, then: of these rules")).min(200.0) + (wide(if rules.all { tr("all||of these rules") } else { tr("any||of these rules") }) + 44.0).max(90.0) + wide(tr("of these rules||after: songs that match all, or any")).min(200.0) + 40.0;
            let right = w::button_width(ui.painter(), tr("Done"), true).max(92.0) + (wide(&limit) + 44.0).max(150.0) + 170.0 + (wide(tr("Order||of a smart playlist")) + 10.0).max(if rules.sort == Sort::Random { 110.0 } else { 0.0 }) + 46.0;
            let low = if inner.width() < (left + right + 20.0).max(780.0) { 40.0 } else { 0.0 };
            let h = 20.0 + low + 32.0 + 16.0 + rules.rules.len() as f32 * ROW + 36.0 + 20.0;
            let r = Rect::from_min_size(pos2(inner.left(), top), vec2(inner.width(), h));
            w::glass(ui.painter(), src, r, &t, t.c.corner, false);
            let p = ui.painter().clone();
            let (x0, mut y) = (r.left() + 20.0, r.top() + 20.0);
            // Match all / any, then the order, the limit and Done on the right.
            let g = w::line(&p, tr("Songs that match||then all or any, then: of these rules"), w::font(13.0), t.p.ink_muted, 200.0);
            let gw = g.size().x;
            w::put(&p, g, x0, y + 16.0);
            let (pick, cr) = chip(ui, &mut self.icons, &t, sid.with("all"), pos2(x0 + gw + 10.0, y), 90.0, if rules.all { tr("all||of these rules") } else { tr("any||of these rules") }, &[tr("all||of these rules"), tr("any||of these rules")], if rules.all { 0 } else { 1 });
            if let Some(i) = pick {
                edits.push(Edit::All(i == 0));
            }
            w::put(&p, w::line(&p, tr("of these rules||after: songs that match all, or any"), w::font(13.0), t.p.ink_muted, 200.0), cr.right() + 10.0, y + 16.0);
            let (done, dr) = w::button(ui, &mut self.icons, &t, "smart-done", pos2(r.right() - 20.0 - w::button_width(&p, tr("Done"), true).max(92.0), y - 2.0), tr("Done"), Some("check"), true);
            if done.clicked() {
                self.smart_edit = None;
            }
            let limits: Vec<String> = smart::LIMITS.iter().map(|&n| if n == 0 { tr("No limit").to_string() } else { count("Up to {n} songs", n as u64, &[]) }).collect();
            let lrefs: Vec<&str> = limits.iter().map(|s| s.as_str()).collect();
            let li = smart::LIMITS.iter().position(|&n| n == rules.limit).unwrap_or(0);
            let lx = if low > 0.0 { r.right() - 20.0 } else { dr.left() - 16.0 } - (w::line(&p, lrefs[li], w::font(13.0), t.p.ink, 260.0).size().x + 44.0).max(150.0);
            y += low;
            let (pick, lr) = chip(ui, &mut self.icons, &t, sid.with("limit"), pos2(lx, y), 150.0, lrefs[li], &lrefs, li);
            if let Some(i) = pick {
                edits.push(Edit::Limit(smart::LIMITS[i]));
            }
            let si = Sort::ALL.iter().position(|&s| s == rules.sort).unwrap_or(0);
            let sx = lr.left() - 10.0 - 170.0;
            voice::about(ui.ctx(), tr("Order||of a smart playlist"));
            let (pick, sr) = chip(ui, &mut self.icons, &t, sid.with("sort"), pos2(sx, y), 170.0, tr(Sort::LABELS[si]), &Sort::LABELS.map(tr), si);
            if let Some(i) = pick {
                edits.push(Edit::Sort(Sort::ALL[i]));
            }
            w::put_right(&p, w::line(&p, tr("Order||of a smart playlist"), w::font(13.0), t.p.ink_muted, 100.0), sr.left() - 10.0, y + 16.0);
            if rules.sort == Sort::Random {
                let mr = Rect::from_min_size(pos2(sr.left() - 70.0 - 40.0, y - 2.0), vec2(36.0, 36.0));
                if w::icon_button(ui, &mut self.icons, &t, "smart-mix-e", mr, "shuffle", 18.0, false).on_hover_text(tr("Deal a new mix")).clicked() {
                    edits.push(Edit::Mix);
                }
            }
            y += 32.0 + 16.0;
            p.line_segment([pos2(x0, y - 8.0), pos2(r.right() - 20.0, y - 8.0)], egui::Stroke::new(1.0, t.p.line));
            // One row a rule: field, way of comparing, value, and a remove button.
            let names: Vec<&str> = Field::ALL.iter().map(|f| tr(f.label())).collect();
            for (i, rule) in rules.rules.iter().enumerate() {
                let cy = y + ROW / 2.0;
                let at = |x: f32| pos2(x, cy - 16.0);
                let fi = Field::ALL.iter().position(|&f| f == rule.field).unwrap_or(0);
                let (pick, fr) = chip(ui, &mut self.icons, &t, sid.with(("field", i)), at(x0), 150.0, tr(rule.field.label()), &names, fi);
                if let Some(k) = pick {
                    edits.push(Edit::Field(i, Field::ALL[k]));
                }
                let ops = rule.field.ops();
                let opn: Vec<&str> = ops.iter().map(|o| tr(o.label(rule.field))).collect();
                let oi = ops.iter().position(|&o| o == rule.op).unwrap_or(0);
                let (pick, or) = chip(ui, &mut self.icons, &t, sid.with(("op", i)), at(fr.right() + 8.0), 150.0, opn[oi], &opn, oi);
                if let Some(k) = pick {
                    edits.push(Edit::Op(i, k));
                }
                let mut x = or.right() + 8.0;
                match rule.field.kind() {
                    Kind::Flag => {}
                    Kind::Choice => {
                        let ci = smart::QUALITY.iter().position(|&q| q == rule.value).unwrap_or(0);
                        let (pick, vr) = chip(ui, &mut self.icons, &t, sid.with(("choice", i)), at(x), 130.0, tr(smart::QUALITY[ci]), &smart::QUALITY.map(tr), ci);
                        if let Some(k) = pick {
                            edits.push(Edit::Value(i, smart::QUALITY[k].into()));
                        }
                        x = vr.right() + 8.0;
                    }
                    kind => {
                        let wide = if kind == Kind::Text { 260.0 } else { 90.0 };
                        let vr = Rect::from_min_size(at(x), vec2(wide, 32.0));
                        let bad = kind != Kind::Text && !rule.ready();
                        w::fill(&p, vr, &t, t.c.corner_sm, t.p.surface_sunken);
                        w::edge(&p, vr, &t, t.c.corner_sm, egui::Stroke::new(1.0, if bad { t.p.danger } else { t.p.line }));
                        let mut text = rule.value.clone();
                        let hint = if kind == Kind::Text { tr("Type to match") } else { "" };
                        let edit = egui::TextEdit::singleline(&mut text)
                            .id(sid.with(("value", i)))
                            .frame(egui::Frame::NONE)
                            .font(w::font(14.0))
                            .text_color(t.p.ink)
                            .hint_text(egui::RichText::new(hint).color(t.p.ink_faint));
                        let field = ui.put(vr.shrink2(vec2(10.0, 6.0)), edit);
                        voice::name(&field, tr(rule.field.label()));
                        if text != rule.value {
                            edits.push(Edit::Value(i, text));
                        }
                        x = vr.right() + 10.0;
                        let unit = tr(rule.field.unit());
                        if !unit.is_empty() {
                            x = w::put(&p, w::line(&p, unit, w::font(13.0), t.p.ink_muted, 80.0), x, cy).right() + 8.0;
                        }
                    }
                }
                let xr = Rect::from_min_size(pos2(x.max(r.left() + 640.0), cy - 16.0), vec2(32.0, 32.0));
                if rules.rules.len() > 1 && w::icon_button(ui, &mut self.icons, &t, &format!("smart-rm-{i}"), xr, "close", 16.0, false).on_hover_text(tr("Remove this rule")).clicked() {
                    edits.push(Edit::Remove(i));
                }
                y += ROW;
            }
            let (add, _) = w::button(ui, &mut self.icons, &t, "smart-add", pos2(x0, y + 4.0), tr("Add rule"), Some("plus"), false);
            if add.clicked() {
                edits.push(Edit::Add);
            }
            r.bottom()
        };
        if !edits.is_empty() {
            self.edit_rules(id, |s| {
                for e in edits {
                    match e {
                        Edit::All(a) => s.all = a,
                        Edit::Field(i, f) => s.rules[i].set_field(f),
                        Edit::Op(i, k) => {
                            let f = s.rules[i].field;
                            s.rules[i].op = f.ops()[k];
                        }
                        Edit::Value(i, v) => s.rules[i].value = v,
                        Edit::Remove(i) => {
                            s.rules.remove(i);
                        }
                        Edit::Add => s.rules.push(Rule::new(Field::Artist)),
                        Edit::Sort(o) => s.sort = o,
                        Edit::Limit(n) => s.limit = n,
                        Edit::Mix => s.seed = s.seed.wrapping_add(0x9E37_79B9),
                    }
                }
            });
        }
        bottom
    }

    /// Changes a smart playlist's rules, saves them and picks its songs again.
    fn edit_rules(&mut self, id: i64, f: impl FnOnce(&mut Smart)) {
        if let Some(r) = self.playlists.iter_mut().find(|p| p.id == id).and_then(|p| p.rules.as_mut()) {
            f(r);
            self.smart_gen += 1;
            self.save_playlist(id);
        }
    }

    /// The menu under New smart playlist: start empty or from a ready-made one.
    pub(crate) fn smart_menu(&mut self, resp: &Response) {
        let mut pick: Option<Option<usize>> = None;
        let presets = smart::presets();
        egui::Popup::menu(resp).show(|ui| {
            ui.set_min_width(220.0);
            if ui.button(tr("Start from scratch")).clicked() {
                pick = Some(None);
            }
            ui.separator();
            for (i, (name, _)) in presets.iter().enumerate() {
                if ui.button(tr(name)).clicked() {
                    pick = Some(Some(i));
                }
            }
        });
        let Some(which) = pick else { return };
        let (name, rules) = match which {
            Some(i) => {
                let (n, r) = presets[i].clone();
                (tr(n).to_string(), r)
            }
            None => {
                let n = (1..).find(|n| !self.playlists.iter().any(|p| p.name == fill("Smart playlist {n}", &[("n", &n)]))).unwrap_or(1);
                (fill("Smart playlist {n}", &[("n", &n)]), Smart::default())
            }
        };
        let id = self.push_playlist(crate::store::Playlist { name, rules: Some(rules), ..Default::default() });
        self.go(super::View::Playlist(id));
        self.smart_edit = Some(id);
    }
}
