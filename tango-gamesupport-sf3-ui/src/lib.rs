//! Star Force 3's save editor: the shared editor over the views the
//! save exposes (the folders and the card list, for now).

use tango_gamesupport_common_ui::editor::{GameSaveEditor, SaveEditorShell};

pub struct Ui;

impl GameSaveEditor for Ui {}

/// The instance tango's per-family registry hands out.
pub static SAVE_EDITOR: SaveEditorShell<Ui> = SaveEditorShell(Ui);
