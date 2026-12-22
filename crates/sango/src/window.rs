//! Window sizing policy: the resolutions the window offers, the size it
//! opens at, the smallest it may be, and the UI scale a new setup
//! starts with.
//!
//! Sizes here are in *UI units* unless they say otherwise: what iced
//! calls logical, which is physical pixels divided by the OS DPI scale
//! times the UI scale. The window's saved size and the resolution
//! picker are in these units, so 1280×720 at 125% is 1600×900 pixels
//! on a 100% desktop.

use crate::platform::Display;

/// Standard windowed resolutions surfaced in the graphics settings
/// pick-list. Selecting one resizes the live window and updates
/// `config.last_window_size`.
pub const STANDARD_RESOLUTIONS: &[(u32, u32)] = &[
    (960, 720),
    (1280, 720),
    (1280, 800),
    (1366, 768),
    (1440, 900),
    (1600, 900),
    (1680, 1050),
    (1920, 1080),
    (2560, 1440),
    (3840, 2160),
];

/// The size a window opens at when there is no saved size to restore,
/// shrunk to fit the screen where it doesn't ([`default_size`]).
pub const DEFAULT_RESOLUTION: (u32, u32) = (1280, 720);

/// The smallest the window may be on the menus: below this the tabs,
/// sidebars and editor panes start to overlap.
pub const MENU_MINIMUM: (u32, u32) = (800, 600);

/// The smallest the window may be during a match, replay or watch, in
/// desktop pixels (it doesn't grow with the UI scale): one DS screen,
/// so a session can be shrunk down to just its picture.
pub const SESSION_MINIMUM: (u32, u32) = (256, 192);

/// The share of the work area a default-size window may take, leaving
/// room for its title bar and frame.
const FIT_SHARE: f32 = 0.9;

/// The primary monitor, read once (before the window opens).
pub fn primary_display() -> Option<Display> {
    static DISPLAY: std::sync::OnceLock<Option<Display>> = std::sync::OnceLock::new();
    *DISPLAY.get_or_init(|| {
        let d = crate::platform::primary_display();
        log::info!("primary display: {d:?}");
        d
    })
}

/// The work area in UI units at `ui_scale`, where it is known.
fn work_area(ui_scale: f32) -> Option<(f32, f32)> {
    let d = primary_display()?;
    let k = (d.os_scale * ui_scale).max(0.01);
    Some((d.work_area.0 as f32 / k, d.work_area.1 as f32 / k))
}

/// The window's minimum size in UI units. On the menus it is
/// [`MENU_MINIMUM`], but never more than fits the screen (a 1920×600
/// panel has less than 600 units of height to give); in a session it
/// is [`SESSION_MINIMUM`] desktop pixels.
pub fn min_size(in_session: bool, ui_scale: f32) -> (f32, f32) {
    let ui = ui_scale.max(0.01);
    let session = (SESSION_MINIMUM.0 as f32 / ui, SESSION_MINIMUM.1 as f32 / ui);
    if in_session {
        return session;
    }
    let (mut w, mut h) = (MENU_MINIMUM.0 as f32, MENU_MINIMUM.1 as f32);
    if let Some((aw, ah)) = work_area(ui_scale) {
        w = w.min(aw * FIT_SHARE);
        h = h.min(ah * FIT_SHARE);
    }
    (w.max(session.0), h.max(session.1))
}

/// The size a window with no saved size opens at: [`DEFAULT_RESOLUTION`],
/// scaled down (keeping its shape) where it wouldn't fit the work area,
/// as at 125% on a 1366×768 laptop.
pub fn default_size(ui_scale: f32) -> (f32, f32) {
    let (w, h) = (DEFAULT_RESOLUTION.0 as f32, DEFAULT_RESOLUTION.1 as f32);
    let Some((aw, ah)) = work_area(ui_scale) else {
        return (w, h);
    };
    let fit = (aw * FIT_SHARE / w).min(ah * FIT_SHARE / h).min(1.0);
    (w * fit, h * fit)
}

/// The UI scales a new setup can start at: never below 100% (75% text
/// is too small to read), and up to the settings' largest.
const AUTO_SCALES: &[f32] = &[1.0, 1.25, 1.5, 1.75, 2.0];

/// Screen height per 100% of UI scale. 1080 / 850 = 1.27 → 125% and
/// 1440 / 850 = 1.69 → 175%: the two sizes the owner picked by eye.
const HEIGHT_PER_SCALE: f32 = 850.0;

/// The fewest pixels of screen width per 100% of UI scale. Height picks
/// the scale; width only lowers it, once the screen is too narrow for
/// it: 1920×1200 stays at 125%, 1680×1050 and 1080×1920 get 100%.
const WIDTH_PER_SCALE: f32 = 1400.0;

/// The UI scale a first launch starts at, for the monitor it opens on.
///
/// Worked out in physical pixels, then divided by the OS scale, since
/// the UI scale multiplies on top of it: a 2560×1440 desktop at 125%
/// wants about 169% in all, which is 136% from Sango (it lands on 125%,
/// the nearer step, for 156% in all). Height decides (nearest step), so
/// an ultrawide gets what a 16:9 screen of its height does, and width
/// can only step it down.
pub fn auto_ui_scale(d: &Display) -> f32 {
    let os = d.os_scale.max(0.5);
    let want = d.size.1 as f32 / HEIGHT_PER_SCALE / os;
    let most = d.size.0 as f32 / WIDTH_PER_SCALE / os;
    let nearest = AUTO_SCALES
        .iter()
        .copied()
        .min_by(|a, b| (a - want).abs().total_cmp(&(b - want).abs()))
        .unwrap_or(1.0);
    AUTO_SCALES
        .iter()
        .copied()
        .filter(|&s| s <= nearest && s <= most + 1e-4)
        .last()
        .unwrap_or(AUTO_SCALES[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(w: u32, h: u32, os: f32) -> f32 {
        auto_ui_scale(&Display { size: (w, h), work_area: (w, h), os_scale: os })
    }

    #[test]
    fn auto_ui_scale_picks() {
        assert_eq!(pick(1280, 720, 1.0), 1.0);
        assert_eq!(pick(1366, 768, 1.0), 1.0);
        assert_eq!(pick(1600, 900, 1.0), 1.0);
        assert_eq!(pick(1680, 1050, 1.0), 1.0);
        assert_eq!(pick(1920, 1080, 1.0), 1.25);
        assert_eq!(pick(1920, 1200, 1.0), 1.25);
        assert_eq!(pick(1920, 600, 1.0), 1.0);
        assert_eq!(pick(1600, 1200, 1.0), 1.0);
        assert_eq!(pick(1080, 1920, 1.0), 1.0);
        assert_eq!(pick(2560, 1080, 1.0), 1.25);
        assert_eq!(pick(2560, 1440, 1.0), 1.75);
        assert_eq!(pick(2560, 1600, 1.0), 1.75);
        assert_eq!(pick(3440, 1440, 1.0), 1.75);
        assert_eq!(pick(3840, 2160, 1.0), 2.0);
        // The OS scale counts against it.
        assert_eq!(pick(1920, 1080, 1.25), 1.0);
        assert_eq!(pick(1920, 1080, 1.5), 1.0);
        assert_eq!(pick(2560, 1440, 1.25), 1.25);
        assert_eq!(pick(3840, 2160, 1.5), 1.75);
        assert_eq!(pick(3840, 2160, 2.0), 1.25);
    }
}
