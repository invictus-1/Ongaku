//! Windows' own title bar in the theme's colours: light or dark buttons, and the bar painted like
//! the window under it (Windows 10 has no colour for it and leaves it black or white).

use egui::Color32;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::WM_SETTINGCHANGE;

/// Paints the title bar of window `hwnd` in `c`, and keeps it so.
pub fn paint(hwnd: isize, c: Color32) {
    if hwnd == 0 {
        return;
    }
    let hwnd = HWND(hwnd as *mut _);
    let bgr = u32::from_le_bytes([c.r(), c.g(), c.b(), 0]);
    apply(hwnd, bgr);
    // Called again, this only changes the colour it keeps.
    let _ = unsafe { SetWindowSubclass(hwnd, Some(proc), 0x4F6F, bgr as usize) };
}

fn apply(hwnd: HWND, bgr: u32) {
    let [r, g, b, _] = bgr.to_le_bytes();
    let dark = u32::from(crate::theme::luminance(Color32::from_rgb(r, g, b)) <= 0.5);
    let set = |what: DWMWINDOWATTRIBUTE, v: u32| unsafe {
        let _ = DwmSetWindowAttribute(hwnd, what, &raw const v as _, 4);
    };
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, dark);
    set(DWMWA_CAPTION_COLOR, bgr);
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, bgr: usize) -> LRESULT {
    let out = unsafe { DefSubclassProc(hwnd, msg, wp, lp) };
    // winit has just put Windows' own light or dark back.
    if msg == WM_SETTINGCHANGE {
        apply(hwnd, bgr as u32);
    }
    out
}
