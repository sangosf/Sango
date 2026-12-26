//! The DS screen geometry the live game view, the replay export and
//! the Settings screens editor ([`crate::ui::layout_editor`]) share: the
//! layout settings a configuration's screens are laid out with, a game
//! area laid out as a [`Scene`], the area Settings measures it in, and a
//! Custom layout's places.

mod area;
pub use area::*;

mod params;
pub use params::*;

mod places;
pub use places::*;

mod scene;
pub use scene::*;

#[cfg(test)]
pub(crate) mod test_scenes;
#[cfg(test)]
mod tests;
