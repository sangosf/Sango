//! Star Force 3's save editor: the shared editor over the views the
//! save exposes (the folders, picked in the bar above the tabs, and the
//! card list), the Overview, the Abilities, Noise
//! Cards, Brother, Purpose Card, White Cards, Brother Folders and
//! Miscellaneous tabs.

mod abilities;
mod boss_records;
mod brother_folders;
mod brothers;
mod flow;
mod folders;
mod miscellaneous;
mod noise_cards;
mod overview;
mod purpose;
mod rich_pick_list;
mod white_cards;
mod window_overlay;

use tango_gamesupport_common_ui::editor::loaded::OpenSave;
use tango_gamesupport_common_ui::editor::view::{self as sv, RenderOpts, State, Tab};
use tango_gamesupport_common_ui::editor::{Action, GameSaveEditor, SaveEditorShell};
use tango_gamesupport_common_ui::t;
use tango_gamesupport_sf3_dataview::edit::{SetNoiseCardsOn, SetPlayerWhiteCardOn, SetPurposesOn};
use unic_langid::LanguageIdentifier;

pub struct Ui;

/// The instance tango's per-family registry hands out.
pub static SAVE_EDITOR: SaveEditorShell<Ui> = SaveEditorShell(Ui);

impl GameSaveEditor for Ui {
    /// The shared tabs, then the Abilities and the Noise Cards, which
    /// need the save and the cart's tables, and the Brothers.
    fn tabs(&self, loaded: &OpenSave) -> Vec<Tab> {
        let mut tabs = vec![];
        if abilities::save_of(loaded).is_some() && abilities::cart_of(loaded).is_some() {
            tabs.push(Tab::Overview);
        }
        tabs.extend(sv::standard_tabs(loaded.save.as_ref()));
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
        if abilities::save_of(loaded).is_some() {
            tabs.push(Tab::BrotherFolders);
            tabs.push(Tab::Miscellaneous);
        }
        tabs
    }

    /// The Folder tab's "Group by card" tick follows its folder pick.
    fn folder_group_in_controls(&self, tab: Tab) -> bool {
        tab == Tab::Folder
    }

    /// The Miscellaneous tab's Records scroll their rows themselves and
    /// keep the Brother Rankings in view, so they take the full height.
    fn render_fills(&self, tab: Tab, opts: &RenderOpts) -> bool {
        tab == Tab::Miscellaneous && opts.misc_section == miscellaneous::RECORDS
    }

    fn tab_editable(&self, tab: Tab, loaded: &OpenSave) -> bool {
        match tab {
            Tab::Overview | Tab::Abilities | Tab::NoiseCards => {
                abilities::save_of(loaded).is_some() && abilities::cart_of(loaded).is_some()
            }
            Tab::Brothers | Tab::Purpose | Tab::BrotherFolders | Tab::Miscellaneous => {
                abilities::save_of(loaded).is_some()
            }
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
            Tab::Overview => overview::render(
                lang,
                loaded,
                opts.overview_abilities_shown,
                opts.noise_card_inverted,
                opts.overview_collapsed,
            ),
            Tab::Abilities => abilities::render(lang, loaded),
            Tab::NoiseCards => noise_cards::render(lang, loaded, opts.noise_card_inverted),
            Tab::Brothers => brothers::render(lang, loaded),
            Tab::Purpose => purpose::render(lang, loaded),
            Tab::WhiteCards => white_cards::render(lang, loaded),
            Tab::BrotherFolders if opts.brother_folders_advanced => {
                sv::render_standard(lang, Tab::Folder, loaded, opts)
            }
            Tab::BrotherFolders => brother_folders::render(lang, loaded),
            Tab::Miscellaneous => miscellaneous::render(lang, loaded, opts.misc_section, opts.misc_boss),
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
            Tab::Overview => overview::render_edit(lang, loaded, state),
            Tab::Abilities => abilities::render_edit(lang, loaded, state),
            Tab::NoiseCards => noise_cards::render_edit(lang, loaded, state),
            Tab::Brothers => brothers::render_edit(lang, loaded, state),
            Tab::Purpose => purpose::render_edit(lang, loaded, state),
            Tab::WhiteCards => white_cards::render_edit(lang, loaded, state),
            Tab::BrotherFolders if state.brother_folders_advanced => {
                sv::render_standard_edit(lang, Tab::Folder, loaded, state)
            }
            Tab::BrotherFolders => brother_folders::render_edit(lang, loaded, state),
            Tab::Miscellaneous => miscellaneous::render_edit(lang, loaded, state),
            tab => sv::render_standard_edit(lang, tab, loaded, state),
        }
    }

    fn tab_as_text(&self, lang: &LanguageIdentifier, tab: Tab, loaded: &OpenSave, opts: RenderOpts) -> Option<String> {
        match tab {
            Tab::Overview => overview::as_text(lang, loaded),
            Tab::Abilities => abilities::as_text(loaded),
            Tab::NoiseCards => noise_cards::as_text(lang, loaded),
            Tab::Brothers => brothers::as_text(loaded),
            Tab::Purpose => purpose::as_text(lang, loaded),
            Tab::WhiteCards => white_cards::as_text(lang, loaded),
            Tab::BrotherFolders if opts.brother_folders_advanced => {
                sv::standard_as_text(lang, Tab::Folder, loaded, opts)
            }
            Tab::BrotherFolders => brother_folders::as_text(lang, loaded),
            tab => sv::standard_as_text(lang, tab, loaded, opts),
        }
    }

    /// The save's navi view is there for the folder rules; Mega Man isn't
    /// a pick, so the strip carries no navi card. Its room goes to the
    /// Folder and Brother Folders tabs' controls.
    fn identity_strip<'a>(
        &self,
        lang: &'a LanguageIdentifier,
        loaded: &'a OpenSave,
        _edit: Option<Action>,
        editing: bool,
        lead: Option<iced::Element<'a, Action>>,
        actions: iced::Element<'a, Action>,
        tab: Option<Tab>,
        state: &'a State,
    ) -> iced::Element<'a, Action> {
        let card = match (abilities::save_of(loaded), tab) {
            (Some(save), Some(Tab::Folder)) => folders::controls(lang, save, state.folder, editing, state.folder_grouped, loaded),
            (Some(_), Some(Tab::BrotherFolders)) => {
                folders::brother_controls(lang, state.folder, state.brother_folders_advanced)
            }
            (Some(save), Some(Tab::Brothers)) => folders::brother_team_control(lang, save, editing),
            (Some(save), Some(Tab::Overview)) => overview::bar_controls(lang, save, abilities::cart_of(loaded), state.editing.as_ref().filter(|_| editing)),
            (Some(_), Some(Tab::Miscellaneous)) => miscellaneous::controls(lang, state.misc_section),
            (Some(save), Some(Tab::Purpose)) => folders::switch_control(
                t!(lang, "sf3-turned-on"),
                save.purposes_on(),
                editing,
                t!(lang, "sf3-purposes-turned-on-tip"),
                |on| Action::Game(std::sync::Arc::new(SetPurposesOn(on))),
            ),
            (Some(save), Some(Tab::NoiseCards)) => folders::switch_control(
                t!(lang, "sf3-turned-on"),
                save.noise_cards_on(),
                editing,
                t!(lang, "sf3-noise-cards-turned-on-tip"),
                |on| Action::Game(std::sync::Arc::new(SetNoiseCardsOn(on))),
            ),
            (Some(save), Some(Tab::WhiteCards)) => folders::switch_control(
                t!(lang, "sf3-player-white-card-turned-on"),
                save.player_white_card_on(),
                editing,
                t!(lang, "sf3-player-white-card-turned-on-tip"),
                |on| Action::Game(std::sync::Arc::new(SetPlayerWhiteCardOn(on))),
            ),
            // While editing, the Results screen's ABILITY card at half size.
            // The "Show Abilities present on the save file" tick to its left.
            (Some(_), Some(Tab::Abilities)) if editing => iced::widget::row![abilities::owned_only_tick(lang, state.ability_owned_only)]
                .push(abilities::cart_of(loaded).and_then(|cart| abilities::ability_card(cart, true)))
                .spacing(12)
                .align_y(iced::Alignment::Center)
                .into(),
            // Read-only, the Ace/Joker Program note (while editing it sits
            // left of Clear all).
            (Some(save), Some(Tab::Abilities)) => match abilities::cart_of(loaded) {
                Some(cart) => abilities::program_note(lang, save, cart),
                None => iced::widget::Space::new().into(),
            },
            _ => iced::widget::Space::new().into(),
        };
        // The Overview's title screen marks (32 px stars, the emblem a
        // little taller) and the Abilities tab's ABILITY card use the
        // strip's padding rather than growing it.
        if matches!(tab, Some(Tab::Overview | Tab::Abilities)) {
            tango_gamesupport_common_ui::editor::view::navi::render_identity_strip_tall_card(lead, card, actions)
        } else {
            tango_gamesupport_common_ui::editor::view::navi::render_identity_strip(lead, card, actions)
        }
    }
}
