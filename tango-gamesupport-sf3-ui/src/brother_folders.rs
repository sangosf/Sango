//! The Brother Folders tab's Simple mode: the six Brothers one after the
//! other, each with a Mega slot and a Giga slot, the only cards a Brother
//! card takes from a folder that matter. They are the first two slots of
//! the Brother's folder when they're set here, listed in two columns
//! (Brothers 1-3 and 4-6) while the window is at least 16:10 and, in the
//! editor, the cards fit. Shown is the first Mega and Giga wherever they
//! sit; a change touches only those ([`SetBrotherClassCards`]), and any
//! others stay, with a warning. Both modes show Gigas from both editions
//! and enable each exclusive Giga only for a Brother of its edition.

use std::ops::Range;
use std::sync::Arc;

use iced::widget::{column, container, mouse_area, responsive, row, text};
use iced::{Alignment, Element, Fill, Length};
use tango_gamesupport_common_ui::dataview::rom::ChipClass;
use tango_gamesupport_common_ui::editor::loaded::OpenSave;
use tango_gamesupport_common_ui::editor::view::{
    baseline_row, caption_on_baseline, clear_all_button, edit_row_wrap, editor_pane, editor_panes, folder, limit_caption, placeholder, remove_button_right,
    Action, State,
};
use tango_gamesupport_common_ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use tango_gamesupport_common_ui::t;
use tango_gamesupport_common_ui::widgets::{self, muted_text_style};
use tango_gamesupport_sf3_dataview::edit::{
    brother_can_hold, brother_class_card, brother_extra_class_cards, brother_opposing_gigas, BrotherClassCards,
    SetBrotherClassCards,
};
use tango_gamesupport_sf3_dataview::save::{Save, Version, FIRST_BROTHER_FOLDER, NUM_BROTHER_FOLDERS};
use unic_langid::LanguageIdentifier;

use crate::abilities::{cart_of, save_of};
use crate::brothers::version_label;
use crate::purpose::owner_label;

const CLASSES: [ChipClass; 2] = [ChipClass::Mega, ChipClass::Giga];
/// The first Brother of the wide layout's second column.
const SECOND_COLUMN: usize = 3;
/// An editor slot's width besides its icon, name and element: the stripe,
/// the padding, the gaps between cells, the attack and the remove button.
const SLOT_CHROME: f32 = 6.0 + 2.0 * 12.0 + 4.0 * 8.0 + 46.0 + 29.0;
/// The pane's scrollbar.
const SCROLLBAR_WIDTH: f32 = 12.0;
/// The share of the text size an average ASCII card name letter takes.
const LETTER_WIDTH: f32 = 0.6;

pub(crate) fn class_card(loaded: &OpenSave, save: &Save, brother: usize, class: ChipClass) -> Option<u16> {
    brother_class_card(save, loaded.assets.as_ref(), brother, class)
}

/// The edit that sets a class's card for `brothers`, or removes it.
fn set_cards(brothers: impl IntoIterator<Item = usize>, class: ChipClass, card: Option<u16>) -> Action {
    let changes = brothers.into_iter().map(|brother| BrotherClassCards {
        brother,
        mega: (class == ChipClass::Mega).then_some(card),
        giga: (class == ChipClass::Giga).then_some(card),
    });
    Action::Game(Arc::new(SetBrotherClassCards(changes.collect())))
}

/// The warning about the Brother's folder, if it needs one: Megas or
/// Gigas past the ones shown, and Gigas of the version the Brother
/// doesn't play, in one sentence that ends with the Advanced Mode hint.
fn extra_cards_warning(lang: &LanguageIdentifier, loaded: &OpenSave, save: &Save, brother: usize) -> Option<String> {
    let assets = loaded.assets.as_ref();
    let extra = |class| brother_extra_class_cards(save, assets, brother, class) as i64;
    let (mega, giga) = (extra(ChipClass::Mega), extra(ChipClass::Giga));
    let opposing = brother_opposing_gigas(save, assets, brother) as i64;
    let mut parts = vec![];
    match (mega, giga) {
        (0, 0) => {}
        (1, 0) => parts.push(t!(lang, "sf3-brother-folders-one-mega")),
        (0, 1) => parts.push(t!(lang, "sf3-brother-folders-one-giga")),
        (mega, 0) => parts.push(t!(lang, "sf3-brother-folders-more-mega", mega = mega)),
        (0, giga) => parts.push(t!(lang, "sf3-brother-folders-more-giga", giga = giga)),
        (mega, giga) => parts.push(t!(lang, "sf3-brother-folders-more-both", mega = mega, giga = giga)),
    }
    if opposing > 0 {
        parts.push(t!(lang, "sf3-brother-folders-opposing-giga"));
    }
    if parts.is_empty() {
        return None;
    }
    parts.push(if mega + giga + opposing == 1 {
        t!(lang, "sf3-brother-folders-advanced-hint-one")
    } else {
        t!(lang, "sf3-brother-folders-advanced-hint-more")
    });
    let sentence = parts.join(", ");
    let mut letters = sentence.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect())
}

/// A Brother's name over their slots, and the warning if there's more in
/// their folder than the slots show.
fn brother_label<'a>(
    lang: &LanguageIdentifier,
    loaded: &OpenSave,
    save: &Save,
    brother: usize,
) -> Element<'a, Action> {
    let mut label = row![text(owner_label(lang, brother + 1))
        .size(TEXT_CAPTION)
        .style(muted_text_style)]
    .spacing(8)
    .align_y(Alignment::Center);
    if let Some(warning) = extra_cards_warning(lang, loaded, save, brother) {
        let icon = lucide_icons::Icon::TriangleAlert
            .widget()
            .size(TEXT_CAPTION)
            .style(|theme: &iced::Theme| text::Style { color: Some(theme.palette().danger) });
        label = label
            .push(row![icon, limit_caption(warning, true)].spacing(4).align_y(Alignment::Center).width(Fill));
    }
    container(label).padding([4, 12]).into()
}

/// The Brothers as `brother_column` lays out a run of them, in two
/// columns or one.
fn brother_columns<'a>(two: bool, brother_column: impl Fn(Range<usize>) -> Element<'a, Action>) -> Element<'a, Action> {
    if two {
        row![
            brother_column(0..SECOND_COLUMN),
            brother_column(SECOND_COLUMN..NUM_BROTHER_FOLDERS)
        ]
        .spacing(widgets::row_gap())
        .into()
    } else {
        brother_column(0..NUM_BROTHER_FOLDERS)
    }
}

pub fn render<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave) -> Element<'a, Action> {
    let Some(save) = save_of(loaded) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let list = brother_columns(widgets::window_is_wide(), |brothers| {
        let mut list = column![].spacing(widgets::row_gap()).width(Fill);
        let mut row_idx = 0;
        for brother in brothers {
            list = list.push(brother_label(lang, loaded, save, brother));
            for class in CLASSES {
                let card = class_card(loaded, save, brother, class).map(|c| c as usize);
                let shown = folder::GroupedChip::default();
                list = list.push(folder::chip_row(
                    lang,
                    loaded,
                    card,
                    &shown,
                    false,
                    row_idx,
                    vec![],
                    None,
                ));
                row_idx += 1;
            }
        }
        // Its slots' stripes make it Fill as they go in, which would leave
        // the columns' row with no height to share in a scrolling pane.
        widgets::hover_gaps(list.height(Length::Shrink))
    });
    container(list).width(Fill).style(widgets::pane).into()
}

/// One editor slot: the card with its remove button, or "—", under the
/// class's stripe. Like its library row, a card gives itself to the
/// first Brother without one of its class who can hold it when clicked,
/// to every such Brother when right-clicked.
fn slot_row<'a>(
    loaded: &'a OpenSave,
    save: &Save,
    brother: usize,
    class: ChipClass,
    card: Option<u16>,
    row_idx: usize,
) -> Element<'a, Action> {
    let accent = folder::class_accent(Some(class));
    let id = card.map(|c| c as usize);
    let mut inner = row![folder::chip_icon(loaded, id)].spacing(8).align_y(Alignment::Center);
    match id {
        Some(id) => {
            let name = loaded.assets.chip(id).and_then(|c| c.name()).unwrap_or_else(|| "???".to_string());
            let [element, atk] = folder::chip_stat_cells(loaded, None, id);
            inner = inner
                .push(text(name).size(TEXT_BODY).width(Fill))
                .push(element)
                .push(atk)
                // Right-clicked, the ✕ takes this card from every Brother
                // holding it as its card of the class.
                .push(remove_button_right(
                    set_cards([brother], class, None),
                    Some(set_cards(
                        (0..NUM_BROTHER_FOLDERS).filter(|&b| class_card(loaded, save, b, class) == card),
                        class,
                        None,
                    )),
                ));
        }
        None => inner = inner.push(text("—").size(TEXT_BODY).style(muted_text_style).width(Fill)),
    }
    let tipped = folder::with_chip_tooltip(loaded, id, accent, inner.padding([3, 12]).into());
    let row = edit_row_wrap(tipped, accent, row_idx, None);
    let Some(id) = id else {
        return row;
    };
    let assets = loaded.assets.as_ref();
    let open: Vec<usize> = without_card(loaded, save, class)
        .into_iter()
        .filter(|&b| brother_can_hold(save, assets, b, id))
        .collect();
    match open.first() {
        Some(&first) => mouse_area(row)
            .on_press(set_cards([first], class, card))
            .on_right_press(set_cards(open.iter().copied(), class, card))
            .interaction(iced::mouse::Interaction::Pointer)
            .into(),
        None => row,
    }
}

/// The Brothers without a card of `class`.
fn without_card(loaded: &OpenSave, save: &Save, class: ChipClass) -> Vec<usize> {
    (0..NUM_BROTHER_FOLDERS)
        .filter(|&b| class_card(loaded, save, b, class).is_none())
        .collect()
}

/// The list pane's width that fits two columns of editor slots, each
/// with room for the longest Mega or Giga name beside its element icons.
fn two_column_width(loaded: &OpenSave) -> f32 {
    let assets = loaded.assets.as_ref();
    // Folder cards only: not the server and Galaxy Advance cards from 0x500.
    let name_width = (0..assets.num_chips().min(0x500))
        .filter_map(|id| assets.chip(id))
        .filter(|c| CLASSES.contains(&c.class()))
        .filter_map(|c| c.name())
        .map(|name| {
            name.chars()
                .map(|c| if c.is_ascii() { LETTER_WIDTH } else { 1.0 })
                .sum::<f32>()
                * TEXT_BODY
        })
        .fold(0.0, f32::max);
    let icon = folder::chip_icon_box(loaded).0.max(28.0);
    let slot = SLOT_CHROME + icon + name_width + folder::element_cell_width(loaded);
    2.0 * slot + 1.0 + SCROLLBAR_WIDTH
}

/// The left pane: the Brothers' slots, under the class counts.
fn brothers_pane<'a>(
    lang: &'a LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &'a Save,
    two_columns: bool,
) -> Element<'a, Action> {
    let brothers = 0..NUM_BROTHER_FOLDERS;
    let list = brother_columns(two_columns, |brothers| {
        let mut list = column![].spacing(widgets::row_gap()).width(Fill);
        let mut row_idx = 0;
        for brother in brothers {
            list = list.push(brother_label(lang, loaded, save, brother));
            for class in CLASSES {
                list = list.push(slot_row(
                    loaded,
                    save,
                    brother,
                    class,
                    class_card(loaded, save, brother, class),
                    row_idx,
                ));
                row_idx += 1;
            }
        }
        // Its slots' stripes make it Fill as they go in, which would leave
        // the columns' row with no height to share in a scrolling pane.
        widgets::hover_gaps(list.height(Length::Shrink))
    });
    let count = |class: ChipClass| brothers.len() - without_card(loaded, save, class).len();
    let clear_all = clear_all_button(
        lang,
        Action::Game(Arc::new(SetBrotherClassCards(
            brothers
                .clone()
                .map(|brother| BrotherClassCards { brother, mega: Some(None), giga: Some(None) })
                .collect(),
        ))),
    );
    let tally = |class: ChipClass| limit_caption(format!("{} / {}", count(class), brothers.len()), false);
    // The tip takes the spare width, its text wrapping there; under
    // TIP_MIN_WIDTH of it, it moves to a line of its own.
    const TIP_MIN_WIDTH: f32 = 140.0;
    let header = container(
        tango_gamesupport_common_ui::editor::view::wrap_bar()
            .push(baseline_row([
                text(t!(lang, "sf3-brother-folders-mega")).size(TEXT_BODY).into(),
                caption_on_baseline(tally(ChipClass::Mega)),
            ]))
            .push(baseline_row([
                text(t!(lang, "sf3-brother-folders-giga")).size(TEXT_BODY).into(),
                caption_on_baseline(tally(ChipClass::Giga)),
            ]))
            .push_stretch(
                text(t!(lang, "sf3-brother-folders-fill-tip"))
                    .size(TEXT_CAPTION)
                    .style(muted_text_style)
                    .width(Fill)
                    .align_x(iced::alignment::Horizontal::Right),
                TIP_MIN_WIDTH,
            )
            .push_end(clear_all),
    )
    .width(Fill)
    .padding(style::HEADER_PADDING);
    editor_pane(header, list)
}

/// The editor: the Brothers' slots (left) beside the Mega and Giga cards
/// (right), the left pane down to one column before a card's element
/// icons reach its name. A card row gives the card to the first Brother
/// without one of its class; right-clicked, to every such Brother.
pub fn render_edit<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, state: &'a State) -> Element<'a, Action> {
    let Some(save) = save_of(loaded) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let needed = two_column_width(loaded);
    let brothers = responsive(move |size| {
        brothers_pane(lang, loaded, save, widgets::window_is_wide() && size.width >= needed)
    });

    // ----- Right pane: the Mega and Giga cards -----
    let (no_mega, no_giga) = (
        without_card(loaded, save, ChipClass::Mega),
        without_card(loaded, save, ChipClass::Giga),
    );
    let assets = loaded.assets.as_ref();
    let cart = cart_of(loaded);
    let visible = |id| match cart {
        Some(cart) => {
            cart.card_is_legal_for(id, Version::BlackAce.byte()) || cart.card_is_legal_for(id, Version::RedJoker.byte())
        }
        None => assets.chip_is_legal(id),
    };
    let library = folder::library_pane(lang, loaded, state, visible, |id, name, shown| {
        let class = loaded.assets.chip(id)?.class();
        let without = match class {
            ChipClass::Mega => &no_mega,
            ChipClass::Giga => &no_giga,
            _ => return None,
        };
        let never = tango_gamesupport_sf3_dataview::rom::NEVER_OBTAINABLE_CARDS.contains(&id);
        let can_hold = |brother| !never && brother_can_hold(save, assets, brother, id);
        let open: Vec<usize> = without.iter().copied().filter(|&b| can_hold(b)).collect();
        let card = Some(id as u16);
        // Every Brother holding one already is a full list, not dimmed.
        let mut full = false;
        let issue = open.is_empty().then(|| {
            if never {
                return t!(lang, "sf3-card-never-obtainable");
            }
            match cart.and_then(|cart| cart.exclusive_giga_version(id)) {
                Some(version) if !(0..NUM_BROTHER_FOLDERS).any(can_hold) => required_brother(lang, version),
                Some(version) if !without.is_empty() => {
                    t!(lang, "sf3-brother-folders-cannot-add-version", version = version_label(lang, version))
                }
                _ => {
                    full = true;
                    t!(lang, "sf3-brother-folders-cannot-add-full")
                }
            }
        });
        let on_press = open.first().map(|&b| set_cards([b], class, card));
        let on_right = (!open.is_empty()).then(|| set_cards(open.iter().copied(), class, card));
        Some(folder::library_row(loaded, None, id, name, shown, issue, on_press, on_right, !full))
    });
    editor_panes(brothers.into(), library)
}

fn required_brother(lang: &LanguageIdentifier, version: Version) -> String {
    t!(lang, "sf3-brother-folders-version-required", version = version_label(lang, version))
}

pub fn render_advanced_edit<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, state: &'a State) -> Element<'a, Action> {
    let save = save_of(loaded);
    let cart = cart_of(loaded);
    folder::render_folder_edit(lang, loaded, state, |folder_idx, id| {
        if tango_gamesupport_sf3_dataview::rom::NEVER_OBTAINABLE_CARDS.contains(&id) {
            return Some(t!(lang, "sf3-card-never-obtainable"));
        }
        let brother = folder_idx.checked_sub(FIRST_BROTHER_FOLDER).filter(|&b| b < NUM_BROTHER_FOLDERS)?;
        let version = cart?.exclusive_giga_version(id)?;
        (!brother_can_hold(save?, loaded.assets.as_ref(), brother, id)).then(|| required_brother(lang, version))
    })
}

/// The tab as text: a Brother a line, "Brother 1: Mega, Giga".
pub fn as_text(lang: &LanguageIdentifier, loaded: &OpenSave) -> Option<String> {
    let save = save_of(loaded)?;
    let name = |brother: usize, class: ChipClass| {
        class_card(loaded, save, brother, class)
            .and_then(|c| loaded.assets.chip(c as usize))
            .and_then(|c| c.name())
            .unwrap_or_else(|| "---".to_string())
    };
    let mut out = String::new();
    for brother in 0..NUM_BROTHER_FOLDERS {
        let [mega, giga] = CLASSES.map(|class| name(brother, class));
        out.push_str(&format!("{}: {mega}, {giga}\n", owner_label(lang, brother + 1)));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_brother_reason_names_the_required_edition() {
        let lang = "en-US".parse().unwrap();
        assert_eq!(required_brother(&lang, Version::RedJoker), "Cannot add: a Red Joker brother is required");
        assert_eq!(required_brother(&lang, Version::BlackAce), "Cannot add: a Black Ace brother is required");
    }
}
