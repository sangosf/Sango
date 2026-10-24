//! The White Cards tab: each profile's White Card set (profile +0x69),
//! its four cards drawn the way the game's profile page shows them,
//! cards 1-2 on top and 3-4 under them, with their names in the same
//! order ("Bushido3, Bushido3" over "Bushido2, Bushido1"). The sets are
//! the cart's (`subscreen_infotbl.bin` entry 8); a number past them
//! gives the empty set 0, as in game.

use iced::widget::{column, container, image, row, text, Space};
use iced::{Alignment, Element, Fill, Length};
use tango_gamesupport_common_ui::editor::loaded::OpenSave;
use tango_gamesupport_common_ui::editor::view::{edit_row_wrap, folder, placeholder, Action};
use tango_gamesupport_common_ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use tango_gamesupport_common_ui::t;
use tango_gamesupport_common_ui::widgets::{self, muted_text_style};
use tango_gamesupport_sf3_dataview::rom;
use tango_gamesupport_sf3_dataview::save::{Save, NUM_PROFILES};
use unic_langid::LanguageIdentifier;

use crate::abilities::{cart_of, save_of};
use crate::brothers::{kind_label, REAL_BROTHER};
use crate::purpose::owner_label;

/// "Brother 6" as a caption, kept on one line (the Purpose Card's).
const OWNER_WIDTH: f32 = 50.0;
/// A Standard card's picture, and the gap between the four.
const ART_WIDTH: u32 = 72;
const ART_HEIGHT: u32 = 54;
const ART_GAP: f32 = 4.0;

/// The four cards of the set a profile holds; the empty set (all 0)
/// when the number is past the cart's table.
fn set_cards(cart: &rom::Assets, set: u8) -> [u16; 4] {
    cart.white_card_set(set as usize)
        .or_else(|| cart.white_card_set(0))
        .unwrap_or_default()
}

fn is_empty(cards: &[u16; 4]) -> bool {
    cards.iter().all(|&c| c == 0)
}

fn card_name(loaded: &OpenSave, card: u16) -> String {
    loaded
        .assets
        .chip(card as usize)
        .and_then(|c| c.name())
        .unwrap_or_else(|| "???".to_string())
}

/// The names two to a line, as the art: "1, 2" then "3, 4".
fn name_lines(loaded: &OpenSave, cards: &[u16; 4]) -> [String; 2] {
    let n = |i: usize| card_name(loaded, cards[i]);
    [format!("{}, {}", n(0), n(1)), format!("{}, {}", n(2), n(3))]
}

/// A card's picture at a whole number of screen pixels per picture
/// pixel, its description on hover; without one, the same space.
fn card_art<'a>(loaded: &'a OpenSave, card: u16) -> Element<'a, Action> {
    let width = widgets::whole_pixel_size(ART_WIDTH, ART_WIDTH as f32);
    let picture = (card != 0)
        .then(|| loaded.chip_images.get(card as usize).cloned().flatten())
        .flatten();
    let Some((w, h, handle)) = picture else {
        return Space::new()
            .width(Length::Fixed(width))
            .height(Length::Fixed(width * ART_HEIGHT as f32 / ART_WIDTH as f32))
            .into();
    };
    let width = widgets::whole_pixel_size(w, w as f32);
    let art = image(handle)
        .width(Length::Fixed(width))
        .height(Length::Fixed(width * h as f32 / w as f32))
        .filter_method(image::FilterMethod::Nearest);
    let description = loaded.assets.chip(card as usize).and_then(|c| c.description());
    folder::chip_popover(art.into(), None, description, None)
}

/// The set's four pictures, two over two.
fn art_grid<'a>(loaded: &'a OpenSave, cards: [u16; 4]) -> Element<'a, Action> {
    column![
        row![card_art(loaded, cards[0]), card_art(loaded, cards[1])].spacing(ART_GAP),
        row![card_art(loaded, cards[2]), card_art(loaded, cards[3])].spacing(ART_GAP),
    ]
    .spacing(ART_GAP)
    .into()
}

fn caption<'a>(label: String) -> Element<'a, Action> {
    text(label).size(TEXT_CAPTION).style(muted_text_style).into()
}

/// The set number as the game's tables give it, "Set 0x3A".
fn set_label(lang: &LanguageIdentifier, set: u8) -> String {
    t!(lang, "white-cards-set", set = format!("0x{set:02X}"))
}

/// One profile's row: its owner, then the set's art and names. A slot
/// with no real Brother says what it holds instead.
fn profile_row<'a>(
    lang: &LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &Save,
    cart: &rom::Assets,
    profile: usize,
) -> Element<'a, Action> {
    let owner = text(owner_label(lang, profile))
        .size(TEXT_CAPTION)
        .style(muted_text_style)
        .wrapping(text::Wrapping::None)
        .width(Length::Fixed(OWNER_WIDTH));
    let body: Element<'a, Action> = if profile != 0 && save.brother_kind(profile) != REAL_BROTHER {
        text(format!("— {}", kind_label(lang, save.brother_kind(profile))))
            .size(TEXT_BODY)
            .style(muted_text_style)
            .width(Fill)
            .into()
    } else {
        let set = save.profile_white_card(profile);
        let cards = set_cards(cart, set);
        let names: Element<'a, Action> = if is_empty(&cards) {
            text(t!(lang, "white-cards-none")).size(TEXT_BODY).style(muted_text_style).into()
        } else {
            let [top, bottom] = name_lines(loaded, &cards);
            column![text(top).size(TEXT_BODY), text(bottom).size(TEXT_BODY)].spacing(2).into()
        };
        row![
            art_grid(loaded, cards),
            column![caption(set_label(lang, set)), names].spacing(4).width(Fill)
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
    };
    let inner = row![owner, body].spacing(8).align_y(Alignment::Center).padding([6, 12]);
    edit_row_wrap(container(inner).into(), None, profile, None)
}

pub fn render<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave) -> Element<'a, Action> {
    let (Some(save), Some(cart)) = (save_of(loaded), cart_of(loaded)) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let header = container(text(t!(lang, "save-tab-white-cards")).size(TEXT_BODY))
        .width(Fill)
        .padding(style::HEADER_PADDING);
    let mut list = column![].spacing(1);
    for profile in 0..NUM_PROFILES {
        list = list.push(profile_row(lang, loaded, save, cart, profile));
    }
    // As tall as its rows, in the scrolling tab body (see the Purpose Card).
    container(column![header, list])
        .width(Fill)
        .height(Length::Shrink)
        .style(widgets::pane)
        .into()
}

/// The tab as text: a profile a line, "Player: Bushido3, Bushido3,
/// Bushido2, Bushido1".
pub fn as_text(lang: &LanguageIdentifier, loaded: &OpenSave) -> Option<String> {
    let (save, cart) = (save_of(loaded)?, cart_of(loaded)?);
    let mut out = String::new();
    for profile in 0..NUM_PROFILES {
        if profile != 0 && save.brother_kind(profile) != REAL_BROTHER {
            continue;
        }
        let cards = set_cards(cart, save.profile_white_card(profile));
        let set = if is_empty(&cards) {
            t!(lang, "white-cards-none")
        } else {
            let [top, bottom] = name_lines(loaded, &cards);
            format!("{top}, {bottom}")
        };
        out.push_str(&format!("{}: {set}\n", owner_label(lang, profile)));
    }
    Some(out)
}
