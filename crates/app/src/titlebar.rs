//! Warna bilah judul mengikuti tema aplikasi, bukan tema sistem.
//! Windows 11 memakai DWM; sistem lain cukup lewat SetTheme dari winit.
use eframe::egui::Color32;

#[cfg(windows)]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: isize, attr: u32, val: *const std::ffi::c_void, len: u32) -> i32;
}

pub fn hwnd(h: &impl raw_window_handle::HasWindowHandle) -> Option<isize> {
    match h.window_handle().ok()?.as_raw() {
        raw_window_handle::RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
        _ => None,
    }
}

#[cfg(windows)]
pub fn apply(hwnd: isize, dark: bool, bg: Color32, fg: Color32) {
    let set = |attr: u32, v: u32| unsafe {
        DwmSetWindowAttribute(hwnd, attr, (&v as *const u32).cast(), 4);
    };
    let rgb = |c: Color32| c.r() as u32 | (c.g() as u32) << 8 | (c.b() as u32) << 16;
    set(20, dark as u32); // DWMWA_USE_IMMERSIVE_DARK_MODE
    set(35, rgb(bg)); // DWMWA_CAPTION_COLOR (Windows 11)
    set(36, rgb(fg)); // DWMWA_TEXT_COLOR
}

#[cfg(not(windows))]
pub fn apply(_hwnd: isize, _dark: bool, _bg: Color32, _fg: Color32) {}
