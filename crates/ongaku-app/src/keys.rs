//! Hotkeys: every action can be rebound (Settings › Keys), inside Ongaku and, if the listener
//! turns them on, everywhere in Windows. Media keys and the Windows media overlay always work.

use ongaku_words::key;
use std::collections::BTreeMap;

use egui::Key;

/// (id, label, default inside Ongaku, default everywhere). An empty default means unbound.
pub const ACTIONS: [(&str, &str, &str, &str); 14] = [
    ("toggle", key("Play or pause"), "Space", "Ctrl+Alt+Space"),
    ("next", key("Next song, or chapter"), "Ctrl+Right", "Ctrl+Alt+Right"),
    ("previous", key("Previous song, or chapter"), "Ctrl+Left", "Ctrl+Alt+Left"),
    ("forward", key("Forward 5 seconds"), "Right", ""),
    ("back", key("Back 5 seconds"), "Left", ""),
    ("volume_up", key("Volume up"), "Ctrl+Up", "Ctrl+Alt+Up"),
    ("volume_down", key("Volume down"), "Ctrl+Down", "Ctrl+Alt+Down"),
    ("bookmark", key("Bookmark, in a book"), "B", ""),
    ("search", key("Search"), "Ctrl+K", ""),
    ("mini", key("Mini player"), "Ctrl+M", "Ctrl+Alt+M"),
    ("lyrics", key("Lyrics"), "L", ""),
    ("layout", key("Modern or Deck"), "Ctrl+D", ""),
    ("settings", key("Settings"), "Ctrl+Comma", ""),
    ("fullscreen", key("Full screen"), "F11", ""),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Combo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: Key,
}

impl Combo {
    /// "Ctrl+Alt+Space", "B", "Ctrl+Comma".
    pub fn parse(s: &str) -> Option<Combo> {
        let mut c = Combo { ctrl: false, alt: false, shift: false, key: Key::Space };
        let mut key = None;
        for part in s.split('+').map(str::trim).filter(|p| !p.is_empty()) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => c.ctrl = true,
                "alt" => c.alt = true,
                "shift" => c.shift = true,
                _ => key = Key::from_name(part).or_else(|| Key::from_name(&part.to_ascii_uppercase())),
            }
        }
        c.key = key?;
        Some(c)
    }

    pub fn label(&self) -> String {
        let mut s = String::new();
        for (on, name) in [(self.ctrl, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+")] {
            if on {
                s += name;
            }
        }
        s + self.key.name()
    }

    /// True on the frame these keys are pressed, with exactly these modifiers.
    pub fn pressed(&self, i: &egui::InputState) -> bool {
        let m = i.modifiers;
        i.key_pressed(self.key) && m.command == self.ctrl && m.alt == self.alt && m.shift == self.shift
    }

    /// The keys being pressed this frame, for Settings › Keys to record. Modifiers alone don't count.
    pub fn from_input(i: &egui::InputState) -> Option<Combo> {
        i.events.iter().find_map(|e| match e {
            egui::Event::Key { key, pressed: true, modifiers, .. } => Some(Combo { ctrl: modifiers.command, alt: modifiers.alt, shift: modifiers.shift, key: *key }),
            _ => None,
        })
    }

    /// The Windows virtual-key code, for global hotkeys.
    fn vk(&self) -> Option<u32> {
        let name = self.key.name();
        let b = name.as_bytes();
        Some(match name {
            _ if b.len() == 1 && (b[0].is_ascii_uppercase() || b[0].is_ascii_digit()) => b[0] as u32,
            _ if name.starts_with('F') && name[1..].parse::<u32>().is_ok_and(|n| (1..=24).contains(&n)) => 0x6F + name[1..].parse::<u32>().ok()?,
            "Space" => 0x20,
            "PageUp" => 0x21,
            "PageDown" => 0x22,
            "End" => 0x23,
            "Home" => 0x24,
            "Left" => 0x25,
            "Up" => 0x26,
            "Right" => 0x27,
            "Down" => 0x28,
            "Insert" => 0x2D,
            "Delete" => 0x2E,
            "Semicolon" => 0xBA,
            "Equals" | "Plus" => 0xBB,
            "Comma" => 0xBC,
            "Minus" => 0xBD,
            "Period" => 0xBE,
            "Slash" => 0xBF,
            "Backtick" => 0xC0,
            "OpenBracket" => 0xDB,
            "Backslash" => 0xDC,
            "CloseBracket" => 0xDD,
            "Quote" => 0xDE,
            _ => return None,
        })
    }
}

/// The bindings in effect: the listener's, else the defaults. `global` picks the second set.
pub fn bindings(over: &BTreeMap<String, String>, global: bool) -> Vec<(&'static str, Option<Combo>)> {
    ACTIONS
        .iter()
        .map(|(id, _, app, everywhere)| {
            let s = over.get(*id).map_or(if global { *everywhere } else { *app }, |s| s.as_str());
            (*id, Combo::parse(s))
        })
        .collect()
}

// ---------- global hotkeys ----------

/// Hotkeys registered with Windows on a thread of their own, which forwards each press.
pub struct Global {
    thread: u32,
    pub rx: crossbeam_channel::Receiver<&'static str>,
    want: std::sync::Arc<std::sync::Mutex<Vec<(&'static str, Combo)>>>,
    /// Keys another app already holds, after the last registration.
    pub taken: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

#[cfg(windows)]
impl Global {
    pub fn start(ctx: egui::Context) -> Option<Global> {
        use windows::Win32::System::Threading::GetCurrentThreadId;
        use windows::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey};
        use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, WM_APP, WM_HOTKEY};

        let (tx, rx) = crossbeam_channel::unbounded();
        let (id_tx, id_rx) = crossbeam_channel::bounded(1);
        let want: std::sync::Arc<std::sync::Mutex<Vec<(&'static str, Combo)>>> = Default::default();
        let taken: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
        let (w, tk) = (want.clone(), taken.clone());
        std::thread::Builder::new()
            .name("ongaku-hotkeys".into())
            .spawn(move || unsafe {
                let mut msg = MSG::default();
                // Make the thread's message queue before anyone posts to it.
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                let _ = id_tx.send(GetCurrentThreadId());
                let mut held: Vec<&'static str> = Vec::new();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    match msg.message {
                        WM_HOTKEY => {
                            if let Some(id) = held.get(msg.wParam.0) {
                                let _ = tx.send(*id);
                                ctx.request_repaint();
                            }
                        }
                        m if m == WM_APP => {
                            for i in 0..held.len() {
                                let _ = UnregisterHotKey(None, i as i32);
                            }
                            held.clear();
                            let mut failed = Vec::new();
                            for (id, c) in w.lock().unwrap().iter() {
                                let Some(vk) = c.vk() else {
                                    failed.push(c.label());
                                    continue;
                                };
                                let mut mods = MOD_NOREPEAT;
                                for (on, m) in [(c.ctrl, MOD_CONTROL), (c.alt, MOD_ALT), (c.shift, MOD_SHIFT)] {
                                    if on {
                                        mods = HOT_KEY_MODIFIERS(mods.0 | m.0);
                                    }
                                }
                                if RegisterHotKey(None, held.len() as i32, mods, vk).is_ok() {
                                    held.push(id);
                                } else {
                                    failed.push(c.label());
                                    // Keep ids lined up with `held`.
                                }
                            }
                            *tk.lock().unwrap() = failed;
                            ctx.request_repaint();
                        }
                        m if m == WM_APP + 1 => break,
                        _ => {}
                    }
                }
                for i in 0..held.len() {
                    let _ = UnregisterHotKey(None, i as i32);
                }
            })
            .ok()?;
        let thread = id_rx.recv_timeout(std::time::Duration::from_secs(2)).ok()?;
        Some(Global { thread, rx, want, taken })
    }

    /// Registers exactly these hotkeys (an empty list releases them all).
    pub fn set(&self, list: Vec<(&'static str, Combo)>) {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP};
        *self.want.lock().unwrap() = list;
        unsafe {
            let _ = PostThreadMessageW(self.thread, WM_APP, WPARAM(0), LPARAM(0));
        }
    }
}

#[cfg(windows)]
impl Drop for Global {
    fn drop(&mut self) {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP};
        unsafe {
            let _ = PostThreadMessageW(self.thread, WM_APP + 1, WPARAM(0), LPARAM(0));
        }
    }
}

#[cfg(not(windows))]
impl Global {
    pub fn start(_ctx: egui::Context) -> Option<Global> {
        None
    }
    pub fn set(&self, _list: Vec<(&'static str, Combo)>) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combos_read_and_write_the_same() {
        for (_, _, a, g) in ACTIONS {
            for s in [a, g].into_iter().filter(|s| !s.is_empty()) {
                let c = Combo::parse(s).unwrap_or_else(|| panic!("{s}"));
                assert_eq!(c.label(), s);
                assert!(c.vk().is_some(), "{s}");
            }
        }
        assert_eq!(Combo::parse("ctrl+shift+k").map(|c| c.label()), Some("Ctrl+Shift+K".into()));
        assert_eq!(Combo::parse("Ctrl+"), None);
    }

    /// Registers a hotkey with Windows, then shows that a second registration of the same keys is
    /// reported as taken rather than failing quietly.
    #[cfg(windows)]
    #[test]
    fn global_hotkeys_register_and_report_conflicts() {
        let combo = Combo::parse("Ctrl+Alt+Shift+F23").unwrap();
        let a = Global::start(egui::Context::default()).expect("hotkey thread");
        a.set(vec![("toggle", combo)]);
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(a.taken.lock().unwrap().is_empty(), "{:?}", a.taken.lock().unwrap());
        let b = Global::start(egui::Context::default()).expect("hotkey thread");
        b.set(vec![("toggle", combo)]);
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(*b.taken.lock().unwrap(), vec!["Ctrl+Alt+Shift+F23".to_string()]);
        drop(a);
        drop(b);
    }

    #[test]
    fn the_listeners_bindings_win() {
        let mut over = BTreeMap::new();
        over.insert("toggle".to_string(), "P".to_string());
        over.insert("search".to_string(), String::new());
        let b = bindings(&over, false);
        assert_eq!(b[0].1.map(|c| c.label()), Some("P".into()));
        assert_eq!(b.iter().find(|x| x.0 == "search").unwrap().1, None, "an empty binding unbinds");
        assert_eq!(b.iter().find(|x| x.0 == "next").unwrap().1.map(|c| c.label()), Some("Ctrl+Right".into()));
    }
}
