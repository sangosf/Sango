//! The White Cards tab: each profile's White Card set (profile +0x69),
//! its four cards drawn the way the game's profile page shows them,
//! cards 1-2 on top and 3-4 under them, with their names in the same
//! order ("Bushido3, Bushido3" over "Bushido2, Bushido1"). The sets are
//! the cart's (`subscreen_infotbl.bin` entry 8); a number past them
//! gives the empty set 0, as in game. The editor is the Purpose Card's
//! two panes, used like the Folder editor's: the profiles on the left,
//! the sets on the right; a set row gives the set to the first profile
//! without one.

use std::sync::Arc;

use iced::widget::{button, column, container, image, mouse_area, row, stack, text, Space};
use iced::{Alignment, ContentFit, Element, Fill, Length};
use sango_gamesupport_common_ui::editor::loaded::OpenSave;
use sango_gamesupport_common_ui::editor::view::{
    clear_all_button, edit_row_wrap, editor_pane, editor_panes, folder, placeholder, remove_button_right,
    sorted_library_header, Action, State, WhiteCardSort,
};
use sango_gamesupport_common_ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use sango_gamesupport_common_ui::t;
use sango_gamesupport_common_ui::widgets::{self, muted_text_style};
use sango_gamesupport_sf3_dataview::edit::SetWhiteCards;
use sango_gamesupport_sf3_dataview::rom;
use sango_gamesupport_sf3_dataview::save::{Save, NUM_PROFILES};
use unic_langid::LanguageIdentifier;

use crate::abilities::{cart_of, save_of};
use crate::brothers::{kind_label, OPPONENT_NOISE, REAL_BROTHER, SERVER};
use crate::purpose::owner_label;

/// "Brother 6" as a caption, kept on one line (the Purpose Card's).
const OWNER_WIDTH: f32 = 50.0;
/// A library row's set number, "0x3A".
const NUMBER_WIDTH: f32 = 34.0;

/// The four cards of the set a profile holds; the empty set (all 0)
/// when the number is past the cart's table.
pub(crate) fn set_cards(cart: &rom::Assets, set: u8) -> [u16; 4] {
    cart.white_card_set(set as usize)
        .or_else(|| cart.white_card_set(0))
        .unwrap_or_default()
}

pub(crate) fn is_empty(cards: &[u16; 4]) -> bool {
    cards.iter().all(|&c| c == 0)
}

/// The cards a Brother card's Roulette uses in place of the empty set
/// 0x00 (and every number past the table, which reads as set 0): Sword,
/// Cannon, AirSpread1, Recover30. The battle code (RJ US ov008
/// `func_ov008_02130c30`) puts the card at the same place in this table
/// into each slot whose card is 0; the table (RJ US 0x0217D3CC) holds the
/// same four cards in all four versions. Mega Man's own folder has no
/// such table: his set 0x00 gives no White Cards.
pub(crate) const BROTHER_FALLBACK_CARDS: [u16; 4] = [0x013, 0x001, 0x005, 0x07f];

/// The cards profile `profile`'s set `set` gives in game, and whether
/// they are the Roulette's fallback ([`BROTHER_FALLBACK_CARDS`]): a
/// Brother's empty set gives the fallback cards, Mega Man's gives none.
pub(crate) fn profile_cards(cart: &rom::Assets, profile: usize, set: u8) -> ([u16; 4], bool) {
    let cards = set_cards(cart, set);
    if profile != 0 && is_empty(&cards) {
        (BROTHER_FALLBACK_CARDS, true)
    } else {
        (cards, false)
    }
}

fn card_name(loaded: &OpenSave, card: u16) -> String {
    loaded
        .assets
        .chip(card as usize)
        .and_then(|c| c.name())
        .unwrap_or_else(|| "???".to_string())
}

/// The names two to a line, as the art: "1, 2" then "3, 4".
pub(crate) fn name_lines(loaded: &OpenSave, cards: &[u16; 4]) -> [String; 2] {
    let n = |i: usize| card_name(loaded, cards[i]);
    [format!("{}, {}", n(0), n(1)), format!("{}, {}", n(2), n(3))]
}

/// A card's hover area over the set picture: its picture and description
/// on hover, as the Folder tab's rows; the picture itself is drawn by [`art_grid`].
fn card_hover<'a>(loaded: &'a OpenSave, card: u16, width: f32, height: f32) -> Element<'a, Action> {
    let cell: Element<'a, Action> = Space::new()
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .into();
    if card == 0 || folder::chip_icon_handle(loaded, card as usize).is_none() {
        return cell;
    }
    // The battle cards' flyout: the card's picture, its description and
    // its class colour.
    let chip = loaded.assets.chip(card as usize);
    let description = folder::card_description(chip.as_ref().and_then(|c| c.description()), card as usize);
    let picture = loaded.chip_images.get(card as usize).cloned().flatten();
    folder::chip_popover(cell, picture, description, folder::chip_tint(chip.as_deref()))
}

/// The gap between a set's four pictures, across and down, in screen
/// pixels: the Overview's Folder strip's gap (3 up to 125%, 4 at
/// 150%-175%, 5 from 200%).
fn art_gap_px() -> u32 {
    (folder::strip_gap() * widgets::pixel_scale()).round() as u32
}

/// The four pictures and their gaps composed into one image at screen
/// resolution, keyed by the open save's art (its bake), the cards,
/// the cell size and the gap.
type GridKey = (usize, [u16; 4], u32, u32, u32);

thread_local! {
    static GRIDS: std::cell::RefCell<std::collections::HashMap<GridKey, image::Handle>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// `src` (RGBA, `sw` x `sh`) drawn nearest-neighbour into the `cw` x `ch`
/// cell at (`x0`, `y0`) of `out` (`ow` wide), fitted and centred.
fn blit(out: &mut [u8], ow: u32, x0: u32, y0: u32, cw: u32, ch: u32, src: &[u8], sw: u32, sh: u32) {
    if sw == 0 || sh == 0 {
        return;
    }
    let fit = (cw as f32 / sw as f32).min(ch as f32 / sh as f32);
    let (dw, dh) = (
        ((sw as f32 * fit).round() as u32).clamp(1, cw),
        ((sh as f32 * fit).round() as u32).clamp(1, ch),
    );
    let (ox, oy) = (x0 + (cw - dw) / 2, y0 + (ch - dh) / 2);
    for y in 0..dh {
        let sy = (y * sh / dh).min(sh - 1);
        for x in 0..dw {
            let sx = (x * sw / dw).min(sw - 1);
            let s = ((sy * sw + sx) * 4) as usize;
            let d = (((oy + y) * ow + ox + x) * 4) as usize;
            out[d..d + 4].copy_from_slice(&src[s..s + 4]);
        }
    }
}

/// The set's four pictures, two over two, [`art_gap_px`] apart. They are
/// drawn as one image at screen resolution, so every gap is the same
/// number of screen pixels wherever the row lands on the pixel grid
/// (four separate pictures at fractional positions round their edges
/// differently, giving 1 px gaps beside 2 px ones). The cards'
/// descriptions show on hover over each picture, each hover area taking
/// its half of the gaps beside it.
pub(crate) fn art_grid<'a>(loaded: &'a OpenSave, cards: [u16; 4]) -> Element<'a, Action> {
    art_grid_spaced(loaded, cards, art_gap_px(), true)
}

/// [`art_grid`] `gap` screen pixels apart; with `hover_gaps`, each card's
/// hover area takes its half of the gaps beside it, so the flyout goes
/// straight from one card to the next (the Overview's Folder strip's
/// gaps and hover areas).
pub(crate) fn art_grid_spaced<'a>(loaded: &'a OpenSave, cards: [u16; 4], gap: u32, hover_gaps: bool) -> Element<'a, Action> {
    let scale = widgets::pixel_scale();
    let (width, height) = folder::chip_icon_box(loaded);
    let (cw, ch) = (
        (width * scale).round().max(1.0) as u32,
        (height * scale).round().max(1.0) as u32,
    );
    let (ow, oh) = (cw * 2 + gap, ch * 2 + gap);
    let handle = GRIDS.with(|grids| {
        grids
            .borrow_mut()
            .entry((loaded.art_id, cards, cw, ch, gap))
            .or_insert_with(|| {
                let mut out = vec![0u8; (ow * oh * 4) as usize];
                for (i, &card) in cards.iter().enumerate() {
                    let Some(image::Handle::Rgba { width: sw, height: sh, pixels, .. }) = (card != 0)
                        .then(|| folder::chip_icon_handle(loaded, card as usize))
                        .flatten()
                    else {
                        continue;
                    };
                    let (x0, y0) = ((i as u32 % 2) * (cw + gap), (i as u32 / 2) * (ch + gap));
                    blit(&mut out, ow, x0, y0, cw, ch, &pixels, sw, sh);
                }
                image::Handle::from_rgba(ow, oh, out)
            })
            .clone()
    });
    let (cell_w, cell_h, gap_l) = (cw as f32 / scale, ch as f32 / scale, gap as f32 / scale);
    let picture = image(handle)
        .width(Length::Fixed(ow as f32 / scale))
        .height(Length::Fixed(oh as f32 / scale))
        .filter_method(image::FilterMethod::Nearest)
        .content_fit(ContentFit::Fill);
    let hover: Element<'a, Action> = if hover_gaps {
        // Each cell grown by its half of the gaps (the first half of a gap
        // to the card before it, the rest to the card after).
        let before = (gap / 2) as f32 / scale;
        let after = (gap - gap / 2) as f32 / scale;
        let cell = |i: usize| {
            let (w, h) = (
                cell_w + if i % 2 == 0 { before } else { after },
                cell_h + if i < 2 { before } else { after },
            );
            card_hover(loaded, cards[i], w, h)
        };
        column![row![cell(0), cell(1)], row![cell(2), cell(3)]].into()
    } else {
        column![
            row![card_hover(loaded, cards[0], cell_w, cell_h), card_hover(loaded, cards[1], cell_w, cell_h)]
                .spacing(gap_l),
            row![card_hover(loaded, cards[2], cell_w, cell_h), card_hover(loaded, cards[3], cell_w, cell_h)]
                .spacing(gap_l),
        ]
        .spacing(gap_l)
        .into()
    };
    stack![widgets::pixel_snap(picture), hover].into()
}

/// A set's art and, beside it, its names; the empty set says so. With
/// `fallback`, the cards are the Roulette's fallback for the empty set,
/// said under the names.
fn set_cells<'a>(lang: &LanguageIdentifier, loaded: &'a OpenSave, cards: [u16; 4], fallback: bool) -> Element<'a, Action> {
    set_cells_with_issue(lang, loaded, cards, fallback, None)
}

/// [`set_cells`], the names with `issue` as their tooltip. The card art
/// keeps its own flyouts, so the issue never covers one.
fn set_cells_with_issue<'a>(
    lang: &LanguageIdentifier,
    loaded: &'a OpenSave,
    cards: [u16; 4],
    fallback: bool,
    issue: Option<String>,
) -> Element<'a, Action> {
    let names: Element<'a, Action> = if is_empty(&cards) {
        text(t!(lang, "white-cards-none")).size(TEXT_BODY).style(muted_text_style).into()
    } else {
        let [top, bottom] = name_lines(loaded, &cards);
        let mut lines = column![text(top).size(TEXT_BODY), text(bottom).size(TEXT_BODY)].spacing(2);
        if fallback {
            lines = lines.push(
                text(t!(lang, "white-cards-fallback"))
                    .size(TEXT_CAPTION)
                    .style(muted_text_style),
            );
        }
        lines.into()
    };
    let names = container(names).width(Fill).into();
    let names = match issue {
        Some(issue) => folder::detail_popover_with_issue(names, None, None, None, Some(issue)),
        None => names,
    };
    row![art_grid(loaded, cards), names]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
}

/// Profile `profile`'s set `set` as cells: a Brother's empty set shows
/// the Roulette's fallback cards, Mega Man's says it is empty.
fn set_cards_or_none<'a>(
    lang: &LanguageIdentifier,
    loaded: &'a OpenSave,
    cart: &rom::Assets,
    profile: usize,
    set: u8,
) -> Element<'a, Action> {
    let (cards, fallback) = profile_cards(cart, profile, set);
    set_cells(lang, loaded, cards, fallback)
}

/// Whether a profile holds a White Card the game reads: Mega Man's
/// while the folder's White Card switch is on, a real Brother's or an
/// Opponent Noise's.
pub(crate) fn holds_profile(save: &Save, profile: usize) -> bool {
    match profile {
        0 => save.player_white_card_on(),
        _ => matches!(save.brother_kind(profile), REAL_BROTHER | OPPONENT_NOISE),
    }
}

/// Whether a profile's set is shown and can be edited: one the game
/// reads, or one it keeps but doesn't read (washed out, see
/// [`washed_out`]): Mega Man's with the White Card switch off, a BCD
/// Access Port slot's or an empty slot's for when the slot holds a
/// Brother again.
fn editable_profile(save: &Save, profile: usize) -> bool {
    profile == 0 || holds_profile(save, profile) || matches!(save.brother_kind(profile), SERVER | EMPTY_SLOT)
}

/// An empty Brother slot's kind byte.
const EMPTY_SLOT: u8 = 0;

/// `content` washed out the way a set row nothing can take is.
fn washed_out<'a>(content: Element<'a, Action>) -> Element<'a, Action> {
    stack![
        content,
        container(Space::new())
            .width(Fill)
            .height(Fill)
            .style(|theme: &iced::Theme| container::Style {
                background: Some(iced::Background::Color(iced::Color {
                    a: 0.6,
                    ..widgets::plate_color(theme)
                })),
                ..Default::default()
            }),
    ]
    .into()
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
    let body: Element<'a, Action> = if !editable_profile(save, profile) {
        text(format!("— {}", kind_label(lang, save.brother_kind(profile))))
            .size(TEXT_BODY)
            .style(muted_text_style)
            .width(Fill)
            .into()
    } else {
        set_cards_or_none(lang, loaded, cart, profile, save.profile_white_card(profile))
    };
    row![owner, body].spacing(8).align_y(Alignment::Center).into()
}

/// A profile's whole list row (`inner` in the list's zebra row), washed
/// out from edge to edge, as the set list's rows are, when the game
/// doesn't read the profile's set.
fn profile_list_row<'a>(save: &Save, profile: usize, inner: Element<'a, Action>) -> Element<'a, Action> {
    let row = edit_row_wrap(inner, None, profile, None);
    if holds_profile(save, profile) {
        row
    } else {
        washed_out(row)
    }
}

pub fn render<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave) -> Element<'a, Action> {
    let (Some(save), Some(cart)) = (save_of(loaded), cart_of(loaded)) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let header = container(text(t!(lang, "save-tab-white-cards")).size(TEXT_BODY))
        .width(Fill)
        .padding(style::HEADER_PADDING);
    let mut list = column![].spacing(widgets::row_gap());
    for profile in 0..NUM_PROFILES {
        let inner = container(profile_row(lang, loaded, save, cart, profile)).padding([6, 12]);
        list = list.push(profile_list_row(save, profile, inner.into()));
    }
    // As tall as its rows, in the scrolling tab body (see the Purpose Card).
    container(column![header, list])
        .width(Fill)
        .height(Length::Shrink)
        .style(widgets::pane)
        .round_clip()
        .into()
}

fn set_white_cards(sets: Vec<(usize, u8)>) -> Action {
    Action::Game(Arc::new(SetWhiteCards(sets)))
}

fn set_white_card(profile: usize, set: u8) -> Action {
    set_white_cards(vec![(profile, set)])
}

/// One set row: the whole row gives the set to `open`, the first
/// profile without one, like the Folder library adds a card to the first
/// empty slot; right-clicked, it gives it to every profile without one
/// (`on_fill`). With no such profile it is unavailable (not dimmed).
fn library_row<'a>(
    inner: Element<'a, Action>,
    row_idx: usize,
    on_add: Option<Action>,
    on_fill: Option<Action>,
) -> Element<'a, Action> {
    let content = row![
        Space::new().width(Length::Fixed(6.0)),
        container(inner).width(Fill).padding([6, 12])
    ]
    .align_y(Alignment::Center);
    let addable = on_add.is_some();
    let body = button(content)
        .width(Fill)
        .padding(0)
        .style(widgets::list_item(false, row_idx))
        .on_press_maybe(on_add);
    if addable {
        let mut row = mouse_area(body);
        if let Some(fill) = on_fill {
            row = row.on_right_press(fill);
        }
        return row.into();
    }
    // Every profile having one is a full list: unavailable, not dimmed.
    // The tooltip saying so sits on the number and names (see the caller).
    body.into()
}

/// Whether set `n` matches the (lowercase) filter: one of its card
/// names, or its number ("3a", "0x3a").
fn matches(loaded: &OpenSave, n: usize, cards: &[u16; 4], filter: &str) -> bool {
    filter.is_empty()
        || format!("0x{n:02x}").contains(filter)
        || cards
            .iter()
            .any(|&c| c != 0 && card_name(loaded, c).to_lowercase().contains(filter))
}

/// The editor: the profiles (left) beside the sets (right), like the
/// Folder editor without the reordering. A profile's set can be removed
/// (set 0, the empty one); a set row, or a profile with a set, gives that
/// set to the first profile without one, so clicking it again fills the
/// next.
pub fn render_edit<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, state: &'a State) -> Element<'a, Action> {
    let (Some(edit), Some(save), Some(cart)) = (state.editing.as_ref(), save_of(loaded), cart_of(loaded)) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let has_set = |profile: usize| !is_empty(&set_cards(cart, save.profile_white_card(profile)));

    let empty: Vec<usize> = (0..NUM_PROFILES)
        .filter(|&p| editable_profile(save, p) && !has_set(p))
        .collect();
    let open = empty.first().copied();

    // ----- Left pane: the profiles; one with a set gives it to the first
    // profile without one when clicked, to all of them when right-clicked,
    // like a set row -----
    let mut profiles = column![].spacing(widgets::row_gap());
    for profile in 0..NUM_PROFILES {
        let mut inner = row![profile_row(lang, loaded, save, cart, profile)].align_y(Alignment::Center);
        let holds_set = editable_profile(save, profile) && has_set(profile);
        if holds_set {
            // Right-clicked, the ✕ takes this set from every profile
            // holding it.
            let set = save.profile_white_card(profile);
            let holders = (0..NUM_PROFILES).filter(|&p| editable_profile(save, p) && save.profile_white_card(p) == set);
            inner = inner.push(remove_button_right(
                set_white_card(profile, 0),
                Some(set_white_cards(holders.map(|p| (p, 0)).collect())),
            ));
        }
        let inner = container(inner).padding([6, 12]);
        let row = profile_list_row(save, profile, inner.into());
        let set = save.profile_white_card(profile);
        profiles = profiles.push(match open.filter(|_| holds_set) {
            Some(first) => mouse_area(row)
                .on_press(set_white_card(first, set))
                .on_right_press(set_white_cards(empty.iter().map(|&p| (p, set)).collect()))
                .interaction(iced::mouse::Interaction::Pointer)
                .into(),
            None => row,
        });
    }
    // Clear all empties every profile's set (set 0).
    let holders = (0..NUM_PROFILES).filter(|&p| editable_profile(save, p));
    let clear_all = clear_all_button(lang, set_white_cards(holders.map(|p| (p, 0)).collect()));
    // The tip takes the spare width, its text wrapping there; under
    // TIP_MIN_WIDTH of it, it moves to a line of its own.
    const TIP_MIN_WIDTH: f32 = 140.0;
    let profiles_header = container(
        sango_gamesupport_common_ui::editor::view::wrap_bar()
            .push(text(t!(lang, "white-cards-edit-profiles")).size(TEXT_BODY))
            .push_stretch(
                text(t!(lang, "white-cards-fill-tip"))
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

    // ----- Right pane: the sets; set 0, the empty one, is the remove button -----
    let filter = edit.white_card_filter.to_lowercase();
    let mut library = column![].spacing(widgets::row_gap());
    let mut shown = 0usize;
    for (n, cards) in sorted_sets(loaded, cart, state.white_card_sort, state.white_card_descending) {
        if !matches(loaded, n, &cards, &filter) {
            continue;
        }
        let number = text(format!("0x{n:02X}"))
            .size(TEXT_CAPTION)
            .style(muted_text_style)
            .width(Length::Fixed(NUMBER_WIDTH));
        let fallback = n == 0;
        // With every profile holding one the row is unavailable. The
        // number and names say why; the card art keeps its own flyouts.
        let issue = (open.is_none() && !fallback).then(|| t!(lang, "white-cards-cannot-add-full"));
        let number: Element<'a, Action> = match &issue {
            Some(issue) => folder::detail_popover_with_issue(number.into(), None, None, None, Some(issue.clone())),
            None => number.into(),
        };
        let inner = row![number, set_cells_with_issue(lang, loaded, cards, fallback, issue)]
            .spacing(8)
            .align_y(Alignment::Center);
        if fallback {
            // Set 0x00 is what a profile without a set already holds, so
            // it gives nothing; it is listed for its fallback cards.
            let row = container(
                row![
                    Space::new().width(Length::Fixed(6.0)),
                    container(inner).width(Fill).padding([6, 12])
                ]
                .align_y(Alignment::Center),
            )
            .width(Fill)
            .style(widgets::zebra_row(shown));
            library = library.push(row);
            shown += 1;
            continue;
        }
        let on_add = open.map(|p| set_white_card(p, n as u8));
        let on_fill = open.map(|_| set_white_cards(empty.iter().map(|&p| (p, n as u8)).collect()));
        library = library.push(library_row(inner.into(), shown, on_add, on_fill));
        shown += 1;
    }
    let library_header = sorted_library_header(
        lang,
        t!(lang, "white-cards-edit-search"),
        &edit.white_card_filter,
        Action::WhiteCardFilterChanged,
        &WhiteCardSort::ALL,
        state.white_card_sort,
        sort_label,
        Action::WhiteCardSortChanged,
        Some((state.white_card_descending, Action::WhiteCardDescendingChanged)),
    );
    editor_panes(
        editor_pane(profiles_header, profiles),
        editor_pane(library_header, library),
    )
}

fn sort_label(sort: WhiteCardSort, lang: &LanguageIdentifier) -> String {
    match sort {
        WhiteCardSort::Hex => t!(lang, "white-cards-sort-hex"),
        WhiteCardSort::Name => t!(lang, "white-cards-sort-name"),
    }
}

/// Every set with its cards, in `sort` order, back to front when
/// `descending`: by set number, or by the name of the set's first card,
/// ties by number. The empty set 0x00 is listed with the Roulette's
/// fallback cards ([`BROTHER_FALLBACK_CARDS`]).
fn sorted_sets(loaded: &OpenSave, cart: &rom::Assets, sort: WhiteCardSort, descending: bool) -> Vec<(usize, [u16; 4])> {
    let mut sets: Vec<(usize, [u16; 4])> = (0..cart.num_white_card_sets())
        .map(|n| match set_cards(cart, n as u8) {
            cards if n == 0 && is_empty(&cards) => (n, BROTHER_FALLBACK_CARDS),
            cards => (n, cards),
        })
        .collect();
    if sort == WhiteCardSort::Name {
        sets.sort_by_cached_key(|&(n, cards)| {
            let first = cards.iter().copied().find(|&c| c != 0);
            (first.map(|c| card_name(loaded, c).to_lowercase()), n)
        });
    }
    if descending {
        sets.reverse();
    }
    sets
}

/// The tab as text: a profile a line, "Player: Bushido3, Bushido3,
/// Bushido2, Bushido1".
pub fn as_text(lang: &LanguageIdentifier, loaded: &OpenSave) -> Option<String> {
    let (save, cart) = (save_of(loaded)?, cart_of(loaded)?);
    let mut out = String::new();
    for profile in 0..NUM_PROFILES {
        if !holds_profile(save, profile) {
            continue;
        }
        let (cards, fallback) = profile_cards(cart, profile, save.profile_white_card(profile));
        let set = if is_empty(&cards) {
            t!(lang, "white-cards-none")
        } else {
            let [top, bottom] = name_lines(loaded, &cards);
            if fallback {
                format!("{top}, {bottom} ({})", t!(lang, "white-cards-fallback"))
            } else {
                format!("{top}, {bottom}")
            }
        };
        out.push_str(&format!("{}: {set}\n", owner_label(lang, profile)));
    }
    Some(out)
}
