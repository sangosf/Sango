//! A card's list row ([`chip_row`]): its accent and tint colors, its marks
//! and its element and attack cells.

use super::super::*;
use super::icons::{element_cell, icon_element};
use super::popover::{card_description, chip_popover_with_issue};
use super::strip::StripMark;
use super::wash::washed_out;
use super::BuildViolationKind;
use sweeten::widget::row;

pub fn render_build_violation_reasons(
    lang: &LanguageIdentifier,
    loaded: &OpenSave,
    issues: &[BuildViolationKind],
) -> Option<String> {
    let _ = loaded;
    (!issues.is_empty()).then(|| {
        issues
            .iter()
            .cloned()
            .map(|issue| crate::legality::slot_violation_reason(lang, issue))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// The default card's mark color.
pub(super) const REGULAR_COLOR: iced::Color = iced::Color::from_rgb8(0xfb, 0x18, 0x08);

/// The tag cards' mark color.
pub(super) const TAG_COLOR: iced::Color = iced::Color::from_rgb8(0x41, 0xa2, 0xe3);

#[derive(Default)]
pub struct GroupedChip {
    pub count: usize,
    pub is_regular: bool,
    pub has_tag1: bool,
    pub has_tag2: bool,
    /// A game's own mark after the name (SF3's White Cards' "W").
    pub mark: Option<StripMark>,
    /// Grayed out: switched off on the game's folder screen.
    pub dimmed: bool,
    /// A stripe of the game's own in place of the card's (SF3's White
    /// Cards' white one).
    pub accent: Option<iced::Color>,
    /// Raw folder slots represented by this row. Empty for rows that aren't
    /// a folder's own (a Brother's Mega and Giga list).
    pub slots: Vec<usize>,
}

// `show_count_cell` toggles the leading "N×" column — on for the
// folder's grouped mode.
pub fn chip_row<M: 'static>(
    lang: &LanguageIdentifier,
    loaded: &OpenSave,
    chip_id: Option<usize>,
    g: &folder::GroupedChip,
    show_count_cell: bool,
    row_idx: usize,
    issues: Vec<BuildViolationKind>,
    folder: Option<usize>,
) -> Element<'static, M> {
    chip_row_with_tail(lang, loaded, chip_id, g, show_count_cell, row_idx, issues, folder, None)
}

/// The room at a row's end for an edit button ([`edit_button`](super::extras::edit_button)).
pub(super) const TAIL_WIDTH: f32 = 32.0;

/// [`chip_row`] with `tail` (an edit button, or nothing to keep its
/// room) after the attack, in a [`TAIL_WIDTH`] column.
#[allow(clippy::too_many_arguments)]
pub(super) fn chip_row_with_tail<M: 'static>(
    lang: &LanguageIdentifier,
    loaded: &OpenSave,
    chip_id: Option<usize>,
    g: &folder::GroupedChip,
    show_count_cell: bool,
    row_idx: usize,
    issues: Vec<BuildViolationKind>,
    folder: Option<usize>,
    tail: Option<Element<'static, M>>,
) -> Element<'static, M> {
    let info = chip_id.and_then(|id| loaded.assets.chip(id));
    let accent = g.accent.or_else(|| chip_accent(info.as_deref()));
    let tint = chip_tint(info.as_deref());
    let is_empty_slot = chip_id.is_none();
    let illegal = !issues.is_empty();

    // Chip icon — in-game sprite at 28 px so it reads as a chip
    // graphic rather than a row decoration. Empty slots reserve the
    // same 28 px square so their rows match filled rows' height.
    let icon: Element<'static, M> = icon_element(loaded, chip_id);

    // Element icon, then the chip's marks, on a whole multiple of
    // their pixels at the current scale (see `element_cell`).
    let element_id = info.as_ref().map(|i| i.element());
    let element_icon = element_cell(loaded, element_id, chip_id);

    let name_text = info
        .as_ref()
        .and_then(|i| i.name())
        .unwrap_or_else(|| "???".to_string());
    let power = info.as_ref().map(|i| i.attack_power()).unwrap_or(0);

    let title: Element<'static, M> = if is_empty_slot {
        text("—").size(TEXT_BODY).style(muted_text_style).into()
    } else {
        text(name_text).size(TEXT_BODY).into()
    };

    // REG / TAG indicators sit inline with the title so the
    // row stays single-line and the card height stops growing
    // with metadata.
    let mut indicator_row = row![].spacing(4).align_y(Alignment::Center);
    if g.is_regular {
        indicator_row = indicator_row.push(badge(
            loaded.assets.regular_chip_label(),
            REGULAR_COLOR,
        ));
    }
    // Tag chips come in pairs (tag1 + tag2). For the chip list
    // it's the chip-IS-a-tag-chip status the user cares about,
    // not which slot — collapse both flags into a single "TAG".
    if g.has_tag1 {
        indicator_row = indicator_row.push(badge("TAG1", TAG_COLOR));
    }
    if g.has_tag2 {
        indicator_row = indicator_row.push(badge("TAG2", TAG_COLOR));
    }
    if let Some(mark) = g.mark {
        indicator_row = indicator_row.push(mark_badge(mark));
    }

    // The attack sits in a fixed-width right-aligned column so the numbers
    // line up vertically across rows, in the theme's text color.
    let bonus = chip_id.map_or(0, |id| attack_bonus(loaded, folder, id));
    let power_text: Element<'static, M> = container(text(attack_label(power, bonus)).size(TEXT_BODY))
        .width(Length::Fixed(50.0))
        .align_x(iced::alignment::Horizontal::Right)
        .into();

    // Count column on the left for grouped mode, every count in the
    // text color (a muted "1×" read as thin and gray next to the others,
    // owner 2026-12-14), as the Overview's counts are.
    let mut r = row![].spacing(10).align_y(Alignment::Center);
    if show_count_cell {
        r = r.push(
            text(format!("{}×", g.count))
                .size(TEXT_BODY)
                .width(Length::Fixed(22.0))
                .style(move |theme: &iced::Theme| iced::widget::text::Style {
                    color: Some(if illegal { theme.palette().danger } else { theme.palette().text }),
                }),
        );
    }
    r = r
        .push(icon)
        .push(container(row![title, indicator_row].spacing(8).align_y(Alignment::Center)).width(Length::Fill))
        .push(element_icon)
        .push(power_text);
    if let Some(tail) = tail {
        r = r.push(container(tail).width(Length::Fixed(TAIL_WIDTH)).align_x(iced::alignment::Horizontal::Right));
    }

    // The damage ends the row: keep it as far off the scrollbar as the
    // editors' rows keep theirs.
    let padding = iced::Padding {
        top: 3.0,
        right: 20.0,
        bottom: 3.0,
        left: 12.0,
    };
    let card = card_wrap_maybe_danger_text(r.padding(padding).into(), accent, row_idx, illegal);
    let card = if g.dimmed { washed_out(card) } else { card };
    // Hover tooltip with card image preview + description, whenever the
    // card has either.
    let Some(id) = chip_id else {
        return card;
    };
    let description = card_description(loaded.assets.chip(id).and_then(|info| info.description()), id);
    let image_handle = loaded.chip_images.get(id).cloned().flatten();
    let issue = render_build_violation_reasons(lang, loaded, &issues);
    chip_popover_with_issue(card, image_handle, description, tint, issue)
}

/// Accent color for the left edge of a chip row. None = no accent (the
/// row reads as a default chip with no class adornment).
pub fn class_accent(class: Option<crate::dataview::rom::ChipClass>) -> Option<iced::Color> {
    match class {
        Some(crate::dataview::rom::ChipClass::Mega) => Some(iced::Color::from_rgb8(0x44, 0x7f, 0xa4)),
        Some(crate::dataview::rom::ChipClass::Giga) => Some(iced::Color::from_rgb8(0xc7, 0x53, 0x53)),
        _ => None,
    }
}

/// [`class_accent`] for a chip from the ROM, plus a stripe for SF3's
/// White cards (Standard by every rule, which stay unstriped).
pub fn chip_accent(info: Option<&(dyn crate::dataview::rom::Chip + '_)>) -> Option<iced::Color> {
    // A mod's card type is striped only when its package says so. One
    // that keeps its class keeps the class's stripe unless it brings a
    // striped color of its own.
    if let Some(t) = info.and_then(|i| i.card_type()) {
        if t.separate_class {
            return if t.strip { chip_tint(info) } else { None };
        }
        if t.strip && t.color.is_some() {
            return chip_tint(info);
        }
    }
    match info.and_then(|i| i.standard_color()) {
        Some(crate::dataview::rom::StandardColor::White) => Some(iced::Color::from_rgb8(0xc0, 0xc0, 0xc0)),
        _ => chip_tint(info),
    }
}

/// The popover tint for a chip from the ROM: its class color only, so
/// Standard chips keep the plain popover even where they're striped.
pub fn chip_tint(info: Option<&(dyn crate::dataview::rom::Chip + '_)>) -> Option<iced::Color> {
    // A card type from a mod's package brings its own color. One that
    // keeps its class and names none keeps the class's color.
    if let Some(t) = info.and_then(|i| i.card_type()) {
        if let Some([r, g, b]) = t.color {
            return Some(iced::Color::from_rgb8(r, g, b));
        }
        if t.separate_class {
            return None;
        }
    }
    class_accent(info.map(|i| i.class()))
}

/// What the save adds to chip `id`'s attack in `folder` (none outside a
/// folder).
fn attack_bonus(loaded: &OpenSave, folder: Option<usize>, id: usize) -> u32 {
    let Some(folder) = folder else {
        return 0;
    };
    loaded
        .save
        .view_chips(loaded.assets.as_ref())
        .map_or(0, |view| view.attack_bonus(loaded.assets.as_ref(), folder, id))
}

/// The ATK cell's text: the attack, "+bonus" after it as the game's
/// folder screen shows it, nothing for a chip without one.
fn attack_label(power: u32, bonus: u32) -> String {
    match (power, bonus) {
        (0, _) => String::new(),
        (power, 0) => format!("{power}"),
        (power, bonus) => format!("{power}+{bonus}"),
    }
}

/// Element-icon / ATK stat cells shared by both editor panes, matching
/// the read-only card list's columns. `folder` is the folder the card
/// sits in or would go in, for the attack's bonus.
pub fn chip_stat_cells<'a>(loaded: &'a OpenSave, folder: Option<usize>, chip_id: usize) -> [Element<'a, Action>; 2] {
    let info = loaded.assets.chip(chip_id);
    let element = element_cell(loaded, info.as_ref().map(|i| i.element()), Some(chip_id));
    let power = info.as_ref().map(|i| i.attack_power()).unwrap_or(0);
    let bonus = attack_bonus(loaded, folder, chip_id);
    let atk: Element<'a, Action> = container(text(attack_label(power, bonus)).size(TEXT_BODY))
        .width(Length::Fixed(46.0))
        .align_x(iced::alignment::Horizontal::Right)
        .into();
    [element, atk]
}

/// A game's mark as a REG / TAG badge is drawn, in its own colors: in a
/// list row after the name, and on an [`icon_strip`](super::icon_strip) card.
pub(super) fn mark_badge<'a, M: 'a>(mark: StripMark) -> Element<'a, M> {
    container(text(mark.label).size(10).color(mark.text))
        .padding([1, 4])
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(mark.color)),
            border: iced::Border {
                radius: 3.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}
