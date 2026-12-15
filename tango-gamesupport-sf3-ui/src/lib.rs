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
mod link_power;
mod miscellaneous;
mod noise_cards;
mod overview;
mod purpose;
mod rich_pick_list;
mod split;
mod white_cards;
mod window_overlay;

use tango_gamesupport_common_ui::editor::loaded::OpenSave;
use tango_gamesupport_common_ui::editor::view::{self as sv, RenderOpts, State, Tab};
use tango_gamesupport_common_ui::editor::{Action, GameSaveEditor, SaveEditorShell};
use tango_gamesupport_common_ui::t;
use tango_gamesupport_sf3_dataview::edit::{SetNoiseCardsOn, SetPlayerWhiteCardOn, SetPurposesOn};
use unic_langid::LanguageIdentifier;

/// The height of the bar's own controls (a button: body text at 1.3
/// line height and the control padding); a picture in the bar a little
/// taller than this bleeds into the bar's padding ([`sv::bleed`]).
pub(crate) const BAR_CONTROL_HEIGHT: f32 = tango_gamesupport_common_ui::style::TEXT_BODY * 1.3
    + 2.0 * tango_gamesupport_common_ui::style::CONTROL_PADDING[0];
/// The least width the bar's card keeps beside the Edit / Play actions.
const CARD_MIN_WIDTH: f32 = 220.0;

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
            // White Cards and Brother cards after the folder's own, as the
            // game's folder screen lists them.
            Tab::Folder => sv::folder::render_folder_with(lang, loaded, opts, {
                // The ticks beside "Group by card" list either kind or not.
                let mut extras = folders::folder_extras(lang, loaded, true);
                extras.retain(|e| match e.item {
                    sv::folder::StripItem::Card(..) => opts.folder_show_white_cards,
                    sv::folder::StripItem::Picture { .. } => opts.folder_show_brother_cards,
                });
                extras
            }),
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
                brother_folders::render_advanced_edit(lang, loaded, state)
            }
            Tab::BrotherFolders => brother_folders::render_edit(lang, loaded, state),
            Tab::Miscellaneous => miscellaneous::render_edit(lang, loaded, state),
            // A folder showing its Transformation Archive's cards: they're
            // the ROM's, so read-only ("Show original cards" edits the
            // save's own).
            Tab::Folder if folders::shows_archive(loaded, state.folder) => {
                let all = folders::folder_extras(lang, loaded, false);
                // The editor's ticks, on a line of their own where its
                // Mega / Giga line would be (owner, 2026-12-16).
                let ticks = sv::folder::extras_ticks(
                    lang,
                    state,
                    all.iter().any(|e| matches!(e.item, sv::folder::StripItem::Card(..))),
                    all.iter().any(|e| matches!(e.item, sv::folder::StripItem::Picture { .. })),
                );
                let list = iced::widget::scrollable(sv::folder::render_folder_with(
                lang,
                loaded,
                RenderOpts {
                    folder_grouped: state.folder_grouped,
                    folder_show_white_cards: state.folder_show_white_cards,
                    folder_show_brother_cards: state.folder_show_brother_cards,
                    brother_folders_advanced: state.brother_folders_advanced,
                    misc_section: state.misc_section,
                    misc_boss: state.misc_boss,
                    overview_abilities_shown: state.overview_abilities_shown,
                    overview_collapsed: state.overview_collapsed,
                    folder: state.folder,
                    noise_card_inverted: state.noise_card_inverted,
                },
                {
                    let mut extras = all;
                    extras.retain(|e| match e.item {
                        sv::folder::StripItem::Card(..) => state.folder_show_white_cards,
                        sv::folder::StripItem::Picture { .. } => state.folder_show_brother_cards,
                    });
                    extras
                },
            ))
            .style(tango_gamesupport_common_ui::widgets::chunky_scrollable)
            .width(iced::Fill)
            .height(iced::Fill);
                let head = iced::widget::container(iced::widget::Row::with_children(ticks).spacing(12))
                    .width(iced::Fill)
                    .padding(tango_gamesupport_common_ui::style::HEADER_PADDING);
                iced::widget::column![head, list].into()
            }
            // Cards the game never gives this folder are listed grayed out.
            // White Cards and Brother cards after the folder's own, each
            // with its switch.
            Tab::Folder => sv::folder::render_folder_edit(
                lang,
                loaded,
                state,
                |folder_idx, id| folders::unobtainable_reason(lang, loaded, folder_idx, id),
                folders::folder_extras(lang, loaded, false),
            ),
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
            (Some(save), Some(Tab::Folder)) => folders::controls(lang, save, state.folder, editing, state, loaded),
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
            // The "Turned On" tick and, while editing, the presets.
            (Some(save), Some(Tab::NoiseCards)) => sv::wrap_bar()
                .spacing(12.0)
                .push(folders::switch_control(
                    t!(lang, "sf3-turned-on"),
                    save.noise_cards_on(),
                    editing,
                    t!(lang, "sf3-noise-cards-turned-on-tip"),
                    |on| Action::Game(std::sync::Arc::new(SetNoiseCardsOn(on))),
                ))
                .extend(match (abilities::cart_of(loaded), state.editing.as_ref()) {
                    (Some(cart), Some(edit)) if editing => noise_cards::presets(lang, cart, edit),
                    _ => vec![],
                })
                .into(),
            (Some(save), Some(Tab::WhiteCards)) => folders::switch_control(
                t!(lang, "sf3-player-white-card-turned-on"),
                save.player_white_card_on(),
                editing,
                t!(lang, "sf3-player-white-card-turned-on-tip"),
                |on| Action::Game(std::sync::Arc::new(SetPlayerWhiteCardOn(on))),
            ),
            // The Ace/Joker Program note, in both modes (the editor's ticks
            // and ABILITY card are over its library).
            (Some(save), Some(Tab::Abilities)) => match abilities::cart_of(loaded) {
                Some(cart) => abilities::program_note(lang, save, cart),
                None => iced::widget::Space::new().into(),
            },
            _ => iced::widget::Space::new().into(),
        };
        // The card wraps inside the width the actions leave; under
        // CARD_MIN_WIDTH of it, the actions take a line of their own.
        tango_gamesupport_common_ui::editor::view::identity::render_identity_strip_wrapping(lead, card, actions, CARD_MIN_WIDTH)
    }

    /// The shared folder rules, plus the Abilities tab when its abilities
    /// would keep the game from starting ([`abilities::errors`]).
    fn build_report(&self, loaded: &OpenSave) -> tango_gamesupport_common_ui::editor::BuildReport {
        let save = loaded.save.as_ref();
        let assets = loaded.assets.as_ref();
        let violations = tango_gamesupport_common_ui::dataview::build::violations(save, assets);
        let mut report = tango_gamesupport_common_ui::build::report(&violations);
        if !abilities::errors(&LanguageIdentifier::default(), loaded).is_empty() {
            report.error_tabs.insert(Tab::Abilities);
        }
        if !brother_folders::errors(&LanguageIdentifier::default(), loaded).is_empty() {
            report.error_tabs.insert(Tab::BrotherFolders);
        }
        if !noise_cards::errors(&LanguageIdentifier::default(), loaded).is_empty() {
            report.error_tabs.insert(Tab::NoiseCards);
        }
        report
    }

    fn tab_errors(&self, lang: &LanguageIdentifier, tab: Tab, loaded: &OpenSave) -> Vec<String> {
        let mut errors = tango_gamesupport_common_ui::build::tab_errors(lang, tab, loaded.save.as_ref(), loaded.assets.as_ref());
        if tab == Tab::Abilities {
            errors.extend(abilities::errors(lang, loaded));
        }
        if tab == Tab::BrotherFolders {
            errors.extend(brother_folders::errors(lang, loaded));
        }
        if tab == Tab::NoiseCards {
            errors.extend(noise_cards::errors(lang, loaded));
        }
        errors
    }
}
