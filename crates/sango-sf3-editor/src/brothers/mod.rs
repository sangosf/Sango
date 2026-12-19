//! The Brother tab: Mega Man's profile in the middle and the six Brother
//! slots around it, the way the game's Brother screen lays them out
//! (slots 1-3 down the left, 4-6 down the right). In edit mode each
//! card picks its Noise form at the top right, and its pen button opens
//! the profile's page, where the rest of its fields are edited. Left of
//! the pen (or in its place outside edit mode) is the DS menu icon of the
//! profile's game version.
//!
//! Split by topic; everything is reached through the re-exports below,
//! so outside paths stay `crate::brothers::<item>`.

mod cards;
mod folder_card;
mod inputs;
mod labels;
mod noise;
mod page;
mod pictures;
mod screen;
mod signs;
mod slot_inputs;
mod team_lines;
mod team_logo;

pub(crate) use folder_card::{folder_card, folder_card_and_icons};
pub(crate) use inputs::{set_text, version_label};
pub(crate) use labels::{kind_label, server_label};
pub(crate) use noise::{archive_override_tip, noise_label, noise_pick_list, shown_noise, shown_noise_text};
pub(crate) use pictures::{
    access_card_times, art, cart_handle, opponent_card_times, portrait_times, version_icon, Art,
};
pub use screen::{as_text, render, render_edit};
pub(crate) use signs::{player_noise_signs, slot_signs};
pub(crate) use slot_inputs::{server_kind_label, server_level_label};
