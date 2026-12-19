use std::{cmp::Ordering, collections::HashMap, io::Cursor};

use super::*;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use sweeten::widget::{column, row};

pub fn render_folder<M: 'static>(lang: &LanguageIdentifier, loaded: &OpenSave, opts: RenderOpts) -> Element<'static, M> {
    render_folder_with(lang, loaded, opts, vec![])
}

/// A row a game lists after the folder's own cards: SF3's White Cards
/// and Brother cards, which the game's folder screen puts at the end of
/// every folder (owner, 2026-12-14). `item` is a card by ID with its mark,
/// or a picture of the game's own (a Brother card); either is grayed out
/// when switched off (its `dimmed`). A picture's row shows `name` and
/// its list icon `icons`; `accent` is its row's stripe. In the editor,
/// a click on the row sends `switch` (turning it on or off, as a click
/// on a folder card adds a copy), and `edit` is the button in the ✕'s
/// place, which goes to the item's own tab, with its hover text.
pub struct FolderExtra {
    pub item: StripItem,
    /// A picture row's names, comma-separated, each muted (gray) when
    /// `true`: a nameless Brother's "(no name)".
    pub name: Vec<(String, bool)>,
    pub icons: Option<crate::editor::loaded::ArtIcons>,
    pub accent: Option<iced::Color>,
    /// How many of it the row stands for (Brothers alike stack), shown
    /// as the grouped list's count.
    pub count: usize,
    pub switch: Option<Action>,
    pub edit: Option<(Action, String)>,
    /// A game picture for a picture row's state, as (width, height,
    /// handle): the folder screen's EQUIPD label on a Brother card, lit
    /// or not (owner, 2026-12-15). In the edit row it sits where a
    /// card's mark does and switches the row; in the list, after the
    /// names.
    pub badge: Option<(u32, u32, iced_image::Handle)>,
}

/// The ticks that show the White Cards and the Brother cards after a
/// folder's cards in the editor, each while the folder has that kind
/// (`has_white_cards`, `has_brother_cards`), at the Mega / Giga counts'
/// size so their line keeps its height, the box's border and corners
/// scaled down with it (owner, 2026-12-16).
pub fn extras_ticks<'a>(
    lang: &LanguageIdentifier,
    state: &State,
    has_white_cards: bool,
    has_brother_cards: bool,
) -> Vec<Element<'a, Action>> {
    let tick = small_tick;
    let mut ticks = vec![];
    if has_white_cards {
        ticks.push(tick(
            state.folder_show_white_cards,
            t!(lang, "sf3-folder-show-white-cards"),
            Action::ToggleFolderShowWhiteCards,
        ));
    }
    if has_brother_cards {
        ticks.push(tick(
            state.folder_show_brother_cards,
            t!(lang, "sf3-folder-show-brother-cards"),
            Action::ToggleFolderShowBrotherCards,
        ));
    }
    ticks
}

/// A caption-size tick, for the line under a pane's title.
pub fn small_tick<'a>(on: bool, label: String, toggle: fn(bool) -> Action) -> Element<'a, Action> {
    crate::widgets::sized_checkbox(on, label, TEXT_CAPTION, TEXT_CAPTION, toggle)
}

/// A game picture's logical size, scaled as the element icons and card
/// marks are (owner, 2026-12-15): twice its pixels from 100 %, three
/// times from 175 %, whole screen pixels each.
pub fn game_picture_size(w: u32, h: u32) -> (f32, f32) {
    game_picture_size_down(w, h, 0)
}

/// [`game_picture_size`] `down` whole multiples smaller, never under 1×
/// (a small field's picture: the Overview's folder picker, owner,
/// 2026-12-16).
pub fn game_picture_size_down(w: u32, h: u32, down: u32) -> (f32, f32) {
    (sprite_side_down(w, down), sprite_side_down(h, down))
}

/// A game picture at [`game_picture_size`], nearest neighbour, on whole
/// screen pixels.
pub fn game_picture<'a, M: 'a>(picture: (u32, u32, iced_image::Handle)) -> Element<'a, M> {
    game_picture_down(picture, 0)
}

/// [`game_picture`] at [`game_picture_size_down`].
pub fn game_picture_down<'a, M: 'a>(picture: (u32, u32, iced_image::Handle), down: u32) -> Element<'a, M> {
    let (w, h, handle) = picture;
    let (width, height) = game_picture_size_down(w, h, down);
    crate::widgets::pixel_snap(
        iced_image::Image::new(handle)
            .width(Length::Fixed(width))
            .height(Length::Fixed(height))
            .filter_method(iced_image::FilterMethod::Nearest)
            .content_fit(ContentFit::Fill),
    )
}

impl FolderExtra {
    fn dimmed(&self) -> bool {
        match &self.item {
            StripItem::Card(_, _, dimmed) | StripItem::Picture { dimmed, .. } => *dimmed,
        }
    }
}

/// Whether `extras` hold White Cards (cards by ID) and Brother cards
/// (pictures): which of the Show ticks the folder has.
fn extra_kinds(extras: &[FolderExtra]) -> (bool, bool) {
    let has_white_cards = extras.iter().any(|e| matches!(e.item, StripItem::Card(..)));
    let has_brother_cards = extras.iter().any(|e| matches!(e.item, StripItem::Picture { .. }));
    (has_white_cards, has_brother_cards)
}

/// The `extras` the Show White Cards and Show Brother cards ticks in
/// `state` leave in, in their order.
fn shown_extras(mut extras: Vec<FolderExtra>, state: &State) -> Vec<FolderExtra> {
    extras.retain(|e| match e.item {
        StripItem::Card(..) => state.folder_show_white_cards,
        StripItem::Picture { .. } => state.folder_show_brother_cards,
    });
    extras
}

/// `extras` side by side as the folder lists them, with how many each
/// row stands for: grouped, the same card with the same mark and switch
/// one row (the White Cards a set holds twice); a picture is its own.
fn extra_rows(extras: Vec<FolderExtra>, grouped: bool) -> Vec<(FolderExtra, usize)> {
    let mut rows: Vec<(FolderExtra, usize)> = vec![];
    for extra in extras {
        if grouped {
            if let StripItem::Card(id, mark, dimmed) = &extra.item {
                let same = rows.iter_mut().find(|(o, _)| match &o.item {
                    StripItem::Card(o_id, o_mark, o_dimmed) => {
                        o_id == id && o_dimmed == dimmed && o_mark.map(|m| m.label) == mark.map(|m| m.label)
                    }
                    _ => false,
                });
                if let Some((_, count)) = same {
                    *count += extra.count;
                    continue;
                }
            }
        }
        let count = extra.count;
        rows.push((extra, count));
    }
    rows
}

/// [`render_folder`] with the game's `extras` listed after the folder's
/// own cards.
pub fn render_folder_with<M: 'static>(
    lang: &LanguageIdentifier,
    loaded: &OpenSave,
    opts: RenderOpts,
    extras: Vec<FolderExtra>,
) -> Element<'static, M> {
    let grouped = opts.folder_grouped;
    let Some((mut body, mut visible_idx, folder_idx)) = view_card_rows(lang, loaded, opts, false) else {
        return placeholder(t!(lang, "save-empty"));
    };
    // The game's own rows after the folder's cards, grayed out while
    // switched off.
    for (extra, count) in extra_rows(extras, grouped) {
        body = body.push(extra_view_row(lang, loaded, extra, count, grouped, visible_idx, folder_idx, None));
        visible_idx += 1;
    }
    // Rows are flush to the pane edges; the outer scrollable in
    // `view` handles vertical overflow once total content exceeds
    // the available height.
    container(crate::widgets::hover_gaps(body))
        .width(Fill)
        .style(crate::widgets::pane)
        .round_clip()
        .into()
}

/// A folder shown read-only while editing (one showing its
/// Transformation Archive's cards): the folder's box as the editor draws
/// it, its title and under it Group by card and the Show ticks, then the
/// cards, and the White Cards and Brother cards with their switches, as
/// those stay the save's to turn on and off (owner, 2026-12-16).
pub fn render_folder_read_only_edit<'a>(
    lang: &'a LanguageIdentifier,
    loaded: &'a OpenSave,
    state: &'a State,
    opts: RenderOpts,
    extras: Vec<FolderExtra>,
) -> Element<'a, Action> {
    let Some((body, visible_idx, folder_idx)) = view_card_rows::<Action>(lang, loaded, opts, true) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let (has_white_cards, has_brother_cards) = extra_kinds(&extras);
    let mut rows: Vec<Element<'a, Action>> = vec![body.into()];
    // Laid out and grouped as the cards above them are, the White Cards
    // stacking with Group by card (owner, 2026-12-16); a click switches
    // one on or off, as its edit row's does.
    let shown = shown_extras(extras, state);
    for (i, (extra, count)) in extra_rows(shown, opts.folder_grouped).into_iter().enumerate() {
        let switch = extra.switch.clone();
        // Its edit button at the end, in the room the cards above keep
        // for it (owner, 2026-12-16).
        let edit = extra.edit.clone().map(|(action, tip)| edit_button(action, tip));
        let row = extra_view_row(lang, loaded, extra, count, opts.folder_grouped, visible_idx + i, folder_idx, edit);
        rows.push(clickable(row, switch, None));
    }
    let list = crate::widgets::hover_gaps(
        iced::widget::Column::with_children(rows)
            .spacing(crate::widgets::row_gap())
            .width(Fill),
    );
    let count = loaded
        .save
        .view_chips(loaded.assets.as_ref())
        .map(|v| {
            let size = v.folder_size();
            let filled = (0..size).filter(|&i| v.chip(folder_idx, i).is_some()).count();
            limit_caption(
                t!(lang, "folder-edit-count", count = filled as i64, limit = size as i64),
                false,
            )
        });
    let title = super::wrap_bar().push(baseline_row(
        std::iter::once(text(t!(lang, "folder-edit-folder")).size(TEXT_BODY).into())
            .chain(count.map(caption_on_baseline)),
    ));
    let mut ticks = super::wrap_bar().spacing(12.0).line_spacing(2.0).push(small_tick(
        state.folder_grouped,
        t!(lang, "folder-group-cards"),
        Action::ToggleFolderGrouped,
    ));
    for tick in extras_ticks(lang, state, has_white_cards, has_brother_cards) {
        ticks = ticks.push(tick);
    }
    // The title line as tall as an edited folder's, which its sort and
    // Clear all buttons set (owner, 2026-12-16).
    let title = container(title)
        .height(iced::Length::Fixed(TEXT_BODY * 1.3 + 2.0 * style::CONTROL_PADDING[0]))
        .align_y(iced::alignment::Vertical::Center);
    let header = container(column![title, ticks].spacing(4))
        .width(Fill)
        .padding(style::HEADER_PADDING);
    editor_pane(header, list)
}

/// The folder's card rows as the read-only view lists them, with the
/// next row's index and the folder shown.
fn view_card_rows<M: 'static>(
    lang: &LanguageIdentifier,
    loaded: &OpenSave,
    opts: RenderOpts,
    tail_room: bool,
) -> Option<(sweeten::widget::Column<'static, M>, usize, usize)> {
    let grouped = opts.folder_grouped;
    let chips_view = loaded.save.view_chips(loaded.assets.as_ref())?;
    let assets = loaded.assets.as_ref();
    let folder_idx = crate::dataview::save::shown_folder(&*chips_view, opts.folder);
    let limits = crate::dataview::build::folder_limits(loaded.save.as_ref(), assets, folder_idx);
    let usage = FolderUsage::scan(loaded.save.as_ref(), loaded.assets.as_ref(), folder_idx);
    let items = folder_items(&*chips_view, folder_idx, grouped);

    // No column header. The rows themselves carry enough visual info
    // (icon, name, element icon, ATK value) that a label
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
        let mut issues = vec![];
        for slot in &g.slots {
            for issue in usage.issues_for_slot(loaded.save.as_ref(), loaded.assets.as_ref(), folder_idx, *slot, &limits) {
                if !issues.contains(&issue) {
                    issues.push(issue);
                }
            }
        }
        body = body.push(chip_row_with_tail(
            lang,
            loaded,
            chip_id,
            g,
            grouped,
            visible_idx,
            issues,
            Some(folder_idx),
            tail_room.then(|| Space::new().into()),
        ));
        visible_idx += 1;
    }
    Some((body, visible_idx, folder_idx))
}

/// The folder's cards as the read-only list and the clipboard show them:
/// grouped, one item per card (collapsed by card identity, the empty
/// slots one item too) with its count, slots and marks; else one item
/// per slot, empty or not.
fn folder_items(
    chips_view: &dyn crate::dataview::save::ChipsView,
    folder_idx: usize,
    grouped: bool,
) -> Vec<(Option<crate::dataview::save::Chip>, GroupedChip)> {
    // Read-only display treats "unsupported" and "unset" the same —
    // flatten the outer Option away.
    let regular_idx = chips_view.regular_chip_index(folder_idx).flatten();
    let tag_idxs = chips_view.tag_chip_indexes(folder_idx).flatten();

    // Pull the 30-chip folder. The Regular chip is stored at its real
    // grid slot in every game that has one, so `regular_idx` already is
    // its display position.
    let chips: Vec<Option<crate::dataview::save::Chip>> =
        (0..chips_view.folder_size()).map(|i| chips_view.chip(folder_idx, i)).collect();

    if grouped {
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
                        ..Default::default()
                    },
                )
            })
            .collect()
    }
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
/// A reason from `disabled_card_reason(folder, card)` keeps the card visible
/// in the library and prevents adding it from either pane.
pub fn render_folder_edit<'a>(
    lang: &'a LanguageIdentifier,
    loaded: &'a OpenSave,
    state: &'a State,
    disabled_card_reason: impl Fn(usize, usize) -> Option<String>,
    extras: Vec<FolderExtra>,
    show_ticks: bool,
) -> Element<'a, Action> {
    // Only reached while editing, so the EditState is present.
    let Some(edit) = state.editing.as_ref() else {
        return placeholder(t!(lang, "save-empty"));
    };
    let Some(chips_view) = loaded.save.view_chips(loaded.assets.as_ref()) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let folder_idx = crate::dataview::save::shown_folder(&*chips_view, state.folder);

    // Folder-construction limits (Mega/Giga class caps, per-card copy cap,
    // Standard-only DEF/TAG). A folder the game doesn't check has none.
    let assets = loaded.assets.as_ref();
    let limits = crate::dataview::build::folder_limits(loaded.save.as_ref(), assets, folder_idx);
    let usage = FolderUsage::scan(loaded.save.as_ref(), loaded.assets.as_ref(), folder_idx);

    // ----- Left pane: the folder -----
    let folder_size = chips_view.folder_size();
    let filled = (0..folder_size)
        .filter(|&i| chips_view.chip(folder_idx, i).is_some())
        .count();
    let folder_rows =
        folder_edit_slot_rows(lang, loaded, edit, &*chips_view, folder_idx, &limits, &usage, &disabled_card_reason, filled);
    // Draggable list: grab a card row (or a gap) and drop it to reorder.
    let folder_list = reorder_list(folder_rows, Action::ReorderChips);
    // The game's own rows after the folder's cards (they don't move),
    // each with its switch.
    // Which kinds the folder has, before the ticks on the Mega / Giga
    // line (owner, 2026-12-16) leave any out: a tick shows while its kind
    // is there to show.
    let (has_white_cards, has_brother_cards) = extra_kinds(&extras);
    let folder_list = with_extra_edit_rows(loaded, folder_list, shown_extras(extras, state), folder_size, folder_idx);
    let header_row = folder_edit_title(lang, state, filled, folder_size, chips_view.folder_checked(folder_idx));
    let stats_row = folder_edit_stats(
        lang,
        state,
        assets,
        &limits,
        &usage,
        show_ticks && has_white_cards,
        show_ticks && has_brother_cards,
    );
    let header_col = column![header_row, stats_row].spacing(4);
    let folder_header = container(header_col).width(Fill).padding(style::HEADER_PADDING);
    let folder_pane = editor_pane(folder_header, folder_list);

    // ----- Right pane: the card library -----
    let library = folder_edit_library(
        lang,
        loaded,
        state,
        folder_idx,
        &limits,
        &usage,
        &disabled_card_reason,
        filled >= folder_size,
    );
    editor_panes(folder_pane, library)
}

/// The folder editor's slot rows, one per slot of the folder, with each
/// card's DEF / TAG toggles allowed or not, its issues and the copies a
/// click on it adds (see [`render_folder_edit`]).
#[allow(clippy::too_many_arguments)]
fn folder_edit_slot_rows<'a>(
    lang: &'a LanguageIdentifier,
    loaded: &'a OpenSave,
    edit: &EditState,
    chips_view: &dyn crate::dataview::save::ChipsView,
    folder_idx: usize,
    limits: &crate::dataview::save::FolderLimits,
    usage: &FolderUsage,
    disabled_card_reason: &dyn Fn(usize, usize) -> Option<String>,
    filled: usize,
) -> Vec<Element<'a, Action>> {
    let assets = loaded.assets.as_ref();
    // Outer Some = the game has the feature, so show its toggle.
    let reg = chips_view.regular_chip_index(folder_idx);
    let regular_supported = reg.is_some();
    let regular_idx = reg.flatten();
    let tag_supported = chips_view.tag_chip_indexes(folder_idx).is_some();
    let folder_size = chips_view.folder_size();
    let mut folder_rows: Vec<Element<'a, Action>> = Vec::with_capacity(folder_size);
    for slot in 0..folder_size {
        let chip = chips_view.chip(folder_idx, slot);
        let is_regular = regular_idx == Some(slot);
        let is_tag = edit.tags.contains(&slot);
        // Where the folder allows only Standard cards (and package card
        // types that say so) as the default or a tag card, any other card
        // can't be newly marked.
        let info = chip.as_ref().and_then(|c| assets.chip(c.id));
        let class_ok = |rule: fn(&dyn crate::dataview::rom::Chip) -> bool| {
            !limits.reg_tag_standard_only || info.as_ref().is_some_and(|c| rule(c.as_ref()))
        };
        // A card can be the default only if it isn't already a tag card (a
        // card can't be both); clearing the current default is always
        // allowed.
        let reg_allowed = is_regular || (!is_tag && class_ok(crate::dataview::rom::may_be_regular));
        // It can join the tag pair only if it isn't the default card. A
        // third tag can't be added: once two are picked, only the
        // already-tagged cards stay toggleable (so one can be deselected).
        let tag_allowed = is_tag || (!is_regular && class_ok(crate::dataview::rom::may_be_tag) && edit.tags.len() < 2);
        // Mark every equivalent card that contributes to a violation; no
        // arbitrary copy becomes "the" bad one merely because the folder
        // was reordered.
        let issues = usage.issues_for_slot(loaded.save.as_ref(), loaded.assets.as_ref(), folder_idx, slot, limits);
        // A card in the folder adds a copy of itself the way its library
        // row does (another click, another copy; right-clicked, a Standard
        // up to 5), under the same limits.
        let more = chip.as_ref().and_then(|c| {
            // The Debug tab's Ignore editor limits leaves only a full folder.
            let addable = filled < folder_size
                && (crate::widgets::ignore_editor_limits()
                    || limits.id_is_legal(assets, c.id)
                        && disabled_card_reason(folder_idx, c.id).is_none()
                        && usage.chip_issues(assets, c.id, limits, 1).is_empty());
            let standard = assets
                .chip(c.id)
                .is_some_and(|i| matches!(i.class(), crate::dataview::rom::ChipClass::Standard));
            addable.then(|| {
                (
                    Action::AddChip { chip_id: c.id },
                    standard.then_some(Action::AddChipCopies {
                        chip_id: c.id,
                        copies: STANDARD_CARD_COPIES,
                    }),
                )
            })
        });
        // The slots holding this card, which its ✕ right-clicked empties.
        let copies_of: Vec<usize> = chip
            .as_ref()
            .map(|c| {
                (0..folder_size)
                    .filter(|&i| chips_view.chip(folder_idx, i).is_some_and(|o| o.id == c.id))
                    .collect()
            })
            .unwrap_or_default();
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
            issues,
            more,
            copies_of,
        ));
    }
    folder_rows
}

/// The folder editor's `folder_list`, then the game's own rows the Show
/// ticks leave in (`extras`), numbered on from the folder's `folder_size`
/// rows.
fn with_extra_edit_rows<'a>(
    loaded: &'a OpenSave,
    folder_list: Element<'a, Action>,
    extras: Vec<FolderExtra>,
    folder_size: usize,
    folder_idx: usize,
) -> Element<'a, Action> {
    if extras.is_empty() {
        return folder_list;
    }
    let mut rows = column![].spacing(crate::widgets::row_gap()).width(Fill);
    for (i, extra) in extras.into_iter().enumerate() {
        rows = rows.push(extra_edit_row(loaded, extra, folder_size + i, folder_idx));
    }
    column![folder_list, crate::widgets::hover_gaps(rows)]
        .spacing(crate::widgets::row_gap())
        .width(Fill)
        .into()
}

/// The folder editor's title line: "Folder" and its count of `filled`
/// slots (red while a `checked` folder is short), then the sort, the
/// copies tip and Clear all.
fn folder_edit_title<'a>(
    lang: &'a LanguageIdentifier,
    state: &'a State,
    filled: usize,
    folder_size: usize,
    checked: bool,
) -> Element<'a, Action> {
    let clear_all = clear_all_button(lang, Action::ClearFolder);
    // "Folder" label, then a smaller count that turns red while the
    // folder is short of the 30 cards a legal folder needs (a folder the
    // game doesn't check can stay short).
    let count = limit_caption(
        t!(
            lang,
            "folder-edit-count",
            count = filled as i64,
            limit = folder_size as i64
        ),
        filled < folder_size && checked,
    );
    // The title and count, then at the right the sort (picking one
    // re-orders the folder itself, as the game's does), the tip and Clear
    // all. What doesn't fit wraps onto further lines, whole.
    const TIP_MIN_WIDTH: f32 = 140.0;
    let mut header_row = super::wrap_bar()
        .push(baseline_row([text(t!(lang, "folder-edit-folder")).size(TEXT_BODY).into(), caption_on_baseline(count)]));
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
    header_row.push_end(clear_all).into()
}

/// The folder editor's second line (only for folders with limits):
/// Mega/Giga usage vs their caps and a mod's card types' totals, red
/// when over, then the Show ticks for the kinds `white_cards_tick` and
/// `brother_cards_tick` ask for.
fn folder_edit_stats<'a>(
    lang: &'a LanguageIdentifier,
    state: &'a State,
    assets: &dyn crate::dataview::rom::Assets,
    limits: &crate::dataview::save::FolderLimits,
    usage: &FolderUsage,
    white_cards_tick: bool,
    brother_cards_tick: bool,
) -> Element<'a, Action> {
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
        limits.mega_limit.filter(|_| limits.class_limit_choices.is_none()).map(mega_stat),
        limits.giga_limit.filter(|_| limits.class_limit_choices.is_none()).map(giga_stat),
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
    // A mod's card types with a folder limit, after the classes
    // (none in a folder the game doesn't check).
    for t in assets.card_types().iter().filter(|t| limits.card_type_limits && t.separate_class) {
        let Some(limit) = t.folder_limit else { continue };
        let used = usage.custom.get(&t.name).copied().unwrap_or(0);
        r = r.push(limit_caption(
            t!(lang, "folder-edit-custom", name = t.name.clone(), used = used as i64, limit = limit as i64),
            used > limit,
        ));
    }
    // After the counts, the view's ticks that show the White Cards and
    // the Brother cards after the folder's, where the game's bar doesn't
    // have them (`show_ticks` in [`render_folder_edit`]; owner,
    // 2026-12-16).
    for tick in extras_ticks(lang, state, white_cards_tick, brother_cards_tick) {
        r = r.push(tick);
    }
    r.into()
}

/// The folder editor's card library: every card the folder may hold or
/// `disabled_card_reason` explains, each row adding it unless the folder
/// is `full` or a limit keeps it out.
#[allow(clippy::too_many_arguments)]
fn folder_edit_library<'a>(
    lang: &'a LanguageIdentifier,
    loaded: &'a OpenSave,
    state: &'a State,
    folder_idx: usize,
    limits: &crate::dataview::save::FolderLimits,
    usage: &FolderUsage,
    disabled_card_reason: &dyn Fn(usize, usize) -> Option<String>,
    full: bool,
) -> Element<'a, Action> {
    let assets = loaded.assets.as_ref();
    let visible = |id| limits.id_is_legal(assets, id) || disabled_card_reason(folder_idx, id).is_some();
    library_pane(lang, loaded, state, visible, |id, name, shown| {
        // The Debug tab's Ignore editor limits leaves only a full folder.
        let ignore = crate::widgets::ignore_editor_limits();
        if let Some(reason) = disabled_card_reason(folder_idx, id).filter(|_| !ignore) {
            return Some(library_row(loaded, Some(folder_idx), id, name, shown, Some(reason), None, None, true));
        }
        // A full folder and any addition that would violate a folder limit
        // are disabled, the tooltip saying why. Only a limit grays the row
        // out: a full folder leaves the list in its own colors, but a card
        // at its own limit still grays in one.
        let issues = if ignore {
            vec![]
        } else if full {
            usage
                .chip_issues(loaded.assets.as_ref(), id, limits, 1)
                .into_iter()
                .filter(blocks_adding)
                .collect()
        } else {
            // Every limit keeps the card out; only its own limits gray
            // it, not a Mega, Giga or package card type total.
            usage.chip_issues(loaded.assets.as_ref(), id, limits, 1)
        };
        let addable = !full && issues.is_empty();
        let dim = issues.iter().any(blocks_adding);
        Some(library_entry_row(
            lang,
            loaded,
            folder_idx,
            id,
            name,
            shown,
            issues,
            addable,
            dim,
        ))
    })
}

/// The editors' card library pane: the search and sort header over the
/// matching entries, the IDs `legal` lets in, each row what `row` (id,
/// name, row number) makes of it, `None` leaving it out.
pub fn library_pane<'a>(
    lang: &'a LanguageIdentifier,
    loaded: &'a OpenSave,
    state: &'a State,
    legal: impl Fn(usize) -> bool,
    row: impl Fn(usize, String, usize) -> Option<Element<'a, Action>>,
) -> Element<'a, Action> {
    let Some(edit) = state.editing.as_ref() else {
        return placeholder(t!(lang, "save-empty"));
    };
    let filter = edit.library_filter.to_lowercase();
    let mut lib_list = column![].spacing(crate::widgets::row_gap()).padding(0);
    let mut shown = 0usize;
    let descending = state.library_descending;
    for (id, name) in sorted_library_entries(loaded, &legal, state.library_sort, descending) {
        if !filter.is_empty() && !name.to_lowercase().contains(filter.as_str()) {
            continue;
        }
        if let Some(entry) = row(id, name, shown) {
            lib_list = lib_list.push(entry);
            shown += 1;
        }
    }
    let lib_header = sorted_library_header(
        lang,
        t!(lang, "folder-edit-search-cards"),
        &edit.library_filter,
        Action::LibraryFilterChanged,
        &LibrarySort::CARDS,
        state.library_sort,
        library_sort_label,
        Action::LibrarySortChanged,
        Some((descending, Action::LibraryDescendingChanged as fn(bool) -> Action)),
    );
    editor_pane(lib_header, crate::widgets::hover_gaps(lib_list))
}

/// One folder slot in the editor: the card's stats (element / ATK, like
/// the read-only list) plus Remove / DEF / TAG controls (DEF/TAG only
/// where the folder has them); empty slots show a muted placeholder.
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
    issues: Vec<BuildViolationKind>,
    more: Option<(Action, Option<Action>)>,
    copies_of: Vec<usize>,
) -> Element<'a, Action> {
    let assets = loaded.assets.as_ref();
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
            let [element, atk] = chip_stat_cells(loaded, Some(folder_idx), c.id);
            inner = inner.push(text(name).size(TEXT_BODY).width(Fill)).push(element).push(atk);
            if regular_supported {
                // Greyed out (no message) when the card can't be the
                // default; see render_folder_edit.
                inner = inner.push(edit_toggle_maybe(
                    assets.regular_chip_label(),
                    is_regular,
                    REGULAR_COLOR,
                    reg_allowed.then_some(Action::ToggleRegular { slot }),
                ));
            }
            if tag_supported {
                // Greyed out when the card can't join the tag pair.
                inner = inner.push(edit_toggle_maybe(
                    "TAG",
                    is_tag,
                    TAG_COLOR,
                    tag_allowed.then_some(Action::ToggleTag { slot }),
                ));
            }
            // ✕ → remove this chip (back out to the library);
            // right-clicked, every copy of it in the folder.
            inner = inner.push(remove_button_right(
                Action::RemoveChip { slot },
                Some(Action::RemoveChips { slots: copies_of.clone() }),
            ));
        }
        None => {
            inner = inner.push(text("—").size(TEXT_BODY).style(muted_text_style).width(Fill));
        }
    }
    // Drag handle in the far-left gutter (left of the accent stripe); an
    // empty slot drags like a card.
    let leading: Option<Element<'a, Action>> = Some(drag_handle());
    // Tooltip wraps only the chip content — not the leading grip gutter — so
    // hovering the drag handle doesn't pop the chip card.
    let illegal = !issues.is_empty();
    let issue = render_build_violation_reasons(lang, loaded, &issues);
    let tipped = with_chip_tooltip_issue(loaded, chip_id, tint, issue, inner.padding([3, 12]).into());
    // `more` takes the press, so a row that adds copies drags only by its
    // grip.
    let (on_press, on_right) = more.map_or((None, None), |(on_press, on_right)| (Some(on_press), on_right));
    let tipped = clickable(tipped, on_press, on_right);
    edit_row_wrap_maybe_danger_text(tipped, accent, slot, leading, illegal)
}

/// One card in the editor's right pane (the library). Shows the card's
/// stats (element / ATK, like the read-only list). The whole row is a
/// click-to-add button that drops this card into the folder. A full folder or a folder-limit violation
/// makes it unavailable; only the limit grays it out.
fn library_entry_row<'a>(
    lang: &'a LanguageIdentifier,
    loaded: &'a OpenSave,
    folder_idx: usize,
    chip_id: usize,
    name: String,
    row_idx: usize,
    issues: Vec<BuildViolationKind>,
    addable: bool,
    dim: bool,
) -> Element<'a, Action> {
    let info = loaded.assets.chip(chip_id);
    let issue = if !issues.is_empty() {
        let mut reasons: Vec<String> = vec![];
        for reason in issues.iter().map(|issue| crate::build::library_add_reason(lang, issue.clone())) {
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
    let on_right = (addable && standard).then_some(Action::AddChipCopies {
        chip_id,
        copies: STANDARD_CARD_COPIES,
    });
    library_row(
        loaded,
        Some(folder_idx),
        chip_id,
        name,
        row_idx,
        issue,
        addable.then_some(Action::AddChip { chip_id }),
        on_right,
        dim,
    )
}

/// One library entry: pressing the row sends `on_press`, right-clicking it
/// `on_right`. Without `on_press` it is unavailable, `issue` saying why,
/// and washed out when `dim` (not when the list it goes in is just full).
/// `folder` is the folder it would go in, for the attack's bonus.
pub fn library_row<'a>(
    loaded: &'a OpenSave,
    folder: Option<usize>,
    chip_id: usize,
    name: String,
    row_idx: usize,
    issue: Option<String>,
    on_press: Option<Action>,
    on_right: Option<Action>,
    dim: bool,
) -> Element<'a, Action> {
    use crate::widgets;
    let info = loaded.assets.chip(chip_id);
    let accent = chip_accent(info.as_deref());
    let tint = chip_tint(info.as_deref());
    let [element, atk] = chip_stat_cells(loaded, folder, chip_id);
    let addable = on_press.is_some();

    let inner = row![
        chip_icon(loaded, Some(chip_id)),
        text(name).size(TEXT_BODY).width(Fill),
        element,
        atk,
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    // The whole row is the add control: clicking anywhere drops this
    // card into the folder. The class-accent stripe rides inside the
    // button as its leading column (flush left — the button carries no
    // padding of its own), so `list_item`'s zebra base paints the full
    // width behind it and the gutter stays tinted even when a chip has no
    // accent. Same composition as `edit_row_wrap` / `card_wrap`, so the
    // library row isn't a bespoke wrapper.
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
    // row when the addition would break a rule; a full list isn't dimmed.
    let row_el: Element<'a, Action> = if addable {
        match on_right {
            Some(action) => iced::widget::mouse_area(body).on_right_press(action).into(),
            None => body.into(),
        }
    } else if !dim {
        body.into()
    } else {
        background_washed(body.into())
    };
    with_chip_tooltip_issue(loaded, Some(chip_id), tint, issue, row_el)
}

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
            .map(|issue| crate::build::slot_violation_reason(lang, issue))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// Localized label for a [`LibrarySort`] picker entry. A free function
/// (not a method) because the enum is save-view *state*, public API in
/// sango-gamesupport, while the strings live in this crate's bundle.
pub fn library_sort_label(sort: LibrarySort, lang: &LanguageIdentifier) -> String {
    match sort {
        LibrarySort::Id => t!(lang, "folder-sort-id"),
        LibrarySort::Name => t!(lang, "folder-sort-name"),
        LibrarySort::Attack => t!(lang, "folder-sort-attack"),
        LibrarySort::Element => t!(lang, "folder-sort-element"),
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
        .map(|(id, _)| id)
        .collect()
}

/// What a [`LibrarySort`] compares cards by.
struct SortEntry {
    id: usize,
    /// The game's own "ID" order, where the ROM gives one.
    order: usize,
    name_order: usize,
    name: String,
    atk: u32,
    elem: usize,
    /// The color's slot (see `CardType::color_slot`), then the package
    /// card type: a type shares its cards' in-game color (Example Type is
    /// Mega's), so without its own slot its cards would only part from
    /// that class by the ID tiebreak, which no order flips.
    color: (usize, Option<String>),
    count: usize,
}

impl SortEntry {
    fn new(id: usize, info: &dyn crate::dataview::rom::Chip, name: String, count: usize) -> Self {
        SortEntry {
            id,
            order: info.library_sort_order().unwrap_or(id),
            name_order: info.library_name_order().unwrap_or(id),
            name,
            atk: info.library_attack(),
            elem: info.element(),
            // A type that keeps its class sorts with the class unless it
            // names its own place.
            color: match info.card_type().filter(|t| t.separate_class || t.color_slot.is_some()) {
                Some(t) => (t.color_slot.unwrap_or(info.library_color() * 2 + 2), Some(t.name.clone())),
                None => (info.library_color() * 2 + 1, None),
            },
            count,
        }
    }
}

/// Sort cards by `sort`, high to low when `descending`. All ties fall back
/// to the game's ID order, then the ID, so the order stays stable. Like
/// the game's, they stay that way round when `descending`.
fn sort_entries<T>(entries: &mut [T], entry: impl Fn(&T) -> &SortEntry, sort: LibrarySort, descending: bool) {
    type E = SortEntry;
    let cmp: fn(&E, &E) -> Ordering = match sort {
        LibrarySort::Id => |a, b| a.order.cmp(&b.order),
        LibrarySort::Name => |a, b| a.name.cmp(&b.name),
        LibrarySort::Attack => |a, b| a.atk.cmp(&b.atk),
        LibrarySort::Element => |a, b| a.elem.cmp(&b.elem),
        LibrarySort::Hex => |a, b| a.id.cmp(&b.id),
        LibrarySort::Abcd => |a, b| a.name_order.cmp(&b.name_order),
        LibrarySort::Color => |a, b| a.color.cmp(&b.color),
        LibrarySort::Number => |a, b| a.count.cmp(&b.count),
    };
    entries.sort_by(|a, b| {
        let (a, b) = (entry(a), entry(b));
        let ordered = if descending { cmp(b, a) } else { cmp(a, b) };
        ordered.then(a.order.cmp(&b.order)).then(a.id.cmp(&b.id))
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
    let Some(chips_view) = loaded.save.view_chips(loaded.assets.as_ref()) else {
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
        rows.push((slot, SortEntry::new(chip.id, &*info, name, copies)));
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
) -> Vec<(usize, String)> {
    let assets = loaded.assets.as_ref();
    let box_counts = match (sort, loaded.save.view_chips(loaded.assets.as_ref())) {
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
        // The game/patch legality ranges decide which card IDs are offered;
        // inventory counts do not constrain the editor's library.
        let count = box_counts.get(id).copied().unwrap_or(0);
        rows.push(SortEntry::new(id, &*info, name, count));
    }
    sort_entries(&mut rows, |entry| entry, sort, descending);
    rows.into_iter().map(|e| (e.id, e.name)).collect()
}

// The folder's class/copy tallies and structured legality answers live with
// the model, in `sango_gamesupport::model::rules`. Re-exported here because
// this is where the panes that render them look.
pub use crate::build::BuildViolationKind;
pub use crate::model::rules::FolderUsage;

/// The default card's mark color.
const REGULAR_COLOR: iced::Color = iced::Color::from_rgb8(0xfb, 0x18, 0x08);

/// The tag cards' mark color.
const TAG_COLOR: iced::Color = iced::Color::from_rgb8(0x41, 0xa2, 0xe3);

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

/// The room at a row's end for an edit button ([`edit_button`]).
const TAIL_WIDTH: f32 = 32.0;

/// [`chip_row`] with `tail` (an edit button, or nothing to keep its
/// room) after the attack, in a [`TAIL_WIDTH`] column.
#[allow(clippy::too_many_arguments)]
fn chip_row_with_tail<M: 'static>(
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
/// is drawn at (`sango_ui::widgets::card_art_level`).
fn art_icon_level() -> (usize, f32) {
    sango_ui::widgets::card_art_level()
}

/// The handle a chip's list icon draws: its card art at the size for the
/// current display scale when it has one, else its sprite icon.
pub fn chip_icon_handle(loaded: &OpenSave, id: usize) -> Option<iced_image::Handle> {
    match loaded.chip_art_icons.get(id) {
        Some(Some(icons)) => {
            // A size not made yet (the display scale changed): the list
            // is about to want it for every card, so make them all now.
            let level = art_icon_level().0;
            if !icons.has(level) {
                crate::editor::loaded::make_art_level(&loaded.chip_art_icons, level);
            }
            Some(icons[level].clone())
        }
        _ => loaded.chip_icons.get(id).cloned().flatten(),
    }
}

/// The one of card art's list icons (see
/// [`crate::editor::loaded::art_icons`]) drawn at the current display
/// scale.
pub fn art_icon_handle(icons: &crate::editor::loaded::ArtIcons) -> iced_image::Handle {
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

/// Whether an issue one more copy of a card would have grays its library
/// row out: the card's own copy limit or legality, not a Mega, Giga
/// (owner, 2026-12-05) or package card type total (owner, 2026-12-18:
/// a card of such a type grays at its own limit, not when the folder holds
/// the type's limit). Every issue keeps the card from being added
/// (owner, 2026-12-14): a card whose class is at its limit stays in its
/// colors, its tooltip saying why, as with a full folder.
fn blocks_adding(kind: &crate::build::BuildViolationKind) -> bool {
    use crate::build::BuildViolationKind as K;
    match kind {
        K::ChipIllegalForGame | K::TooManyCopiesOfChip { .. } => true,
        K::TooManyMegaChips { .. } | K::TooManyGigaChips { .. } | K::TooManyCustomCards { .. } => false,
    }
}

/// Screen pixels per art pixel in the card popover: 2 up to 175% display
/// scale, then one more per 50% (3 from 175%, 4 from 225%, ...).
fn popover_art_multiple() -> f32 {
    (2.0 * crate::widgets::pixel_scale() - 0.5 + 1e-3).floor().max(2.0)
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
/// red legality dot. Every editor row uses this so every red subject explains
/// itself the same way on hover.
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
    // Every line and gap a whole number of screen pixels, so each line
    // sits the same fraction of a pixel from the flyout's corner. At 125%
    // a caption line (11 x 1.3) and a 6 gap are 17.875 and 7.5 screen
    // pixels: each line landed on its own fraction, and the ones near a
    // half rounded up or down as the pointer moved (a line jiggling).
    let whole = |v: f32| {
        let scale = crate::widgets::pixel_scale();
        (v * scale).round().max(1.0) / scale
    };
    let line = |s: String| text(s).size(TEXT_CAPTION).line_height(iced::Pixels(whole(TEXT_CAPTION * 1.3)));
    let mut tip = column![].spacing(whole(6.0));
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
        // breaks are authored.
        for line_text in desc.lines() {
            tip = tip.push(line(line_text.to_string()));
        }
    }
    if let Some(issue) = issue {
        // Callers join distinct legality findings with newlines. Give each
        // finding its own dot, then wrap only that finding's text beneath it.
        for issue in issue.lines() {
            let mut warning = column![].spacing(whole(2.0));
            for wrapped in wrap_issue_line(issue) {
                warning = warning.push(line(wrapped));
            }
            tip = tip.push(
                row![crate::widgets::error_dot::<M>(), warning]
                    .spacing(whole(6.0))
                    .align_y(Alignment::Start),
            );
        }
    }
    tooltip(
        inner,
        // In a layer of its own, so an open dropdown's text doesn't show
        // through it (see `on_top`).
        // Snapped whole: the flyout sits wherever the pointer and its
        // height put it, between screen pixels, so its text, frame and
        // art each rounded to the grid their own way as the pointer
        // moved (a jiggle, and a doubled row of art pixels). The padding
        // is whole screen pixels at every scale, so the art lands on the
        // grid too.
        crate::widgets::pixel_snap(super::on_top::on_top(
            container(tip).padding(8).style(chip_tooltip_style(accent)),
        )),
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
    let description = card_description(info.as_ref().and_then(|i| i.description()), id);
    let image_handle = loaded.chip_images.get(id).cloned().flatten();
    detail_popover_with_issue(inner, image_handle, description, accent, issue)
}

/// A card's flyout text: its description, and in Debug mode (the Debug
/// tab unlocked) its ID, in decimal and in hex, below it.
pub fn card_description(description: Option<String>, id: usize) -> Option<String> {
    if !crate::widgets::debug_mode() {
        return description;
    }
    let line = format!("ID: {id}\nHex: 0x{id:03X}");
    Some(match description {
        Some(d) => format!("{d}\n{line}"),
        None => line,
    })
}

/// A sprite handle's size in pixels (`None` for an undecoded one).
pub fn sprite_dimensions(h: &iced_image::Handle) -> Option<(u32, u32)> {
    match h {
        iced_image::Handle::Rgba { width, height, .. } => Some((*width, *height)),
        _ => None,
    }
}

/// The logical size that draws `source` sprite pixels at the whole
/// multiple that is at least native size, but 2 from 100% and 3 from
/// 175% (the owner's picks): 1x below 100%, 2x at 100% to 150%, 3x from
/// 175% to 300%, so nearest filtering keeps every pixel the same size at
/// any UI scale.
fn sprite_side(source: u32) -> f32 {
    sprite_side_down(source, 0)
}

/// [`sprite_side`] `down` whole multiples smaller, never under 1×.
fn sprite_side_down(source: u32, down: u32) -> f32 {
    let scale = crate::widgets::pixel_scale();
    let native = crate::widgets::whole_pixel_size(source, source as f32);
    let times: u32 = if scale >= 1.75 - 1e-3 {
        3
    } else if scale >= 1.0 - 1e-3 {
        2
    } else {
        return native;
    };
    let times = times.saturating_sub(down);
    // Stepped down to 1×: one screen pixel a sprite pixel, which at 125%
    // is smaller than `native` (that rounds up to reach the sprite's own
    // logical size, so 2×).
    if times <= 1 {
        return if down > 0 { source as f32 / scale } else { native };
    }
    let times = times as f32;
    native.max(crate::widgets::whole_pixel_size(source, source as f32 * times / scale))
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
    let chips_view = loaded.save.view_chips(loaded.assets.as_ref())?;
    let folder_idx = crate::dataview::save::shown_folder(&*chips_view, opts.folder);
    let grouped = opts.folder_grouped;
    let rows = folder_items(&*chips_view, folder_idx, grouped)
        .into_iter()
        .map(|(chip, g)| clipboard_row(assets, grouped.then_some(g.count), chip, &g))
        .collect();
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
        if row.chip.is_some() {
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

        if row.chip.is_some() {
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

/// A picture row's names, comma-separated and wrapping, a muted one
/// (a nameless Brother's "(no name)") in gray, as the Overview's
/// Brothers list writes them.
fn extra_names<'a, M: 'a>(names: Vec<(String, bool)>) -> Element<'a, M> {
    let count = names.len();
    let words = names.into_iter().enumerate().map(|(i, (name, muted))| -> Element<'a, M> {
        let comma = if i + 1 < count { "," } else { "" };
        let word = text(name).size(TEXT_BODY);
        let word: Element<'a, M> = if muted { word.style(muted_text_style).into() } else { word.into() };
        iced::widget::Row::with_children([word, text(comma).size(TEXT_BODY).into()]).into()
    });
    iced::widget::Row::with_children(words).spacing(4).wrap().into()
}

/// A game's mark as a REG / TAG badge is drawn, in its own colors: in a
/// list row after the name, and on an [`icon_strip`] card.
fn mark_badge<'a, M: 'a>(mark: StripMark) -> Element<'a, M> {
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

/// A game's mark in an editor row, a button the size of the DEF / TAG
/// toggles beside it, in its own colors (owner, 2026-12-14: a button
/// saying "W"), sending `on_press`.
fn mark_button<'a>(mark: StripMark, on_press: Option<Action>) -> Element<'a, Action> {
    button(text(mark.label).size(TEXT_CAPTION))
        .padding([4, 8])
        // Lit as a REG / TAG toggle is (its fade, border and glow), in
        // the mark's color, its words in the mark's own.
        .style(move |theme: &iced::Theme, status| iced::widget::button::Style {
            text_color: mark.text,
            ..crate::widgets::tinted_button(theme, status, mark.color)
        })
        .on_press_maybe(on_press)
        .into()
}

/// A whole row grayed out, as a switched-off card is: a translucent wash
/// of the pane's color over it from edge to edge, stripe and buttons too,
/// as the White Cards tab washes out a set row (owner, 2026-12-14).
fn washed_out<'a, M: 'a>(content: Element<'a, M>) -> Element<'a, M> {
    wash(content, crate::widgets::plate_color)
}

/// `content` under a wash of the theme's background color: a library
/// row that would break a rule, a switched-off [`icon_strip`] card.
fn background_washed<'a, M: 'a>(content: Element<'a, M>) -> Element<'a, M> {
    wash(content, |theme| theme.palette().background)
}

/// `content` under a translucent (0.6) layer of `base`'s color from edge
/// to edge.
fn wash<'a, M: 'a>(content: Element<'a, M>, base: fn(&iced::Theme) -> iced::Color) -> Element<'a, M> {
    stack![
        content,
        container(Space::new())
            .width(Fill)
            .height(Fill)
            .style(move |theme: &iced::Theme| container::Style {
                background: Some(iced::Background::Color(iced::Color { a: 0.6, ..base(theme) })),
                ..Default::default()
            }),
    ]
    .into()
}

/// One of a game's own rows in the read-only folder list, standing for
/// `count` of them (the count shown when `show_count_cell`): a card as a
/// folder card's row with its mark, a picture with its name and no
/// element or attack, the flyout its bigger picture and description.
fn extra_view_row<M: 'static>(
    lang: &LanguageIdentifier,
    loaded: &OpenSave,
    extra: FolderExtra,
    count: usize,
    show_count_cell: bool,
    row_idx: usize,
    folder: usize,
    tail: Option<Element<'static, M>>,
) -> Element<'static, M> {
    let dimmed = extra.dimmed();
    match extra.item {
        StripItem::Card(id, mark, _) => {
            let g = GroupedChip {
                count,
                mark,
                dimmed,
                accent: extra.accent,
                ..Default::default()
            };
            chip_row_with_tail(lang, loaded, Some(id), &g, show_count_cell, row_idx, vec![], Some(folder), tail)
        }
        StripItem::Picture { flyout, description, .. } => {
            let hole = Hole::default();
            let mut r = row![].spacing(10).align_y(Alignment::Center);
            if show_count_cell {
                r = r.push(
                    text(format!("{}×", count))
                        .size(TEXT_BODY)
                        .width(Length::Fixed(22.0))
                        .style(|theme: &iced::Theme| iced::widget::text::Style {
                            color: Some(theme.palette().text),
                        }),
                );
            }
            // No element or attack: their cells stay empty so the rows'
            // columns keep lining up.
            r = r
                .push(icon_cell(loaded, extra.icons.as_ref().map(art_icon_handle)))
                .push(container(extra_names(extra.name)).width(Length::Fill))
                // The element and attack's room, holding the row's game
                // picture where the element starts, if it has one; kept
                // out of the off row's wash (its off frame says it).
                .push(
                    container(match extra.badge {
                        Some(badge) => unwashed(game_picture(badge), hole.clone()),
                        None => Space::new().into(),
                    })
                    .width(Length::Fixed(element_cell_width(loaded) + 10.0 + 50.0))
                    .align_x(iced::alignment::Horizontal::Left),
                );
            if let Some(tail) = tail {
                r = r.push(container(tail).width(Length::Fixed(TAIL_WIDTH)).align_x(iced::alignment::Horizontal::Right));
            }
            let padding = iced::Padding {
                top: 3.0,
                right: 20.0,
                bottom: 3.0,
                left: 12.0,
            };
            let card = card_wrap_maybe_danger_text(r.padding(padding).into(), extra.accent, row_idx, false);
            let card = if dimmed { washed_out_except(card, hole) } else { card };
            chip_popover(card, flyout, description, None)
        }
    }
}

/// One of a game's own rows in the folder editor, after the folder's
/// cards, laid out as a folder card's row (owner, 2026-12-14) so its
/// element, attack and buttons line up with theirs: no grip (it doesn't
/// move); a card's mark in the default card toggle's place, lit while on
/// as a toggle is; the edit button in the ✕'s place. A click anywhere
/// else on it switches it on or off; off, all but its buttons is grayed
/// out.
fn extra_edit_row<'a>(loaded: &'a OpenSave, extra: FolderExtra, row_idx: usize, folder: usize) -> Element<'a, Action> {
    let assets = loaded.assets.as_ref();
    let dimmed = extra.dimmed();
    // Where the row's game picture is drawn, kept out of the off row's
    // wash (its off frame says it).
    let hole = Hole::default();
    // An empty cell as wide as a toggle saying `label`, so the next cells
    // sit where a folder card's do.
    let toggle_room = |label: &'static str| -> Element<'a, Action> {
        container(text(label).size(TEXT_CAPTION).color(iced::Color::TRANSPARENT))
            .padding([4, 8])
            .into()
    };
    let (stats, mark, accent, tint, id) = match &extra.item {
        StripItem::Card(id, mark, _) => {
            let info = assets.chip(*id);
            let [element, atk] = chip_stat_cells(loaded, Some(folder), *id);
            (
                row![element, atk].spacing(8).align_y(Alignment::Center),
                *mark,
                extra.accent.or_else(|| chip_accent(info.as_deref())),
                chip_tint(info.as_deref()),
                Some(*id),
            )
        }
        // No element or attack: their room holds the row's game picture
        // (a bare button that switches the row), centred, if it has one.
        StripItem::Picture { .. } => (
            row![container(match extra.badge.clone() {
                Some(badge) => unwashed(
                    button(game_picture(badge))
                        .padding(0)
                        .style(|_: &iced::Theme, _| iced::widget::button::Style::default())
                        .on_press_maybe(extra.switch.clone())
                        .into(),
                    hole.clone(),
                ),
                None => Space::new().into(),
            })
            .width(Length::Fixed(element_cell_width(loaded) + 8.0 + 46.0))
            .align_x(iced::alignment::Horizontal::Left)],
            None,
            extra.accent,
            None,
            None,
        ),
    };
    let (icon, name): (Element<'a, Action>, Element<'a, Action>) = match id {
        Some(id) => (
            chip_icon(loaded, Some(id)),
            text(assets.chip(id).and_then(|i| i.name()).unwrap_or_else(|| "???".to_string()))
                .size(TEXT_BODY)
                .into(),
        ),
        None => (icon_cell(loaded, extra.icons.as_ref().map(art_icon_handle)), extra_names(extra.name.clone())),
    };
    let named = row![icon, container(name).width(Fill), stats]
        .spacing(8)
        .align_y(Alignment::Center);
    let named: Element<'a, Action> = container(named).width(Fill).into();
    // The default card and tag toggles' room, the mark centred in the
    // first: a button that switches it, as the row does, grayed out with
    // the row while off.
    let reg_label = assets.regular_chip_label();
    let mark_cell: Element<'a, Action> = match mark {
        Some(mark) => {
            let shown = mark_button(mark, extra.switch.clone());
            stack![toggle_room(reg_label), container(shown).center_x(Fill)].into()
        }
        None => toggle_room(reg_label),
    };
    let mut inner = row![named, mark_cell].spacing(8).align_y(Alignment::Center);
    // The tag toggle's room only where the folder cards have one.
    let tag_supported = loaded
        .save
        .view_chips(loaded.assets.as_ref())
        .is_some_and(|v| v.tag_chip_indexes(folder).is_some());
    if tag_supported {
        inner = inner.push(toggle_room("TAG"));
    }
    if let Some((action, tip)) = extra.edit {
        inner = inner.push(edit_button(action, tip));
    }
    let inner: Element<'a, Action> = inner.padding([3, 12]).into();
    let tipped = match &extra.item {
        StripItem::Card(..) => with_chip_tooltip(loaded, id, tint, inner),
        StripItem::Picture { flyout, description, .. } => chip_popover(inner, flyout.clone(), description.clone(), None),
    };
    let tipped = clickable(tipped, extra.switch, None);
    // The grip's room, empty, so the rows line up with the folder's.
    let leading: Element<'a, Action> = Space::new().width(Length::Fixed(16.0)).into();
    let row = edit_row_wrap_maybe_danger_text(tipped, accent, row_idx, Some(leading), false);
    // Off, the whole row is grayed out, stripe and buttons too, all but
    // its game picture.
    if dimmed { washed_out_except(row, hole) } else { row }
}

/// `content` under a pointer, a click on it sending `on_press` and a
/// right-click `on_right`; unchanged without `on_press`.
fn clickable<'a>(content: Element<'a, Action>, on_press: Option<Action>, on_right: Option<Action>) -> Element<'a, Action> {
    let Some(on_press) = on_press else {
        return content;
    };
    let mut area = iced::widget::mouse_area(content)
        .on_press(on_press)
        .interaction(iced::mouse::Interaction::Pointer);
    if let Some(on_right) = on_right {
        area = area.on_right_press(on_right);
    }
    area.into()
}

/// A game row's edit button (to its own tab), `tip` under it.
fn edit_button(action: Action, tip: String) -> Element<'static, Action> {
    let edit = button(lucide_icons::Icon::Pencil.widget().size(TEXT_BODY))
        .padding([3, 8])
        .style(crate::widgets::neutral)
        .on_press(action);
    iced::widget::tooltip(
        edit,
        container(text(tip).size(TEXT_CAPTION)).padding(6).style(tooltip_style),
        iced::widget::tooltip::Position::Bottom,
    )
    .into()
}

/// Where an [`unwashed`] picture was drawn, for the [`washed_out_except`]
/// around it to leave out of its wash.
type Hole = std::rc::Rc<std::cell::Cell<Option<iced::Rectangle>>>;

/// [`washed_out`], but for the picture [`unwashed`] marks with `hole`:
/// the game picture that says the row is off (the EQUIPD label's blue
/// frame) keeps its own colors (owner, 2026-12-16).
fn washed_out_except<'a, M: 'a>(content: Element<'a, M>, hole: Hole) -> Element<'a, M> {
    Element::new(Washed { content, hole })
}

/// `content`, its bounds kept in `hole` each time it is drawn.
fn unwashed<'a, M: 'a>(content: Element<'a, M>, hole: Hole) -> Element<'a, M> {
    Element::new(Marked { content, hole })
}

struct Washed<'a, M> {
    content: Element<'a, M>,
    hole: Hole,
}

struct Marked<'a, M> {
    content: Element<'a, M>,
    hole: Hole,
}

macro_rules! delegate_widget {
    ($content:ident) => {
        fn children(&self) -> Vec<iced::advanced::widget::Tree> {
            vec![iced::advanced::widget::Tree::new(&self.$content)]
        }

        fn diff(&self, tree: &mut iced::advanced::widget::Tree) {
            tree.diff_children(std::slice::from_ref(&self.$content));
        }

        fn size(&self) -> iced::Size<Length> {
            self.$content.as_widget().size()
        }

        fn size_hint(&self) -> iced::Size<Length> {
            self.$content.as_widget().size_hint()
        }

        fn layout(
            &mut self,
            tree: &mut iced::advanced::widget::Tree,
            renderer: &iced::Renderer,
            limits: &iced::advanced::layout::Limits,
        ) -> iced::advanced::layout::Node {
            self.$content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
        }

        fn operate(
            &mut self,
            tree: &mut iced::advanced::widget::Tree,
            layout: iced::advanced::Layout<'_>,
            renderer: &iced::Renderer,
            operation: &mut dyn iced::advanced::widget::Operation,
        ) {
            self.$content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
        }

        fn update(
            &mut self,
            tree: &mut iced::advanced::widget::Tree,
            event: &iced::Event,
            layout: iced::advanced::Layout<'_>,
            cursor: iced::mouse::Cursor,
            renderer: &iced::Renderer,
            clipboard: &mut dyn iced::advanced::Clipboard,
            shell: &mut iced::advanced::Shell<'_, M>,
            viewport: &iced::Rectangle,
        ) {
            self.$content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }

        fn mouse_interaction(
            &self,
            tree: &iced::advanced::widget::Tree,
            layout: iced::advanced::Layout<'_>,
            cursor: iced::mouse::Cursor,
            viewport: &iced::Rectangle,
            renderer: &iced::Renderer,
        ) -> iced::mouse::Interaction {
            self.$content
                .as_widget()
                .mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
        }

        fn overlay<'b>(
            &'b mut self,
            tree: &'b mut iced::advanced::widget::Tree,
            layout: iced::advanced::Layout<'b>,
            renderer: &iced::Renderer,
            viewport: &iced::Rectangle,
            translation: iced::Vector,
        ) -> Option<iced::advanced::overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
            self.$content
                .as_widget_mut()
                .overlay(&mut tree.children[0], layout, renderer, viewport, translation)
        }
    };
}

impl<M> iced::advanced::Widget<M, iced::Theme, iced::Renderer> for Washed<'_, M> {
    delegate_widget!(content);

    fn draw(
        &self,
        tree: &iced::advanced::widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        self.hole.set(None);
        self.content
            .as_widget()
            .draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
        // Out to whole screen pixels, the row and the hole alike: a wash
        // edge part-covering a pixel left the accent strip's edge pixels
        // half washed, brighter (owner, 2026-12-16). Past the row there's
        // only the gap between rows, in the pane's own plate color.
        let scale = crate::widgets::pixel_scale();
        let snap_out = |r: iced::Rectangle| {
            let x0 = (r.x * scale).floor() / scale;
            let y0 = (r.y * scale).floor() / scale;
            let x1 = ((r.x + r.width) * scale).ceil() / scale;
            let y1 = ((r.y + r.height) * scale).ceil() / scale;
            iced::Rectangle::new(iced::Point::new(x0, y0), iced::Size::new(x1 - x0, y1 - y0))
        };
        let bounds = snap_out(layout.bounds());
        // Only where the row can be seen: the layer isn't clipped by the
        // scrolled list around it, so a row half out of the list washed
        // past the list's edge (owner, 2026-12-16).
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };
        let color = iced::Color {
            a: 0.6,
            ..crate::widgets::plate_color(theme)
        };
        // The wash over all of it but the hole: the bands above and
        // below the hole, and left and right of it.
        let rects = match self.hole.get().map(snap_out).and_then(|h| h.intersection(&bounds)) {
            None => vec![bounds],
            Some(h) => vec![
                iced::Rectangle::new(bounds.position(), iced::Size::new(bounds.width, h.y - bounds.y)),
                iced::Rectangle::new(
                    iced::Point::new(bounds.x, h.y + h.height),
                    iced::Size::new(bounds.width, bounds.y + bounds.height - h.y - h.height),
                ),
                iced::Rectangle::new(iced::Point::new(bounds.x, h.y), iced::Size::new(h.x - bounds.x, h.height)),
                iced::Rectangle::new(
                    iced::Point::new(h.x + h.width, h.y),
                    iced::Size::new(bounds.x + bounds.width - h.x - h.width, h.height),
                ),
            ],
        };
        // A layer of its own, over the content's text and pictures.
        renderer.with_layer(clip, |renderer| {
            for r in rects.into_iter().filter_map(|r| r.intersection(&clip)).filter(|r| r.width > 0.0 && r.height > 0.0) {
                renderer.fill_quad(
                    iced::advanced::renderer::Quad {
                        bounds: r,
                        ..Default::default()
                    },
                    color,
                );
            }
        });
    }
}

impl<M> iced::advanced::Widget<M, iced::Theme, iced::Renderer> for Marked<'_, M> {
    delegate_widget!(content);

    fn draw(
        &self,
        tree: &iced::advanced::widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
    ) {
        self.hole.set(Some(layout.bounds()));
        self.content
            .as_widget()
            .draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }
}
