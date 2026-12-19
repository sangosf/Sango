//! Where a DS's two screens go in a pane: rotation, gap, layout, sizing,
//! aspect and integer scaling, exactly as melonDS lays them out, except
//! Hybrid, which keeps the screen gap between its big screen and the pair
//! and, with integer scaling, makes the big screen's scale whole too.
//! Sango's Hybrid mode ([`Params::hybrid`]) is melonDS's Hybrid layout
//! for its own layouts, and a third place in Sango's Custom one.
//!
//! A port of melonDS 1.1's `src/frontend/ScreenLayout.cpp` (GPLv3, like
//! Tango), kept close to the original so its behavior can be checked line
//! by line: [`setup`] is `ScreenLayout::Setup`, [`Layout::touch`] is
//! `GetTouchCoords`. Each screen comes out as a 2×3 affine transform from
//! the screen's own pixels (`0..256 × 0..192`) to the pane's pixels, X
//! right and Y down.
//!
//! Pure presentation: nothing here reaches the emulator, so no setting
//! can change a match, a replay or what goes over the wire.

mod custom;

mod last_drawn;
pub use last_drawn::*;

mod layout;
pub use layout::*;

mod matrix;
pub use matrix::*;

mod melonds;
pub use melonds::*;

mod panes;
pub use panes::*;

mod params;
pub use params::*;

mod pip;
pub use pip::*;

#[cfg(test)]
mod tests;
