//! The read-only Folder tab: the folder's card rows, the game's own rows
//! after them, and the read-only folder shown while editing.

use super::super::*;
use super::extras::{
    clickable, edit_button, extra_kinds, extra_rows, extra_view_row, extras_ticks, shown_extras, small_tick,
    FolderExtra,
};
use super::rows::{chip_row_with_tail, GroupedChip};
use super::FolderUsage;
use sweeten::widget::column;

pub fn render_folder<M: 'static>(lang: &LanguageIdentifier, loaded: &OpenSave, opts: RenderOpts) -> Element<'static, M> {
    render_folder_with(lang, loaded, opts, vec![])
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
    let title = super::super::wrap_bar().push(baseline_row(
        std::iter::once(text(t!(lang, "folder-edit-folder")).size(TEXT_BODY).into())
            .chain(count.map(caption_on_baseline)),
    ));
    let mut ticks = super::super::wrap_bar().spacing(12.0).line_spacing(2.0).push(small_tick(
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
    let limits = crate::dataview::legality::folder_limits(loaded.save.as_ref(), assets, folder_idx);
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
pub(super) fn folder_items(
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
