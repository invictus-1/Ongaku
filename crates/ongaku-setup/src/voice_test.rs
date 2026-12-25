//! What a screen reader is told of the setup, and where it starts. Made-up places; nothing is installed or removed.

use std::time::Duration;

use super::*;
use egui::accesskit::{Action, Live, NodeId, Toggled};
use egui::{Event, Modifiers, RawInput};
use ongaku_voice::test::{Told, request};

struct Desk {
    app: Setup,
    ctx: egui::Context,
    frame: eframe::Frame,
}

impl Desk {
    fn new(mode: Mode) -> Desk {
        let ctx = egui::Context::default();
        let places = Places::test(&std::env::temp_dir().join("ongaku-setup-told"));
        let app = Setup::new(&eframe::CreationContext::_new_kittest(ctx.clone()), mode, places, None);
        Desk { app, ctx, frame: eframe::Frame::_new_kittest() }
    }
    fn run(&mut self, events: Vec<Event>) -> egui::FullOutput {
        let input = RawInput { events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(760.0, 480.0))), focused: true, ..Default::default() };
        let (app, frame) = (&mut self.app, &mut self.frame);
        let mut out = self.ctx.run_ui(input, |ui| eframe::App::ui(app, ui, frame));
        out.textures_delta.clear();
        out
    }
    fn told_after(&mut self, events: Vec<Event>) -> Told {
        self.ctx.enable_accesskit();
        Told::new(&self.run(events))
    }
    /// When everything has faded in.
    fn told(&mut self) -> Told {
        self.app.t0 -= Duration::from_secs(4);
        self.told_after(vec![]);
        self.told_after(vec![]);
        self.told_after(vec![])
    }
    fn press(&mut self, target: NodeId) -> Told {
        self.told_after(vec![request(target, Action::Click, None)]);
        self.told()
    }
    fn enter(&mut self) {
        self.told_after(vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    }
}

#[test]
fn installing_is_told_from_start_to_end() {
    let mut d = Desk::new(Mode::Install);
    let t = d.told();
    t.get(Role::Heading, "Ongaku  音楽");
    t.get(Role::Button, tr("Minimize"));
    let options = t.get(Role::Button, tr("Install options")).0;
    let t = d.press(options);
    assert!(d.app.screen == Screen::Options);
    // On the button that changes nothing.
    assert_eq!(Told::name(t.focus()), tr("Back||to the screen before"));
    let (id, node) = t.get(Role::Switch, tr("Desktop shortcut")).clone();
    let on = d.app.opts.desktop;
    assert_eq!(node.toggled(), Some(Toggled::from(on)));
    let t = d.press(id);
    assert_eq!((d.app.opts.desktop, t.node(id).toggled()), (!on, Some(Toggled::from(!on))));
    let go = t.get(Role::Button, tr("Install")).0;
    let t = d.press(go);
    assert!(d.app.working());
    assert_eq!(t.live(Live::Polite), [tr("Installing Ongaku")]);
    let bar = |t: &Told| t.get(Role::ProgressIndicator, tr("Installing Ongaku")).1.numeric_value();
    assert_eq!(bar(&t), Some(0.0));
    d.app.shown = 0.57;
    d.app.job.as_ref().unwrap().lock().unwrap().frac = 0.57;
    assert_eq!(bar(&d.told_after(vec![])), Some(50.0));
    d.app.go(Screen::Done);
    let t = d.told();
    assert_eq!(t.live(Live::Polite), [tr("Ongaku is ready")]);
    assert_eq!(Told::name(t.focus()), tr("Close"));
}

/// Enter is for the control that has the keyboard, not for installing.
#[test]
fn enter_presses_only_what_has_the_keyboard() {
    let mut d = Desk::new(Mode::Install);
    let options = d.told().get(Role::Button, tr("Install options")).0;
    d.told_after(vec![request(options, Action::Focus, None)]);
    d.enter();
    assert!(d.app.screen == Screen::Options && d.app.job.is_none(), "{:?}", d.app.screen);
    // With nothing chosen it installs, as before.
    let mut d = Desk::new(Mode::Install);
    d.told();
    d.enter();
    assert!(d.app.working());
}

/// Removing starts on "Keep Ongaku", and Enter there removes nothing.
#[test]
fn removing_starts_on_the_safe_side() {
    let mut d = Desk::new(Mode::Uninstall);
    let t = d.told();
    assert_eq!(Told::name(t.focus()), tr("Keep Ongaku"));
    assert_eq!(t.get(Role::Switch, tr("Also remove my library, playlists and settings")).1.toggled(), Some(Toggled::False));
    d.enter();
    assert!(d.app.screen == Screen::Welcome);
    let remove = t.get(Role::Button, tr("Remove")).0;
    let t = d.press(remove);
    assert!(d.app.working() && !d.app.remove_data);
    assert_eq!(t.live(Live::Polite), [tr("Removing Ongaku")]);
}

#[test]
fn what_went_wrong_is_read_out() {
    let mut d = Desk::new(Mode::Install);
    d.told();
    d.app.go(Screen::Failed("The disk is full.".into()));
    let t = d.told();
    let loud = t.live(Live::Assertive);
    assert!(loud.contains(&tr("That didn't work")) && loud.contains(&"The disk is full."), "{loud:?}");
    assert_eq!(Told::name(t.focus()), tr("Close"));
}

/// Without a reader nothing is kept for one, and the keyboard starts nowhere, as before.
#[test]
fn nothing_changes_without_a_reader() {
    let mut d = Desk::new(Mode::Uninstall);
    d.app.t0 -= Duration::from_secs(4);
    d.run(vec![]);
    assert!(d.run(vec![]).platform_output.accesskit_update.is_none());
    assert!(d.ctx.memory(|m| m.focused().is_none()));
}
