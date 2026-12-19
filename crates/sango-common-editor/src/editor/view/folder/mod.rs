//! The Folder tab and the folder editor, with the card rows, flyouts,
//! pictures, library and sorts the other editor tabs reuse. Split by
//! topic; everything is reached through the re-exports below, so outside
//! paths stay `editor::view::folder::<item>`.

mod clipboard;
mod edit;
mod extras;
mod icons;
mod library;
mod popover;
mod read_only;
mod rows;
mod sort;
mod strip;
mod wash;

pub use clipboard::{as_html, as_text};
pub use edit::render_folder_edit;
pub use extras::{extra_kinds, extras_ticks, small_tick, FolderExtra};
pub use icons::{
    art_icon_handle, card_art_filter, chip_icon, chip_icon_box, chip_icon_handle, element_cell, element_cell_width,
    game_picture, game_picture_down, game_picture_size, game_picture_size_down, icon_cell, sprite_dimensions,
};
pub use library::{library_pane, library_row};
pub use popover::{
    card_description, chip_popover, chip_popover_with_issue, chip_tooltip_style, detail_popover_with_issue,
    with_chip_tooltip, with_chip_tooltip_issue,
};
pub use read_only::{render_folder, render_folder_read_only_edit, render_folder_with};
pub use rows::{
    chip_accent, chip_row, chip_stat_cells, chip_tint, class_accent, render_build_violation_reasons, GroupedChip,
};
pub use sort::library_sort_label;
pub(super) use sort::{folder_order, library_order};
pub use strip::{icon_strip, strip_card_picture, strip_gap, StripItem, StripMark};
pub use wash::{background_washed, washed_out};

// The folder's class/copy tallies and structured legality answers live with
// the model, in `sango_gamesupport::model::rules`. Re-exported here because
// this is where the panes that render them look.
pub use crate::legality::BuildViolationKind;
pub use crate::model::rules::FolderUsage;
