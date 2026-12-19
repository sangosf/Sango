//! The rows a game lists after a folder's own cards ([`FolderExtra`]): their
//! Show ticks, their read-only and editor rows, and those rows' buttons.

use super::super::*;
use super::icons::{art_icon_handle, chip_icon, element_cell_width, game_picture, icon_cell};
use super::popover::{chip_popover, with_chip_tooltip};
use super::rows::{chip_accent, chip_row_with_tail, chip_stat_cells, chip_tint, GroupedChip, TAIL_WIDTH};
use super::strip::{StripItem, StripMark};
use super::wash::{unwashed, washed_out_except, Hole};
use sweeten::widget::row;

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

impl FolderExtra {
    fn dimmed(&self) -> bool {
        match &self.item {
            StripItem::Card(_, _, dimmed) | StripItem::Picture { dimmed, .. } => *dimmed,
        }
    }
}

/// Whether `extras` hold White Cards (cards by ID) and Brother cards
/// (pictures): which of the Show ticks the folder has.
pub(super) fn extra_kinds(extras: &[FolderExtra]) -> (bool, bool) {
    let has_white_cards = extras.iter().any(|e| matches!(e.item, StripItem::Card(..)));
    let has_brother_cards = extras.iter().any(|e| matches!(e.item, StripItem::Picture { .. }));
    (has_white_cards, has_brother_cards)
}

/// The `extras` the Show White Cards and Show Brother cards ticks in
/// `state` leave in, in their order.
pub(super) fn shown_extras(mut extras: Vec<FolderExtra>, state: &State) -> Vec<FolderExtra> {
    extras.retain(|e| match e.item {
        StripItem::Card(..) => state.folder_show_white_cards,
        StripItem::Picture { .. } => state.folder_show_brother_cards,
    });
    extras
}

/// `extras` side by side as the folder lists them, with how many each
/// row stands for: grouped, the same card with the same mark and switch
/// one row (the White Cards a set holds twice); a picture is its own.
pub(super) fn extra_rows(extras: Vec<FolderExtra>, grouped: bool) -> Vec<(FolderExtra, usize)> {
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

/// One of a game's own rows in the read-only folder list, standing for
/// `count` of them (the count shown when `show_count_cell`): a card as a
/// folder card's row with its mark, a picture with its name and no
/// element or attack, the flyout its bigger picture and description.
pub(super) fn extra_view_row<M: 'static>(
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
pub(super) fn extra_edit_row<'a>(loaded: &'a OpenSave, extra: FolderExtra, row_idx: usize, folder: usize) -> Element<'a, Action> {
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
pub(super) fn clickable<'a>(content: Element<'a, Action>, on_press: Option<Action>, on_right: Option<Action>) -> Element<'a, Action> {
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
pub(super) fn edit_button(action: Action, tip: String) -> Element<'static, Action> {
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
