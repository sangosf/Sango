//! The editors' card library: its pane, its rows and which issues gray a
//! row out.

use super::super::*;
use super::edit::STANDARD_CARD_COPIES;
use super::icons::chip_icon;
use super::popover::with_chip_tooltip_issue;
use super::rows::{chip_accent, chip_stat_cells, chip_tint};
use super::sort::{library_sort_label, sorted_library_entries};
use super::wash::background_washed;
use super::{BuildViolationKind, FolderUsage};
use sweeten::widget::{column, row};

/// The folder editor's card library: every card the folder may hold or
/// `disabled_card_reason` explains, each row adding it unless the folder
/// is `full` or a limit keeps it out.
#[allow(clippy::too_many_arguments)]
pub(super) fn folder_edit_library<'a>(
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
        for reason in issues.iter().map(|issue| crate::legality::library_add_reason(lang, issue.clone())) {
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

/// Whether an issue one more copy of a card would have grays its library
/// row out: the card's own copy limit or legality, not a Mega, Giga
/// (owner, 2026-12-05) or package card type total (owner, 2026-12-18:
/// a card of such a type grays at its own limit, not when the folder holds
/// the type's limit). Every issue keeps the card from being added
/// (owner, 2026-12-14): a card whose class is at its limit stays in its
/// colors, its tooltip saying why, as with a full folder.
fn blocks_adding(kind: &crate::legality::BuildViolationKind) -> bool {
    use crate::legality::BuildViolationKind as K;
    match kind {
        K::ChipIllegalForGame | K::TooManyCopiesOfChip { .. } => true,
        K::TooManyMegaChips { .. } | K::TooManyGigaChips { .. } | K::TooManyCustomCards { .. } => false,
    }
}
