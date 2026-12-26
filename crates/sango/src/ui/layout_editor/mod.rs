//! The DS screens editor (Settings > Graphics, Interactive mode): the
//! whole window shows the game area of one kind of session, its screens
//! live when that session is running and as labeled boxes when not, with
//! the settings that resizing leaves alone along the top.
//!
//! - In melonDS's own layouts (Natural, Vertical, Horizontal), the line
//!   between a console's screens drags: one screen grows as the other
//!   shrinks, and the sizes land in the Custom sizing's two multipliers.
//! - Dragging a screen itself moves it, in Sango's Custom layout (a
//!   screen dragged in another layout switches to Custom, every screen
//!   staying where it was). Each screen also resizes from its corner.
//!   Edges are pulled onto the area's edges and middle and onto the other
//!   screens' edges (the screen gap apart when side by side) and middles.
//! - Replays and live spectating can show both consoles: their Custom
//!   layout for both places all four screens over the whole game area.
//! - Hybrid mode adds melonDS's Hybrid third screen, a large copy of one
//!   screen: the Custom layout places it like the others.
//!
//! Whole sizes unless Fractional scaling is on. Every change is a new
//! [`DsDisplay`](crate::config::DsDisplay), applied and saved at once. The same places can be typed
//! in Manual mode ([`effective_places`], [`with_position`]).
//!
//! The DS screen geometry it edits, which the game view and the replay
//! export lay their screens out with too, is [`crate::ui::screen_layout`],
//! re-exported here.

pub use crate::ui::screen_layout::*;

mod canvas;
pub use canvas::*;

mod choices;
pub use choices::*;

mod drag;

mod options_bar;
pub use options_bar::*;

#[cfg(test)]
mod tests;
