//! The folder strip ([`icon_strip`]): a folder's cards as bare icons side by
//! side, with their marks and flyouts.

use super::super::*;
use super::icons::{card_art_filter, chip_icon_box, chip_icon_handle, sprite_dimensions};
use super::popover::{card_description, chip_popover};
use super::rows::{chip_tint, mark_badge, REGULAR_COLOR, TAG_COLOR};
use super::wash::background_washed;
use sweeten::widget::{column, row};

/// A mark over or under a card of an [`icon_strip`]: its words, its
/// color and its words' color.
#[derive(Clone, Copy)]
pub struct StripMark {
    pub label: &'static str,
    pub color: iced::Color,
    pub text: iced::Color,
}

/// A card an [`icon_strip`] adds after the folder's own: a card by ID
/// with its mark, or a picture of the game's own (a Brother card) with
/// its flyout's picture and description.
/// Either is `dimmed` when the folder screen has it switched off. A
/// picture is drawn at `times` screen pixels per picture pixel.
#[derive(Clone)]
pub enum StripItem {
    Card(usize, Option<StripMark>, bool),
    Picture {
        dimmed: bool,
        picture: Option<(u32, u32, iced_image::Handle)>,
        times: f32,
        flyout: Option<(u32, u32, iced_image::Handle)>,
        description: Option<String>,
    },
}

/// The gap between the cards of an [`icon_strip`], in logical pixels
/// ([`strip_gap_pixels`] screen pixels).
pub fn strip_gap() -> f32 {
    let scale = crate::widgets::pixel_scale();
    strip_gap_pixels(scale) / scale
}

/// A card's picture as an [`icon_strip`] draws it: its list icon in a
/// box a whole number of screen pixels on each side, without the 28 px
/// minimum a list row's icon cell keeps.
pub fn strip_card_picture<'a, M: 'a>(loaded: &OpenSave, id: usize) -> Element<'a, M> {
    let scale = crate::widgets::pixel_scale();
    let whole = |v: f32| (v * scale).round().max(1.0) / scale;
    let fit = chip_icon_box(loaded);
    let fit = (whole(fit.0), whole(fit.1));
    match chip_icon_handle(loaded, id) {
        Some(h) => crate::widgets::pixel_snap(
            Image::new(h.clone())
                .width(Length::Fixed(fit.0))
                .height(Length::Fixed(fit.1))
                .filter_method(card_art_filter(sprite_dimensions(&h).unwrap_or((28, 28)), fit))
                .content_fit(ContentFit::Fill),
        ),
        None => Space::new().width(Length::Fixed(fit.0)).height(Length::Fixed(fit.1)).into(),
    }
}

/// The folder strip's gap between cards, in screen pixels: 2 up to 100%
/// display scale, 3 at 125%, 4 at 150% and 175%, 5 from 200%.
fn strip_gap_pixels(scale: f32) -> f32 {
    if scale < 1.125 {
        2.0
    } else if scale < 1.375 {
        3.0
    } else if scale < 1.875 {
        4.0
    } else {
        5.0
    }
}

/// The shown folder's cards as bare icons side by side, ungrouped and in
/// slot order (empty slots left out), then the `extra` cards after them,
/// each card with the Folder tab's hover popover. Two even lines, or as
/// many more as it takes to keep the cards whole in the width there is
/// (they wrap, never shrink). The marks sit above a card on the first
/// line and below it on the others, away from the next line's cards.
/// `None` without a folder.
pub fn icon_strip<'a, M: 'a>(
    loaded: &'a OpenSave,
    folder: Option<usize>,
    extra: Vec<StripItem>,
) -> Option<Element<'a, M>> {
    let view = loaded.save.view_chips(loaded.assets.as_ref())?;
    let assets = loaded.assets.as_ref();
    let folder_idx = crate::dataview::save::shown_folder(&*view, folder);
    let regular = view.regular_chip_index(folder_idx).flatten();
    let tags = view.tag_chip_indexes(folder_idx).flatten();
    let regular_mark = StripMark {
        label: assets.regular_chip_label(),
        color: REGULAR_COLOR,
        text: iced::Color::WHITE,
    };
    let tag_mark = StripMark {
        label: "TAG",
        color: TAG_COLOR,
        text: iced::Color::WHITE,
    };
    let mut items: Vec<StripItem> = (0..view.folder_size())
        .filter_map(|i| {
            let id = view.chip(folder_idx, i)?.id;
            let mark = if regular == Some(i) {
                Some(regular_mark)
            } else if tags.is_some_and(|t| t.contains(&i)) {
                Some(tag_mark)
            } else {
                None
            };
            Some(StripItem::Card(id, mark, false))
        })
        .collect();
    items.extend(extra);
    Some(
        iced::widget::responsive(move |size| strip_lines(loaded, items.clone(), size.width))
            .height(Length::Shrink)
            .into(),
    )
}

/// [`icon_strip`]'s lines for `width` logical pixels.
fn strip_lines<'a, M: 'a>(loaded: &'a OpenSave, items: Vec<StripItem>, width: f32) -> Element<'a, M> {
    // Every card a whole number of screen pixels wide and 2 logical
    // pixels apart, rounded to whole screen pixels too, so the gaps
    // don't alternate at a fractional display scale.
    let scale = crate::widgets::pixel_scale();
    let whole = |v: f32| (v * scale).round().max(1.0) / scale;
    let fit = chip_icon_box(loaded);
    let fit = (whole(fit.0), whole(fit.1));
    // The gaps between the cards and between the lines are their hover
    // areas, half to each side, so the flyout goes straight from one card
    // to the next instead of dropping in between.
    let gap = strip_gap_pixels(scale);
    let before = (gap / 2.0).floor();
    let (before, after) = (before / scale, (gap - before) / scale);
    let (per_line, lines_count) = strip_line_lengths(items.len(), width, fit.0, gap / scale);
    let mut lines = column![];
    let mark_gap = whole(4.0);
    let mut items = items.into_iter().peekable();
    let mut line_idx = 0;
    while items.peek().is_some() {
        let line: Vec<StripItem> = items.by_ref().take(per_line).collect();
        let any_mark = line.iter().any(|item| matches!(item, StripItem::Card(_, Some(_), _)));
        let above = line_idx == 0;
        let mut r = row![].align_y(if above { Alignment::End } else { Alignment::Start });
        let count = line.len();
        for (i, item) in line.into_iter().enumerate() {
            let padding = iced::Padding {
                top: if line_idx > 0 { after } else { 0.0 },
                bottom: if line_idx + 1 < lines_count { before } else { 0.0 },
                left: if i > 0 { after } else { 0.0 },
                right: if i + 1 < count { before } else { 0.0 },
            };
            r = r.push(strip_cell(loaded, item, fit, any_mark, above, mark_gap, padding));
        }
        lines = lines.push(r);
        line_idx += 1;
    }
    lines.into()
}

/// How an [`icon_strip`] of `count` cards `cell_width` wide, `gap_width`
/// apart, lays out in `width`: the cards to a line and the lines. As many
/// cards to a line as fit, the lines as even as they go; two at the
/// least.
fn strip_line_lengths(count: usize, width: f32, cell_width: f32, gap_width: f32) -> (usize, usize) {
    let fitting = (((width + gap_width) / (cell_width + gap_width)).floor() as usize).max(1);
    let lines_count = count.div_ceil(fitting).max(2).min(count.max(1));
    let per_line = count.div_ceil(lines_count).max(1);
    (per_line, count.div_ceil(per_line))
}

/// A strip card's flyout: its picture, description and tint.
type StripFlyout = (Option<(u32, u32, iced_image::Handle)>, Option<String>, Option<iced::Color>);

/// One card of an [`icon_strip`] line in its `fit` box, `padding` round
/// it, with its flyout: its mark in a row of its own when the line has
/// any (`any_mark`), above the picture on the first line (`above`) and
/// below it on the others, `mark_gap` from it.
fn strip_cell<'a, M: 'a>(
    loaded: &'a OpenSave,
    item: StripItem,
    fit: (f32, f32),
    any_mark: bool,
    above: bool,
    mark_gap: f32,
    padding: iced::Padding,
) -> Element<'a, M> {
    let width = Length::Fixed(fit.0);
    let (picture, mark, flyout, off) = strip_cell_parts(loaded, item, fit);
    // Switched off: the picture and its mark washed out, as the
    // editor tabs wash out what is turned off.
    let wash = |content: Element<'a, M>| -> Element<'a, M> {
        if off {
            background_washed(content)
        } else {
            content
        }
    };
    let picture = wash(picture);
    let mut cell = column![].align_x(Alignment::Center).width(width).spacing(mark_gap);
    let mark = any_mark.then(|| strip_mark(mark.map(|m| wash(mark_badge(m))), width, above));
    if above {
        if let Some(mark) = mark {
            cell = cell.push(mark);
        }
        cell = cell.push(picture);
    } else {
        cell = cell.push(picture);
        if let Some(mark) = mark {
            cell = cell.push(mark);
        }
    }
    let (image, description, tint) = flyout;
    chip_popover(container(cell).padding(padding).into(), image, description, tint)
}

/// A strip card's picture in its `fit` box, its mark, its flyout and
/// whether it is switched off.
fn strip_cell_parts<'a, M: 'a>(
    loaded: &'a OpenSave,
    item: StripItem,
    fit: (f32, f32),
) -> (Element<'a, M>, Option<StripMark>, StripFlyout, bool) {
    match item {
        StripItem::Card(id, mark, off) => {
            let info = loaded.assets.chip(id);
            let tint = chip_tint(info.as_deref());
            let description = card_description(info.as_ref().and_then(|i| i.description()), id);
            let image = loaded.chip_images.get(id).cloned().flatten();
            (strip_card_picture(loaded, id), mark, (image, description, tint), off)
        }
        // In a card's box, as a card's picture takes it.
        StripItem::Picture {
            dimmed,
            picture,
            times,
            flyout,
            description,
        } => {
            let scale = crate::widgets::pixel_scale();
            (
                // Whole screen pixels, so the next card doesn't land
                // at a fractional position.
                container(match picture {
                    Some((w, h, handle)) => {
                        let whole = |n: u32| (n as f32 * times).round() / scale;
                        crate::widgets::pixel_snap(
                            Image::new(handle)
                                .width(Length::Fixed(whole(w)))
                                .height(Length::Fixed(whole(h)))
                                .filter_method(if times < 1.0 {
                                    iced_image::FilterMethod::Linear
                                } else {
                                    iced_image::FilterMethod::Nearest
                                }),
                        )
                    }
                    None => Space::new().into(),
                })
                .center_x(Length::Fixed(fit.0))
                .center_y(Length::Fixed(fit.1))
                .into(),
                None,
                (flyout, description, None),
                dimmed,
            )
        }
    }
}

/// A strip card's mark row, `width` wide: its `badge` (empty for a card
/// without one) at the bottom above the picture, else at the top.
fn strip_mark<'a, M: 'a>(badge: Option<Element<'a, M>>, width: Length, above: bool) -> Element<'a, M> {
    let mark_height = 16.0;
    container(badge.unwrap_or_else(|| Space::new().into()))
        .height(Length::Fixed(mark_height))
        .center_x(width)
        .align_y(if above {
            iced::alignment::Vertical::Bottom
        } else {
            iced::alignment::Vertical::Top
        })
        .into()
}
