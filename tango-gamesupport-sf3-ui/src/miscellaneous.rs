//! The Miscellaneous tab: a dropdown for each of the six checks the
//! game's anti-cheat combines ([`SaveCheck`]), and one for the owner key
//! of Crimson Meteor and Acid Arrest ([`Save::set_owner_keys`]), which
//! feeds the Battle Card list's check.

use std::sync::Arc;

use iced::widget::{column, container, row, scrollable, text};
use iced::{Alignment, Element, Fill, Length};
use tango_gamesupport_common_ui::editor::loaded::OpenSave;
use tango_gamesupport_common_ui::editor::view::{edit_choice, placeholder, Action};
use tango_gamesupport_common_ui::style::{TEXT_BODY, TEXT_CAPTION};
use tango_gamesupport_common_ui::t;
use tango_gamesupport_common_ui::widgets::{self, muted_text_style};
use tango_gamesupport_sf3_dataview::edit::{SetOwnerKeys, SetSaveCheck};
use tango_gamesupport_sf3_dataview::save::{Save, SaveCheck};
use unic_langid::LanguageIdentifier;

use crate::abilities::save_of;

const CHOICE_WIDTH: f32 = 150.0;

/// One setting: its name and description on the left, on the right a
/// dropdown of `labels` in edit mode, or the current one as text.
fn setting<'a>(
    name: String,
    description: String,
    labels: [String; 2],
    selected: usize,
    on_pick: Option<impl Fn(usize) -> Action + 'a>,
) -> Element<'a, Action> {
    let value: Element<'a, Action> = match on_pick {
        Some(on_pick) => edit_choice(labels.into(), selected, Length::Fixed(CHOICE_WIDTH), on_pick),
        None => text(labels[selected].clone()).size(TEXT_BODY).into(),
    };
    row![
        column![text(name).size(TEXT_BODY), text(description).size(TEXT_CAPTION).style(muted_text_style)]
            .spacing(2)
            .width(Fill),
        value,
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

fn check<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    editing: bool,
    check: SaveCheck,
    name: String,
    description: String,
) -> Element<'a, Action> {
    setting(
        name,
        description,
        [t!(lang, "sf3-check-clean"), t!(lang, "sf3-check-cheated")],
        !save.check_clean(check) as usize,
        editing.then_some(move |picked| Action::Game(Arc::new(SetSaveCheck(check, picked == 0)))),
    )
}

fn settings<'a>(lang: &LanguageIdentifier, save: &Save, editing: bool) -> Element<'a, Action> {
    let owner_key = setting(
        t!(lang, "sf3-owner-key"),
        t!(lang, "sf3-owner-key-description"),
        [t!(lang, "sf3-owner-key-matching"), t!(lang, "sf3-owner-key-mismatching")],
        !save.owner_keys_match() as usize,
        editing.then_some(|picked| Action::Game(Arc::new(SetOwnerKeys(picked == 0)))),
    );
    container(
        column![
            check(
                lang,
                save,
                editing,
                SaveCheck::Zenny,
                t!(lang, "sf3-check-zenny"),
                t!(lang, "sf3-check-zenny-description"),
            ),
            check(
                lang,
                save,
                editing,
                SaveCheck::CardList,
                t!(lang, "sf3-check-card-list"),
                t!(lang, "sf3-check-card-list-description"),
            ),
            owner_key,
            check(
                lang,
                save,
                editing,
                SaveCheck::AbilityList,
                t!(lang, "sf3-check-ability-list"),
                t!(lang, "sf3-check-ability-list-description"),
            ),
            check(
                lang,
                save,
                editing,
                SaveCheck::SubCardList,
                t!(lang, "sf3-check-sub-card-list"),
                t!(lang, "sf3-check-sub-card-list-description"),
            ),
            check(
                lang,
                save,
                editing,
                SaveCheck::MysteryData,
                t!(lang, "sf3-check-mystery-data"),
                t!(lang, "sf3-check-mystery-data-description"),
            ),
            check(
                lang,
                save,
                editing,
                SaveCheck::CodeMismatch,
                t!(lang, "sf3-check-code-mismatch"),
                t!(lang, "sf3-check-code-mismatch-description"),
            ),
        ]
        .spacing(14),
    )
    .padding([8, 12])
    .width(Fill)
    .style(widgets::pane)
    .into()
}

pub fn render<'a>(lang: &LanguageIdentifier, loaded: &OpenSave) -> Element<'a, Action> {
    match save_of(loaded) {
        Some(save) => settings(lang, save, false),
        None => placeholder(t!(lang, "save-empty")),
    }
}

/// The editor gets the whole height with no scrollable around it, so it
/// brings its own.
pub fn render_edit<'a>(lang: &LanguageIdentifier, loaded: &OpenSave) -> Element<'a, Action> {
    match save_of(loaded) {
        Some(save) => scrollable(settings(lang, save, true))
            .style(widgets::chunky_scrollable)
            .width(Fill)
            .height(Fill)
            .into(),
        None => placeholder(t!(lang, "save-empty")),
    }
}
