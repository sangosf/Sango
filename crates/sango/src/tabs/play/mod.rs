//! The Play tab: everything in one place. The full loadout selector
//! (family / save / patch pickers + save management, the latter in
//! [`save_manage`]) and the save viewer/editor fill the body, and a
//! netplay band rides the bottom —
//! the link-code strip and Search button when idle, the full lobby
//! ([`lobby`]) once a connection attempt is in flight. The save view
//! stays on screen through it all, so what you're bringing to the
//! match is always visible (and switchable) even mid-lobby. The
//! selection state itself is App-level ([`Selection`])
//! so the lobby settings-resend sees every change made here live.
//!
//! Split by topic and re-exported here, so outside paths stay
//! `crate::tabs::play::<item>`: [`Message`] and [`Effect`] (`messages`),
//! the tab's [`State`] and its update (`state`), its view (`view`), the
//! Ready button's look (`ready_style`) and how a Mod's problems read
//! (`mod_errors`).

pub mod loadout_strip;
mod lobby;
mod messages;
mod mod_errors;
mod patches_screen;
mod ready_style;
mod save_manage;
mod state;
mod view;

pub use messages::*;
pub(crate) use mod_errors::*;
pub(crate) use ready_style::*;
pub use save_manage::SaveAction;
pub use state::*;
pub use view::*;

use crate::i18n::t;
use crate::library::Catalog;
use crate::library::{game, rom};
use crate::ui::style::{self, STANDARD_PADDING, TEXT_BODY, TEXT_CAPTION, TEXT_TITLE};
use crate::ui::widgets;
use crate::{config, selection};
use iced::widget::{button, container, text, Space};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use sweeten::widget::{row, text_input};
use sango_library::loadout::Selection;
use unic_langid::LanguageIdentifier;
