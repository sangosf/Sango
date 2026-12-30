//! The Settings tab: General, Graphics, Audio, Input, Netplay and About
//! panes, one file each.
//!
//! The rest is split by topic and re-exported here, so outside paths stay
//! `crate::tabs::settings::<item>`: the tab's [`State`] (`state`), its
//! [`Message`]s, [`ConfigChange`]s and [`Effect`]s (`messages`), its view
//! (`view`) and the pieces every pane uses (`parts`).

use crate::config;
use crate::i18n::{t, SUPPORTED_LANGS};
use crate::platform::input;
use crate::ui::style::{self, STANDARD_PADDING, TEXT_BODY, TEXT_CAPTION};
use crate::ui::widgets;
use crate::ui::widgets::{option_row, Choice};
use crate::window;
use iced::widget::space::horizontal as horizontal_space;
use iced::widget::{button, container, scrollable, text, Space};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use sweeten::widget::{row, text_input};
use unic_langid::LanguageIdentifier;

mod about;
mod audio;
mod bindings;
mod general;
mod graphics;
/// The UI scale dropdown's choices, shared with the first-launch screen.
pub(crate) use graphics::{ui_scale_choice, UI_SCALE_PRESETS};
mod netplay;
use about::settings_about;
pub use about::AboutMarkdown;
use audio::settings_audio;
use bindings::settings_input;
pub(crate) use general::firmware_color_picker;
use general::settings_general;
use graphics::settings_graphics;
use netplay::settings_netplay;
mod messages;
mod parts;
mod state;
mod view;
pub use messages::*;
pub(crate) use parts::*;
pub use state::*;
pub use view::*;
