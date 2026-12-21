//! Live-PvP session view: the setup drawers and their edge handles,
//! the telemetry deck (see [`telemetry`]), and the disconnect /
//! reconnect modals. The [`Message`]s those controls emit are handled in
//! [`crate::session::update::pvp`].
//!
//! Split by topic: the screen itself (`screen`), the setup drawers and
//! their handles (`drawers`), the build and match warning cards
//! (`warnings`) and the spectating, disconnect and reconnect overlays
//! (`overlays`).

use super::*;
use crate::session::pvp::PvpSession;
pub use crate::session::update::pvp::Message;
use crate::session::Message as SessionMessage;
use crate::ui::theme::player_color;
use sango_gamesupport::OpaqueBuildWarnings;
// Explicit so this wins over iced's prelude `row!` macro (see mod.rs).
use sweeten::widget::row;

mod telemetry;
use telemetry::{frame_delay_overlay, telemetry_panel};

mod drawers;
mod overlays;
mod screen;
mod warnings;
pub(in crate::session::view) use drawers::*;
use overlays::*;
pub(crate) use screen::{replay_as_match, view};
use warnings::*;
