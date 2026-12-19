//! Windows: give the window the exe's own multi-size icon.
//!
//! iced only takes one RGBA image for the window icon (we hand it the
//! 512 px `icon.png`), and Windows shrinks that itself for the title bar
//! and taskbar, which blurs the small sizes. The exe already embeds
//! `icon.ico` (resource 1, see `build.rs`) with hand-made 16-256 px
//! entries, so once the window exists we load the entry Windows wants at
//! this window's DPI and set it with `WM_SETICON`. If the resource is
//! missing (a local build without `icon.ico`), the PNG icon stays.

use iced::window::raw_window_handle::RawWindowHandle;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    LoadImageW, SendMessageW, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, SM_CXICON, SM_CXSMICON,
    SM_CYICON, SM_CYSMICON, WM_SETICON,
};

/// Resource id of the icon `build.rs` embeds (`1 ICON "icon.ico"`).
const ICON_RESOURCE: u16 = 1;

pub fn apply_exe_icon(window: &dyn iced::window::Window) {
    let Ok(handle) = window.window_handle() else { return };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else { return };
    let hwnd = win32.hwnd.get() as windows_sys::Win32::Foundation::HWND;
    // SAFETY: plain Win32 calls on our own live window; a failed load
    // returns null and is skipped, leaving the current icon in place.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let dpi = GetDpiForWindow(hwnd).max(96);
        for (kind, mx, my) in [(ICON_SMALL, SM_CXSMICON, SM_CYSMICON), (ICON_BIG, SM_CXICON, SM_CYICON)] {
            let (w, h) = (GetSystemMetricsForDpi(mx, dpi), GetSystemMetricsForDpi(my, dpi));
            // MAKEINTRESOURCEW: the id travels in the pointer's low word.
            let icon = LoadImageW(module, ICON_RESOURCE as usize as *const u16, IMAGE_ICON, w, h, LR_DEFAULTCOLOR);
            if !icon.is_null() {
                SendMessageW(hwnd, WM_SETICON, kind as usize, icon as isize);
            }
        }
    }
}
