//! The Brother Folders tab's Simple mode: the six Brothers one after the
//! other, each with a Mega slot and a Giga slot, the only cards a Brother
//! card takes from a folder that matter. They are the first two slots of
//! the Brother's folder; shown here is the first Mega and Giga wherever
//! they sit, and a change clears the folder's other ones
//! ([`SetBrotherClassCards`]). Advanced mode is the shared folder view.

use std::sync::Arc;

use iced::widget::{column, container, row, text, Space};
use iced::{Alignment, Element, Fill};
use tango_gamesupport_common_ui::dataview::rom::ChipClass;
use tango_gamesupport_common_ui::editor::loaded::OpenSave;
use tango_gamesupport_common_ui::editor::view::{
    clear_all_button, edit_row_wrap, editor_pane, editor_panes, folder, placeholder, remove_button, Action, State,
};
use tango_gamesupport_common_ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use tango_gamesupport_common_ui::t;
use tango_gamesupport_common_ui::widgets::{self, muted_text_style};
use tango_gamesupport_sf3_dataview::edit::{brother_class_card, BrotherClassCards, SetBrotherClassCards};
use tango_gamesupport_sf3_dataview::save::{Save, NUM_BROTHER_FOLDERS};
use unic_langid::LanguageIdentifier;

use crate::abilities::save_of;
use crate::purpose::owner_label;

const CLASSES: [ChipClass; 2] = [ChipClass::Mega, ChipClass::Giga];

fn class_card(loaded: &OpenSave, save: &Save, brother: usize, class: ChipClass) -> Option<u16> {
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

/// A Brother's name over their slots.
fn brother_label<'a>(lang: &LanguageIdentifier, brother: usize) -> Element<'a, Action> {
    container(
        text(owner_label(lang, brother + 1))
            .size(TEXT_CAPTION)
            .style(muted_text_style),
    )
    .padding([4, 12])
    .into()
}

pub fn render<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave) -> Element<'a, Action> {
    let Some(save) = save_of(loaded) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let mut list = column![].spacing(1);
    let mut row_idx = 0;
    for brother in 0..NUM_BROTHER_FOLDERS {
        list = list.push(brother_label(lang, brother));
        for class in CLASSES {
            let card = class_card(loaded, save, brother, class).map(|c| c as usize);
            let shown = folder::GroupedChip::default();
            list = list.push(folder::chip_row(lang, loaded, card, None, &shown, false, false, row_idx, vec![]));
            row_idx += 1;
        }
    }
    container(list).width(Fill).style(widgets::pane).into()
}

/// One editor slot: the card with its remove button, or "—", under the
/// class's stripe.
fn slot_row<'a>(
    loaded: &'a OpenSave,
    brother: usize,
    class: ChipClass,
    card: Option<u16>,
    row_idx: usize,
) -> Element<'a, Action> {
    let accent = folder::class_accent(Some(class), false);
    let id = card.map(|c| c as usize);
    let mut inner = row![folder::chip_icon(loaded, id)].spacing(8).align_y(Alignment::Center);
    match id {
        Some(id) => {
            let name = loaded.assets.chip(id).and_then(|c| c.name()).unwrap_or_else(|| "???".to_string());
            let [element, atk, _] = folder::chip_stat_cells(loaded, id, false);
            inner = inner
                .push(text(name).size(TEXT_BODY).width(Fill))
                .push(element)
                .push(atk)
                .push(remove_button(set_cards([brother], class, None)));
        }
        None => inner = inner.push(text("—").size(TEXT_BODY).style(muted_text_style).width(Fill)),
    }
    let tipped = folder::with_chip_tooltip(loaded, id, accent, inner.padding([3, 12]).into());
    edit_row_wrap(tipped, accent, row_idx, None)
}

/// The editor: the Brothers' slots (left) beside the Mega and Giga cards
/// (right). A card row gives the card to the first Brother without one of
/// its class; right-clicked, to every such Brother.
pub fn render_edit<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, state: &'a State) -> Element<'a, Action> {
    let Some(save) = save_of(loaded) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let brothers = 0..NUM_BROTHER_FOLDERS;
    let without = |class: ChipClass| -> Vec<usize> {
        brothers.clone().filter(|&b| class_card(loaded, save, b, class).is_none()).collect()
    };

    // ----- Left pane: the Brothers -----
    let mut list = column![].spacing(1);
    let mut row_idx = 0;
    for brother in brothers.clone() {
        list = list.push(brother_label(lang, brother));
        for class in CLASSES {
            list = list.push(slot_row(loaded, brother, class, class_card(loaded, save, brother, class), row_idx));
            row_idx += 1;
        }
    }
    let count = |class: ChipClass| brothers.len() - without(class).len();
    let clear_all = clear_all_button(
        lang,
        Action::Game(Arc::new(SetBrotherClassCards(
            brothers
                .clone()
                .map(|brother| BrotherClassCards { brother, mega: Some(None), giga: Some(None) })
                .collect(),
        ))),
    );
    let limit = brothers.len() as i64;
    let header = container(
        row![
            text(t!(lang, "folder-edit-mega", used = count(ChipClass::Mega) as i64, limit = limit)).size(TEXT_BODY),
            text(t!(lang, "folder-edit-giga", used = count(ChipClass::Giga) as i64, limit = limit)).size(TEXT_BODY),
            Space::new().width(Fill),
            clear_all,
            text(t!(lang, "sf3-brother-folders-fill-tip"))
                .size(TEXT_CAPTION)
                .style(muted_text_style),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .width(Fill)
    .padding(style::HEADER_PADDING);

    // ----- Right pane: the Mega and Giga cards -----
    let (no_mega, no_giga) = (without(ChipClass::Mega), without(ChipClass::Giga));
    let library = folder::library_pane(lang, loaded, state, move |id, name, code, shown| {
        let class = loaded.assets.chip(id)?.class();
        let open = match class {
            ChipClass::Mega => &no_mega,
            ChipClass::Giga => &no_giga,
            _ => return None,
        };
        let card = Some(id as u16);
        let issue = open
            .is_empty()
            .then(|| t!(lang, "sf3-brother-folders-cannot-add-full"));
        let on_press = open.first().map(|&b| set_cards([b], class, card));
        let on_right = (!open.is_empty()).then(|| set_cards(open.iter().copied(), class, card));
        Some(folder::library_row(loaded, id, name, code, shown, false, issue, on_press, on_right))
    });
    editor_panes(editor_pane(header, list), library)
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
