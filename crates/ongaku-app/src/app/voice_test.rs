//! What a screen reader is told of Ongaku, and that it can press nothing a mouse couldn't. Made-up songs, no sound.

use std::sync::{Mutex, MutexGuard};

use super::*;
use egui::accesskit::{Action, ActionData, Live, Node, NodeId, Role, Toggled};
use egui::{Event, Key, Modifiers, Pos2, RawInput};
use ongaku_voice::test::{Told, request};

/// All of them use one library, one after the other.
static ONE: Mutex<()> = Mutex::new(());

struct Desk {
    app: App,
    ctx: egui::Context,
    frame: eframe::Frame,
    time: f64,
    _one: MutexGuard<'static, ()>,
}

fn song(path: &str, title: &str, artist: &str, album: &str, number: u32) -> crate::library::Track {
    let mut t = crate::library::synthetic(1).remove(0);
    (t.path, t.title, t.artist, t.album, t.number, t.duration) = (path.into(), title.into(), artist.into(), album.into(), number, 200.0);
    t
}

impl Desk {
    fn new() -> Desk {
        let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let dir = crate::store::test_data();
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), vec![], Some(dir), Instant::now(), false);
        app.selftest = None;
        let mut tracks = vec![
            song(r"Q:\Music\1.mp3", "First light", "The Made Up", "Morning", 1),
            song(r"Q:\Music\2.mp3", "Second wind", "The Made Up", "Morning", 2),
            song(r"Q:\Music\3.mp3", "Third rail", "Nobody", "Evening", 1),
        ];
        for n in 1..=3 {
            tracks.push(song(&format!(r"Q:\Books\Story\{n}.mp3"), &format!("Part {n}"), "A Writer", "A long story", n));
        }
        let spec = crate::library::BookSpec { roots: vec![r"Q:\Books".into()], albums: Default::default() };
        app.lib = crate::library::build(vec![r"Q:\Music".into()], tracks, &Default::default(), &spec);
        app.loaded = true;
        app.scanning = None;
        app.playlists = vec![
            Playlist { id: 7, name: "For the road".into(), items: vec![r"Q:\Music\1.mp3".into(), r"Q:\Music\3.mp3".into()], rules: None, unread_rules: String::new() },
            Playlist { id: 8, name: "Clever".into(), items: vec![], rules: Some(crate::smart::Smart::default()), unread_rules: String::new() },
        ];
        app.settings.look.motion = crate::settings::Motion::Off;
        app.rev += 1;
        assert_eq!(app.lib.books.len(), 1);
        Desk { app, ctx, frame: eframe::Frame::_new_kittest(), time: 0.0, _one: one }
    }
    fn run(&mut self, events: Vec<Event>) -> egui::FullOutput {
        self.time += 0.1;
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1400.0, 900.0)));
        let input = RawInput { events, screen_rect, time: Some(self.time), focused: true, ..Default::default() };
        let (app, frame) = (&mut self.app, &mut self.frame);
        let mut out = self.ctx.run_ui(input, |ui| eframe::App::ui(app, ui, frame));
        out.textures_delta.clear();
        out
    }
    fn told_after(&mut self, events: Vec<Event>) -> Told {
        self.ctx.enable_accesskit();
        Told::new(&self.run(events))
    }
    /// A few times: what comes up needs a moment.
    fn told(&mut self) -> Told {
        for _ in 0..4 {
            self.told_after(vec![]);
        }
        self.told_after(vec![])
    }
    fn act(&mut self, target: NodeId, action: Action, data: Option<ActionData>) -> Told {
        self.told_after(vec![request(target, action, data)]);
        self.told()
    }
    fn press(&mut self, target: NodeId) -> Told {
        self.act(target, Action::Click, None)
    }
    fn click(&mut self, n: &Node) {
        let b = n.bounds().unwrap();
        let pos = pos2((b.x0 + b.x1) as f32 / 2.0, (b.y0 + b.y1) as f32 / 2.0);
        self.run(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.run(vec![Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
        }
        self.run(vec![Event::PointerGone]);
    }
    fn key(&mut self, key: Key) -> Told {
        for pressed in [true, false] {
            self.told_after(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }]);
        }
        self.told()
    }
    fn play(&mut self, at: usize) {
        self.app.queue = vec![0, 1, 2];
        self.app.qpos = Some(at);
        self.app.status = Status { state: State::Playing, track: Some(at), position: 12.0, duration: Some(200.0), ..Default::default() };
    }
}

fn row<'a>(t: &'a Told, name: &str) -> &'a (NodeId, Node) {
    t.starts(Role::ListBoxOption, name).unwrap_or_else(|| panic!("no row {name}:\n{}", t.all_of_it()))
}

/// Until 0.9.1 Play ignored a lit shuffle button and went through the list in its order.
#[test]
fn play_mixes_while_shuffle_is_on() {
    let mut d = Desk::new();
    let list: Vec<usize> = (0..60).map(|i| i % d.app.lib.tracks.len()).collect();
    d.app.play_all(list.clone());
    assert_eq!((d.app.queue.clone(), d.app.qpos), (list.clone(), Some(0)), "shuffle is off");
    d.app.shuffle = true;
    d.app.play_all(list.clone());
    assert_ne!(d.app.queue, list, "shuffle is on");
    let (mut a, mut b) = (d.app.queue.clone(), list);
    a.sort_unstable();
    b.sort_unstable();
    assert_eq!((a, d.app.qpos), (b, Some(0)), "every song, once each");
}

#[test]
fn the_player_says_what_it_does() {
    let mut d = Desk::new();
    d.app.shuffle = true;
    let t = d.told();
    t.get(Role::Button, tr("Play"));
    assert_eq!(t.get(Role::Button, tr("Shuffle")).1.toggled(), Some(Toggled::True));
    d.play(1);
    let t = d.told();
    for name in [tr("Pause"), tr("Next||song"), tr("Previous||song")] {
        t.get(Role::Button, name);
    }
    let liked = t.get(Role::Button, tr("Liked||songs you like"));
    assert_eq!(liked.1.toggled(), Some(Toggled::False));
    let id = liked.0;
    let t = d.press(id);
    assert_eq!(t.node(id).toggled(), Some(Toggled::True));
    // Repeat: which kind.
    let repeat = t.get(Role::Button, &format!("{}, {}", tr("Repeat"), tr("Off"))).0;
    let t = d.press(repeat);
    assert!(d.app.repeat == Repeat::All);
    t.get(Role::Button, &format!("{}, {}", tr("Repeat"), tr("All songs")));
    let volume = t.get(Role::Slider, tr("Volume")).0;
    let before = d.app.settings.volume;
    d.act(volume, Action::Increment, None);
    assert!((d.app.settings.volume - before - 0.05).abs() < 0.001, "{before} {}", d.app.settings.volume);
    d.act(volume, Action::SetValue, Some(ActionData::NumericValue(0.0)));
    assert_eq!(d.app.settings.volume, 0.0);
}

/// The place in the song runs on, and none of it is read out by itself.
#[test]
fn the_position_does_not_chatter() {
    let mut d = Desk::new();
    d.play(0);
    let t = d.told();
    let (seek, node) = t.get(Role::Slider, tr("Position||in a song"));
    assert_eq!(node.value(), Some("0:10 / 3:20"));
    assert!(node.live().is_none());
    assert!(!t.all_of_it().contains("0:12"), "{}", t.all_of_it());
    let seek = *seek;
    let said = |t: &Told| t.0.nodes.iter().filter(|(_, n)| n.live().is_some()).map(|(id, n)| (*id, Told::name(n).to_owned())).collect::<Vec<_>>();
    let first = said(&t);
    let t = d.act(seek, Action::Focus, None);
    assert_eq!(t.0.focus, seek);
    let at = t.node(seek).value().unwrap().to_owned();
    for s in 13..40 {
        d.app.status.position = f64::from(s);
        let t = d.told_after(vec![]);
        assert_eq!(t.node(seek).value(), Some(at.as_str()));
        assert_eq!(said(&t), first);
    }
    // The next song is announced, once and politely, and the slider belongs to that one.
    d.play(1);
    d.app.status.duration = Some(100.0);
    d.told_after(vec![]);
    let t = d.told();
    assert_eq!(t.live(Live::Polite), [format!("{}: Second wind, The Made Up", tr("Now playing"))]);
    assert_eq!(t.node(seek).value(), Some("0:12 / 1:40"));
}

#[test]
fn songs_are_a_list() {
    let mut d = Desk::new();
    d.play(1);
    let t = d.told();
    let (_, list) = t.get(Role::ListBox, tr("Songs"));
    assert_eq!(list.size_of_set(), Some(3));
    let (first, node) = row(&t, "First light").clone();
    assert!(Told::name(&node).contains("The Made Up") && node.is_selected() == Some(false));
    assert!(Told::name(&row(&t, "Second wind").1).ends_with(tr("Now playing")));
    // The first press chooses it, as a click does.
    (d.app.queue, d.app.qpos) = (vec![], None);
    let t = d.press(first);
    assert_eq!(row(&t, "First light").1.is_selected(), Some(true));
    assert!(d.app.queue.is_empty());
    // The next one plays it, as a double click does.
    d.press(first);
    assert_eq!(d.app.current().map(|c| &*d.app.lib.tracks[c].title), Some("First light"));
    d.app.player.set_queue(vec![], 0);
}

#[test]
fn the_arrow_keys_take_a_reader_along() {
    let mut d = Desk::new();
    d.told();
    d.key(Key::ArrowDown);
    let t = d.key(Key::ArrowDown);
    assert!(t.focus().role() == Role::ListBoxOption && t.focus().is_selected() == Some(true), "{:?}", t.focus());
}

/// The menu of a right click opens with the menu key, and the keyboard goes there.
#[test]
fn a_reader_reaches_the_menu_of_a_song() {
    let mut d = Desk::new();
    let id = row(&d.told(), "First light").0;
    let t = d.act(id, Action::ShowContextMenu, None);
    let item = t.get(Role::Button, tr("Play next")).0;
    assert!(t.focus().role() == Role::Button, "{:?}", t.focus());
    d.press(item);
    assert_eq!(d.app.queue.len(), 1);
}

#[test]
fn every_page_can_be_told() {
    let mut d = Desk::new();
    let pages = [
        View::Songs, View::Albums, View::Album(0), View::Artists, View::Artist(0), View::Folders(None), View::Folders(Some(0)), View::Playlists, View::Playlist(7), View::Playlist(8),
        View::Liked, View::Queue, View::Search, View::Themes, View::Shelf, View::Book(0), View::Bookmarks, View::Stats, View::Wrapped(0), View::Settings, View::Lyrics,
    ];
    for playing in [false, true] {
        if playing {
            d.play(0);
        }
        for v in pages {
            d.app.go(v);
            d.told();
            std::thread::sleep(Duration::from_millis(30));
            // Told::new looks at every control.
            let t = d.told();
            assert!(t.all(Role::Heading).iter().any(|h| !Told::name(h).is_empty()) || matches!(v, View::Wrapped(_) | View::Lyrics), "{v:?}\n{}", t.all_of_it());
            if v == View::Stats {
                // Every hour stands with its heading.
                assert_eq!(t.get(Role::Group, tr("When you listen")).1.children().len(), 26);
            }
            if std::env::var_os("ONGAKU_TOLD").is_some() {
                println!("==== {v:?}\n{}", t.all_of_it());
            }
        }
    }
    for section in 0..8 {
        d.app.view = View::Settings;
        d.app.prefs.section = section;
        let t = d.told();
        assert_eq!(t.all(Role::Tab).iter().filter(|n| n.is_selected() == Some(true)).count(), 2, "{}", t.all_of_it());
        if std::env::var_os("ONGAKU_TOLD").is_some() {
            println!("==== settings {section}\n{}", t.all_of_it());
        }
    }
    d.app.smart_edit = Some(8);
    d.app.view = View::Playlist(8);
    let t = d.told();
    assert!(!t.all(Role::ComboBox).is_empty(), "{}", t.all_of_it());
    // The Deck, and the mini player.
    d.app.settings.deck = true;
    let t = d.told();
    t.get(Role::TabList, tr("Playlists"));
    t.get(Role::Slider, tr("Position||in a song"));
    if std::env::var_os("ONGAKU_TOLD").is_some() {
        println!("==== deck\n{}", t.all_of_it());
    }
    let ctx = d.ctx.clone();
    d.app.toggle_mini(&ctx);
    let t = d.told();
    t.get(Role::Slider, tr("Position||in a song"));
    t.get(Role::Button, tr("Pause"));
    if std::env::var_os("ONGAKU_TOLD").is_some() {
        println!("==== mini\n{}", t.all_of_it());
    }
}

#[test]
fn a_book_says_its_place_and_its_speed() {
    let mut d = Desk::new();
    d.app.book = Some(books::BookNow { id: d.app.lib.books[0].id.clone(), file: 0 });
    d.app.status = Status { state: State::Playing, track: Some(0), position: 30.0, duration: Some(200.0), ..Default::default() };
    d.app.go(View::Book(0));
    let t = d.told();
    let chapters = &t.get(Role::ListBox, tr("Chapters")).1;
    assert_eq!(chapters.size_of_set(), Some(3));
    row(&t, &format!("Part 1, {}", tr("Now reading")));
    row(&t, "Part 2, 3:20");
    let speed = &t.get(Role::RadioGroup, tr("Speed")).1;
    assert_eq!(speed.children().iter().filter(|k| t.node(**k).toggled() == Some(Toggled::True)).count(), 1);
    t.get(Role::RadioGroup, tr("Sleep||sleep timer"));
    assert!(t.live(Live::Polite).contains(&format!("{}: A long story", tr("Now reading")).as_str()));
}

/// Without our copy of its Windows part a reader says typed letters twice. After an update of AccessKit cargo would leave
/// that copy out with no more than a warning.
#[test]
fn each_part_says_which_program_it_belongs_to() {
    let lock = include_str!("../../../../Cargo.lock");
    let used = lock.split("[[package]]").find(|p| p.contains("name = \"accesskit_windows\"")).unwrap();
    assert!(!used.contains("source = "), "not the one in vendor: {used}");
    let copy = include_str!("../../../../vendor/accesskit_windows/src/node.rs");
    assert!(copy.contains("UIA_ProcessIdPropertyId => {"));
}

/// The key for the settings: a reader hears "Settings" and the tab it's on. Without a reader the keyboard goes nowhere.
#[test]
fn the_key_for_the_settings_says_where_it_leads() {
    let press = |pressed| {
        let modifiers = if pressed { Modifiers::COMMAND } else { Modifiers::NONE };
        vec![Event::ModifiersChanged(modifiers), Event::Key { key: Key::Comma, physical_key: None, pressed, repeat: false, modifiers }]
    };
    let mut d = Desk::new();
    d.run(press(true));
    d.run(press(false));
    assert!(d.app.view == View::Settings && d.ctx.memory(|m| m.focused()).is_none());
    d.app.go(View::Songs);
    d.told();
    for section in [0, 2] {
        d.app.prefs.section = section;
        d.told_after(press(true));
        d.told_after(press(false));
        let t = d.told();
        assert!(d.app.view == View::Settings);
        assert_eq!((t.focus().role(), Told::name(t.focus()), t.focus().is_selected()), (Role::Tab, tr(["Appearance", "", "Equalizer"][section]), Some(true)));
        let tabs = &t.get(Role::TabList, tr("Settings")).1;
        assert!(tabs.children().contains(&t.0.focus), "{}", t.all_of_it());
        // Tab goes on from there.
        let next = d.key(Key::Tab);
        assert!(next.focus().role() == Role::Tab && next.0.focus != t.0.focus);
    }
}

#[test]
fn settings_say_what_they_are_for() {
    let mut d = Desk::new();
    d.app.go(View::Settings);
    let t = d.told();
    let (id, plain) = t.get(Role::Switch, tr("Plain background")).clone();
    let before = d.app.settings.look.plain_background;
    assert_eq!(plain.toggled(), Some(Toggled::from(before)));
    let t = d.press(id);
    assert_eq!(d.app.settings.look.plain_background, !before);
    assert_eq!(t.node(id).toggled(), Some(Toggled::from(!before)));
    t.get(Role::ComboBox, tr("Language"));
    d.app.prefs.section = 2;
    let t = d.told();
    let band = t.get(Role::Slider, "1k Hz").0;
    d.act(band, Action::Increment, None);
    assert_eq!(d.app.settings.playback.bands[5], 0.5);
}

/// What happens is read out at once, and only as long as it's there.
#[test]
fn news_is_read_out_once() {
    let mut d = Desk::new();
    d.told();
    d.app.toast("Something went wrong", None);
    let t = d.told();
    assert_eq!(t.live(Live::Assertive), ["Something went wrong"]);
    let ids = |t: &Told| t.0.nodes.iter().filter(|(_, n)| n.live() == Some(Live::Assertive)).map(|n| n.0).collect::<Vec<_>>();
    let first = ids(&t);
    assert_eq!(ids(&d.told()), first);
    d.app.toast = None;
    assert!(d.told().live(Live::Assertive).is_empty());
}

fn newer() -> crate::update::Release {
    crate::update::Release {
        tag: "v99.0.0".into(),
        version: (99, 0, 0),
        name: "Ongaku 99.0.0".into(),
        notes: "- Something made up".into(),
        date: "2026-12-04".into(),
        page: String::new(),
        asset: Some(crate::update::Asset { name: "made-up.exe".into(), url: String::new(), size: 1, sha256: String::new() }),
    }
}

/// No mouse reaches what lies under the card, and egui alone would let a reader press it.
#[test]
fn a_card_covers_what_is_under_it() {
    let mut d = Desk::new();
    d.app.lib = crate::library::build(vec![], crate::library::synthetic(200), &Default::default(), &Default::default());
    d.app.go(View::Albums);
    let t = d.told();
    let all: Vec<(NodeId, Rect)> = t.0.nodes.iter().filter(|(_, n)| n.supports_action(Action::Click)).map(|(id, n)| (*id, n.bounds().unwrap())).map(|(id, b)| (id, Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32)))).collect();
    d.app.updates.result = Some((Ok(Some(newer())), Instant::now()));
    d.app.updates.card = Some(Instant::now());
    let t = d.told();
    let (_, card) = t.get(Role::Dialog, tr("Update available"));
    let b = card.bounds().unwrap();
    let card = Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32));
    let under: Vec<NodeId> = all.iter().filter(|(_, r)| card.contains(r.center())).map(|c| c.0).collect();
    assert!(!under.is_empty(), "nothing is under it");
    for id in under {
        assert!(!t.0.nodes.iter().any(|n| n.0 == id), "{:?}", t.node(id));
        d.press(id);
        assert!(d.app.view == View::Albums && d.app.updates.card.is_some() && d.app.queue.is_empty());
    }
    let later = t.get(Role::Button, tr("Later")).0;
    let t = d.press(later);
    assert!(d.app.updates.card.is_none() && t.find(Role::Dialog, tr("Update available")).is_none());
}

/// A press for something that is gone by now does nothing.
#[test]
fn a_late_press_is_none() {
    let mut d = Desk::new();
    d.app.go(View::Playlist(7));
    let delete = d.told().get(Role::Button, tr("Delete playlist")).0;
    d.app.go(View::Songs);
    d.told();
    d.press(delete);
    assert_eq!(d.app.playlists.len(), 2);
}

/// Deleting takes a reader as many steps as the mouse, and can be taken back as with it.
#[test]
fn a_reader_deletes_in_no_step_less() {
    for by_mouse in [true, false] {
        let mut d = Desk::new();
        d.app.go(View::Playlist(7));
        let t = d.told();
        let (id, node) = t.get(Role::Button, tr("Delete playlist")).clone();
        if by_mouse { d.click(&node) } else { drop(d.press(id)) }
        assert_eq!(d.app.playlists.len(), 1);
        let t = d.told();
        let undo = t.get(Role::Button, tr("Undo")).0;
        d.press(undo);
        assert_eq!(d.app.playlists.len(), 2);
    }
}

/// The question before going back to a backup starts on Cancel.
#[test]
fn the_question_about_a_backup_starts_on_the_safe_side() {
    let mut d = Desk::new();
    d.app.store.as_ref().unwrap().seed_demo_backups(&crate::store::data_dir());
    d.app.view = View::Settings;
    d.app.prefs.section = 5;
    let mut t = d.told();
    for _ in 0..50 {
        if t.find(Role::Button, tr("Use this one")).is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
        t = d.told();
    }
    let ask = t.get(Role::Button, tr("Use this one")).0;
    let t = d.press(ask);
    let (_, question) = t.get(Role::AlertDialog, tr("Use this one"));
    assert!(question.children().len() >= 2);
    assert_eq!(Told::name(t.focus()), tr("Cancel"), "{}", t.all_of_it());
    let no = t.0.focus;
    let t = d.press(no);
    assert!(t.all(Role::AlertDialog).is_empty());
}

/// Every control does the same for a reader as for the mouse.
#[test]
fn a_press_is_a_click() {
    let state = |a: &App| (std::mem::discriminant(&a.view), a.shuffle, a.repeat == Repeat::Off, a.settings.deck, a.playlists.len(), a.queue.len(), a.settings.look.plain_background, a.base.index, a.play_serial, a.liked_order.len(), a.prefs.section);
    for v in [View::Songs, View::Albums, View::Playlists, View::Settings] {
        let start = || {
            let mut d = Desk::new();
            d.app.liked_order.clear();
            d.app.liked.clear();
            d.app.go(v);
            d
        };
        let names: Vec<(Role, String)> = {
            let mut d = start();
            let t = d.told();
            // What opens Explorer or a Windows question isn't for a test.
            let outside = [tr("Add folder"), tr("Open folder"), tr("Choose folder"), tr("Exclusive mode")];
            t.0.nodes.iter().filter(|(_, n)| n.supports_action(Action::Click) && [Role::Button, Role::Tab, Role::Switch, Role::RadioButton].contains(&n.role())).map(|(_, n)| (n.role(), Told::name(n).to_owned())).filter(|(_, n)| !outside.iter().any(|o| n.contains(o))).collect()
        };
        assert!(names.len() > 10);
        for (role, name) in names.iter().take(40) {
            let after = [true, false].map(|mouse| {
                let mut d = start();
                let t = d.told();
                let Some((id, node)) = t.find(*role, name).cloned() else { return None };
                let b = node.bounds().unwrap();
                // Scrolled away: a reader can go there, the mouse has to scroll first.
                if b.y1 > 780.0 && [Role::RadioButton, Role::Switch].contains(role) {
                    return None;
                }
                if mouse { d.click(&node) } else { drop(d.press(id)) }
                d.app.player.set_queue(vec![], 0);
                Some(state(&d.app))
            });
            assert_eq!(after[0], after[1], "{v:?} {role:?} {name}");
        }
    }
}

/// Without a reader nothing is kept for one, and with one the same is painted.
#[test]
fn nothing_changes_for_eyes() {
    let mut d = Desk::new();
    d.play(0);
    // Paused, and the visualizer has come to rest.
    d.app.status.state = State::Paused;
    for _ in 0..40 {
        d.run(vec![]);
        std::thread::sleep(Duration::from_millis(40));
    }
    for v in [View::Songs, View::Albums, View::Settings, View::Book(0)] {
        d.app.go(v);
        let shapes = |d: &mut Desk| {
            for _ in 0..30 {
                d.run(vec![]);
            }
            let out = d.run(vec![]);
            (out.shapes.iter().map(|s| format!("{:?}", s.shape.visual_bounding_rect())).collect::<Vec<_>>(), out.platform_output.accesskit_update.is_some())
        };
        let (plain, told) = shapes(&mut d);
        assert!(!told);
        d.ctx.enable_accesskit();
        let (with, told) = shapes(&mut d);
        assert!(told);
        d.ctx.disable_accesskit();
        let other: Vec<_> = plain.iter().zip(&with).filter(|(a, b)| a != b).take(5).collect();
        assert!(plain == with, "{v:?} {} {} {other:?}", plain.len(), with.len());
    }
}
