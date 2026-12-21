//! Host-machine glue — everything that talks to the OS or hardware,
//! and nothing that knows about tabs, saves, or netplay:
//!
//! * [`audio`]: CPAL audio output and session-stream routing.
//! * [`input`] + [`input_capture`]: physical-input mapping for the
//!   emulator sessions and the capture flow that rebinds it. Gamepad
//!   input itself comes from the standalone [`gamepad_facade`] crate;
//!   [`pad_poll`] reads it again on the emulation thread before each frame.
//! * [`video`]: the wgpu framebuffer widget and its upscale effects.
//! * [`crash`]: native crash capture — the supervisor process and the
//!   hooks it installs in the child UI.
//! * `mac_quit` (macOS): routes the app menu's Quit (⌘Q) through the
//!   window's close request, so `App::quit` runs.
//! * `win_icon` (Windows): sets the exe's multi-size icon on the window.

pub mod audio;
pub mod crash;
pub mod input;
pub mod input_capture;
#[cfg(target_os = "macos")]
pub mod mac_quit;
pub mod pad_poll;
pub mod video;
#[cfg(target_os = "windows")]
pub mod win_icon;

/// Whether this Windows build is running under Wine (Linux, macOS):
/// Wine's ntdll exports `wine_get_version`, which Windows' never has.
pub fn under_wine() -> bool {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
        let ntdll: Vec<u16> = "ntdll.dll\0".encode_utf16().collect();
        // SAFETY: ntdll is loaded in every process; the name strings are
        // NUL-terminated and outlive the calls; the handle isn't freed.
        unsafe {
            let module = GetModuleHandleW(ntdll.as_ptr());
            !module.is_null() && GetProcAddress(module, c"wine_get_version".as_ptr().cast()).is_some()
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Run this process at High priority (Windows): on a busy machine the
/// match, its sound and the window get the CPU before ordinary programs,
/// so a background task can't make a tick late. Sango sleeps between
/// ticks, so this costs nothing when the machine is idle. The crash
/// supervisor, which only waits, stays at Normal.
pub fn raise_priority() {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetPriorityClass, HIGH_PRIORITY_CLASS};
        // SAFETY: the pseudo-handle for this process; nothing to close.
        let ok = unsafe { SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS) };
        if ok != 0 {
            log::info!("process priority: high");
        } else {
            log::warn!("process priority: could not set high: {}", std::io::Error::last_os_error());
        }
    }
}

/// Run the calling thread below the rest of Sango (Windows): for work
/// that can take as long as it likes, like a replay export, which would
/// otherwise compete at [`raise_priority`]'s High with a match started
/// while it runs. Below normal within a High process still sits above
/// ordinary programs, so a render on an idle machine is no slower. The
/// ffmpeg encoders the export starts are separate processes, which
/// Windows starts at Normal, already under Sango's High.
pub fn lower_current_thread_priority() {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        // SAFETY: the pseudo-handle for this thread; nothing to close.
        let ok = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
        if ok == 0 {
            log::warn!("thread priority: could not set below normal: {}", std::io::Error::last_os_error());
        }
    }
}

/// The primary monitor as the window will meet it: its size and its
/// work area (the size less the taskbar) in physical pixels, and the
/// OS's own DPI scale for it (1.0 = 100%).
#[derive(Clone, Copy, Debug)]
pub struct Display {
    pub size: (u32, u32),
    pub work_area: (u32, u32),
    pub os_scale: f32,
}

/// The primary monitor, where the platform tells. Read before the
/// window exists, so on Windows the thread is made per-monitor DPI
/// aware for the calls (the process isn't yet: winit does that when
/// it builds its event loop), which is what makes the sizes physical
/// and the DPI the monitor's real one rather than 96.
pub fn primary_display() -> Option<Display> {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
        use windows_sys::Win32::UI::HiDpi::{
            GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
        };
        // SAFETY: plain Win32 queries with out-params sized as the calls
        // want; the thread's DPI context is put back before returning.
        unsafe {
            let before = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            let got_info = !monitor.is_null() && GetMonitorInfoW(monitor, &mut info) != 0;
            let (mut dpi_x, mut dpi_y) = (0u32, 0u32);
            let got_dpi = !monitor.is_null() && GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) == 0;
            if !before.is_null() {
                SetThreadDpiAwarenessContext(before);
            }
            let extent = |r: windows_sys::Win32::Foundation::RECT| ((r.right - r.left).max(0) as u32, (r.bottom - r.top).max(0) as u32);
            let size = if got_info { Some(extent(info.rcMonitor)) } else { primary_monitor_size() };
            let size = size.filter(|&(w, h)| w > 0 && h > 0)?;
            let work_area = if got_info { extent(info.rcWork) } else { size };
            let os_scale = if got_dpi && dpi_x > 0 { dpi_x as f32 / 96.0 } else { 1.0 };
            Some(Display { size, work_area, os_scale })
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// The primary monitor's resolution in physical pixels (what fullscreen
/// covers), where the platform tells.
pub fn primary_monitor_size() -> Option<(u32, u32)> {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
        // SAFETY: a zeroed DEVMODEW with its size set is what the call
        // fills; a null device name is the primary display.
        let mut mode: DEVMODEW = unsafe { std::mem::zeroed() };
        mode.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        let ok = unsafe { EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut mode) };
        if ok != 0 && mode.dmPelsWidth > 0 && mode.dmPelsHeight > 0 {
            return Some((mode.dmPelsWidth, mode.dmPelsHeight));
        }
        None
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}
