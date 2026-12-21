//! Replay-playback session view: the transport bar (play/pause +
//! scrubber + speed and display toggles), the input-display overlay,
//! the opponent-screen presentation, and the scrub hover thumbnail. The
//! [`Message`]s those controls emit are handled in
//! [`crate::session::update::replay`].
//!
//! Split by topic; everything is reached through the re-exports below,
//! so outside paths stay `crate::session::view::replay::<item>`.

use super::*;
use crate::session::replay::ReplaySession;
use crate::session::scrubber;
use crate::session::update::replay::{playhead_tick, Message, SPEED_STEPS};
use crate::session::Message as SessionMessage;
// Explicit so this wins over iced's prelude `row!` macro (see mod.rs).
use sweeten::widget::row;

mod bar;
mod clip;
mod inputs;
mod live;
mod overlays;
mod pov;
mod screen;
mod transport;
use bar::{bar_tip, replay_controls};
use clip::{clip_lift, clip_strip};
use inputs::input_display_overlay;
pub(crate) use live::{live_drawer_slots, live_drawer_slots_as, setup_seats_now};
use live::{live_badge, live_viewers_chip};
use overlays::{
    catching_up_overlay, live_status_overlay, replay_info_overlay, scrub_thumbnail_overlay, unlock_overlay,
};
pub(crate) use pov::POV_SLOT;
use pov::pov_overlay;
use screen::{LIVE_POPOVER_LIFT, POPOVER_LIFT};
pub(crate) use screen::{view, LIVE_BAR_REST, REPLAY_BAR_REST};
use transport::{pov_line, povs, replay_transport};
