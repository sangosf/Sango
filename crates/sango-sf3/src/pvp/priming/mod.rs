//! The priming walk and the direct input feed, by topic: each build's
//! addresses (`layouts`), the walk (`walk`), the traps that stand for a
//! pair's life (`lifecycle`, `standing`), and the feed (`feed`'s staging,
//! its traps, how it decides a frame, the steps around each tick and the
//! pair's alignment).

mod align;
mod consts;
mod decide;
pub mod feed;
mod feed_traps;
mod layouts;
mod lifecycle;
mod stage;
mod standing;
mod traps;
mod walk;

pub use layouts::{layout_of, Layout, JP_BA, JP_RJ, US_BA, US_RJ};
pub(crate) use traps::merge;
pub use traps::{set_observer, Trap};

// What the traps reach as `super::`: the battle objects' fields, the
// link guard switch and what each sim version runs, the PvP module's.
use super::objects::{attack_request, battle, player_obj, BATTLE_ROUND};
use super::rules::Rules;
use super::settings::LINK_GUARD;
