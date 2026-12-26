//! How the game view was last drawn, kept for Settings and the screen
//! editor to measure against.

use super::panes::GamePane;

/// A game area as last drawn: its size (physical pixels) and how two
/// consoles split it there (`framebuffer::AreaOf`, as a number: 0 whole,
/// 1 side by side, 2 stacked).
pub type GameArea = ((f32, f32), u8);

/// How the game view was last drawn, which Settings and the screen
/// editor measure against. The draw (a widget's `draw`, and the
/// session view) can't reach the App, so it is kept here, in one
/// place, and only ever written while drawing.
struct LastDrawn {
    /// The game view's drawn area and how its panes are laid out: what
    /// the Graphics settings measure the Custom sizing against.
    pane: Option<GamePane>,
    /// The game area each Custom layout was drawn in, by the layout's
    /// index (`config::DsLayoutKey::index`): what the screens editor and
    /// the settings' pixel positions measure against.
    areas: [Option<GameArea>; 7],
    /// The physical pixels per logical one a Custom layout's area was
    /// drawn at (the screens editor's fallback before the UI has one).
    pixel_scale: Option<f32>,
    /// The stacking both top screens as one console's two were drawn
    /// with (a live viewer's window picks it): what Settings lays them
    /// out by.
    joint_view: Option<crate::config::OpponentView>,
}

static LAST_DRAWN: std::sync::Mutex<LastDrawn> = std::sync::Mutex::new(LastDrawn {
    pane: None,
    areas: [None; 7],
    pixel_scale: None,
    joint_view: None,
});

fn last_drawn() -> std::sync::MutexGuard<'static, LastDrawn> {
    LAST_DRAWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Remembers the game view's area (see [`last_game_pane`]).
pub fn remember_game_pane(pane: GamePane) {
    last_drawn().pane = Some(pane);
}

/// The game view's area the last time it was drawn, if it has been.
pub fn last_game_pane() -> Option<GamePane> {
    last_drawn().pane
}

/// Remembers a Custom layout's game area (see [`game_area`]).
pub fn remember_game_area(index: usize, w: f32, h: f32, split: u8) {
    if let Some(slot) = last_drawn().areas.get_mut(index) {
        *slot = Some(((w, h), split));
    }
}

/// A Custom layout's game area as last drawn, if it has been.
pub fn game_area(index: usize) -> Option<GameArea> {
    last_drawn().areas.get(index).copied().flatten()
}

/// Remembers the physical pixels per logical one the game was drawn at.
pub fn remember_pixel_scale(scale: f32) {
    last_drawn().pixel_scale = Some(scale);
}

/// The physical pixels per logical one the game was last drawn at.
pub fn pixel_scale() -> Option<f32> {
    last_drawn().pixel_scale
}

/// Remembers the stacking both top screens as one console's two were
/// drawn with (see [`last_joint_view`]).
pub fn remember_joint_view(view: crate::config::OpponentView) {
    last_drawn().joint_view = Some(view);
}

/// The stacking both top screens as one console's two were last drawn
/// with, if they have been.
pub fn last_joint_view() -> Option<crate::config::OpponentView> {
    last_drawn().joint_view
}
