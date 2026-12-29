//! The folder editor ([`render_folder_edit`]): the folder pane's slot rows,
//! title, limits line and the game's own rows after them.

use super::super::*;
use super::extras::{clickable, extra_edit_row, extra_kinds, extras_ticks, shown_extras, FolderExtra};
use super::icons::chip_icon;
use super::library::folder_edit_library;
use super::popover::with_chip_tooltip_issue;
use super::rows::{chip_accent, chip_stat_cells, chip_tint, render_build_violation_reasons, REGULAR_COLOR, TAG_COLOR};
use super::sort::library_sort_label;
use super::{BuildViolationKind, FolderUsage};
use sweeten::widget::{column, row};

/// How many copies of a Standard card right-clicking it in the library
/// builds up to: as many as a Star Force folder can hold.
pub(super) const STANDARD_CARD_COPIES: usize = 5;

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
    let limits = crate::dataview::legality::folder_limits(loaded.save.as_ref(), assets, folder_idx);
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
        folder_mark_counts(&*chips_view, assets, folder_idx, &edit.tags),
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
    let mut header_row = super::super::wrap_bar()
        .push(baseline_row([text(t!(lang, "folder-edit-folder")).size(TEXT_BODY).into(), caption_on_baseline(count)]));
    for part in super::super::components::sort_control_parts(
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
    mark_counts: Vec<(String, bool)>,
) -> Element<'a, Action> {
    let mut r = super::super::wrap_bar().spacing(12.0).line_spacing(2.0);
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
    // The DEF/REG and TAG counts sit at the right, under Clear all
    // (owner, 2026-12-29).
    for (label, over) in mark_counts {
        r = r.push_end(limit_caption(label, over));
    }
    r.into()
}

/// The folder's DEF/REG count (of 1) and TAG count (of 2), for the games
/// that have them, each with whether it shows red. TAG counts the staged
/// toggles: the game only lets Folder edit close with no TAG card or two
/// and takes a lone one off, and the editor does the same (a single
/// toggle is never written, so Save leaves the folder with none).
fn folder_mark_counts(
    chips_view: &dyn crate::dataview::save::ChipsView,
    assets: &dyn crate::dataview::rom::Assets,
    folder_idx: usize,
    staged_tags: &[usize],
) -> Vec<(String, bool)> {
    let mut counts = Vec::new();
    if let Some(reg) = chips_view.regular_chip_index(folder_idx) {
        counts.push((format!("{} {} / 1", assets.regular_chip_label(), reg.is_some() as usize), false));
    }
    if chips_view.tag_chip_indexes(folder_idx).is_some() {
        let n = staged_tags.len();
        counts.push((format!("TAG {n} / 2"), n == 1));
    }
    counts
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
