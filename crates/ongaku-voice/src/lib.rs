//! What a screen reader is told. Everything in Ongaku is painted by hand, and painted words are only a picture to a
//! reader. So this listens to what is painted: words on a control are its name, and all others are told where they
//! stand. What can't be seen from the paint (what is switched on, where a list begins, what is said aloud) is told with
//! the functions here. They take the painter, because a part of the window is all that is painted between two moments.
//! Without a reader none of this does anything.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use egui::accesskit::{Action, ActionData, Live, Node, NodeId, Role, Toggled};
use egui::{Context, Event, EventFilter, FullOutput, Id, Key, LayerId, Modifiers, Order, Painter, Popup, Pos2, RawInput, Rect, Response, Shape, Ui};

#[cfg(feature = "test")]
pub mod test;

/// Is there a screen reader, or anything else that asks what is in the window?
pub fn listening(ctx: &Context) -> bool {
    ctx.viewport(|v| v.this_pass.accesskit_state.is_some())
}

/// A part of the window: all that is painted from `open` to `close`.
#[derive(Clone, Debug)]
struct Part {
    layer: LayerId,
    /// The first control and the first shape in it, and the first ones after it.
    from: (usize, usize),
    to: (usize, usize),
    kind: Kind,
}

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Group { role: Role, name: String, many: Option<usize>, multi: bool },
    /// Its words are read out as soon as they are there.
    Loud { role: Role, name: String },
    /// Its words are told by the control they belong to; here they would only repeat it.
    Silent,
    /// Its words aren't told anywhere, not even as a control's name.
    Hidden,
}

/// Something told that isn't painted, or not in one piece.
#[derive(Clone, Debug)]
struct Said {
    layer: LayerId,
    part: Option<usize>,
    at: (usize, usize),
    rect: Rect,
    text: String,
    role: Role,
    live: Option<Live>,
    key: Option<&'static str>,
}

/// Words as they were painted.
struct Text {
    layer: LayerId,
    at: usize,
    rect: Rect,
    /// Scrolled out of sight.
    away: bool,
    text: String,
}

struct Control {
    id: NodeId,
    layer: LayerId,
    at: usize,
    rect: Rect,
    away: bool,
}

/// Between the window and the reader. Add it once: `ctx.add_plugin(Voice::default())`.
#[derive(Default)]
pub struct Voice {
    /// All that was told last. `None` before a reader came.
    told: Option<HashSet<NodeId>>,
    parts: Vec<Part>,
    open: Vec<usize>,
    said: Vec<Said>,
    /// Painted capitals and what they were made from; true for a heading.
    meant: HashMap<String, (String, bool)>,
    also: HashMap<NodeId, String>,
    /// Those that were given a name.
    named: HashSet<NodeId>,
    covers: Vec<(LayerId, (usize, usize), Rect)>,
    here: Option<Id>,
    /// The name of the next control in a row of the settings.
    about: String,
    texts: Vec<Text>,
    controls: Vec<Control>,
    layers: Vec<LayerId>,
    /// The slider that has the keyboard, what it said last and how far it goes: it doesn't talk while a song goes on.
    held: Option<(Id, f64, f64)>,
    /// The menus that were open last.
    menus: HashSet<LayerId>,
}

fn with<T>(ctx: &Context, f: impl FnOnce(&mut Voice) -> T) -> Option<T> {
    if !listening(ctx) {
        return None;
    }
    ctx.with_plugin(f)
}

/// How many controls and shapes there are in a layer so far.
fn moment(p: &Painter) -> (usize, usize) {
    let layer = p.layer_id();
    let controls = p.ctx().viewport(|v| v.this_pass.widgets.get_layer(layer).count());
    (controls, p.ctx().graphics(|g| g.get(layer).map_or(0, |l| l.all_entries().len())))
}

fn begin(p: &Painter, kind: Kind) {
    if listening(p.ctx()) {
        let (from, layer) = (moment(p), p.layer_id());
        with(p.ctx(), |v| {
            v.open.push(v.parts.len());
            v.parts.push(Part { layer, from, to: (usize::MAX, usize::MAX), kind });
        });
    }
}

/// From here to `close` it's one part of the window.
pub fn open(p: &Painter, role: Role, name: &str) {
    begin(p, Kind::Group { role, name: name.to_owned(), many: None, multi: false });
}

/// From here to `close` it's a list with so many entries, not only those that are seen.
pub fn list(p: &Painter, name: &str, many: usize, multi: bool) {
    begin(p, Kind::Group { role: Role::ListBox, name: name.to_owned(), many: Some(many), multi });
}

/// From here to `close` words are read out once, as soon as they are there.
pub fn loud(p: &Painter, role: Role, name: &str) {
    begin(p, Kind::Loud { role, name: name.to_owned() });
}

/// From here to `close` words aren't told.
pub fn silent(p: &Painter) {
    begin(p, Kind::Silent);
}

/// From here to `close` words aren't told at all, also not as the name of what they are painted on.
pub fn hidden(p: &Painter) {
    begin(p, Kind::Hidden);
}

pub fn close(p: &Painter) {
    if listening(p.ctx()) {
        let to = moment(p);
        with(p.ctx(), |v| {
            if let Some(i) = v.open.pop() {
                v.parts[i].to = to;
            }
        });
    }
}

/// What comes after this lies over all that was painted in `rect` so far: no mouse reaches that any more.
pub fn cover(p: &Painter, rect: Rect) {
    if listening(p.ctx()) {
        let at = moment(p);
        with(p.ctx(), |v| v.covers.push((p.layer_id(), at, rect)));
    }
}

/// `painted` is how `text` looks in capitals, or in a theme's own signs.
pub fn meant(ctx: &Context, painted: &str, text: &str, heading: bool) {
    with(ctx, |v| v.meant.insert(painted.to_owned(), (text.to_owned(), heading)));
}

/// Words that aren't painted in one piece.
pub fn say(p: &Painter, rect: Rect, text: &str, heading: bool) {
    if listening(p.ctx()) {
        let (at, layer) = (moment(p), p.layer_id());
        let role = if heading { Role::Heading } else { Role::Label };
        with(p.ctx(), |v| v.said.push(Said { layer, part: v.inside(layer), at, rect, text: text.to_owned(), role, live: None, key: None }));
    }
}

/// Something that is announced when it changes, and only then.
pub fn status(p: &Painter, key: &'static str, rect: Rect, text: &str) {
    if listening(p.ctx()) {
        let (at, layer) = (moment(p), p.layer_id());
        with(p.ctx(), |v| v.said.push(Said { layer, part: v.inside(layer), at, rect, text: text.to_owned(), role: Role::Status, live: Some(Live::Polite), key: Some(key) }));
    }
}

/// While no control has the keyboard, it's on this: the row the arrow keys are at.
pub fn here(ctx: &Context, id: Id) {
    with(ctx, |v| v.here = Some(id));
}

/// What the next control is for: its name stands beside it.
pub fn about(ctx: &Context, name: &str) {
    with(ctx, |v| name.clone_into(&mut v.about));
}

/// The name that was given with `about`, once.
pub fn named(ctx: &Context) -> String {
    with(ctx, |v| std::mem::take(&mut v.about)).unwrap_or_default()
}

fn node(r: &Response, f: impl FnOnce(&mut Node)) {
    if listening(&r.ctx) {
        r.ctx.accesskit_node_builder(r.id, f);
    }
}

pub fn name(r: &Response, text: &str) {
    if !text.is_empty() {
        node(r, |n| n.set_label(text));
        with(&r.ctx, |v| v.named.insert(r.id.accesskit_id()));
    }
}

/// More than what is painted on it, after its name.
pub fn also(r: &Response, text: &str) {
    with(&r.ctx, |v| {
        let all = v.also.entry(r.id.accesskit_id()).or_default();
        *all += ", ";
        *all += text;
    });
}

/// A button that is pressed or not.
pub fn pressed(r: &Response, on: bool) {
    node(r, |n| {
        n.set_role(Role::Button);
        n.set_toggled(Toggled::from(on));
    });
}

/// One of several, of which one is chosen.
pub fn choice(r: &Response, on: bool) {
    node(r, |n| {
        n.set_role(Role::RadioButton);
        n.set_toggled(Toggled::from(on));
    });
}

/// A button that opens a choice, and what is chosen now.
pub fn chooser(r: &Response, name: &str, value: &str) {
    node(r, |n| {
        n.set_role(Role::ComboBox);
        n.set_value(value);
        if !name.is_empty() {
            n.set_label(name);
        }
    });
}

pub fn switch(r: &Response, name: &str, on: bool) {
    node(r, |n| {
        n.set_role(Role::Switch);
        n.set_toggled(Toggled::from(on));
        if !name.is_empty() {
            n.set_label(name);
        }
    });
}

/// One entry of a list: its place, counted from 0, and whether it's chosen, if that is possible.
pub fn row(r: &Response, at: usize, chosen: Option<bool>) {
    node(r, |n| {
        n.set_role(Role::ListBoxOption);
        n.set_position_in_set(at);
        if let Some(on) = chosen {
            n.set_selected(on);
        }
    });
}

/// One of the pages, and whether it's the one that is shown.
pub fn tab(r: &Response, on: bool) {
    node(r, |n| {
        n.set_role(Role::Tab);
        n.set_selected(on);
    });
}

/// A heading that shows or hides what is under it.
pub fn folds(r: &Response, open: bool) {
    node(r, |n| {
        n.set_role(Role::Button);
        n.set_expanded(open);
    });
}

/// More about it, after its name and its kind.
pub fn describe(r: &Response, text: &str) {
    if !text.is_empty() {
        node(r, |n| n.set_description(text));
    }
}

/// The keyboard starts here when this comes up, if a reader listens: on what does no harm.
pub fn first(r: &Response) {
    if listening(&r.ctx) && !r.ctx.viewport(|v| v.prev_pass.widgets.contains(r.id)) {
        r.request_focus();
    }
}

/// The menu of a right click, which the menu key and Shift + F10 open too, and a reader.
pub fn menu(r: &Response) -> Popup<'_> {
    let at_row = r.has_focus() || with(&r.ctx, |v| v.here == Some(r.id)).unwrap_or_default() && r.ctx.memory(|m| m.focused().is_none());
    let asked = r.ctx.input(|i| {
        at_row && (i.key_pressed(Key::Menu) || i.modifiers.shift && i.key_pressed(Key::F10)) || i.has_accesskit_action_request(r.id, Action::ShowContextMenu)
    });
    node(r, |n| n.add_action(Action::ShowContextMenu));
    let popup = Popup::context_menu(r);
    // The mouse opens it where it is, the keyboard under the row.
    let by_key = popup.get_id().with("by key");
    if asked {
        Popup::open_id(&r.ctx, popup.get_id());
        r.ctx.data_mut(|d| d.insert_temp(by_key, r.rect.left_bottom()));
    } else if r.secondary_clicked() {
        r.ctx.data_mut(|d| d.remove::<Pos2>(by_key));
    }
    match r.ctx.data(|d| d.get_temp(by_key)) {
        Some(at) => popup.at_position(at),
        None => popup,
    }
}

/// Did a reader press this, or Enter while it has the keyboard? Not the mouse.
pub fn asked(r: &Response) -> bool {
    r.ctx.input(|i| i.has_accesskit_action_request(r.id, Action::Click)) || r.has_focus() && r.ctx.input(|i| i.key_pressed(Key::Enter))
}

/// What a slider says and does.
pub struct Slide<'a> {
    pub name: &'a str,
    /// How a value is said.
    pub say: &'a dyn Fn(f64) -> String,
    pub value: f64,
    pub range: (f64, f64),
    pub step: f64,
    /// It moves by itself: while it has the keyboard, it says only what the listener did.
    pub moving: bool,
}

/// Tells a slider and moves it with the arrow keys while it has the keyboard, or as a reader asks. Returns the new value.
pub fn slide(r: &Response, s: &Slide) -> Option<f64> {
    let mut to = s.value;
    let focus = r.has_focus();
    if focus {
        r.ctx.memory_mut(|m| m.set_focus_lock_filter(r.id, EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() }));
        r.ctx.input_mut(|i| {
            for (key, by) in [(Key::ArrowRight, 1.0), (Key::ArrowUp, 1.0), (Key::ArrowLeft, -1.0), (Key::ArrowDown, -1.0)] {
                to += by * s.step * i.count_and_consume_key(Modifiers::NONE, key) as f64;
            }
        });
    }
    if listening(&r.ctx) {
        r.ctx.input(|i| {
            to += s.step * i.num_accesskit_action_requests(r.id, Action::Increment) as f64;
            to -= s.step * i.num_accesskit_action_requests(r.id, Action::Decrement) as f64;
            for request in i.accesskit_action_requests(r.id, Action::SetValue) {
                if let Some(ActionData::NumericValue(v)) = request.data {
                    to = v;
                }
            }
        });
    }
    to = to.clamp(s.range.0, s.range.1.max(s.range.0));
    let moved = to != s.value;
    if !listening(&r.ctx) {
        return moved.then_some(to);
    }
    let (mut value, end) = (to, s.range.1);
    if s.moving {
        with(&r.ctx, |v| {
            match v.held {
                Some((id, at, of)) if focus && !moved && id == r.id && of == end => value = at,
                _ if focus => v.held = Some((r.id, value, end)),
                _ => {
                    v.held = v.held.filter(|h| h.0 != r.id);
                    value = (value / 5.0).floor() * 5.0;
                }
            }
        });
    }
    node(r, |n| {
        n.set_role(Role::Slider);
        n.set_label(s.name);
        n.set_value((s.say)(value));
        n.set_numeric_value(value);
        n.set_min_numeric_value(s.range.0);
        n.set_max_numeric_value(s.range.1);
        n.set_numeric_value_step(s.step);
        for action in [Action::SetValue, Action::Increment, Action::Decrement] {
            n.add_action(action);
        }
    });
    moved.then_some(to)
}

/// How far something is, in percent.
pub fn progress(p: &Painter, rect: Rect, name: &str, done: f32) {
    if listening(p.ctx()) {
        // In tens: a reader beeps or speaks at each step.
        let text = format!("{name}\n{}", (done.clamp(0.0, 1.0) * 10.0).floor() * 10.0);
        let (at, layer) = (moment(p), p.layer_id());
        with(p.ctx(), |v| v.said.push(Said { layer, part: v.inside(layer), at, rect, text, role: Role::ProgressIndicator, live: None, key: Some("progress") }));
    }
}

fn texts(shape: &Shape, clip: Rect, layer: LayerId, at: usize, out: &mut Vec<Text>) {
    match shape {
        Shape::Vec(v) => v.iter().for_each(|s| texts(s, clip, layer, at, out)),
        Shape::Text(t) if t.opacity_factor > 0.05 && t.override_text_color.is_none_or(|c| c.a() > 8) && t.galley.text().chars().any(char::is_alphanumeric) => {
            let rect = t.galley.rect.translate(t.pos.to_vec2());
            // The glow around a title is the title again.
            let again = out.iter().rev().take(9).any(|o| o.text == t.galley.text() && o.rect.center().distance(rect.center()) < 6.0);
            if !again && clip.is_positive() && rect.right() > clip.left() && rect.left() < clip.right() {
                out.push(Text { layer, at, rect, away: !clip.intersects(rect), text: t.galley.text().replace('\n', " ") });
            }
        }
        _ => {}
    }
}

impl egui::Plugin for Voice {
    fn debug_name(&self) -> &'static str {
        "voice"
    }

    /// egui itself would press what lies behind something else, which no mouse can.
    fn input_hook(&mut self, _: &Context, input: &mut RawInput) {
        let told = self.told.as_ref();
        input.events.retain(|e| match e {
            Event::AccessKitActionRequest(r) => told.is_some_and(|t| t.contains(&r.target_node)),
            _ => true,
        });
    }

    fn on_begin_pass(&mut self, _: &mut Ui) {
        *self = Voice { told: self.told.take(), held: self.held.take(), menus: std::mem::take(&mut self.menus), ..Default::default() };
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        if !listening(ctx) {
            return;
        }
        self.layers = ctx.memory(|m| m.layer_ids().filter(|l| l.order != Order::Tooltip && l.order != Order::Debug).collect());
        ctx.graphics(|g| {
            for &layer in &self.layers {
                for (at, s) in g.get(layer).into_iter().flat_map(|l| l.all_entries()).enumerate() {
                    texts(&s.shape, s.clip_rect, layer, at, &mut self.texts);
                }
            }
        });
        // A menu that has just come up gets the keyboard, or a reader wouldn't notice it.
        let mut menus = HashSet::new();
        let mut first = None;
        ctx.viewport(|v| {
            let popups = v.this_pass.layers.values().flat_map(|l| l.open_popups.iter());
            for layer in popups.filter_map(|id| self.layers.iter().find(|l| l.id == *id)) {
                let fresh = menus.insert(*layer) && !self.menus.contains(layer);
                let item = v.this_pass.widgets.get_layer(*layer).find(|w| w.enabled && w.sense.is_focusable());
                if let Some(item) = item.filter(|_| fresh) {
                    first = Some(item.id);
                } else if fresh {
                    // Its first frame only finds its size.
                    menus.remove(layer);
                }
            }
        });
        self.menus = menus;
        if let Some(id) = first {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        ctx.viewport(|v| {
            for &layer in &self.layers {
                for (at, w) in v.this_pass.widgets.get_layer(layer).enumerate() {
                    self.controls.push(Control { id: w.id.accesskit_id(), layer, at, rect: w.rect, away: !w.interact_rect.is_positive() });
                }
            }
        });
    }

    fn output_hook(&mut self, _: &Context, output: &mut FullOutput) {
        let Some(update) = &mut output.platform_output.accesskit_update else { return };
        let Some(root) = update.tree.as_ref().map(|t| t.root) else { return };
        let mut nodes: HashMap<NodeId, Node> = std::mem::take(&mut update.nodes).into_iter().collect();
        let kids = self.tree(&mut nodes);
        if let Some(n) = nodes.get_mut(&root) {
            n.set_children(kids);
        }
        let (mut todo, mut told) = (vec![root], HashSet::new());
        while let Some(id) = todo.pop() {
            if let Some(n) = nodes.get(&id)
                && told.insert(id)
            {
                todo.extend(n.children());
            }
        }
        update.nodes = nodes.into_iter().filter(|(id, _)| told.contains(id)).collect();
        if !told.contains(&update.focus) || update.focus == root {
            update.focus = self.here.map(|h| h.accesskit_id()).filter(|h| told.contains(h)).unwrap_or(root);
        }
        self.told = Some(told);
    }
}

/// A place in the tree.
struct Item {
    id: NodeId,
    rect: Rect,
    /// The large parts of the window come as they were painted.
    turn: Option<usize>,
}

fn hash(of: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    ("voice", of).hash(&mut h);
    h.finish()
}

fn plain(n: &Node) -> bool {
    matches!(n.role(), Role::GenericContainer | Role::ScrollView | Role::Unknown | Role::Window | Role::Pane) && !n.supports_action(Action::Click) && !n.supports_action(Action::Focus)
}

fn holds(role: Role) -> bool {
    matches!(role, Role::Menu | Role::Dialog | Role::ListBox | Role::RadioGroup | Role::Group | Role::MenuBar)
}

fn bounds(r: Rect) -> egui::accesskit::Rect {
    let [x0, y0, x1, y1] = [r.min.x, r.min.y, r.max.x, r.max.y].map(f64::from);
    egui::accesskit::Rect { x0, y0, x1, y1 }
}

/// Line by line, as one reads.
fn in_order(items: &mut Vec<Item>) {
    if items.iter().any(|i| i.turn.is_some()) {
        items.sort_by_key(|i| i.turn.unwrap_or(usize::MAX));
        return;
    }
    items.sort_by(|a, b| a.rect.center().y.total_cmp(&b.rect.center().y));
    let mut out: Vec<Item> = Vec::with_capacity(items.len());
    let mut from = 0;
    for item in items.drain(..) {
        if let Some(first) = out.get(from) {
            let near = (first.rect.height().min(item.rect.height()) / 2.0).max(6.0);
            if item.rect.center().y - first.rect.center().y > near {
                out[from..].sort_by(|a, b| a.rect.left().total_cmp(&b.rect.left()));
                from = out.len();
            }
        }
        out.push(item);
    }
    out[from..].sort_by(|a, b| a.rect.left().total_cmp(&b.rect.left()));
    *items = out;
}

impl Voice {
    /// The part that is open now.
    fn inside(&self, layer: LayerId) -> Option<usize> {
        self.open.iter().rev().copied().find(|i| self.parts[*i].layer == layer && !matches!(self.parts[*i].kind, Kind::Silent | Kind::Hidden))
    }

    /// The innermost part something belongs to, and if its words are kept back there, how.
    fn part(&self, layer: LayerId, inside: impl Fn(&Part) -> bool) -> (Option<usize>, Option<&Kind>) {
        let mut silent = None;
        for (i, p) in self.parts.iter().enumerate().rev() {
            if p.layer == layer && inside(p) {
                if !matches!(p.kind, Kind::Silent | Kind::Hidden) {
                    return (Some(i), silent);
                }
                silent = silent.or(Some(&p.kind));
            }
        }
        (None, silent)
    }

    fn covered(&self, layer: LayerId, before: impl Fn((usize, usize)) -> bool, rect: Rect, away: bool) -> bool {
        self.covers.iter().any(|(l, at, r)| *l == layer && before(*at) && (r.contains(rect.center()) || away && r.x_range().contains(rect.center().x)))
    }

    /// Puts the window together from controls, words and parts. Returns what stands at the top.
    fn tree(&mut self, nodes: &mut HashMap<NodeId, Node>) -> Vec<NodeId> {
        let mut inside: HashMap<NodeId, NodeId> = HashMap::new();
        for (id, n) in nodes.iter() {
            inside.extend(n.children().iter().map(|k| (*k, *id)));
        }
        // Controls, and the part each is in. What is inside another control stays there.
        let mut controls: Vec<(usize, Option<usize>)> = vec![];
        let mut holders: HashMap<LayerId, NodeId> = HashMap::new();
        for (i, c) in self.controls.iter().enumerate() {
            let Some(n) = nodes.get(&c.id) else { continue };
            if holds(n.role()) {
                holders.entry(c.layer).or_insert(c.id);
                continue;
            }
            let mut up = inside.get(&c.id);
            let within = loop {
                match up.and_then(|u| Some((u, nodes.get(u)?))) {
                    // A menu stands for itself, also when egui counts it to the control that opened it.
                    Some((_, n)) if holds(n.role()) => break false,
                    Some((u, n)) if plain(n) => up = inside.get(u),
                    Some(_) => break true,
                    None => break false,
                }
            };
            if plain(n) || within || self.covered(c.layer, |at| c.at < at.0, c.rect, c.away) {
                continue;
            }
            controls.push((i, self.part(c.layer, |p| (p.from.0..p.to.0).contains(&c.at)).0));
        }
        let mut items: HashMap<(LayerId, Option<usize>), Vec<Item>> = HashMap::new();
        let mut names: HashMap<NodeId, Vec<(Pos2, String)>> = HashMap::new();
        let mut many: HashMap<u64, u32> = HashMap::new();
        let mut fresh = |of: u64| {
            let nth = many.entry(of).or_default();
            *nth += 1;
            NodeId(hash((of, *nth)))
        };
        for t in &self.texts {
            if self.covered(t.layer, |at| t.at < at.1, t.rect, t.away) {
                continue;
            }
            let (part, silent) = self.part(t.layer, |p| (p.from.1..p.to.1).contains(&t.at));
            if silent == Some(&Kind::Hidden) {
                continue;
            }
            let on = controls.iter().filter(|(i, p)| {
                let c = &self.controls[*i];
                c.layer == t.layer && *p == part && c.rect.contains(t.rect.center())
            });
            let on = on.min_by(|a, b| self.controls[a.0].rect.area().total_cmp(&self.controls[b.0].rect.area()));
            let (mut text, mut heading) = (t.text.clone(), false);
            // Capitals of a title that is still coming in, at the most.
            for _ in 0..2 {
                if let Some((of, head)) = self.meant.get(&text) {
                    (text, heading) = (of.clone(), heading || *head);
                }
            }
            if let Some((i, _)) = on {
                let all = names.entry(self.controls[*i].id).or_default();
                if all.iter().all(|a| a.1 != text) {
                    all.push((t.rect.left_center(), text));
                }
            } else if silent.is_none() {
                // Numbers in it may run: it stays the same words.
                let still: String = text.chars().map(|c| if c.is_numeric() { '#' } else { c }).collect();
                let id = fresh(hash((t.layer, part, still)));
                let mut n = Node::new(if heading { Role::Heading } else { Role::Label });
                if heading {
                    n.set_label(text);
                    n.set_level(if t.rect.height() > 24.0 { 1 } else { 2 });
                } else {
                    n.set_value(text);
                }
                if matches!(part.map(|p| &self.parts[p].kind), Some(Kind::Loud { .. })) {
                    n.set_live(Live::Assertive);
                }
                n.set_bounds(bounds(t.rect));
                nodes.insert(id, n);
                items.entry((t.layer, part)).or_default().push(Item { id, rect: t.rect, turn: None });
            }
        }
        for s in &self.said {
            if self.covered(s.layer, |at| s.at.1 < at.1, s.rect, false) && s.live.is_none() {
                continue;
            }
            let part = s.part;
            let id = fresh(s.key.map_or_else(|| hash((s.layer, part, &s.text)), hash));
            let mut n = Node::new(s.role);
            n.set_bounds(bounds(s.rect));
            match (s.role, s.text.split_once('\n')) {
                (Role::ProgressIndicator, Some((name, done))) => {
                    n.set_label(name);
                    n.set_min_numeric_value(0.0);
                    n.set_max_numeric_value(100.0);
                    n.set_numeric_value(done.parse().unwrap_or_default());
                }
                (Role::Label, _) => n.set_value(s.text.as_str()),
                _ => n.set_label(s.text.as_str()),
            }
            if let Some(live) = s.live {
                n.set_live(live);
            }
            if matches!(part.map(|p| &self.parts[p].kind), Some(Kind::Loud { .. })) {
                n.set_live(Live::Assertive);
            }
            nodes.insert(id, n);
            items.entry((s.layer, part)).or_default().push(Item { id, rect: s.rect, turn: None });
        }
        for (i, part) in &controls {
            let c = &self.controls[*i];
            let n = nodes.get_mut(&c.id).unwrap();
            let mut painted = names.remove(&c.id).unwrap_or_default();
            // From the left, line by line.
            painted.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
            for line in painted.chunk_by_mut(|a, b| b.0.y - a.0.y < 4.0) {
                line.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
            }
            let painted = painted.into_iter().map(|p| p.1).collect::<Vec<_>>().join(", ");
            let tip = n.description().map(str::to_owned);
            // egui takes the words that come up under the mouse for a name if there is none.
            let own = n.label().filter(|l| self.named.contains(&c.id) || Some(*l) != tip.as_deref()).map(str::to_owned);
            let choice = matches!(n.role(), Role::ComboBox | Role::TextInput | Role::MultilineTextInput | Role::SearchInput);
            let name = match own {
                Some(name) => name,
                None if choice => n.placeholder().map(str::to_owned).or(tip.clone()).unwrap_or_default(),
                None if painted.is_empty() => tip.clone().unwrap_or_default(),
                None => painted,
            };
            let name = name + self.also.get(&c.id).map_or("", String::as_str);
            let name = name.trim_start_matches(", ");
            if name.is_empty() {
                n.clear_label();
            } else {
                n.set_label(name);
            }
            if tip.is_some_and(|t| name.contains(&t)) {
                n.clear_description();
            }
            if matches!(n.role(), Role::Unknown | Role::GenericContainer) {
                n.set_role(Role::Button);
            }
            if n.children().iter().any(|k| holders.values().any(|h| h == k)) {
                n.set_children(n.children().iter().copied().filter(|k| !holders.values().any(|h| h == k)).collect::<Vec<_>>());
            }
            items.entry((c.layer, *part)).or_default().push(Item { id: c.id, rect: c.rect, turn: None });
        }
        // The parts, the innermost first: each stands in the one around it.
        for (i, p) in self.parts.iter().enumerate().rev() {
            let Some(mut kids) = items.remove(&(p.layer, Some(i))) else { continue };
            in_order(&mut kids);
            let (role, name, set) = match &p.kind {
                Kind::Group { role, name, many, multi } => (*role, name, Some((*many, *multi))),
                Kind::Loud { role, name } => (*role, name, None),
                Kind::Silent | Kind::Hidden => continue,
            };
            let mut n = Node::new(role);
            if !name.is_empty() {
                n.set_label(name.as_str());
            }
            if let Some((many, multi)) = set {
                if let Some(many) = many {
                    n.set_size_of_set(many);
                }
                if multi {
                    n.set_multiselectable();
                }
            }
            let rect = kids.iter().fold(Rect::NOTHING, |r, k| r.union(k.rect));
            n.set_bounds(bounds(rect));
            n.set_children(kids.iter().map(|k| k.id).collect::<Vec<_>>());
            let id = fresh(hash((p.layer, role as u8, name)));
            nodes.insert(id, n);
            let around = self.part(p.layer, |o| (o.from.0, o.from.1) <= p.from && p.to <= o.to && !std::ptr::eq(o, p));
            // Two that began at the same moment: the first one is around.
            let around = around.0.filter(|o| *o < i);
            items.entry((p.layer, around)).or_default().push(Item { id, rect, turn: matches!(role, Role::Navigation | Role::Main | Role::Region).then_some(i) });
        }
        let mut top = vec![];
        for layer in &self.layers {
            let Some(mut kids) = items.remove(&(*layer, None)) else { continue };
            in_order(&mut kids);
            let kids: Vec<NodeId> = kids.iter().map(|k| k.id).collect();
            match holders.get(layer).and_then(|h| Some((*h, nodes.get_mut(h)?))) {
                Some((id, n)) => {
                    n.set_children(kids);
                    top.push(id);
                }
                None => top.extend(kids),
            }
        }
        top
    }
}
