//! Star Force 3's save editor: the shared editor over the views the
//! save exposes (the folders and the card list, for now), plus the
//! card list's anti-cheat cleanup in the edit bar.

use std::sync::Arc;

use tango_gamesupport_common_ui::editor::loaded::OpenSave;
use tango_gamesupport_common_ui::editor::{Action, GameSaveEditor, SaveEditorShell};
use tango_gamesupport_sf3_dataview::edit::FixCardList;
use tango_gamesupport_sf3_dataview::save::Save;
use unic_langid::LanguageIdentifier;

pub struct Ui;

/// The instance tango's per-family registry hands out.
pub static SAVE_EDITOR: SaveEditorShell<Ui> = SaveEditorShell(Ui);

impl GameSaveEditor for Ui {
    /// The save's navi view is there for the folder rules; Mega Man isn't
    /// a pick, so the strip carries no navi card.
    fn identity_strip<'a>(
        &self,
        _lang: &'a LanguageIdentifier,
        _loaded: &'a OpenSave,
        _edit: Option<Action>,
        _editing: bool,
        actions: iced::Element<'a, Action>,
    ) -> iced::Element<'a, Action> {
        tango_gamesupport_common_ui::editor::view::navi::render_identity_strip(
            iced::widget::Space::new().into(),
            actions,
        )
    }

    /// The card list's anti-cheat flag, as a tick: ticked when the game
    /// would take the list as clean. Ticking it cleans a list an earlier
    /// cheat left tampered; unticking puts back what that overwrote. A
    /// list that was clean all along has nothing to untick to.
    fn top_bar_control<'a>(
        &self,
        lang: &'a LanguageIdentifier,
        loaded: &'a OpenSave,
    ) -> Option<iced::Element<'a, Action>> {
        let save = loaded.save.as_ref().as_any().downcast_ref::<Save>()?;
        let clean = !save.card_list_tampered();
        let toggle = (!clean || save.card_list_fix_undoable())
            .then_some(|fixed: bool| Action::Game(Arc::new(FixCardList(fixed))));
        Some(
            iced::widget::checkbox(clean)
                .label(tango_gamesupport_common_ui::t!(lang, "sf3-card-list-clean"))
                .on_toggle_maybe(toggle)
                .size(tango_gamesupport_common_ui::style::TEXT_BODY)
                .text_size(12)
                .style(tango_gamesupport_common_ui::widgets::chunky_checkbox)
                .into(),
        )
    }
}
