//! A profile page's plain fields: the field rows, text and number fields,
//! the team name, the game version and the message.

use std::sync::Arc;

use iced::widget::{column, row, text};
use iced::{Alignment, Element, Length};
use sango_gamesupport_common_ui::editor::view::{edit_choice, edit_field, edit_number_field, Action, EditState};
use sango_gamesupport_common_ui::style::TEXT_BODY;
use sango_gamesupport_common_ui::t;
use sango_gamesupport_common_ui::widgets;
use sango_gamesupport_sf3_dataview::edit::{SetProfileNumber, SetProfileTeamBonus, SetProfileText, SetProfileVersion};
use sango_gamesupport_sf3_dataview::save::{ProfileNumber, ProfileText, Save, Version};
use unic_langid::LanguageIdentifier;

use super::labels::caption;
use crate::caption_tooltip;

/// The width of a page's field labels, and of its text fields.
pub(super) const LABEL_WIDTH: f32 = 200.0;
pub(super) const TEXT_FIELD_WIDTH: f32 = 240.0;

pub(crate) fn set_text(profile: usize, field: ProfileText, value: String) -> Action {
    Action::Game(Arc::new(SetProfileText(profile, field, value)))
}

/// A field's row: its label and hint on the left, `input` on the right.
pub(super) fn field_row<'a>(label: String, hint: String, input: Element<'a, Action>) -> Element<'a, Action> {
    row![column![text(label).size(TEXT_BODY), caption(hint)].spacing(2).width(Length::Fixed(LABEL_WIDTH)), input]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
}

pub(super) fn text_input<'a>(save: &Save, profile: usize, field: ProfileText) -> Element<'a, Action> {
    edit_field(&save.profile_text(profile, field), Length::Fixed(TEXT_FIELD_WIDTH), move |s| {
        set_text(profile, field, s)
    })
}

/// The team name field, and for a Brother the "On a team" tick beside
/// it (the team byte, +0x6d), with what it takes on hover.
pub(super) fn team_input<'a>(lang: &LanguageIdentifier, save: &Save, profile: usize) -> Element<'a, Action> {
    let name = text_input(save, profile, ProfileText::Team);
    if profile == 0 {
        return name;
    }
    let tick = iced::widget::checkbox(save.profile_team_bonus(profile))
        .label(t!(lang, "brother-team-bonus"))
        .on_toggle(move |on| Action::Game(Arc::new(SetProfileTeamBonus(profile, on))))
        .size(TEXT_BODY)
        .text_size(TEXT_BODY)
        .style(widgets::chunky_checkbox);
    let tick = caption_tooltip(tick, t!(lang, "brother-team-bonus-tip"));
    row![name, tick].spacing(12).align_y(Alignment::Center).into()
}

/// A number field, capped at the field's most.
pub(super) fn number_input<'a>(save: &Save, edit: &EditState, profile: usize, field: ProfileNumber) -> Element<'a, Action> {
    edit_number_field(
        (profile * 8) as u32 + field as u32,
        save.profile_number(profile, field) as u32,
        Save::profile_number_max(profile, field) as u32,
        edit,
        Length::Fixed(80.0),
        move |value| Action::Game(Arc::new(SetProfileNumber(profile, field, value as u16))),
    )
}

/// The game versions in the picker's order.
const VERSIONS: [Version; 2] = [Version::BlackAce, Version::RedJoker];

pub(crate) fn version_label(lang: &LanguageIdentifier, version: Version) -> String {
    match version {
        Version::BlackAce => t!(lang, "brother-version-black-ace"),
        Version::RedJoker => t!(lang, "brother-version-red-joker"),
    }
}

/// A Brother's game version picker.
pub(super) fn version_input<'a>(lang: &LanguageIdentifier, save: &Save, profile: usize) -> Element<'a, Action> {
    edit_choice(
        VERSIONS.iter().map(|&v| version_label(lang, v)).collect(),
        VERSIONS.iter().position(|&v| v == save.profile_version(profile)).unwrap_or(0),
        Length::Fixed(TEXT_FIELD_WIDTH),
        move |n| Action::Game(Arc::new(SetProfileVersion(profile, VERSIONS[n]))),
    )
}

/// The message's two lines as two fields; each keeps the other line.
pub(super) fn message_input<'a>(save: &Save, profile: usize) -> Element<'a, Action> {
    let message = save.profile_text(profile, ProfileText::Message);
    let (first, second) = message.split_once('\n').unwrap_or((&message, ""));
    let (first, second) = (first.to_string(), second.to_string());
    let line = |value: &str, other: String, is_first: bool| {
        edit_field(value, Length::Fixed(TEXT_FIELD_WIDTH), move |s| {
            let joined = if is_first { format!("{s}\n{other}") } else { format!("{other}\n{s}") };
            set_text(profile, ProfileText::Message, joined)
        })
    };
    column![line(&first, second.clone(), true), line(&second, first.clone(), false)].spacing(4).into()
}

/// A text field's hint: how many characters it holds.
pub(super) fn chars_hint(lang: &LanguageIdentifier, field: ProfileText) -> String {
    t!(lang, "brother-hint-chars", count = field.line_len() as i64)
}

/// A number field's hint: its most.
pub(super) fn max_hint(lang: &LanguageIdentifier, field: ProfileNumber) -> String {
    t!(lang, "brother-hint-max", max = field.max() as i64)
}
