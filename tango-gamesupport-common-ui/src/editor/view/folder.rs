use std::{cmp::Ordering, collections::HashMap, io::Cursor};

use super::*;
use crate::widgets::muted_color;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use sweeten::widget::{column, row};

pub fn render_folder<M: 'static>(lang: &LanguageIdentifier, loaded: &OpenSave, opts: RenderOpts) -> Element<'static, M> {
    let grouped = opts.folder_grouped;
    let Some(chips_view) = loaded.save.view_chips() else {
        return placeholder(t!(lang, "save-empty"));
    };
    let assets = loaded.assets.as_ref();
    let folder_idx = crate::dataview::save::shown_folder(&*chips_view, opts.folder);
    // Read-only display treats "unsupported" and "unset" the same —
    // flatten the outer Option away.
    let regular_idx = chips_view.regular_chip_index(folder_idx).flatten();
    let tag_idxs = chips_view.tag_chip_indexes(folder_idx).flatten();
    let chips_have_mb = assets.chips_have_mb();
    let limits = crate::dataview::build::folder_limits(loaded.save.as_ref(), assets, folder_idx);
    let usage = FolderUsage::scan(loaded.save.as_ref(), loaded.assets.as_ref(), folder_idx);
    let selections = FolderSelections {
        regular: regular_idx,
        tags: tag_idxs,
    };

    // Pull the 30-chip folder. The Regular chip is stored at its real
    // grid slot in every game that has one, so `regular_idx` already is
    // its display position.
    let folder_size = chips_view.folder_size();
    let chips: Vec<Option<crate::dataview::save::Chip>> =
        (0..folder_size).map(|i| chips_view.chip(folder_idx, i)).collect();

    // Build display items: either grouped (collapsed by chip identity)
    // or per-slot (one row per slot, possibly empty).
    type Item = (Option<crate::dataview::save::Chip>, GroupedChip);
    let items: Vec<Item> = if grouped {
        let mut grouped_map: indexmap::IndexMap<Option<crate::dataview::save::Chip>, GroupedChip> =
            indexmap::IndexMap::new();
        for (i, chip) in chips.iter().enumerate() {
            let g = grouped_map.entry(chip.clone()).or_default();
            g.count += 1;
            g.slots.push(i);
            if regular_idx == Some(i) {
                g.is_regular = true;
            }
            if let Some(t) = tag_idxs {
                if t[0] == i {
                    g.has_tag1 = true;
                }
                if t[1] == i {
                    g.has_tag2 = true;
                }
            }
        }
        grouped_map.into_iter().collect()
    } else {
        chips
            .into_iter()
            .enumerate()
            .map(|(i, c)| {
                let [t1, t2] = tag_idxs.map(|t| [t[0] == i, t[1] == i]).unwrap_or([false, false]);
                (
                    c,
                    GroupedChip {
                        count: 1,
                        is_regular: regular_idx == Some(i),
                        has_tag1: t1,
                        has_tag2: t2,
                        slots: vec![i],
                    },
                )
            })
            .collect()
    };

    // No column header. The rows themselves carry enough visual info
    // (icon, name+code, element icon, ATK value, MB value) that a label
    // strip would be redundant — and labels are what make it read as a
    // spreadsheet. When ungrouped, skip empty slots so we don't waste
    // a full-height row on each "—".
    // Tight stack — rows already have their own padding + accent
    // stripe; extra column spacing here adds dead gaps that read
    // as "spreadsheet" rather than "chip list".
    let mut body = column![].spacing(crate::widgets::row_gap()).padding(0);
    let mut visible_idx = 0usize;
    for (chip, g) in &items {
        if !grouped && chip.is_none() {
            continue;
        }
        let chip_id = chip.as_ref().map(|c| c.id);
        let code = chip
            .as_ref()
            .filter(|_| !assets.chips_are_cards())
            .map(|c| c.code.to_string());
        let mut issues = vec![];
        for slot in &g.slots {
            for issue in usage.issues_for_slot(
                loaded.save.as_ref(),
                loaded.assets.as_ref(),
                folder_idx,
                *slot,
                &limits,
                selections,
            ) {
                if !issues.contains(&issue) {
                    issues.push(issue);
                }
            }
        }
        body = body.push(chip_row(
            lang,
            loaded,
            chip_id,
            code,
            g,
            grouped,
            chips_have_mb,
            visible_idx,
            issues,
            Some(folder_idx),
        ));
        visible_idx += 1;
    }

    let _ = grouped;
    // Rows are flush to the pane edges; the outer scrollable in
    // `view` handles vertical overflow once total content exceeds
    // the available height.
    container(crate::widgets::hover_gaps(body)).width(Fill).style(crate::widgets::pane).into()
}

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

/// The folder strip's gap between cards, in screen pixels: 3 up to 125%
/// display scale, 4 at 150% and 175%, 5 from 200%.
fn strip_gap_pixels(scale: f32) -> f32 {
    if scale < 1.375 {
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
    let view = loaded.save.view_chips()?;
    let assets = loaded.assets.as_ref();
    let folder_idx = crate::dataview::save::shown_folder(&*view, folder);
    let regular = view.regular_chip_index(folder_idx).flatten();
    let tags = view.tag_chip_indexes(folder_idx).flatten();
    let regular_mark = StripMark {
        label: assets.regular_chip_label(),
        color: regular_color(assets),
        text: iced::Color::WHITE,
    };
    let tag_mark = StripMark {
        label: "TAG",
        color: tag_color(assets),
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
    let assets = loaded.assets.as_ref();
    // Every card a whole number of screen pixels wide and 2 logical
    // pixels apart, rounded to whole screen pixels too, so the gaps
    // don't alternate at a fractional display scale.
    let scale = crate::widgets::pixel_scale();
    let whole = |v: f32| (v * scale).round().max(1.0) / scale;
    let fit = chip_icon_box(loaded);
    let fit = (whole(fit.0), whole(fit.1));
    let cell_width = fit.0;
    // The gaps between the cards and between the lines are their hover
    // areas, half to each side, so the flyout goes straight from one card
    // to the next instead of dropping in between.
    let gap = strip_gap_pixels(scale);
    let before = (gap / 2.0).floor();
    let (before, after) = (before / scale, (gap - before) / scale);
    let mark_height = 16.0;
    // As many cards to a line as fit, the lines as even as they go; two
    // at the least.
    let gap_width = gap / scale;
    let fitting = (((width + gap_width) / (cell_width + gap_width)).floor() as usize).max(1);
    let lines_count = items.len().div_ceil(fitting).max(2).min(items.len().max(1));
    let per_line = items.len().div_ceil(lines_count).max(1);
    let lines_count = items.len().div_ceil(per_line);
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
            type Flyout = (Option<(u32, u32, iced_image::Handle)>, Option<String>, Option<iced::Color>);
            let (picture, mark, width, flyout, off): (Element<'a, M>, Option<StripMark>, Length, Flyout, bool) = match item {
                StripItem::Card(id, mark, off) => {
                    let info = assets.chip(id);
                    let tint = chip_tint(info.as_deref());
                    let description = info.as_ref().and_then(|i| i.description());
                    let image = loaded.chip_images.get(id).cloned().flatten();
                    // The bare picture in the card's box, without the
                    // 28 px minimum a list row's icon cell keeps.
                    let icon: Element<'a, M> = match chip_icon_handle(loaded, id) {
                        Some(h) => crate::widgets::pixel_snap(
                            Image::new(h.clone())
                                .width(Length::Fixed(fit.0))
                                .height(Length::Fixed(fit.1))
                                .filter_method(card_art_filter(sprite_dimensions(&h).unwrap_or((28, 28)), fit))
                                .content_fit(ContentFit::Fill),
                        ),
                        None => Space::new().width(Length::Fixed(fit.0)).height(Length::Fixed(fit.1)).into(),
                    };
                    (icon, mark, Length::Fixed(cell_width), (image, description, tint), off)
                }
                // In a card's box, as a card's picture takes it.
                StripItem::Picture {
                    dimmed,
                    picture,
                    times,
                    flyout,
                    description,
                } => (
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
                    Length::Fixed(cell_width),
                    (flyout, description, None),
                    dimmed,
                ),
            };
            // Switched off: the picture and its mark washed out, as the
            // editor tabs wash out what is turned off.
            let wash = |content: Element<'a, M>| -> Element<'a, M> {
                if !off {
                    return content;
                }
                stack![
                    content,
                    container(Space::new())
                        .width(Fill)
                        .height(Fill)
                        .style(|theme: &iced::Theme| container::Style {
                            background: Some(iced::Background::Color(iced::Color {
                                a: 0.6,
                                ..theme.palette().background
                            })),
                            ..Default::default()
                        }),
                ]
                .into()
            };
            let picture = wash(picture);
            let mut cell = column![].align_x(Alignment::Center).width(width).spacing(mark_gap);
            let mark: Option<Element<'a, M>> = any_mark.then(|| {
                let badge: Element<'a, M> = match mark {
                    Some(m) => wash(container(text(m.label).size(10).color(m.text))
                        .padding([1, 4])
                        .style(move |_| container::Style {
                            background: Some(iced::Background::Color(m.color)),
                            border: iced::Border {
                                radius: 3.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        })
                        .into()),
                    None => Space::new().into(),
                };
                container(badge)
                    .height(Length::Fixed(mark_height))
                    .center_x(width)
                    .align_y(if above {
                        iced::alignment::Vertical::Bottom
                    } else {
                        iced::alignment::Vertical::Top
                    })
                    .into()
            });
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
            let padding = iced::Padding {
                top: if line_idx > 0 { after } else { 0.0 },
                bottom: if line_idx + 1 < lines_count { before } else { 0.0 },
                left: if i > 0 { after } else { 0.0 },
                right: if i + 1 < count { before } else { 0.0 },
            };
            let (image, description, tint) = flyout;
            r = r.push(chip_popover(container(cell).padding(padding).into(), image, description, tint));
        }
        lines = lines.push(r);
        line_idx += 1;
    }
    lines.into()
}

/// How many copies of a Standard card right-clicking it in the library
/// builds up to: as many as a Star Force folder can hold.
const STANDARD_CARD_COPIES: usize = 5;

/// Editable folder view: the folder (left) beside the chip library
/// (right). The left pane lists the 30 raw slots — each filled slot can
/// be removed or marked REG/TAG; the right pane lists every selectable
/// chip with a button per valid code that adds it to the first empty
/// slot. Each pane scrolls independently. The equipped navi's
/// [`crate::dataview::save::FolderLimits`] (mega/giga caps, per-chip copy
/// cap, Regular/Tag memory) are surfaced in the folder header and enforced
/// by disabled, explained library rows plus disabled REG / TAG toggles that
/// would break their separate memory rules.
pub fn render_folder_edit<'a>(
    lang: &'a LanguageIdentifier,
    loaded: &'a OpenSave,
    state: &'a State,
) -> Element<'a, Action> {
    // Only reached while editing, so the EditState is present.
    let Some(edit) = state.editing.as_ref() else {
        return placeholder(t!(lang, "save-empty"));
    };
    let Some(chips_view) = loaded.save.view_chips() else {
        return placeholder(t!(lang, "save-empty"));
    };
    let folder_idx = crate::dataview::save::shown_folder(&*chips_view, state.folder);
    // Outer Some = the game has the feature, so show its toggle.
    let reg = chips_view.regular_chip_index(folder_idx);
    let regular_supported = reg.is_some();
    let regular_idx = reg.flatten();
    let tag_supported = chips_view.tag_chip_indexes(folder_idx).is_some();
    let fixed_slots = chips_view.fixed_slots();

    // Folder-construction limits for the equipped navi (mega/giga class
    // caps, per-chip copy cap, Regular/Tag memory budgets). `None` for
    // games that don't define them — those stay unrestricted.
    let assets = loaded.assets.as_ref();
    let limits = crate::dataview::build::folder_limits(loaded.save.as_ref(), assets, folder_idx);
    let usage = FolderUsage::scan(loaded.save.as_ref(), loaded.assets.as_ref(), folder_idx);
    // If exactly one Tag chip is picked, a second can only join if the
    // pair's combined MB fits Tag memory; capture the partner's MB so each
    // slot can test its own addition.
    let tag_partner_mb: Option<u32> = match edit.tags.as_slice() {
        [only] => chips_view
            .chip(folder_idx, *only)
            .and_then(|c| assets.chip(c.id))
            .map(|c| c.mb() as u32),
        _ => None,
    };
    let selections = FolderSelections {
        regular: regular_idx,
        tags: match edit.tags.as_slice() {
            [a, b] => Some([*a, *b]),
            _ => None,
        },
    };

    // ----- Left pane: the folder -----
    let folder_size = chips_view.folder_size();
    let filled = (0..folder_size)
        .filter(|&i| chips_view.chip(folder_idx, i).is_some())
        .count();
    let mut folder_rows: Vec<Element<'a, Action>> = Vec::with_capacity(folder_size);
    for slot in 0..folder_size {
        let chip = chips_view.chip(folder_idx, slot);
        let is_regular = regular_idx == Some(slot);
        let is_tag = edit.tags.contains(&slot);
        // This slot's chip MB, for the Regular / Tag memory gates.
        let this_mb = chip.as_ref().and_then(|c| assets.chip(c.id)).map(|c| c.mb());
        // Where the game allows only Standard chips as the Regular or a Tag
        // chip (Star Force), any other chip can't be newly marked.
        let class_ok = !limits.reg_tag_standard_only
            || chip
                .as_ref()
                .and_then(|c| assets.chip(c.id))
                .is_some_and(|c| matches!(c.class(), crate::dataview::rom::ChipClass::Standard));
        // A chip can be made Regular only if its MB fits Regular memory and
        // it isn't already a Tag chip (a chip can't be both); clearing the
        // current Regular is always allowed.
        let reg_fits = match limits.reg_memory {
            Some(cap) => this_mb.is_none_or(|mb| mb <= cap),
            None => true,
        };
        let reg_allowed = is_regular || (!is_tag && reg_fits && class_ok);
        // It can join the Tag pair only if it fits Tag memory on its own
        // (a chip bigger than the whole budget can never be tagged), the
        // pair's combined MB still fits once a partner is picked, and it
        // isn't the Regular chip. Deselecting is always allowed.
        let tag_fits = match limits.tag_memory {
            Some(budget) => {
                let this = this_mb.map(|m| m as u32).unwrap_or(0);
                this <= budget && tag_partner_mb.is_none_or(|partner| partner + this <= budget)
            }
            None => true,
        };
        // A third tag can't be added: once two are picked, only the
        // already-tagged chips stay toggleable (so one can be deselected).
        let tag_allowed = is_tag || (!is_regular && tag_fits && class_ok && edit.tags.len() < 2);
        // A navi/navicust change can lower limits beneath a folder that was
        // legal when it was built. Mark every equivalent chip that
        // contributes to the violation; no arbitrary copy becomes "the" bad
        // one merely because the folder was reordered.
        let issues = usage.issues_for_slot(
            loaded.save.as_ref(),
            loaded.assets.as_ref(),
            folder_idx,
            slot,
            &limits,
            selections,
        );
        // A card in the folder adds a copy of itself the way its library
        // row does (another click, another copy; right-clicked, a Standard
        // up to 5), under the same limits.
        let more = chip.as_ref().filter(|_| assets.chips_are_cards()).and_then(|c| {
            let addable = filled < folder_size
                && limits.id_is_legal(assets, c.id)
                && usage.chip_issues(assets, c.id, &limits, 1).is_empty();
            let standard = assets
                .chip(c.id)
                .is_some_and(|i| matches!(i.class(), crate::dataview::rom::ChipClass::Standard));
            addable.then(|| {
                (
                    Action::AddChip { chip_id: c.id, code: c.code },
                    standard.then_some(Action::AddChipCopies {
                        chip_id: c.id,
                        code: c.code,
                        copies: STANDARD_CARD_COPIES,
                    }),
                )
            })
        });
        folder_rows.push(folder_slot_row(
            lang,
            loaded,
            folder_idx,
            slot,
            chip,
            is_regular,
            regular_supported,
            tag_supported,
            is_tag,
            reg_allowed,
            tag_allowed,
            fixed_slots,
            issues,
            more,
        ));
    }
    // Draggable list: grab a chip row and drop it to reorder. In a packed
    // folder the handler ignores dragging a gap and sends a drop on one to the
    // end of the chips; in a fixed-slot folder gaps move like chips.
    let folder_list = reorder_list(folder_rows, Action::ReorderChips);
    let clear_all = clear_all_button(lang, Action::ClearFolder);
    // "Folder" label, then a smaller count that turns red while the
    // folder is short of the 30 chips a legal folder needs (a folder the
    // game doesn't check can stay short).
    let count = limit_caption(
        t!(
            lang,
            "folder-edit-count",
            count = filled as i64,
            limit = folder_size as i64
        ),
        filled < folder_size && chips_view.folder_checked(folder_idx),
    );
    // The title and count, then at the right the sort (picking one
    // re-orders the folder itself, as the game's does), the tip and Clear
    // all. What doesn't fit wraps onto further lines, whole.
    const TIP_MIN_WIDTH: f32 = 140.0;
    let mut header_row = super::wrap_bar()
        .push(baseline_row([text(t!(lang, "folder-edit-folder")).size(TEXT_BODY).into(), caption_on_baseline(count)]));
    if assets.chips_are_cards() {
        for part in super::components::sort_control_parts(
            lang,
            &LibrarySort::CARDS,
            state.folder_sort,
            library_sort_label,
            Action::FolderSortChanged,
            Some((state.folder_descending, Action::FolderDescendingChanged as fn(bool) -> Action)),
        ) {
            header_row = header_row.push_end(part);
        }
        header_row = header_row
            // The tip's text wraps before anything moves to another line.
            .push_end_shrink(
                text(t!(lang, "folder-edit-copies-tip"))
                    .size(TEXT_CAPTION)
                    .style(muted_text_style),
                TIP_MIN_WIDTH,
            );
    }
    let header_row = header_row.push_end(clear_all);
    // Second line (only for navis with folder limits): mega/dark/giga usage vs
    // their caps (red when over) plus the Regular/Tag memory budgets.
    let stats_row = {
        let mut r = super::wrap_bar().spacing(12.0).line_spacing(2.0);
        // Per-class usage vs cap, red when over. Labels are resolved
        // up front so every `t!` key stays a literal.
        let mega_stat = |l: usize| {
            (
                t!(lang, "folder-edit-mega", used = usage.mega as i64, limit = l as i64),
                usage.mega > l,
            )
        };
        let giga_stat = |l: usize| {
            (
                t!(lang, "folder-edit-giga", used = usage.giga as i64, limit = l as i64),
                usage.giga > l,
            )
        };
        let class_stats = [
            limits.navi_limit.map(|l| {
                (
                    t!(lang, "folder-edit-navi", used = usage.navi as i64, limit = l as i64),
                    usage.navi > l,
                )
            }),
            limits.mega_limit.filter(|_| limits.class_limit_choices.is_none()).map(mega_stat),
            limits.giga_limit.filter(|_| limits.class_limit_choices.is_none()).map(giga_stat),
            limits.dark_limit.map(|l| {
                (
                    t!(lang, "folder-edit-dark", used = usage.dark as i64, limit = l as i64),
                    usage.dark > l,
                )
            }),
        ];
        for (label, over) in class_stats.into_iter().flatten() {
            r = r.push(limit_caption(label, over));
        }
        if let Some([(mega_a, giga_a), (mega_b, giga_b)]) = limits.class_limit_choices {
            for (label, over) in [mega_stat(mega_a), giga_stat(giga_a)] {
                r = r.push(limit_caption(label, over));
            }
            r = r.push(
                text(t!(lang, "folder-edit-limits-or"))
                    .size(TEXT_CAPTION)
                    .style(muted_text_style),
            );
            for (label, over) in [mega_stat(mega_b), giga_stat(giga_b)] {
                r = r.push(limit_caption(label, over));
            }
        }
        if let Some(reg) = limits.reg_memory {
            r = r.push(
                text(t!(lang, "folder-edit-reg-memory", mb = reg as i64))
                    .size(TEXT_CAPTION)
                    .style(muted_text_style),
            );
        }
        if let Some(tag) = limits.tag_memory {
            r = r.push(
                text(t!(lang, "folder-edit-tag-memory", mb = tag as i64))
                    .size(TEXT_CAPTION)
                    .style(muted_text_style),
            );
        }
        r
    };
    let header_col = column![header_row, stats_row].spacing(4);
    let folder_header = container(header_col).width(Fill).padding(style::HEADER_PADDING);
    let folder_pane = editor_pane(folder_header, folder_list);

    // ----- Right pane: the chip library -----
    let chips_have_mb = loaded.assets.chips_have_mb();
    let legal = |id| limits.id_is_legal(assets, id);
    let library = library_pane(lang, loaded, state, legal, |id, name, code, shown| {
        // A full folder and any addition that would violate a folder limit are
        // disabled with the same gray wash. The tooltip explains the reason.
        let full = filled >= folder_size;
        let issues = if full {
            vec![]
        } else {
            usage.chip_issues(loaded.assets.as_ref(), id, &limits, 1)
        };
        let addable = !full && issues.is_empty();
        Some(library_entry_row(
            lang,
            loaded,
            folder_idx,
            id,
            name,
            code,
            shown,
            chips_have_mb,
            issues,
            addable,
        ))
    });
    editor_panes(folder_pane, library)
}

/// The editors' chip library pane: the search and sort header over the
/// matching entries, the IDs `legal` lets in, each row what `row` (id,
/// name, code, row number) makes of it, `None` leaving it out.
pub fn library_pane<'a>(
    lang: &'a LanguageIdentifier,
    loaded: &'a OpenSave,
    state: &'a State,
    legal: impl Fn(usize) -> bool,
    row: impl Fn(usize, String, crate::dataview::save::ChipCode, usize) -> Option<Element<'a, Action>>,
) -> Element<'a, Action> {
    let Some(edit) = state.editing.as_ref() else {
        return placeholder(t!(lang, "save-empty"));
    };
    let filter = edit.library_filter.to_lowercase();
    let mut lib_list = column![].spacing(crate::widgets::row_gap()).padding(0);
    let mut shown = 0usize;
    // Only Star Force's card library offers the direction toggle.
    let descending = state.library_descending && loaded.assets.chips_are_cards();
    for (id, name, code) in sorted_library_entries(loaded, &legal, state.library_sort, descending) {
        if !filter.is_empty() && !name.to_lowercase().contains(filter.as_str()) {
            continue;
        }
        if let Some(entry) = row(id, name, code, shown) {
            lib_list = lib_list.push(entry);
            shown += 1;
        }
    }
    let lib_header = sorted_library_header(
        lang,
        if loaded.assets.chips_are_cards() {
            t!(lang, "folder-edit-search-cards")
        } else {
            t!(lang, "folder-edit-search")
        },
        &edit.library_filter,
        Action::LibraryFilterChanged,
        &library_sorts(loaded.assets.as_ref()),
        state.library_sort,
        library_sort_label,
        Action::LibrarySortChanged,
        loaded
            .assets
            .chips_are_cards()
            .then_some((descending, Action::LibraryDescendingChanged as fn(bool) -> Action)),
    );
    editor_pane(lib_header, crate::widgets::hover_gaps(lib_list))
}

/// chip's full stats (element / code / ATK / MB, like the read-only
/// list) plus Remove / REG / TAG controls (REG/TAG only where the game
/// supports them); empty slots show a muted placeholder.
fn folder_slot_row<'a>(
    lang: &'a LanguageIdentifier,
    loaded: &'a OpenSave,
    folder_idx: usize,
    slot: usize,
    chip: Option<crate::dataview::save::Chip>,
    is_regular: bool,
    regular_supported: bool,
    tag_supported: bool,
    is_tag: bool,
    reg_allowed: bool,
    tag_allowed: bool,
    fixed_slots: bool,
    issues: Vec<BuildViolationKind>,
    more: Option<(Action, Option<Action>)>,
) -> Element<'a, Action> {
    let assets = loaded.assets.as_ref();
    let chips_have_mb = assets.chips_have_mb();
    let chip_id = chip.as_ref().map(|c| c.id);
    let info = chip_id.and_then(|id| assets.chip(id));
    let accent = chip_accent(info.as_deref());
    let tint = chip_tint(info.as_deref());

    let mut inner = row![chip_icon(loaded, chip_id)].spacing(8).align_y(Alignment::Center);
    match chip.as_ref() {
        Some(c) => {
            let name = info
                .as_ref()
                .and_then(|i| i.name())
                .unwrap_or_else(|| "???".to_string());
            let [element, atk, mb] = chip_stat_cells(loaded, Some(folder_idx), c.id, chips_have_mb);
            inner = inner.push(text(name).size(TEXT_BODY).width(Fill)).push(element);
            if !assets.chips_are_cards() {
                inner = inner.push(
                    container(text(c.code.to_string()).size(TEXT_BODY).font(iced::Font::MONOSPACE))
                        .width(Length::Fixed(22.0))
                        .align_x(iced::alignment::Horizontal::Right),
                );
            }
            inner = inner.push(atk).push(mb);
            if regular_supported {
                // Greyed out (no message) when the chip's MB won't fit
                // Regular memory; see render_folder_edit.
                inner = inner.push(edit_toggle_maybe(
                    assets.regular_chip_label(),
                    is_regular,
                    regular_color(assets),
                    reg_allowed.then_some(Action::ToggleRegular { slot }),
                ));
            }
            if tag_supported {
                // Greyed out when joining the Tag pair would bust Tag memory.
                inner = inner.push(edit_toggle_maybe(
                    "TAG",
                    is_tag,
                    tag_color(assets),
                    tag_allowed.then_some(Action::ToggleTag { slot }),
                ));
            }
            // ✕ → remove this chip (back out to the library).
            inner = inner.push(remove_button(Action::RemoveChip { slot }));
        }
        None => {
            inner = inner.push(text("—").size(TEXT_BODY).style(muted_text_style).width(Fill));
        }
    }
    // Drag handle in the far-left gutter (left of the accent stripe) on rows
    // that can be dragged; empty slots of a packed folder can't, and get a
    // same-width spacer so the stripes stay aligned.
    let leading: Option<Element<'a, Action>> = Some(if chip.is_some() || fixed_slots {
        drag_handle()
    } else {
        Space::new().width(Length::Fixed(16.0)).into()
    });
    // Tooltip wraps only the chip content — not the leading grip gutter — so
    // hovering the drag handle doesn't pop the chip card.
    let illegal = !issues.is_empty();
    let issue = render_build_violation_reasons(lang, loaded, &issues);
    let tipped = with_chip_tooltip_issue(loaded, chip_id, tint, issue, inner.padding([3, 12]).into());
    // `more` takes the press, so a row that adds copies drags only by its
    // grip.
    let tipped = match more {
        Some((on_press, on_right)) => {
            let mut area = iced::widget::mouse_area(tipped)
                .on_press(on_press)
                .interaction(iced::mouse::Interaction::Pointer);
            if let Some(on_right) = on_right {
                area = area.on_right_press(on_right);
            }
            area.into()
        }
        None => tipped,
    };
    edit_row_wrap_maybe_danger_text(tipped, accent, slot, leading, illegal)
}

/// One chip+code in the editor's right pane (the library / palette).
/// Shows the chip's stats (element / code / ATK / MB, like the read-only
/// list). The whole row is a click-to-add button that drops this
/// chip+code into the folder. A full folder or a folder-limit violation
/// grays it out and makes it unavailable.
fn library_entry_row<'a>(
    lang: &'a LanguageIdentifier,
    loaded: &'a OpenSave,
    folder_idx: usize,
    chip_id: usize,
    name: String,
    code: crate::dataview::save::ChipCode,
    row_idx: usize,
    chips_have_mb: bool,
    issues: Vec<BuildViolationKind>,
    addable: bool,
) -> Element<'a, Action> {
    let info = loaded.assets.chip(chip_id);
    let issue = if !issues.is_empty() {
        let cards = loaded.assets.chips_are_cards();
        let mut reasons: Vec<String> = vec![];
        for reason in issues
            .iter()
            .map(|&issue| crate::build::library_add_reason_for(lang, issue, cards))
        {
            if !reasons.contains(&reason) {
                reasons.push(reason);
            }
        }
        Some(reasons.join("\n"))
    } else if !addable {
        Some(t!(lang, "folder-cannot-add-full"))
    } else {
        None
    };
    let standard = info
        .as_ref()
        .is_some_and(|i| matches!(i.class(), crate::dataview::rom::ChipClass::Standard));
    let on_right = (addable && standard && loaded.assets.chips_are_cards()).then_some(Action::AddChipCopies {
        chip_id,
        code,
        copies: STANDARD_CARD_COPIES,
    });
    library_row(
        loaded,
        Some(folder_idx),
        chip_id,
        name,
        code,
        row_idx,
        chips_have_mb,
        issue,
        addable.then_some(Action::AddChip { chip_id, code }),
        on_right,
    )
}

/// One library entry: pressing the row sends `on_press`, right-clicking it
/// `on_right`. Without `on_press` it is washed out, `issue` saying why.
/// `folder` is the folder it would go in, for the attack's bonus.
pub fn library_row<'a>(
    loaded: &'a OpenSave,
    folder: Option<usize>,
    chip_id: usize,
    name: String,
    code: crate::dataview::save::ChipCode,
    row_idx: usize,
    chips_have_mb: bool,
    issue: Option<String>,
    on_press: Option<Action>,
    on_right: Option<Action>,
) -> Element<'a, Action> {
    use crate::widgets;
    let info = loaded.assets.chip(chip_id);
    let accent = chip_accent(info.as_deref());
    let tint = chip_tint(info.as_deref());
    let [element, atk, mb] = chip_stat_cells(loaded, folder, chip_id, chips_have_mb);
    let addable = on_press.is_some();

    let mut inner = row![
        chip_icon(loaded, Some(chip_id)),
        text(name).size(TEXT_BODY).width(Fill),
        element
    ];
    if !loaded.assets.chips_are_cards() {
        inner = inner.push(
            container(text(code.to_string()).size(TEXT_BODY).font(iced::Font::MONOSPACE))
                .width(Length::Fixed(22.0))
                .align_x(iced::alignment::Horizontal::Right),
        );
    }
    let inner = inner
        .push(atk)
        .push(mb)
        .spacing(8)
    .align_y(Alignment::Center);

    // The whole row is the add control: clicking anywhere drops this
    // chip+code into the folder. The class-accent stripe rides inside the
    // button as its leading column (flush left — the button carries no
    // padding of its own), so `list_item`'s zebra base paints the full
    // width behind it and the gutter stays tinted even when a chip has no
    // accent. Same composition as `edit_row_wrap` / `card_wrap`, so the
    // library row isn't a bespoke wrapper. ChipCode is Copy.
    let stripe: Element<'a, Action> = container(Space::new())
        .width(Length::Fixed(6.0))
        .height(Length::Fill)
        .style(move |_theme: &iced::Theme| container::Style {
            background: accent.map(iced::Background::Color),
            ..Default::default()
        })
        .into();
    let content = row![stripe, container(inner).width(Fill).padding([3, 12])]
        .height(Length::Shrink)
        .align_y(Alignment::Center);
    let body = button(content).width(Fill).padding(0);
    let body = body.style(widgets::list_item(false, row_idx)).on_press_maybe(on_press);
    // Unavailable choices use a translucent pane-coloured wash over the whole
    // row, whether the folder is full or the addition would violate a limit.
    let row_el: Element<'a, Action> = if addable {
        match on_right {
            Some(action) => iced::widget::mouse_area(body).on_right_press(action).into(),
            None => body.into(),
        }
    } else {
        stack![
            body,
            container(Space::new())
                .width(Fill)
                .height(Fill)
                .style(|theme: &iced::Theme| container::Style {
                    background: Some(iced::Background::Color(iced::Color {
                        a: 0.6,
                        ..theme.palette().background
                    })),
                    ..Default::default()
                }),
        ]
        .into()
    };
    with_chip_tooltip_issue(loaded, Some(chip_id), tint, issue, row_el)
}

fn render_build_violation_reasons(
    lang: &LanguageIdentifier,
    loaded: &OpenSave,
    issues: &[BuildViolationKind],
) -> Option<String> {
    let cards = loaded.assets.chips_are_cards();
    (!issues.is_empty()).then(|| {
        issues
            .iter()
            .copied()
            .map(|issue| crate::build::slot_violation_reason_for(lang, issue, cards))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// The orders the library offers: not by code when the chips have
/// none, nor by MB when they carry none. Star Force's cards offer the
/// game's Card Box orders.
fn library_sorts(assets: &crate::editor::Assets) -> Vec<LibrarySort> {
    if assets.chips_are_cards() {
        return LibrarySort::CARDS.to_vec();
    }
    LibrarySort::ALL
        .into_iter()
        .filter(|s| *s != LibrarySort::Mb || assets.chips_have_mb())
        .collect()
}

/// Localized label for a [`LibrarySort`] picker entry. A free function
/// (not a method) because the enum is save-view *state*, public API in
/// tango-gamesupport, while the strings live in this crate's bundle.
pub fn library_sort_label(sort: LibrarySort, lang: &LanguageIdentifier) -> String {
    match sort {
        LibrarySort::Id => t!(lang, "folder-sort-id"),
        LibrarySort::Name => t!(lang, "folder-sort-name"),
        LibrarySort::Code => t!(lang, "folder-sort-code"),
        LibrarySort::Attack => t!(lang, "folder-sort-attack"),
        LibrarySort::Element => t!(lang, "folder-sort-element"),
        LibrarySort::Mb => t!(lang, "folder-sort-mb"),
        LibrarySort::Hp => t!(lang, "folder-sort-hp"),
        LibrarySort::Hex => t!(lang, "folder-sort-hex"),
        LibrarySort::Abcd => t!(lang, "folder-sort-abcd"),
        LibrarySort::Color => t!(lang, "folder-sort-color"),
        LibrarySort::Number => t!(lang, "folder-sort-number"),
    }
}

/// The library's chip IDs in `sort` order, high to low when `descending`.
pub(super) fn library_order(loaded: &OpenSave, sort: LibrarySort, descending: bool) -> Vec<usize> {
    sorted_library_entries(loaded, &|id| loaded.chip_is_legal(id), sort, descending)
        .into_iter()
        .map(|(id, _, _)| id)
        .collect()
}

/// What a [`LibrarySort`] compares chips by.
struct SortEntry {
    id: usize,
    /// The game's own "ID" order, where the ROM gives one.
    order: usize,
    name_order: usize,
    name: String,
    code: crate::dataview::save::ChipCode,
    atk: u32,
    elem: usize,
    mb: u8,
    color: usize,
    count: usize,
}

impl SortEntry {
    fn new(
        id: usize,
        info: &dyn crate::dataview::rom::Chip,
        name: String,
        code: crate::dataview::save::ChipCode,
        count: usize,
    ) -> Self {
        SortEntry {
            id,
            order: info.library_sort_order().unwrap_or(id),
            name_order: info.library_name_order().unwrap_or(id),
            name,
            code,
            atk: info.library_attack(),
            elem: info.element(),
            mb: info.mb(),
            color: info.library_color(),
            count,
        }
    }
}

/// Sort chips by `sort`, high to low when `descending`. All ties fall back
/// to the game's ID order, then (id, code), so the order stays stable. Like
/// the game's, they stay that way round when `descending`.
fn sort_entries<T>(entries: &mut [T], entry: impl Fn(&T) -> &SortEntry, sort: LibrarySort, descending: bool) {
    type E = SortEntry;
    let cmp: fn(&E, &E) -> Ordering = match sort {
        LibrarySort::Id => |a, b| a.order.cmp(&b.order),
        // The BN folders have no chip HP to sort on; only BCC offers
        // the option, and it sorts its own library.
        LibrarySort::Hp => |_a, _b| Ordering::Equal,
        LibrarySort::Name => |a, b| a.name.cmp(&b.name),
        LibrarySort::Code => |a, b| a.code.cmp(&b.code),
        LibrarySort::Attack => |a, b| a.atk.cmp(&b.atk),
        LibrarySort::Element => |a, b| a.elem.cmp(&b.elem),
        LibrarySort::Mb => |a, b| a.mb.cmp(&b.mb),
        LibrarySort::Hex => |a, b| a.id.cmp(&b.id),
        LibrarySort::Abcd => |a, b| a.name_order.cmp(&b.name_order),
        LibrarySort::Color => |a, b| a.color.cmp(&b.color),
        LibrarySort::Number => |a, b| a.count.cmp(&b.count),
    };
    entries.sort_by(|a, b| {
        let (a, b) = (entry(a), entry(b));
        let ordered = if descending { cmp(b, a) } else { cmp(a, b) };
        ordered
            .then(a.order.cmp(&b.order))
            .then(a.id.cmp(&b.id))
            .then(a.code.cmp(&b.code))
    });
}

/// The shown folder's slots in `sort` order, the empty ones last. Number
/// is the copies in this folder (`func_ov112_021671e4`).
pub(super) fn folder_order(
    loaded: &OpenSave,
    folder: Option<usize>,
    sort: LibrarySort,
    descending: bool,
) -> Vec<usize> {
    let Some(chips_view) = loaded.save.view_chips() else {
        return Vec::new();
    };
    let folder_idx = crate::dataview::save::shown_folder(&*chips_view, folder);
    let chips: Vec<_> = (0..chips_view.folder_size())
        .map(|slot| chips_view.chip(folder_idx, slot))
        .collect();
    let mut rows: Vec<(usize, SortEntry)> = Vec::new();
    for (slot, chip) in chips.iter().enumerate() {
        let Some(chip) = chip else { continue };
        let Some(info) = loaded.assets.chip(chip.id) else { continue };
        let copies = chips.iter().flatten().filter(|c| c.id == chip.id).count();
        let name = info.name().unwrap_or_default();
        rows.push((slot, SortEntry::new(chip.id, &*info, name, chip.code, copies)));
    }
    sort_entries(&mut rows, |(_, entry)| entry, sort, descending);
    let mut order: Vec<usize> = rows.into_iter().map(|(slot, _)| slot).collect();
    let rest: Vec<usize> = (0..chips.len()).filter(|slot| !order.contains(slot)).collect();
    order.extend(rest);
    order
}

/// The library's rows of the IDs `legal` lets in, in `sort` order, high
/// to low when `descending`.
fn sorted_library_entries(
    loaded: &OpenSave,
    legal: &dyn Fn(usize) -> bool,
    sort: LibrarySort,
    descending: bool,
) -> Vec<(usize, String, crate::dataview::save::ChipCode)> {
    use crate::dataview::save::ChipCode;
    let assets = loaded.assets.as_ref();
    let box_counts = match (sort, loaded.save.view_chips()) {
        (LibrarySort::Number, Some(chips_view)) => chips_view.box_counts(),
        _ => Vec::new(),
    };
    let mut rows: Vec<SortEntry> = Vec::new();
    for id in 0..assets.num_chips() {
        if !legal(id) {
            continue;
        }
        let Some(info) = assets.chip(id) else { continue };
        let Some(name) = info.name() else { continue };
        // One row per valid code (e.g. Cannon A / Cannon B / Cannon *).
        // The game/patch legality ranges decide which chip ids are offered;
        // inventory counts do not constrain the editor palette.
        for ch in info.codes() {
            let Some(code) = ChipCode::from_char(ch) else { continue };
            let count = box_counts.get(id).copied().unwrap_or(0);
            rows.push(SortEntry::new(id, &*info, name.clone(), code, count));
        }
    }
    sort_entries(&mut rows, |entry| entry, sort, descending);
    rows.into_iter().map(|e| (e.id, e.name, e.code)).collect()
}

// The folder's class/copy tallies and structured legality answers live with
// the model, in `tango_gamesupport::model::rules`. Re-exported here because
// this is where the panes that render them look.
pub use crate::build::BuildViolationKind;
pub use crate::model::rules::{FolderSelections, FolderUsage};

/// The Regular chip's mark color: Star Force's default card is red, BN's
/// Regular chip pink.
fn regular_color(assets: &dyn crate::dataview::rom::Assets) -> iced::Color {
    if assets.chips_are_cards() {
        iced::Color::from_rgb8(0xfb, 0x18, 0x08)
    } else {
        iced::Color::from_rgb8(0xff, 0x42, 0xa5)
    }
}

/// The Tag chips' mark color: blue for Star Force's tag cards, green for
/// BN's Tag chips.
fn tag_color(assets: &dyn crate::dataview::rom::Assets) -> iced::Color {
    if assets.chips_are_cards() {
        iced::Color::from_rgb8(0x41, 0xa2, 0xe3)
    } else {
        iced::Color::from_rgb8(0x29, 0xa1, 0x21)
    }
}

#[derive(Default)]
pub struct GroupedChip {
    pub count: usize,
    pub is_regular: bool,
    pub has_tag1: bool,
    pub has_tag2: bool,
    /// Raw folder slots represented by this row. Empty for non-folder users
    /// such as Auto Battle Data.
    pub slots: Vec<usize>,
}

// `code = None` skips the code badge (Auto Battle Data slots
// have a chip id but no code). `show_count_cell` toggles the
// leading "N×" column — on for the folder's grouped mode, off
// for ABD.
pub fn chip_row<M: 'static>(
    lang: &LanguageIdentifier,
    loaded: &OpenSave,
    chip_id: Option<usize>,
    code: Option<String>,
    g: &folder::GroupedChip,
    show_count_cell: bool,
    chips_have_mb: bool,
    row_idx: usize,
    issues: Vec<BuildViolationKind>,
    folder: Option<usize>,
) -> Element<'static, M> {
    let info = chip_id.and_then(|id| loaded.assets.chip(id));
    let chip_class = info.as_ref().map(|i| i.class());
    let accent = chip_accent(info.as_deref());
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
    let mb = info.as_ref().map(|i| i.mb()).unwrap_or(0);

    // Name only — chip code lives in its own right-aligned
    // column below so every row's letters line up cleanly with
    // the element / power / MB stats.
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
            regular_color(loaded.assets.as_ref()),
        ));
    }
    // Tag chips come in pairs (tag1 + tag2). For the chip list
    // it's the chip-IS-a-tag-chip status the user cares about,
    // not which slot — collapse both flags into a single "TAG".
    if g.has_tag1 {
        indicator_row = indicator_row.push(badge("TAG1", tag_color(loaded.assets.as_ref())));
    }
    if g.has_tag2 {
        indicator_row = indicator_row.push(badge("TAG2", tag_color(loaded.assets.as_ref())));
    }

    // Right-side stats: fixed-width right-aligned columns so the
    // numbers line up vertically across rows. Both inherit the theme's
    // text color — no hard-coded white/yellow that breaks on light.
    // `code.filter().map(...)` consumes the String into the
    // Text widget so the resulting Element is `'static` (a
    // `&String` borrow would tie the Element to this stack
    // frame). The filter drops empty codes so we don't render a
    // blank fixed-width slot.
    let code_text: Option<Element<'static, M>> = code.filter(|s| !s.is_empty()).map(|code| {
        container(text(code).size(TEXT_BODY).font(iced::Font::MONOSPACE))
            .width(Length::Fixed(22.0))
            .align_x(iced::alignment::Horizontal::Right)
            .into()
    });
    let bonus = chip_id.map_or(0, |id| attack_bonus(loaded, folder, id));
    let power_text: Element<'static, M> = container(text(attack_label(power, bonus)).size(TEXT_BODY))
        .width(Length::Fixed(50.0))
        .align_x(iced::alignment::Horizontal::Right)
        .into();
    let mb_text: Element<'static, M> = if chips_have_mb {
        container(text(if mb > 0 { format!("{mb}MB") } else { String::new() }).size(TEXT_CAPTION))
            .width(Length::Fixed(50.0))
            .align_x(iced::alignment::Horizontal::Right)
            .into()
    } else {
        Space::new().width(Length::Fixed(0.0)).into()
    };

    // Count column on the left for grouped mode. Theme-aware text:
    // full strength for count > 1, muted for count == 1 (since "1×" is
    // visual noise) — both readable on light + dark.
    let mut r = row![].spacing(10).align_y(Alignment::Center);
    if show_count_cell {
        let count_is_one = g.count == 1;
        r = r.push(
            text(format!("{}×", g.count))
                .size(TEXT_BODY)
                .width(Length::Fixed(22.0))
                .style(move |theme: &iced::Theme| iced::widget::text::Style {
                    color: Some(if illegal {
                        theme.palette().danger
                    } else if count_is_one {
                        muted_color(theme)
                    } else {
                        theme.palette().text
                    }),
                }),
        );
    }
    r = r
        .push(icon)
        .push(container(row![title, indicator_row].spacing(8).align_y(Alignment::Center)).width(Length::Fill))
        .push(element_icon);
    if let Some(code_text) = code_text {
        r = r.push(code_text);
    }
    r = r.push(power_text).push(mb_text);

    // With no MB column the damage ends the row: keep it as far off the
    // scrollbar as the editors' rows keep theirs.
    let padding = iced::Padding {
        top: 3.0,
        right: if chips_have_mb { 12.0 } else { 20.0 },
        bottom: 3.0,
        left: 12.0,
    };
    let card = card_wrap_maybe_danger_text(r.padding(padding).into(), accent, row_idx, illegal);
    // Hover tooltip with chip image preview + description.
    // Always rendered when the chip has either; the folder list
    // and Auto Battle Data both want this affordance, so it
    // lives at the bottom of chip_row instead of as a wrapper
    // the callers have to remember to use.
    let Some(id) = chip_id else {
        return card;
    };
    let description = loaded.assets.chip(id).and_then(|info| info.description());
    // Program advances show description only — no standalone chip image.
    let image_handle = if chip_class == Some(crate::dataview::rom::ChipClass::ProgramAdvance) {
        None
    } else {
        loaded.chip_images.get(id).cloned().flatten()
    };
    let issue = render_build_violation_reasons(lang, loaded, &issues);
    chip_popover_with_issue(card, image_handle, description, tint, issue)
}

/// How card art of `source` pixels is filtered when fit into a `fit`-sized
/// logical box: bilinear only when it is drawn smaller than its pixels,
/// nearest when it is drawn at native size or larger.
pub fn card_art_filter(source: (u32, u32), fit: (f32, f32)) -> iced_image::FilterMethod {
    let scale = crate::widgets::pixel_scale();
    let drawn = (fit.0 * scale / source.0.max(1) as f32).min(fit.1 * scale / source.1.max(1) as f32);
    if drawn < 1.0 - 1e-3 {
        iced_image::FilterMethod::Linear
    } else {
        iced_image::FilterMethod::Nearest
    }
}

/// Which of [`crate::editor::loaded::ART_ICON_FACTORS`] the list draws
/// card art at for the current display scale, and the whole multiple it
/// is drawn at: 3/8 below 100%, half at 100%-125%, 3/4 at 150%-175%,
/// the whole art from 200% (2x from 400%, ...). Each is shown one screen
/// pixel per art pixel, so nothing is enlarged.
fn art_icon_level() -> (usize, f32) {
    let scale = crate::widgets::pixel_scale() + 1e-3;
    if scale < 1.0 {
        (0, 1.0)
    } else if scale < 1.5 {
        (1, 1.0)
    } else if scale < 2.0 {
        (2, 1.0)
    } else {
        (3, (scale / 2.0).floor().max(1.0))
    }
}

/// The handle a chip's list icon draws: its card art at the size for the
/// current display scale when it has one, else its sprite icon.
pub fn chip_icon_handle(loaded: &OpenSave, id: usize) -> Option<iced_image::Handle> {
    match loaded.chip_art_icons.get(id) {
        Some(Some(icons)) => Some(art_icon_handle(icons)),
        _ => loaded.chip_icons.get(id).cloned().flatten(),
    }
}

/// The one of card art's list icons (see
/// [`crate::editor::loaded::art_icons`]) drawn at the current display
/// scale.
pub fn art_icon_handle(icons: &[iced_image::Handle; 4]) -> iced_image::Handle {
    icons[art_icon_level().0].clone()
}

/// The logical box a chip icon is drawn in: small sprites keep the
/// 28x28 box; card art icons take their pixel size at this scale.
pub fn chip_icon_box(loaded: &OpenSave) -> (f32, f32) {
    let (level, multiple) = art_icon_level();
    let scale = crate::widgets::pixel_scale();
    loaded
        .chip_art_icons
        .iter()
        .flatten()
        .find_map(|icons| sprite_dimensions(&icons[level]))
        .map(|(w, h)| (w as f32 * multiple / scale, h as f32 * multiple / scale))
        .unwrap_or((28.0, 28.0))
}

/// A chip's list icon in its [`chip_icon_box`], centred in a cell at
/// least 28x28 so rows keep the sprite rows' spacing when the art is
/// drawn smaller; empty (`None`) renders the bare cell so empty rows keep
/// the same height as filled ones.
fn icon_element<M: 'static>(loaded: &OpenSave, chip_id: Option<usize>) -> Element<'static, M> {
    icon_cell(loaded, chip_id.and_then(|id| chip_icon_handle(loaded, id)))
}

/// A list icon's `handle` in the cell [`icon_element`] draws, for rows
/// whose art isn't a chip of the loaded game; `None` is the bare cell.
pub fn icon_cell<M: 'static>(loaded: &OpenSave, handle: Option<iced_image::Handle>) -> Element<'static, M> {
    let fit = chip_icon_box(loaded);
    let icon: Element<'static, M> = match handle {
        Some(h) => crate::widgets::pixel_snap(
            Image::new(h.clone())
                .width(Length::Fixed(fit.0))
                .height(Length::Fixed(fit.1))
                .filter_method(card_art_filter(sprite_dimensions(&h).unwrap_or((28, 28)), fit))
                .content_fit(ContentFit::Contain),
        ),
        None => Space::new().into(),
    };
    container(icon)
        .width(Length::Fixed(fit.0.max(28.0)))
        .height(Length::Fixed(fit.1.max(28.0)))
        .center_x(Length::Fixed(fit.0.max(28.0)))
        .center_y(Length::Fixed(fit.1.max(28.0)))
        .into()
}

/// Screen pixels per art pixel in the card popover: 2 up to 175% display
/// scale, then one more per 50% (3 from 175%, 4 from 225%, ...).
fn popover_art_multiple() -> f32 {
    (2.0 * crate::widgets::pixel_scale() - 0.5 + 1e-3).floor().max(2.0)
}

/// Accent color for the left edge of a chip row. None = no accent (the
/// row reads as a default chip with no class adornment).
pub fn class_accent(class: Option<crate::dataview::rom::ChipClass>, dark: bool) -> Option<iced::Color> {
    if dark {
        return Some(iced::Color::from_rgb8(0x4a, 0x55, 0x82));
    }
    match class {
        Some(crate::dataview::rom::ChipClass::Mega) => Some(iced::Color::from_rgb8(0x44, 0x7f, 0xa4)),
        Some(crate::dataview::rom::ChipClass::Giga) => Some(iced::Color::from_rgb8(0xc7, 0x53, 0x53)),
        _ => None,
    }
}

/// [`class_accent`] for a chip from the ROM, plus a stripe for SF3's
/// White cards (Standard by every rule, which stay unstriped).
pub fn chip_accent(info: Option<&(dyn crate::dataview::rom::Chip + '_)>) -> Option<iced::Color> {
    match info.and_then(|i| i.standard_color()) {
        Some(crate::dataview::rom::StandardColor::White) => Some(iced::Color::from_rgb8(0xc0, 0xc0, 0xc0)),
        _ => chip_tint(info),
    }
}

/// The popover tint for a chip from the ROM: its class color only, so
/// Standard chips keep the plain popover even where they're striped.
pub fn chip_tint(info: Option<&(dyn crate::dataview::rom::Chip + '_)>) -> Option<iced::Color> {
    class_accent(info.map(|i| i.class()), info.is_some_and(|i| i.dark()))
}

/// 28×28 chip icon. Empty (`None`) renders a same-sized spacer so empty
/// rows keep the same height as filled ones.
pub fn chip_icon<'a>(loaded: &'a OpenSave, chip_id: Option<usize>) -> Element<'a, Action> {
    icon_element(loaded, chip_id)
}

/// Build the chip popover — scaled artwork above its description — and wrap
/// `inner` with it as a follow-cursor tooltip. Returns `inner` unchanged when
/// the chip has neither artwork nor a description. `accent` tints the popover
/// background to match the chip's class stripe.
pub fn chip_popover<'a, M: 'a>(
    inner: Element<'a, M>,
    image_handle: Option<(u32, u32, iced_image::Handle)>,
    description: Option<String>,
    accent: Option<iced::Color>,
) -> Element<'a, M> {
    chip_popover_with_issue(inner, image_handle, description, accent, None)
}

/// [`chip_popover`] with a compact dot-led legality message below the normal
/// artwork/description card. The warning is wrapped narrowly so it cannot
/// stretch or rearrange the preview above it.
pub fn chip_popover_with_issue<'a, M: 'a>(
    inner: Element<'a, M>,
    image_handle: Option<(u32, u32, iced_image::Handle)>,
    description: Option<String>,
    accent: Option<iced::Color>,
    issue: Option<String>,
) -> Element<'a, M> {
    detail_popover_with_issue(inner, image_handle, description, accent, issue)
}

/// Shared artwork/description popover with the save editor's standard plain
/// red legality dot. Chips, patch cards, NaviCust parts, and BCC deck cards all
/// use this so every red subject explains itself the same way on hover.
pub fn detail_popover_with_issue<'a, M: 'a>(
    inner: Element<'a, M>,
    image_handle: Option<(u32, u32, iced_image::Handle)>,
    description: Option<String>,
    accent: Option<iced::Color>,
    issue: Option<String>,
) -> Element<'a, M> {
    if description.is_none() && image_handle.is_none() && issue.is_none() {
        return inner;
    }
    let mut tip = column![].spacing(6);
    if let Some((w, h, h_handle)) = image_handle {
        tip = tip.push(
            Image::new(h_handle)
                .width(Length::Fixed(w as f32 * popover_art_multiple() / crate::widgets::pixel_scale()))
                .height(Length::Fixed(h as f32 * popover_art_multiple() / crate::widgets::pixel_scale()))
                .filter_method(iced_image::FilterMethod::Nearest)
                .content_fit(ContentFit::Contain),
        );
    }
    if let Some(desc) = description {
        // One text widget per line: a single widget can swallow the
        // newlines depending on shaping, and a description's line
        // breaks are authored (BCC's card text).
        for line in desc.lines() {
            tip = tip.push(text(line.to_string()).size(TEXT_CAPTION));
        }
    }
    if let Some(issue) = issue {
        // Callers join distinct legality findings with newlines. Give each
        // finding its own dot, then wrap only that finding's text beneath it.
        for issue in issue.lines() {
            let mut warning = column![].spacing(2);
            for line in wrap_issue_line(issue) {
                warning = warning.push(text(line).size(TEXT_CAPTION));
            }
            tip = tip.push(
                row![crate::widgets::error_dot::<M>(), warning]
                    .spacing(6)
                    .align_y(Alignment::Start),
            );
        }
    }
    tooltip(
        inner,
        // In a layer of its own, so an open dropdown's text doesn't show
        // through it (see `on_top`).
        super::on_top::on_top(container(tip).padding(8).style(chip_tooltip_style(accent))),
        tooltip::Position::FollowCursor,
    )
    .gap(8)
    .into()
}

/// Wrap one localized warning without forcing the tooltip to a fixed width.
/// Each returned string is its own text widget, matching the authored-line
/// treatment used by chip descriptions below.
fn wrap_issue_line(line: &str) -> Vec<String> {
    const MAX_CHARS: usize = 36;
    let mut lines = vec![];
    let mut current = String::new();
    for word in line.split_whitespace() {
        let word_len = word.chars().count();
        if word_len > MAX_CHARS {
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            // CJK sentences commonly contain no spaces. Chunk such a token by
            // character so localized warnings keep the same compact panel.
            let mut chars = word.chars().peekable();
            while chars.peek().is_some() {
                let chunk: String = chars.by_ref().take(MAX_CHARS).collect();
                if chars.peek().is_some() {
                    lines.push(chunk);
                } else {
                    current = chunk;
                }
            }
            continue;
        }
        let joined_len = current.chars().count() + usize::from(!current.is_empty()) + word_len;
        if !current.is_empty() && joined_len > MAX_CHARS {
            lines.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Wrap `inner` so hovering anywhere over it shows the chip's full
/// image and description (the read-only list's chip popover). No-op
/// when the chip has neither, or for an empty slot.
pub fn with_chip_tooltip<'a>(
    loaded: &'a OpenSave,
    chip_id: Option<usize>,
    accent: Option<iced::Color>,
    inner: Element<'a, Action>,
) -> Element<'a, Action> {
    with_chip_tooltip_issue(loaded, chip_id, accent, None, inner)
}

/// [`with_chip_tooltip`] with a localized legality explanation prepended.
/// Unlike the ordinary helper, an issue always produces a tooltip even when
/// the chip has no artwork or description.
pub fn with_chip_tooltip_issue<'a>(
    loaded: &'a OpenSave,
    chip_id: Option<usize>,
    accent: Option<iced::Color>,
    issue: Option<String>,
    inner: Element<'a, Action>,
) -> Element<'a, Action> {
    let Some(id) = chip_id else { return inner };
    let info = loaded.assets.chip(id);
    let description = info.as_ref().and_then(|i| i.description());
    // Program advances have no meaningful standalone artwork, so their
    // popover is description-only.
    let is_pa = info
        .as_ref()
        .is_some_and(|i| i.class() == crate::dataview::rom::ChipClass::ProgramAdvance);
    let image_handle = if is_pa {
        None
    } else {
        loaded.chip_images.get(id).cloned().flatten()
    };
    detail_popover_with_issue(inner, image_handle, description, accent, issue)
}

/// A sprite handle's size in pixels (`None` for an undecoded one).
pub fn sprite_dimensions(h: &iced_image::Handle) -> Option<(u32, u32)> {
    match h {
        iced_image::Handle::Rgba { width, height, .. } => Some((*width, *height)),
        _ => None,
    }
}

/// The logical size that draws `source` sprite pixels at the whole
/// multiple that is at least native size: 1x at 100%, 2x from 125% to
/// 200%, 3x past that, so nearest filtering keeps every pixel the same
/// size at any UI scale.
fn sprite_side(source: u32) -> f32 {
    crate::widgets::whole_pixel_size(source, source as f32)
}

/// A small sprite (element icon, card mark) at a whole-pixel scale.
fn sprite<M: 'static>(h: &iced_image::Handle) -> Element<'static, M> {
    let (w, h_px) = sprite_dimensions(h).unwrap_or((14, 14));
    crate::widgets::pixel_snap(
        Image::new(h.clone())
            .width(Length::Fixed(sprite_side(w)))
            .height(Length::Fixed(sprite_side(h_px)))
            .filter_method(iced_image::FilterMethod::Nearest)
            .content_fit(ContentFit::Fill),
    )
}

/// The logical width of [`element_cell`] and the gap between its icons:
/// the element plus the most marks any chip carries, whatever a row holds.
fn element_cell_size(loaded: &OpenSave) -> (f32, f32) {
    // Every element icon and mark of a game shares one size; take it
    // from any of them.
    let source = loaded
        .element_icons
        .values()
        .next()
        .and_then(sprite_dimensions)
        .map_or(14, |(w, _)| w);
    let side = sprite_side(source);
    let gap = side / source as f32 * 2.0;
    let slots = 1 + loaded.max_chip_marks;
    (slots as f32 * side + (slots - 1) as f32 * gap, gap)
}

/// The room a row's [`element_cell`] takes.
pub fn element_cell_width(loaded: &OpenSave) -> f32 {
    element_cell_size(loaded).0
}

/// The element icon and, after it, the chip's marks (Star Force's sword,
/// break and wind), all at one whole-pixel scale with a two-pixel gap.
/// The cell is as wide as the element plus the most marks any chip
/// carries, so the columns after stay lined up; rows without an element
/// keep the same width.
pub fn element_cell<M: 'static>(
    loaded: &OpenSave,
    element_id: Option<usize>,
    chip_id: Option<usize>,
) -> Element<'static, M> {
    let element = element_id.and_then(|id| loaded.element_icons.get(&id));
    let source = element
        .or_else(|| loaded.element_icons.values().next())
        .and_then(sprite_dimensions)
        .map_or(14, |(w, _)| w);
    let side = sprite_side(source);
    let (width, gap) = element_cell_size(loaded);
    let marks = chip_id.and_then(|id| loaded.chip_marks.get(id)).into_iter().flatten();
    let mut cell = row![].spacing(gap).align_y(Alignment::Center);
    cell = cell.push(match element {
        Some(h) => sprite(h),
        None => Space::new().width(Length::Fixed(side)).into(),
    });
    for h in marks {
        cell = cell.push(sprite(h));
    }
    container(cell).width(Length::Fixed(width)).into()
}

/// What the save adds to chip `id`'s attack in `folder` (none outside a
/// folder).
fn attack_bonus(loaded: &OpenSave, folder: Option<usize>, id: usize) -> u32 {
    let Some(folder) = folder else {
        return 0;
    };
    loaded
        .save
        .view_chips()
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

/// Element-icon / ATK / MB stat cells shared by both editor panes,
/// matching the read-only chip list's columns. The MB cell collapses to
/// nothing when the game doesn't use MB. `folder` is the folder the chip
/// sits in or would go in, for the attack's bonus.
pub fn chip_stat_cells<'a>(
    loaded: &'a OpenSave,
    folder: Option<usize>,
    chip_id: usize,
    chips_have_mb: bool,
) -> [Element<'a, Action>; 3] {
    let info = loaded.assets.chip(chip_id);
    let element = element_cell(loaded, info.as_ref().map(|i| i.element()), Some(chip_id));
    let power = info.as_ref().map(|i| i.attack_power()).unwrap_or(0);
    let mb = info.as_ref().map(|i| i.mb()).unwrap_or(0);
    let bonus = attack_bonus(loaded, folder, chip_id);
    let atk: Element<'a, Action> = container(text(attack_label(power, bonus)).size(TEXT_BODY))
        .width(Length::Fixed(46.0))
        .align_x(iced::alignment::Horizontal::Right)
        .into();
    let mb_cell: Element<'a, Action> = if chips_have_mb {
        container(text(if mb > 0 { format!("{mb}MB") } else { String::new() }).size(TEXT_CAPTION))
            .width(Length::Fixed(42.0))
            .align_x(iced::alignment::Horizontal::Right)
            .into()
    } else {
        Space::new().into()
    };
    [element, atk, mb_cell]
}

/// Tooltip chrome for chip hovers — same shape as
/// [`tooltip_style`](super::tooltip_style) but takes the chip's class
/// accent so mega / giga / dark chips get a background that matches
/// the row's left-edge stripe. Standard chips (accent = None) fall
/// back to the default near-black tooltip.
pub fn chip_tooltip_style(accent: Option<iced::Color>) -> impl Fn(&iced::Theme) -> container::Style {
    move |_theme: &iced::Theme| {
        let bg = accent.unwrap_or(iced::Color::BLACK);
        container::Style {
            background: Some(iced::Background::Color(bg)),
            text_color: Some(iced::Color::WHITE),
            border: iced::Border {
                radius: 4.0.into(),
                width: 1.0,
                color: iced::Color::from_rgba8(255, 255, 255, 0.2),
            },
            ..Default::default()
        }
    }
}

struct ClipboardRow {
    /// Present only in grouped mode.
    count: Option<usize>,
    chip: Option<crate::dataview::save::Chip>,
    name: String,
    suffix: String,
}

/// Materialize the folder once into the rows shared by its plain-text and
/// HTML clipboard representations.
fn clipboard_rows(loaded: &OpenSave, opts: RenderOpts) -> Option<Vec<ClipboardRow>> {
    let assets = loaded.assets.as_ref();
    let chips_view = loaded.save.view_chips()?;
    let folder_idx = crate::dataview::save::shown_folder(&*chips_view, opts.folder);
    // Read-only display treats "unsupported" and "unset" the same.
    let regular_idx = chips_view.regular_chip_index(folder_idx).flatten();
    let tag_idxs = chips_view.tag_chip_indexes(folder_idx).flatten();

    let chips: Vec<Option<crate::dataview::save::Chip>> = (0..chips_view.folder_size())
        .map(|i| chips_view.chip(folder_idx, i))
        .collect();

    let rows = if opts.folder_grouped {
        let mut grouped_map: indexmap::IndexMap<Option<crate::dataview::save::Chip>, GroupedChip> =
            indexmap::IndexMap::new();
        for (i, chip) in chips.iter().enumerate() {
            let g = grouped_map.entry(chip.clone()).or_default();
            g.count += 1;
            if regular_idx == Some(i) {
                g.is_regular = true;
            }
            if let Some(t) = tag_idxs {
                if t[0] == i {
                    g.has_tag1 = true;
                }
                if t[1] == i {
                    g.has_tag2 = true;
                }
            }
        }
        grouped_map
            .into_iter()
            .map(|(chip, g)| clipboard_row(assets, Some(g.count), chip, &g))
            .collect()
    } else {
        chips
            .into_iter()
            .enumerate()
            .map(|(i, chip)| {
                let [has_tag1, has_tag2] = tag_idxs.map(|t| [t[0] == i, t[1] == i]).unwrap_or([false, false]);
                let grouped = GroupedChip {
                    count: 1,
                    is_regular: regular_idx == Some(i),
                    has_tag1,
                    has_tag2,
                    slots: vec![],
                };
                clipboard_row(assets, None, chip, &grouped)
            })
            .collect()
    };
    Some(rows)
}

fn clipboard_row(
    assets: &dyn crate::dataview::rom::Assets,
    count: Option<usize>,
    chip: Option<crate::dataview::save::Chip>,
    grouped: &GroupedChip,
) -> ClipboardRow {
    let name = chip
        .as_ref()
        .and_then(|chip| assets.chip(chip.id))
        .and_then(|info| info.name())
        .unwrap_or_else(|| if chip.is_some() { "???" } else { "---" }.to_string());
    let mut suffix = String::new();
    if chip.is_some() {
        if grouped.is_regular {
            suffix.push_str(&format!("[{}]", assets.regular_chip_label()));
        }
        if grouped.has_tag1 {
            suffix.push_str("[TAG1]");
        }
        if grouped.has_tag2 {
            suffix.push_str("[TAG2]");
        }
    }
    ClipboardRow {
        count,
        chip,
        name,
        suffix,
    }
}

/// The folder tab as TSV text for clipboard "copy as text".
pub fn as_text(loaded: &OpenSave, opts: RenderOpts) -> Option<String> {
    let rows = clipboard_rows(loaded, opts)?;
    let mut out = String::new();
    for row in rows {
        if let Some(count) = row.count {
            out.push_str(&count.to_string());
            out.push('\t');
        }
        out.push_str(&row.name);
        if let Some(chip) = row.chip {
            if !loaded.assets.chips_are_cards() {
                out.push('\t');
                out.push_str(&chip.code.to_string());
            }
            if !row.suffix.is_empty() {
                out.push('\t');
                out.push_str(&row.suffix);
            }
        }
        out.push('\n');
    }
    Some(out)
}

/// The folder tab as a rich clipboard fragment. Each chip icon is a cropped
/// PNG embedded directly in the markup, so the clipboard does not depend on
/// temporary files or externally reachable URLs.
pub fn as_html(loaded: &OpenSave, opts: RenderOpts) -> Option<String> {
    let rows = clipboard_rows(loaded, opts)?;
    let mut icons = HashMap::<usize, String>::new();
    let mut out = String::from(r#"<table><tbody>"#);
    for row in rows {
        out.push_str("<tr>");

        if let Some(count) = row.count {
            out.push_str(r#"<td>"#);
            out.push_str(&count.to_string());
            out.push_str("</td>");
        }

        out.push_str(r#"<td>"#);
        if let Some(chip) = row.chip.as_ref() {
            if !icons.contains_key(&chip.id) {
                if let Some(url) = chip_icon_data_url(loaded, chip.id) {
                    icons.insert(chip.id, url);
                }
            }
            if let Some(url) = icons.get(&chip.id) {
                out.push_str(r#"<img alt="" width="14" height="14" src=""#);
                out.push_str(url);
                out.push_str(r#""> "#);
            }
        }
        out.push_str(&html_escape(&row.name));
        out.push_str("</td>");

        if let Some(chip) = row.chip {
            if !loaded.assets.chips_are_cards() {
                out.push_str(r#"<td>"#);
                out.push_str(&html_escape(&chip.code.to_string()));
                out.push_str("</td>");
            }

            out.push_str(r#"<td>"#);
            out.push_str(&row.suffix);
            out.push_str("</td>");
        }

        out.push_str("</tr>");
    }
    out.push_str("</tbody></table>");
    Some(out)
}

fn chip_icon_data_url(loaded: &OpenSave, chip_id: usize) -> Option<String> {
    let icon = loaded.assets.chip(chip_id)?.icon();
    // Match the 14x14 crop used by the live folder view. Be defensive for
    // patched ROMs that publish an unexpectedly small icon.
    let icon = if icon.width() >= 15 && icon.height() >= 15 {
        image::imageops::crop_imm(&icon, 1, 1, 14, 14).to_image()
    } else {
        icon
    };
    png_data_url(icon)
}

fn png_data_url(icon: image::RgbaImage) -> Option<String> {
    let mut png = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(icon)
        .write_to(&mut png, image::ImageFormat::Png)
        .ok()?;
    let mut url = String::from("data:image/png;base64,");
    BASE64.encode_string(png.into_inner(), &mut url);
    Some(url)
}

fn html_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod clipboard_tests {
    use super::*;

    #[test]
    fn escapes_chip_names_for_html() {
        assert_eq!(
            html_escape("A&B <C> \"D\" 'E'"),
            "A&amp;B &lt;C&gt; &quot;D&quot; &#39;E&#39;"
        );
    }

    #[test]
    fn embeds_icons_as_png_data_urls() {
        let icon = image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]));
        let url = png_data_url(icon).unwrap();
        let encoded = url.strip_prefix("data:image/png;base64,").unwrap();
        let png = BASE64.decode(encoded).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    }
}
