//! The Replays tab: the filtered replay list, the selected replay's
//! detail pane with its HP graph and both sides' builds, and the Export
//! page.
//!
//! Split by topic and re-exported here, so outside paths stay
//! `crate::tabs::replays::<item>`: [`Message`] and [`Effect`]
//! (`messages`), the tab's [`ReplaysState`] and the replay data it keeps
//! (`state`), its update (`update`) and its view (`view`).

use crate::config;
use crate::i18n::t;
use crate::library::replays;
use crate::library::Catalog;
use crate::ui::style::{self, STANDARD_PADDING, TEXT_BODY, TEXT_CAPTION, TEXT_TITLE};
use crate::ui::widgets;
use iced::widget::space::horizontal as horizontal_space;
use iced::widget::{button, container, scrollable, text, Space};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use sweeten::widget::text_input;
use unic_langid::LanguageIdentifier;

mod canvas;
mod detail;
mod export;
mod format;
mod list;
mod messages;
mod page;
mod preview;
mod state;
mod update;
mod view;
use crate::library::game::family_display_name_or_raw;
use detail::replay_detail;
pub use canvas::{canvas as export_canvas, input_spots as export_input_spots, pov_spot as export_pov_spot};
pub use export::{
    clip_span_label, netplay_blocks_export, player_label, progress_caption, progress_text, ExportError, ExportMessage, ExportRate,
    ExportSection, ExportSettings, ExportSummary, PerReplay,
};
use format::{format_ts, link_code_display};
pub use list::DateFilter;
pub use messages::*;
pub use state::*;
