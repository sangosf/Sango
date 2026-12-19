//! Session screens. Each session kind composes its own from the shared
//! pieces here: the emulator body over its backdrop, the framebuffer
//! presentation ([`frame`]), the floating HUD ([`hud`]), and the
//! priming notice ([`priming`]).
//!
//! This module's own pieces are split by topic and re-exported here: the
//! context a screen is drawn with (`ctx`), the session view itself and
//! its body (`screen`), and the shared labels and tips (`labels`).

use super::*;
// Explicit so this wins over iced's prelude `row!` macro, which
// would otherwise clash with the sweeten ones re-exported via `super::*`.
use sweeten::widget::row;

mod frame;
mod hud;
mod priming;
pub mod pvp;
pub mod replay;
pub mod results;
pub mod singleplayer;
pub mod training;
pub(crate) use frame::{hold_frames, live_opponent_view, HeldFrames, ViewHoldState};
use frame::{framebuffer_view, pip_overlay, stacked_framebuffers};
pub use frame::{bar_rest, editor_frames, game_window_view, GameScreen, PIP_MARGIN};
pub(crate) use frame::{joint_view, layout_context, layout_key, live_custom_screens_hidden, pov_stacking};
use hud::{
    corner_commands_overlay, exit_hold_overlay, hud_chip_plate, lit_plate_button, telemetry_plate_button,
    CONTROLS_SLIDE,
};
pub use results::results_view;

mod ctx;
mod labels;
mod screen;
pub use ctx::*;
pub(crate) use labels::*;
pub use screen::*;
