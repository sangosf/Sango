//! The Miscellaneous tab, in three sections picked on the bar:
//! - Records: the boss times behind the Galaxy Advances' damage
//!   ([`crate::boss_records`]).
//! - Camera: the battle camera mode (Normal, Side, Off).
//! - Items: the Sub Cards' counts and the Opponent Noise records.
//! - Transformation Archive: which archive each folder holds.
//! - Cheat Flags: a dropdown for each of the six checks the game's
//!   anti-cheat combines ([`SaveCheck`]), and one for the owner key of
//!   Crimson Meteor and Acid Arrest ([`Save::set_owner_keys`]), which
//!   feeds the Battle Card list's check. Below them, the online match
//!   poweroff flag and Mega Man's own Brother mark, which takes Rogue
//!   Noise away ([`Save::player_brother_mark`]).

use std::sync::Arc;

use iced::widget::{checkbox, column, container, row, scrollable, text};
use iced::{Alignment, Element, Fill, Length};
use sweeten::widget::text_input;
use lucide_icons::Icon;
use sango_common_editor::editor::loaded::OpenSave;
use sango_common_editor::editor::view::{
    caption_on_baseline, edit_choice, edit_field, edit_number_field, placeholder, Action, EditState, State,
};
use sango_common_editor::style::{self, TEXT_BODY, TEXT_CAPTION};
use sango_common_editor::t;
use sango_common_editor::widgets::{self, muted_text_style};
use sango_sf3_data::edit::{
    SetBattleCamera, SetFolderArchive, SetOpponentNoiseForm, SetOpponentNoiseName, SetOpponentNoiseOwned, SetOpponentNoiseWhiteCard, SetOwnerKeys,
    SetKeyItemCount, SetOnlinePoweroff, SetPlayerBrotherMark, SetSaveCheck, SetSubCardCount,
};
use sango_sf3_data::rom;
use sango_sf3_data::save::{
    Save, SaveCheck, MAX_KEY_ITEM_COUNT, MAX_SUB_CARD_COUNT, MR_HERTZ, NOISE_FRAG, NUM_ARCHIVE_FOLDERS, NUM_CAMERA_MODES,
    NUM_OPPONENT_NOISE, NUM_SUB_CARDS,
};
use unic_langid::LanguageIdentifier;

use crate::abilities::{cart_of, save_of};
use crate::brothers::noise_label;
use crate::noise_cards::Unchanged;

/// The Sub Cards' names when the cart's aren't loaded (the US carts').
const SUB_CARD_NAMES: [&str; NUM_SUB_CARDS] = ["SmEnrgy", "LrgEnrgy", "D.Enrgy", "Unlocker", "Cloaker", "SrchEye"];
/// Number field keys ([`edit_number_field`]): one per field on the page.
const SUB_CARD_KEY: u32 = 0x1000;
const KEY_ITEM_KEY: u32 = 0x1100;
/// The Opponent Noise records' White Card set fields, one each.
const WHITE_CARD_KEY: u32 = 0x1200;
/// The Hertzes and Noise Frags section's items, with the names to show
/// when the cart's aren't loaded (the US carts').
const KEY_ITEMS: [(usize, &str); 2] = [(MR_HERTZ, "Mr. Hertz"), (NOISE_FRAG, "Noise Frag")];
const NAME_WIDTH: f32 = 160.0;
const NUMBER_WIDTH: f32 = 80.0;

/// The sections, in [`State::misc_section`]'s numbering.
/// Records first, so the tab opens on it ([`State::misc_section`] starts at 0).
pub(crate) const RECORDS: u8 = 0;
const ITEMS: u8 = 1;
const CHEAT_FLAGS: u8 = 2;
const TRANSFORMATION_ARCHIVE: u8 = 3;
const CAMERA: u8 = 4;

/// The bar's section pills: Records, Camera, Items, Transformation
/// Archive, then Cheat Flags.
pub fn controls<'a>(lang: &LanguageIdentifier, section: u8) -> Element<'a, Action> {
    // The tab pill's look at the bar's controls' height (the control padding, not
    // the tab strip's 6), so the sections don't make the bar taller.
    let pill = |icon: Icon, label: String, to: u8| -> Element<'a, Action> {
        iced::widget::button(
            row![icon.widget().size(TEXT_BODY), text(label)]
                .spacing(8)
                .align_y(Alignment::Center),
        )
        .padding([style::CONTROL_PADDING[0], 14.0])
        .style(widgets::pill_tab_style(section == to))
        .on_press(Action::SetMiscSection(to))
        .into()
    };
    sango_common_editor::editor::view::wrap_bar()
        .spacing(6.0)
        .push(pill(Icon::Timer, t!(lang, "sf3-misc-records"), RECORDS))
        .push(pill(Icon::ScanBox, t!(lang, "sf3-misc-camera"), CAMERA))
        .push(pill(Icon::Package, t!(lang, "sf3-misc-items"), ITEMS))
        .push(pill(Icon::Layers, t!(lang, "sf3-misc-transformation-archive"), TRANSFORMATION_ARCHIVE))
        .push(pill(Icon::ShieldAlert, t!(lang, "sf3-misc-cheat-flags"), CHEAT_FLAGS))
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
    // The card and ability lists are signed with keys read from an SF3
    // ROM: with none read, there's no telling whether they are clean.
    let keyed = matches!(check, SaveCheck::CardList | SaveCheck::AbilityList);
    if keyed && sango_sf3_data::rom::check_keys().is_none() {
        let needs = t!(lang, "sf3-check-needs-rom");
        return setting(name, description, [needs.clone(), needs], 0, None::<fn(usize) -> Action>);
    }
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
    // The online match poweroff flag, when the small region reads.
    let online_poweroff = save.online_poweroff().map(|on| {
        setting(
            t!(lang, "sf3-check-online-poweroff"),
            t!(lang, "sf3-check-online-poweroff-description"),
            [t!(lang, "sf3-check-online-poweroff-clean"), t!(lang, "sf3-check-online-poweroff-set")],
            on as usize,
            editing.then_some(|picked| Action::Game(Arc::new(SetOnlinePoweroff(picked == 1)))),
        )
    });
    let brother_mark = setting(
        t!(lang, "sf3-brother-mark"),
        t!(lang, "sf3-brother-mark-description"),
        [t!(lang, "sf3-brother-mark-clear"), t!(lang, "sf3-brother-mark-set")],
        save.player_brother_mark() as usize,
        editing.then_some(|picked| Action::Game(Arc::new(SetPlayerBrotherMark(picked == 1)))),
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
        .extend(online_poweroff)
        .push(brother_mark)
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

/// A White Card set's number as the White Cards tab shows it, "0x3A".
fn set_label(set: u8) -> String {
    format!("0x{set:02X}")
}

/// A White Card set's four cards' names.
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

/// A White Card set number as typed in hex ("3A", "0x3A"): the field's
/// text (up to two digits, upper case, no "0x") and its set, `None` while
/// empty. Past `max`, it takes `max`.
fn typed_set(typed: &str, max: u8) -> (String, Option<u8>) {
    let typed = typed.trim();
    let typed = typed.strip_prefix("0x").or_else(|| typed.strip_prefix("0X")).unwrap_or(typed);
    let digits: String = typed.chars().filter(|c| c.is_ascii_hexdigit()).take(2).collect::<String>().to_uppercase();
    match u8::from_str_radix(&digits, 16) {
        Ok(set) if set > max => (format!("{max:02X}"), Some(max)),
        Ok(set) => (digits, Some(set)),
        Err(_) => (String::new(), None),
    }
}

/// The White Card set field, in hex. It keeps the digits as typed while
/// it has focus, so they read left to right like any field, and shows
/// them padded ("03") once it loses focus; emptied, it keeps the set it
/// had.
fn white_card_field<'a>(key: u32, value: u8, max: u8, edit: &EditState, on_set: impl Fn(u8) -> Action + 'a) -> Element<'a, Action> {
    let draft = edit.field_draft.as_ref().filter(|(k, _)| *k == key).map(|(_, t)| t.clone());
    let shown = draft.unwrap_or_else(|| format!("{value:02X}"));
    text_input("", &shown)
        .on_input(move |typed| {
            let (digits, set) = typed_set(&typed, max);
            let edit = set.map(&on_set).and_then(|action| match action {
                Action::Game(e) => Some(e),
                _ => None,
            });
            Action::TypeField(key, digits, edit)
        })
        .on_blur(Action::FieldBlurred(key, None))
        .padding(style::CONTROL_PADDING)
        .size(TEXT_BODY)
        .width(Length::Fixed(NUMBER_WIDTH))
        .style(widgets::chunky_text_input)
        .into()
}

/// The 8 Opponent Noise records: kept or not, name, Noise form and
/// White Card set (in hex, with its cards' names).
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
                    // The set number typed in hex, up to the cart's last set.
                    let last = (cart.map_or(0x61, |c| c.num_white_card_sets()).clamp(1, 0x100) - 1) as u8;
                    let white = row![
                        text("0x").size(TEXT_BODY),
                        white_card_field(WHITE_CARD_KEY + n as u32, record.white_card, last, edit, move |set| {
                            Action::Game(Arc::new(SetOpponentNoiseWhiteCard(n, set)))
                        }),
                    ]
                    .spacing(2)
                    .align_y(Alignment::Center);
                    row![
                        number,
                        kept,
                        name,
                        form,
                        text(t!(lang, "sf3-items-white-card")).size(TEXT_CAPTION).style(muted_text_style),
                        white,
                        text(white_card_names(loaded, cart, record.white_card))
                            .size(TEXT_CAPTION)
                            .style(muted_text_style)
                            .width(Fill),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .into()
                }
                None if owned => row![
                    caption_on_baseline(number),
                    text(record.name.clone()).size(TEXT_BODY).width(Length::Fixed(NAME_WIDTH)),
                    text(noise_label(lang, record.noise)).size(TEXT_BODY).width(Length::Fixed(NAME_WIDTH)),
                    caption_on_baseline(text(t!(lang, "sf3-items-white-card")).size(TEXT_CAPTION).style(muted_text_style)),
                    text(set_label(record.white_card)).size(TEXT_BODY),
                    caption_on_baseline(
                        text(white_card_names(loaded, cart, record.white_card))
                            .size(TEXT_CAPTION)
                            .style(muted_text_style)
                            .width(Fill),
                    ),
                ]
                .spacing(10)
                // Texts only: the small ones on the big ones' baseline
                // (see `baseline_row`).
                .align_y(Alignment::Start)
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

/// Mr. Hertz (the Hertzes saved) and Noise Frags: a name and a count each.
fn key_items<'a>(lang: &LanguageIdentifier, save: &Save, cart: Option<&rom::Assets>, edit: Option<&EditState>) -> Element<'a, Action> {
    let rows = KEY_ITEMS
        .iter()
        .map(|&(n, fallback)| {
            let count = save.key_item_count(n);
            let value: Element<'a, Action> = match edit {
                Some(edit) => edit_number_field(
                    KEY_ITEM_KEY + n as u32,
                    count as u32,
                    MAX_KEY_ITEM_COUNT as u32,
                    edit,
                    Length::Fixed(NUMBER_WIDTH),
                    move |c| Action::Game(Arc::new(SetKeyItemCount(n, c as u8))),
                ),
                None => text(count.to_string()).size(TEXT_BODY).into(),
            };
            let name = cart.and_then(|c| c.key_item_name(n)).unwrap_or(fallback).to_string();
            row![text(name).size(TEXT_BODY).width(Length::Fixed(NAME_WIDTH)), value]
                .spacing(12)
                .align_y(Alignment::Center)
                .into()
        })
        .collect();
    section(
        t!(lang, "sf3-items-key-items"),
        t!(lang, "sf3-items-key-items-hint", max = MAX_KEY_ITEM_COUNT as i64),
        rows,
    )
}

fn items<'a>(lang: &LanguageIdentifier, loaded: &OpenSave, save: &Save, edit: Option<&EditState>) -> Element<'a, Action> {
    let cart = cart_of(loaded);
    column![
        sub_cards(lang, save, cart, edit),
        key_items(lang, save, cart, edit),
        opponent_noise(lang, loaded, save, cart, edit)
    ]
        .spacing(style::PANE_GAP)
        .into()
}

/// The battle camera mode: a dropdown of Normal, Side and Off while
/// editing (plus the raw value when the save holds one past them), else
/// the mode as text.
fn camera<'a>(lang: &LanguageIdentifier, save: &Save, editing: bool) -> Element<'a, Action> {
    let held = save.battle_camera();
    let mut labels = vec![t!(lang, "sf3-camera-normal"), t!(lang, "sf3-camera-side"), t!(lang, "sf3-camera-off")];
    if held >= NUM_CAMERA_MODES {
        labels.push(t!(lang, "sf3-camera-unknown", value = format!("0x{held:02X}")));
    }
    let selected = (held as usize).min(labels.len() - 1);
    let value: Element<'a, Action> = if editing {
        edit_choice(labels, selected, Length::Fixed(CHOICE_WIDTH), |i| {
            if i < NUM_CAMERA_MODES as usize {
                Action::Game(Arc::new(SetBattleCamera(i as u8)))
            } else {
                // The value out of range: as it is.
                Action::Game(Arc::new(Unchanged))
            }
        })
    } else {
        text(labels[selected].clone()).size(TEXT_BODY).into()
    };
    let rows = vec![row![text(t!(lang, "sf3-camera-mode")).size(TEXT_BODY).width(Length::Fixed(NAME_WIDTH)), value]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()];
    section(t!(lang, "sf3-camera-title"), t!(lang, "sf3-camera-hint"), rows)
}

const ARCHIVE_WIDTH: f32 = 220.0;

/// An archive's name, from the cart, else its ID.
fn archive_name(cart: Option<&rom::Assets>, id: u16) -> String {
    cart.and_then(|c| c.archive(id))
        .map(|a| a.name.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("0x{id:04X}"))
}

/// Each folder's archive: a dropdown of None and the 30
/// archives while editing (plus "Locked, no archive" when the entry holds
/// another value, as the Folder tab's tick writes), then the Noise form
/// the archive fights in and, for F2 and F3, the base HP the game wants
/// before it lets you put it on.
fn transformation_archives<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    cart: Option<&rom::Assets>,
    editing: bool,
) -> Element<'a, Action> {
    let ids: Vec<u16> = match cart.map(|c| c.archives()).filter(|a| !a.is_empty()) {
        Some(archives) => archives.iter().map(|a| a.id).collect(),
        None => (0..rom::NUM_ARCHIVES as u16).map(|k| rom::FIRST_ARCHIVE_ID + k).collect(),
    };
    let rows = (0..NUM_ARCHIVE_FOLDERS)
        .map(|folder| {
            let held = save.folder_archive(folder);
            let archive = cart.and_then(|c| c.archive(held));
            let known = held == 0 || ids.contains(&held);
            let mut labels = vec![t!(lang, "sf3-archive-none")];
            labels.extend(ids.iter().map(|&id| archive_name(cart, id)));
            let locked = t!(lang, "sf3-archive-locked", value = format!("0x{held:04X}"));
            let selected = match ids.iter().position(|&id| id == held) {
                Some(i) => i + 1,
                None if held == 0 => 0,
                None => {
                    labels.push(locked.clone());
                    labels.len() - 1
                }
            };
            let value: Element<'a, Action> = if editing {
                let ids = ids.clone();
                edit_choice(labels, selected, Length::Fixed(ARCHIVE_WIDTH), move |i| {
                    match i {
                        0 => Action::Game(Arc::new(SetFolderArchive(folder, 0))),
                        i if i <= ids.len() => Action::Game(Arc::new(SetFolderArchive(folder, ids[i - 1]))),
                        // "Locked, no archive": as it is.
                        _ => Action::Game(Arc::new(Unchanged)),
                    }
                })
            } else {
                text(labels[selected].clone()).size(TEXT_BODY).width(Length::Fixed(ARCHIVE_WIDTH)).into()
            };
            let mut notes: Vec<String> = Vec::new();
            if let Some(archive) = archive {
                notes.push(t!(lang, "sf3-archive-noise", noise = noise_label(lang, archive.noise)));
                if save.base_hp() < archive.min_base_hp() {
                    notes.push(t!(
                        lang,
                        "sf3-archive-hp",
                        needed = archive.min_base_hp() as i64,
                        hp = save.base_hp() as i64
                    ));
                }
            } else if !known {
                notes.push(t!(lang, "sf3-archive-locked-note"));
            }
            row![
                text(crate::folders::name(lang, save, folder)).size(TEXT_BODY).width(Length::Fixed(NAME_WIDTH)),
                value,
                text(notes.join(" - ")).size(TEXT_CAPTION).style(muted_text_style).width(Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
        })
        .collect();
    section(t!(lang, "sf3-archive-title"), t!(lang, "sf3-archive-hint"), rows)
}

pub fn render<'a>(lang: &LanguageIdentifier, loaded: &OpenSave, section: u8, boss: usize) -> Element<'a, Action> {
    match save_of(loaded) {
        Some(save) if section == CHEAT_FLAGS => settings(lang, save, false),
        Some(save) if section == CAMERA => camera(lang, save, false),
        Some(save) if section == TRANSFORMATION_ARCHIVE => transformation_archives(lang, save, cart_of(loaded), false),
        Some(save) if section == RECORDS => crate::boss_records::render(lang, loaded, save, cart_of(loaded), boss, None),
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
    let body = match state.misc_section {
        CHEAT_FLAGS => settings(lang, save, true),
        CAMERA => camera(lang, save, true),
        TRANSFORMATION_ARCHIVE => transformation_archives(lang, save, cart_of(loaded), true),
        // Scrolls its rows itself, keeping the times pane in view.
        RECORDS => return crate::boss_records::render(lang, loaded, save, cart_of(loaded), state.misc_boss, Some(edit)),
        _ => items(lang, loaded, save, Some(edit)),
    };
    scrollable(widgets::scroll_snap(body)).style(widgets::chunky_scrollable).width(Fill).height(Fill).into()
}

#[cfg(test)]
mod tests {
    use super::typed_set;

    #[test]
    fn set_numbers_typed_in_hex() {
        assert_eq!(typed_set("3a", 0x60), ("3A".into(), Some(0x3a)));
        assert_eq!(typed_set("0x3a", 0x60), ("3A".into(), Some(0x3a)));
        assert_eq!(typed_set("3", 0x60), ("3".into(), Some(0x03)), "one digit stays as typed");
        assert_eq!(typed_set("3A4", 0x60), ("3A".into(), Some(0x3a)), "a third digit isn't taken");
        assert_eq!(typed_set("61", 0x60), ("60".into(), Some(0x60)), "past the last set: the last");
        assert_eq!(typed_set("", 0x60), (String::new(), None));
        assert_eq!(typed_set("zz", 0x60), (String::new(), None));
    }
}
