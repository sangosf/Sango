//! The Miscellaneous tab, in two sections picked on the bar:
//! - Items: the Sub Cards' counts and the Opponent Noise records.
//! - Cheat Flags: a dropdown for each of the six checks the game's
//!   anti-cheat combines ([`SaveCheck`]), and one for the owner key of
//!   Crimson Meteor and Acid Arrest ([`Save::set_owner_keys`]), which
//!   feeds the Battle Card list's check.

use std::sync::Arc;

use iced::widget::{checkbox, column, container, row, scrollable, text};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use tango_gamesupport_common_ui::editor::loaded::OpenSave;
use tango_gamesupport_common_ui::editor::view::{
    edit_choice, edit_field, edit_number_field, placeholder, Action, EditState, State,
};
use tango_gamesupport_common_ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use tango_gamesupport_common_ui::t;
use tango_gamesupport_common_ui::widgets::{self, muted_text_style};
use tango_gamesupport_sf3_dataview::edit::{
    SetOpponentNoiseForm, SetOpponentNoiseName, SetOpponentNoiseOwned, SetOpponentNoiseWhiteCard, SetOwnerKeys,
    SetSaveCheck, SetSubCardCount,
};
use tango_gamesupport_sf3_dataview::rom;
use tango_gamesupport_sf3_dataview::save::{
    BrotherSlot, Save, SaveCheck, MAX_SUB_CARD_COUNT, NUM_OPPONENT_NOISE, NUM_SUB_CARDS,
};
use unic_langid::LanguageIdentifier;

use crate::abilities::{cart_of, save_of};
use crate::brothers::noise_label;

/// The Sub Cards' names when the cart's aren't loaded (the US carts').
const SUB_CARD_NAMES: [&str; NUM_SUB_CARDS] = ["SmEnrgy", "LrgEnrgy", "D.Enrgy", "Unlocker", "Cloaker", "SrchEye"];
/// Number field keys ([`edit_number_field`]): one per field on the page.
const SUB_CARD_KEY: u32 = 0x1000;
const WHITE_CARD_KEY: u32 = 0x2000;
const NAME_WIDTH: f32 = 160.0;
const NUMBER_WIDTH: f32 = 80.0;

/// The bar's section pills: Items, then Cheat Flags.
pub fn controls<'a>(lang: &LanguageIdentifier, cheat_flags: bool) -> Element<'a, Action> {
    row![
        widgets::tab_button(Icon::Package, t!(lang, "sf3-misc-items"), Action::SetMiscCheatFlags(false), !cheat_flags, None),
        widgets::tab_button(
            Icon::ShieldAlert,
            t!(lang, "sf3-misc-cheat-flags"),
            Action::SetMiscCheatFlags(true),
            cheat_flags,
            None
        ),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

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

/// A section's titled pane: its title and hint, then `rows`.
fn section<'a>(title: String, hint: String, rows: Vec<Element<'a, Action>>) -> Element<'a, Action> {
    container(
        column![
            column![text(title).size(TEXT_BODY), text(hint).size(TEXT_CAPTION).style(muted_text_style)].spacing(2),
            column(rows).spacing(10),
        ]
        .spacing(12),
    )
    .padding([8, 12])
    .width(Fill)
    .style(widgets::pane)
    .into()
}

fn sub_card_name(cart: Option<&rom::Assets>, n: usize) -> String {
    cart.and_then(|c| c.sub_card_name(n))
        .filter(|name| !name.is_empty())
        .unwrap_or(SUB_CARD_NAMES[n])
        .to_string()
}

/// The Sub Cards: a name and a count each, the count a field while editing.
fn sub_cards<'a>(lang: &LanguageIdentifier, save: &Save, cart: Option<&rom::Assets>, edit: Option<&EditState>) -> Element<'a, Action> {
    let rows = (0..NUM_SUB_CARDS)
        .map(|n| {
            let count = save.sub_card_count(n);
            let value: Element<'a, Action> = match edit {
                Some(edit) => edit_number_field(
                    SUB_CARD_KEY + n as u32,
                    count as u32,
                    MAX_SUB_CARD_COUNT as u32,
                    edit,
                    Length::Fixed(NUMBER_WIDTH),
                    move |c| Action::Game(Arc::new(SetSubCardCount(n, c as u8))),
                ),
                None => text(count.to_string()).size(TEXT_BODY).into(),
            };
            row![text(sub_card_name(cart, n)).size(TEXT_BODY).width(Length::Fixed(NAME_WIDTH)), value]
                .spacing(12)
                .align_y(Alignment::Center)
                .into()
        })
        .collect();
    section(
        t!(lang, "sf3-items-sub-cards"),
        t!(lang, "sf3-items-sub-cards-hint", max = MAX_SUB_CARD_COUNT as i64),
        rows,
    )
}

/// The Brother slot holding Opponent Noise record `n`, if one does.
fn slot_of(save: &Save, n: usize) -> Option<usize> {
    (1..=6).find(|&s| save.brother_slot(s) == BrotherSlot::OpponentNoise(n))
}

/// A White Card set's first two cards, as a reminder of which it is.
fn white_card_names(loaded: &OpenSave, cart: Option<&rom::Assets>, set: u8) -> String {
    let Some(cards) = cart.and_then(|c| c.white_card_set(set as usize)) else {
        return String::new();
    };
    cards
        .iter()
        .filter(|&&c| c != 0)
        .filter_map(|&c| loaded.assets.chip(c as usize).and_then(|c| c.name()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The 8 Opponent Noise records: kept or not, name, Noise form and
/// White Card set, and which Brother slot holds a copy.
fn opponent_noise<'a>(
    lang: &LanguageIdentifier,
    loaded: &OpenSave,
    save: &Save,
    cart: Option<&rom::Assets>,
    edit: Option<&EditState>,
) -> Element<'a, Action> {
    let forms: Vec<String> = (1..=10).map(|f| noise_label(lang, f)).collect();
    let rows = (0..NUM_OPPONENT_NOISE)
        .map(|n| {
            let record = save.opponent_noise_record(n).unwrap();
            let owned = save.opponent_noise_owned(n);
            let number = text(format!("{}", n + 1)).size(TEXT_CAPTION).style(muted_text_style).width(Length::Fixed(16.0));
            let in_slot = slot_of(save, n)
                .map(|s| t!(lang, "sf3-items-in-slot", slot = s as i64))
                .unwrap_or_default();
            let cards = white_card_names(loaded, cart, record.white_card);
            let line: Element<'a, Action> = match edit {
                Some(edit) => {
                    let kept = checkbox(owned)
                        .label(t!(lang, "sf3-items-owned"))
                        .on_toggle(move |on| Action::Game(Arc::new(SetOpponentNoiseOwned(n, on))))
                        .size(TEXT_BODY)
                        .text_size(TEXT_BODY)
                        .style(widgets::chunky_checkbox);
                    let name = edit_field(&record.name, Length::Fixed(NAME_WIDTH), move |s| {
                        Action::Game(Arc::new(SetOpponentNoiseName(n, s)))
                    });
                    let form = edit_choice(
                        forms.clone(),
                        (record.noise.clamp(1, 10) - 1) as usize,
                        Length::Fixed(NAME_WIDTH),
                        move |i| Action::Game(Arc::new(SetOpponentNoiseForm(n, i as u8 + 1))),
                    );
                    let sets = cart.map_or(0x61, |c| c.num_white_card_sets()).max(1) - 1;
                    let white = edit_number_field(
                        WHITE_CARD_KEY + n as u32,
                        record.white_card as u32,
                        sets as u32,
                        edit,
                        Length::Fixed(NUMBER_WIDTH),
                        move |v| Action::Game(Arc::new(SetOpponentNoiseWhiteCard(n, v as u8))),
                    );
                    row![
                        number,
                        kept,
                        name,
                        form,
                        text(t!(lang, "sf3-items-white-card")).size(TEXT_CAPTION).style(muted_text_style),
                        white,
                        text(cards).size(TEXT_CAPTION).style(muted_text_style).width(Fill),
                        text(in_slot).size(TEXT_CAPTION).style(muted_text_style),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .into()
                }
                None if owned => row![
                    number,
                    text(record.name.clone()).size(TEXT_BODY).width(Length::Fixed(NAME_WIDTH)),
                    text(noise_label(lang, record.noise)).size(TEXT_BODY).width(Length::Fixed(NAME_WIDTH)),
                    text(format!("{} 0x{:02X}", t!(lang, "sf3-items-white-card"), record.white_card))
                        .size(TEXT_CAPTION)
                        .style(muted_text_style),
                    text(cards).size(TEXT_CAPTION).style(muted_text_style).width(Fill),
                    text(in_slot).size(TEXT_CAPTION).style(muted_text_style),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .into(),
                None => row![number, text(t!(lang, "sf3-items-empty")).size(TEXT_BODY).style(muted_text_style)]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .into(),
            };
            line
        })
        .collect();
    section(t!(lang, "sf3-items-opponent-noise"), t!(lang, "sf3-items-opponent-noise-hint"), rows)
}

fn items<'a>(lang: &LanguageIdentifier, loaded: &OpenSave, save: &Save, edit: Option<&EditState>) -> Element<'a, Action> {
    let cart = cart_of(loaded);
    column![sub_cards(lang, save, cart, edit), opponent_noise(lang, loaded, save, cart, edit)]
        .spacing(style::PANE_GAP)
        .into()
}

pub fn render<'a>(lang: &LanguageIdentifier, loaded: &OpenSave, cheat_flags: bool) -> Element<'a, Action> {
    match save_of(loaded) {
        Some(save) if cheat_flags => settings(lang, save, false),
        Some(save) => items(lang, loaded, save, None),
        None => placeholder(t!(lang, "save-empty")),
    }
}

/// The editor gets the whole height with no scrollable around it, so it
/// brings its own.
pub fn render_edit<'a>(lang: &LanguageIdentifier, loaded: &OpenSave, state: &State) -> Element<'a, Action> {
    let (Some(save), Some(edit)) = (save_of(loaded), state.editing.as_ref()) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let body = if state.misc_cheat_flags { settings(lang, save, true) } else { items(lang, loaded, save, Some(edit)) };
    scrollable(body).style(widgets::chunky_scrollable).width(Fill).height(Fill).into()
}
