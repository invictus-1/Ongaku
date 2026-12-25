//! Buttons under the window's taskbar thumbnail: previous, play or pause, next. Windows sends
//! their clicks to the window as WM_COMMAND, so the window is subclassed to catch them; each
//! click comes out as the id of the matching hotkey action ("previous", "toggle", "next").
//!
//! The icons are the app's own, drawn white at the small-icon size.

use std::sync::OnceLock;

use crossbeam_channel::{Receiver, Sender};

/// Button ids, in order, with the action each one does.
const ACTIONS: [&str; 3] = ["previous", "toggle", "next"];

pub struct Thumbs {
    #[cfg(windows)]
    inner: imp::Inner,
    pub rx: Receiver<&'static str>,
}

/// Where the window procedure sends clicks, and how it wakes the app.
static SINK: OnceLock<(Sender<&'static str>, egui::Context)> = OnceLock::new();

#[cfg(windows)]
impl Thumbs {
    /// Adds the buttons to window `hwnd`. Only once per run.
    pub fn new(hwnd: isize, ctx: egui::Context) -> Option<Thumbs> {
        let (tx, rx) = crossbeam_channel::unbounded();
        SINK.set((tx, ctx)).ok()?;
        let inner = imp::Inner::new(hwnd)?;
        Some(Thumbs { inner, rx })
    }

    /// Shows the play or the pause button.
    pub fn set_playing(&mut self, playing: bool) {
        self.inner.set_playing(playing);
    }

    /// The names of the buttons again, in a new language.
    pub fn rename(&mut self) {
        self.inner.rename();
    }

    /// True when Explorer has restarted and the buttons must be added again (the app calls
    /// this every frame; it is cheap).
    pub fn refresh(&mut self) {
        self.inner.refresh();
    }
}

#[cfg(not(windows))]
impl Thumbs {
    pub fn new(_hwnd: isize, _ctx: egui::Context) -> Option<Thumbs> {
        None
    }
    pub fn set_playing(&mut self, _playing: bool) {}
    pub fn rename(&mut self) {}
    pub fn refresh(&mut self) {}
}

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx};
    use windows::Win32::UI::Shell::{
        DefSubclassProc, ITaskbarList3, SetWindowSubclass, TaskbarList, THB_FLAGS, THB_ICON, THB_TOOLTIP, THBF_ENABLED, THBN_CLICKED, THUMBBUTTON,
    };
    use windows::Win32::UI::WindowsAndMessaging::{CreateIcon, DestroyIcon, GetSystemMetrics, HICON, RegisterWindowMessageW, SM_CXSMICON, WM_COMMAND};
    use ongaku_words::tr;
    use windows::core::w;

    use super::{ACTIONS, SINK};

    /// The "TaskbarButtonCreated" message: Explorer (re)made the window's taskbar button.
    static CREATED: AtomicU32 = AtomicU32::new(0);
    static READD: AtomicBool = AtomicBool::new(false);

    pub(super) struct Inner {
        list: ITaskbarList3,
        hwnd: HWND,
        /// prev, play, pause, next.
        icons: [HICON; 4],
        playing: bool,
    }

    impl Inner {
        pub(super) fn new(hwnd: isize) -> Option<Inner> {
            let hwnd = HWND(hwnd as *mut _);
            unsafe {
                // The UI thread already has COM (winit uses OLE for drag and drop); this is a no-op then.
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                CREATED.store(RegisterWindowMessageW(w!("TaskbarButtonCreated")), Ordering::Relaxed);
                let list: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).ok()?;
                list.HrInit().ok()?;
                if !SetWindowSubclass(hwnd, Some(proc), 0x4F6E, 0).as_bool() {
                    return None;
                }
                let px = GetSystemMetrics(SM_CXSMICON).clamp(16, 48) as u32;
                let icons = ["prev", "play", "pause", "next"].map(|n| icon(n, px));
                let me = Inner { list, hwnd, icons, playing: false };
                me.add();
                Some(me)
            }
        }

        fn buttons(&self) -> [THUMBBUTTON; 3] {
            let tips = [tr("Previous||song"), if self.playing { tr("Pause") } else { tr("Play") }, tr("Next||song")];
            let icons = [self.icons[0], if self.playing { self.icons[2] } else { self.icons[1] }, self.icons[3]];
            std::array::from_fn(|i| {
                let mut b = THUMBBUTTON { dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS, iId: i as u32, hIcon: icons[i], dwFlags: THBF_ENABLED, ..Default::default() };
                for (d, s) in b.szTip.iter_mut().zip(tips[i].encode_utf16()) {
                    *d = s;
                }
                b
            })
        }

        fn add(&self) {
            if let Err(e) = unsafe { self.list.ThumbBarAddButtons(self.hwnd, &self.buttons()) } {
                log::warn!("taskbar buttons: {e}");
            }
        }

        pub(super) fn set_playing(&mut self, playing: bool) {
            if playing != self.playing {
                self.playing = playing;
                let _ = unsafe { self.list.ThumbBarUpdateButtons(self.hwnd, &self.buttons()) };
            }
        }

        pub(super) fn rename(&mut self) {
            let _ = unsafe { self.list.ThumbBarUpdateButtons(self.hwnd, &self.buttons()) };
        }

        pub(super) fn refresh(&mut self) {
            if READD.swap(false, Ordering::Relaxed) {
                // A new taskbar button has none: add them afresh.
                let _ = unsafe { self.list.HrInit() };
                self.add();
            }
        }
    }

    impl Drop for Inner {
        fn drop(&mut self) {
            for i in self.icons {
                let _ = unsafe { DestroyIcon(i) };
            }
        }
    }

    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
        if msg == WM_COMMAND && ((wp.0 >> 16) & 0xFFFF) as u32 == THBN_CLICKED {
            if let (Some(action), Some((tx, ctx))) = (ACTIONS.get(wp.0 & 0xFFFF), SINK.get()) {
                let _ = tx.send(action);
                ctx.request_repaint();
            }
            return LRESULT(0);
        }
        if msg != 0 && msg == CREATED.load(Ordering::Relaxed) {
            READD.store(true, Ordering::Relaxed);
            if let Some((_, ctx)) = SINK.get() {
                ctx.request_repaint();
            }
        }
        unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
    }

    /// Icon `name` from the app's set, white, `px` square, as a Windows icon.
    fn icon(name: &str, px: u32) -> HICON {
        let d = crate::icons::path(name);
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="white" stroke="white" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="{d}"/></svg>"#
        );
        let img = crate::art::render_svg(&svg, px, px);
        // 32-bit BGRA, top row first, straight alpha; the AND mask is all clear.
        let bgra: Vec<u8> = img.pixels.iter().flat_map(|c| [255, 255, 255, c.a()]).collect();
        let and = vec![0u8; px.div_ceil(16) as usize * 2 * px as usize];
        unsafe { CreateIcon(None, px as i32, px as i32, 1, 32, and.as_ptr(), bgra.as_ptr()) }.unwrap_or_default()
    }
}
