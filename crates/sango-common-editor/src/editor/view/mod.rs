//! The save editor's view layer: the state machine (tabs, [`State`],
//! [`Action`], [`Outcome`]), the shell ([`view`]) that hosts a game's
//! editor, and the shared components the per-game editor crates compose.
//! Nothing here is visible outside the gamesupport layer — the app
//! drives all of it through the shell in [`crate::editor::shell`].
//!
//! The shell itself is split by topic: the page with its tab strip
//! (`screen`), the controls around the strip (`controls`) and what each
//! tab is called and how the standard ones draw and copy (`tabs`).

use crate::editor::loaded::OpenSave;
use crate::i18n::t;
use crate::style::{self, TEXT_BODY, TEXT_CAPTION};
use crate::widgets::muted_text_style;
use iced::widget::{button, container, image as iced_image, scrollable, stack, text, tooltip, Image, Space};
use iced::{Alignment, ContentFit, Element, Fill, Length};
use sweeten::widget::row;
use unic_langid::LanguageIdentifier;

pub mod cover;
pub mod folder;
pub mod identity;

mod actions;
mod components;
mod keep_state;
// Shared with the app's reorder lists (the Patches Selection screen).
use sango_ui::drag_scroll;
mod smooth_scroll;
mod state;
mod wrap_bar;
mod on_top;

pub use actions::{Action, Outcome};
pub use components::{
    badge, baseline_row, caption_on_baseline, card_wrap, card_wrap_maybe_danger_text, clear_all_button, colored_badge, colored_badge_sized,
    colored_badge_sized_with_danger, drag_handle, edit_row_wrap, edit_row_wrap_maybe_danger_text, edit_toggle_maybe,
    edit_choice, edit_field, edit_number_field, editor_header, editor_pane, editor_panes, library_header, limit_caption, placeholder, remove_button, remove_button_right,
    reorder_drag_style, reorder_list, sort_controls, sorted_library_header, stat, tooltip_style,
};
pub use drag_scroll::drag_scrolling;
pub use keep_state::keep_state;
pub use on_top::on_top;
pub use wrap_bar::{bleed, wrap_bar, WrapBar};
/// The drag gesture a [`reorder_list`] reports, for a game's editor crate to
/// read the drop out of.
pub use sweeten::widget::drag::DragEvent;
pub use state::{
    AbilitySort, EditState, LibrarySort, NoiseCardSort, RenderOpts, State, Tab, WhiteCardSort, brother_clipboard,
};

mod controls;
mod screen;
mod tabs;
pub use controls::*;
pub use screen::*;
pub use tabs::*;
