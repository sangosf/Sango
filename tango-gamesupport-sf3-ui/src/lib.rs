//! Star Force 3's save editor: the shared editor over the views the
//! save exposes (the folders, picked in the bar above the tabs, and the
//! card list), the Abilities, Noise
//! Cards, Brother, Purpose Card and White Cards tabs, and the card list's anti-cheat cleanup in the
//! edit bar.

mod abilities;
mod brothers;
mod folders;
mod noise_cards;
mod purpose;
mod white_cards;

use std::sync::Arc;

use tango_gamesupport_common_ui::editor::loaded::OpenSave;
use tango_gamesupport_common_ui::editor::view::{self as sv, RenderOpts, State, Tab};
use tango_gamesupport_common_ui::editor::{Action, GameSaveEditor, SaveEditorShell};
use tango_gamesupport_sf3_dataview::edit::FixCardList;
use tango_gamesupport_sf3_dataview::save::Save;
use unic_langid::LanguageIdentifier;

pub struct Ui;

/// The instance tango's per-family registry hands out.
pub static SAVE_EDITOR: SaveEditorShell<Ui> = SaveEditorShell(Ui);

impl GameSaveEditor for Ui {
    /// The shared tabs, then the Abilities and the Noise Cards, which
    /// need the save and the cart's tables, and the Brothers.
    fn tabs(&self, loaded: &OpenSave) -> Vec<Tab> {
        let mut tabs = sv::standard_tabs(loaded.save.as_ref());
        if abilities::save_of(loaded).is_some() && abilities::cart_of(loaded).is_some() {
            tabs.push(Tab::Abilities);
            tabs.push(Tab::NoiseCards);
        }
        if abilities::save_of(loaded).is_some() {
            tabs.push(Tab::Brothers);
            tabs.push(Tab::Purpose);
        }
        if abilities::save_of(loaded).is_some() && abilities::cart_of(loaded).is_some() {
            tabs.push(Tab::WhiteCards);
        }
        tabs
    }

    fn tab_editable(&self, tab: Tab, loaded: &OpenSave) -> bool {
        match tab {
            Tab::Abilities | Tab::NoiseCards => {
                abilities::save_of(loaded).is_some() && abilities::cart_of(loaded).is_some()
            }
            Tab::Brothers | Tab::Purpose => abilities::save_of(loaded).is_some(),
            Tab::WhiteCards => abilities::save_of(loaded).is_some() && abilities::cart_of(loaded).is_some(),
            tab => tab.editable_on(&loaded.editability),
        }
    }

    fn render<'a>(
        &self,
        lang: &'a LanguageIdentifier,
        tab: Tab,
        loaded: &'a OpenSave,
        opts: RenderOpts,
    ) -> iced::Element<'a, Action> {
        match tab {
            Tab::Abilities => abilities::render(lang, loaded),
            Tab::NoiseCards => noise_cards::render(lang, loaded),
            Tab::Brothers => brothers::render(lang, loaded),
            Tab::Purpose => purpose::render(lang, loaded),
            Tab::WhiteCards => white_cards::render(lang, loaded),
            tab => sv::render_standard(lang, tab, loaded, opts),
        }
    }

    fn render_edit<'a>(
        &self,
        lang: &'a LanguageIdentifier,
        tab: Tab,
        loaded: &'a OpenSave,
        state: &'a State,
    ) -> iced::Element<'a, Action> {
        match tab {
            Tab::Abilities => abilities::render_edit(lang, loaded, state),
            Tab::NoiseCards => noise_cards::render_edit(lang, loaded, state),
            Tab::Brothers => brothers::render_edit(lang, loaded, state),
            Tab::Purpose => purpose::render_edit(lang, loaded, state),
            Tab::WhiteCards => white_cards::render_edit(lang, loaded, state),
            tab => sv::render_standard_edit(lang, tab, loaded, state),
        }
    }

    fn tab_as_text(&self, lang: &LanguageIdentifier, tab: Tab, loaded: &OpenSave, opts: RenderOpts) -> Option<String> {
        match tab {
            Tab::Abilities => abilities::as_text(loaded),
            Tab::NoiseCards => noise_cards::as_text(lang, loaded),
            Tab::Brothers => brothers::as_text(loaded),
            Tab::Purpose => purpose::as_text(lang, loaded),
            Tab::WhiteCards => white_cards::as_text(lang, loaded),
            tab => sv::standard_as_text(lang, tab, loaded, opts),
        }
    }

    /// The save's navi view is there for the folder rules; Mega Man isn't
    /// a pick, so the strip carries no navi card. Its room goes to the
    /// Folder tab's controls.
    fn identity_strip<'a>(
        &self,
        lang: &'a LanguageIdentifier,
        loaded: &'a OpenSave,
        _edit: Option<Action>,
        editing: bool,
        actions: iced::Element<'a, Action>,
        tab: Option<Tab>,
        state: &'a State,
    ) -> iced::Element<'a, Action> {
        let card = match abilities::save_of(loaded).filter(|_| tab == Some(Tab::Folder)) {
            Some(save) => folders::controls(lang, save, state.folder, editing),
            None => iced::widget::Space::new().into(),
        };
        tango_gamesupport_common_ui::editor::view::navi::render_identity_strip(card, actions)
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
