//! The Abilities tab: the 20 ability slots against the Ability Wave's
//! capacity (Mega Man's Link Power), laid out like the Folder tab. The
//! editor is the folder editor's two panes: the slots on the left, every
//! ability the wave can take on the right, sorted by ID, raw ID, P
//! value or name, either way round.

use std::sync::Arc;

use iced::widget::{button, column, container, row, stack, text, Space};
use iced::{Alignment, Element, Fill, Length};
use sango_gamesupport_common_ui::dataview::rom::ChipClass;
use sango_gamesupport_common_ui::editor::loaded::OpenSave;
use sango_gamesupport_common_ui::editor::view::{
    baseline_row, caption_on_baseline, clear_all_button, drag_handle, edit_row_wrap, editor_pane, editor_panes, folder, limit_caption, placeholder,
    remove_button, reorder_list, sorted_library_header, AbilitySort, Action, DragEvent, State,
};
use sango_gamesupport_common_ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use sango_gamesupport_common_ui::t;
use sango_gamesupport_common_ui::widgets::{self, muted_text_style};
use sango_gamesupport_sf3_dataview::edit::{with_ability, SetAbilities};
use sango_gamesupport_sf3_dataview::rom;
use sango_gamesupport_sf3_dataview::save::{Save, Version, NUM_ABILITY_SLOTS};
use unic_langid::LanguageIdentifier;

/// A P value of 3000 is the capacity table's "no such level".
const NO_P_VALUE: u16 = 3000;
/// The effects the game skips without doing anything (Fire, Aqua, Elec
/// and Wood +40, Sword +40, Break +30).
const DO_NOTHING: [u16; 6] = [0x3874, 0x3877, 0x387a, 0x387d, 0x3880, 0x3883];
/// Mega Class +1 and Giga Class +1, which take the Mega and Giga card
/// stripes.
const MEGA_CLASS: u16 = 0x386f;
const GIGA_CLASS: u16 = 0x3871;
/// The abilities the game gives only once, so only one can be equipped:
/// HP+500 at 450 and 350 P, Mega Class +1 at 270 and 200 P, Giga Class
/// +1 at 400 P, Ace (Joker) Program and Humor Word.
const UNIQUE: [u16; 7] = [0x38d9, 0x38e5, 0x38da, 0x38e6, 0x38db, ACE_PROGRAM, 0x382b];
/// The most of one ability ID the game holds (the owned count at
/// +0x772 + 2 * (id - 0x3800) is 0-9), so the most that can be equipped;
/// only the group-0 class abilities can be equipped more than once.
const MAX_COPIES: usize = 9;
/// Ace Program, Joker Program on Red Joker (the cart's text names it
/// AcePrgm in both).
const ACE_PROGRAM: u16 = 0x382a;

pub fn save_of(loaded: &OpenSave) -> Option<&Save> {
    loaded.save.as_ref().as_any().downcast_ref::<Save>()
}

/// The cart's own tables, through any override layering.
pub fn cart_of(loaded: &OpenSave) -> Option<&rom::Assets> {
    loaded.assets.underlying_any().downcast_ref::<rom::Assets>()
}

/// Whether the Ability Wave can take this ability: it has a name and a
/// P value, and does something.
fn equippable(a: &rom::Ability) -> bool {
    a.capacity < NO_P_VALUE && !a.name.is_empty() && !DO_NOTHING.contains(&a.effect)
}

fn p_value(cart: &rom::Assets, id: u16) -> u32 {
    cart.ability(id).map_or(0, |a| a.capacity as u32)
}

fn total_p(cart: &rom::Assets, abilities: &[u16]) -> u32 {
    abilities.iter().map(|&id| p_value(cart, id)).sum()
}

fn group(cart: &rom::Assets, id: u16) -> u8 {
    cart.ability(id).map_or(0, |a| a.group)
}

pub(crate) fn name(cart: &rom::Assets, joker: bool, id: u16) -> String {
    if joker && cart.ability(id).is_some_and(|a| a.effect == ACE_PROGRAM) && !cart.joker_program().is_empty() {
        return cart.joker_program().to_owned();
    }
    cart.ability(id)
        .map(|a| a.name.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("{id:#06x}"))
}

/// The class stripe a card row would carry: Mega Class +1 the Mega
/// card's, Giga Class +1 the Giga card's, nothing for the rest.
pub(crate) fn accent(cart: &rom::Assets, id: u16) -> Option<iced::Color> {
    match cart.ability(id).map(|a| a.effect) {
        Some(MEGA_CLASS) => folder::class_accent(Some(ChipClass::Mega)),
        Some(GIGA_CLASS) => folder::class_accent(Some(ChipClass::Giga)),
        _ => None,
    }
}

/// The note that Ace Program (Joker Program on Red Joker, named as the
/// cart names it) is what Noise forms and the Noise gauge need, small
/// and gray, after the title screen's version mark: in the bar above the
/// tabs, and while editing left of Clear all.
pub(crate) fn program_note<'a>(lang: &LanguageIdentifier, save: &Save, cart: &rom::Assets) -> Element<'a, Action> {
    let program = name(cart, joker(save), ACE_PROGRAM);
    let note = text(t!(lang, "sf3-ability-program-note", program = program))
        .size(TEXT_CAPTION)
        .style(sango_gamesupport_common_ui::widgets::muted_text_style);
    // Before it, the title screen's Black Ace / Red Joker mark (the
    // cart's own), which bleeds over the line instead of making it taller.
    let mark = sango_gamesupport_common_ui::editor::view::bleed(
        crate::overview::title_mark(
            Some(cart),
            sango_gamesupport_sf3_dataview::save::MainMenuStar::Emblem,
            true,
        ),
        TEXT_BODY * 1.3,
    );
    row![mark, note].spacing(6).align_y(Alignment::Center).into()
}

/// Whether the save is Red Joker's, where Ace Program is Joker Program.
pub(crate) fn joker(save: &Save) -> bool {
    save.version() == Version::RedJoker
}

/// How many of an ability the save holds beyond its equipped copies:
/// the owned count counts the equipped ones too, so taking one off keeps
/// it in the save and equipping one uses up a held copy.
fn stock(save: &Save, equipped: &[u16], id: u16) -> u8 {
    let on = equipped.iter().filter(|&&e| e == id).count() as u8;
    save.ability_count(id).saturating_sub(on)
}

/// The tick for [`render_edit`]'s library: "Show Abilities present on
/// the save file".
pub(crate) fn owned_only_tick<'a>(lang: &LanguageIdentifier, on: bool) -> Element<'a, Action> {
    iced::widget::checkbox(on)
        .label(t!(lang, "ability-owned-only"))
        .on_toggle(Action::ToggleAbilityOwnedOnly)
        .size(TEXT_BODY)
        .text_size(12)
        .style(widgets::chunky_checkbox)
        .into()
}

/// The equipped abilities, empty slots dropped.
/// What in the equipped abilities keeps the game from starting with the
/// save, one line each: more P than the Link Power, an ability the game
/// gives only one of equipped twice, or more than [`MAX_COPIES`] of one.
/// These block Save (see `GameSaveEditor::build_report`).
pub(crate) fn errors(lang: &LanguageIdentifier, loaded: &OpenSave) -> Vec<String> {
    let (Some(save), Some(cart)) = (save_of(loaded), cart_of(loaded)) else {
        return vec![];
    };
    let equipped = packed(save);
    let joker = joker(save);
    let mut out = vec![];
    let used = total_p(cart, &equipped);
    let capacity = save.computed_link_power() as u32;
    if used > capacity {
        out.push(t!(lang, "ability-over-capacity", used = used as i64, capacity = capacity as i64));
    }
    let mut seen: Vec<u16> = vec![];
    for &id in &equipped {
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        let count = equipped.iter().filter(|&&e| e == id).count();
        if UNIQUE.contains(&id) && count > 1 {
            out.push(t!(lang, "ability-error-unique", ability = name(cart, joker, id), count = count as i64));
        } else if count > MAX_COPIES {
            out.push(t!(
                lang,
                "ability-error-copies",
                ability = name(cart, joker, id),
                count = count as i64,
                max = MAX_COPIES as i64
            ));
        }
    }
    out
}

fn packed(save: &Save) -> Vec<u16> {
    save.equipped_abilities().into_iter().filter(|&a| a != 0).collect()
}

/// An ability's name and P value, the line every list here shares: the
/// P value just after the name, on its baseline, filling the rest of the
/// row.
fn cells<'a>(cart: &rom::Assets, joker: bool, id: u16) -> Element<'a, Action> {
    baseline_row([
        text(name(cart, joker, id)).size(TEXT_BODY).into(),
        caption_on_baseline(
            text(format!("{}p", p_value(cart, id)))
                .size(TEXT_CAPTION)
                .style(muted_text_style)
                .width(Fill),
        ),
    ])
    .width(Fill)
    .into()
}

/// Rows keep a card row's height, which its 28 px picture sets.
const ROW_HEIGHT: f32 = 28.0;

/// The ability's description on hover, with `issue` beneath it.
fn with_description<'a>(
    cart: &rom::Assets,
    id: u16,
    note: Option<String>,
    issue: Option<String>,
    inner: Element<'a, Action>,
) -> Element<'a, Action> {
    let mut description = cart.ability(id).map(|a| a.description.clone()).unwrap_or_default();
    if let Some(note) = note {
        if !description.is_empty() {
            description.push('\n');
        }
        description.push_str(&note);
    }
    let description = (!description.is_empty()).then_some(description);
    folder::detail_popover_with_issue(inner, None, description, accent(cart, id), issue)
}

/// The cart's ABILITY card (the battle Results screen's picture for an
/// ability reward) as the popover and list icon draw it, made once per
/// cart.
fn ability_art(
    cart: &rom::Assets,
) -> Option<(
    (u32, u32, iced::widget::image::Handle),
    sango_gamesupport_common_ui::editor::loaded::ArtIcons,
)> {
    type Art = Option<(
        (u32, u32, iced::widget::image::Handle),
        sango_gamesupport_common_ui::editor::loaded::ArtIcons,
    )>;
    static HANDLES: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<usize, Art>>> =
        std::sync::LazyLock::new(Default::default);
    HANDLES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(cart.load_id())
        .or_insert_with(|| {
            let picture = cart.ability_picture()?.clone();
            let icons = sango_gamesupport_common_ui::editor::loaded::art_icons(&picture);
            let (w, h) = picture.dimensions();
            Some((
                (w, h, iced::widget::image::Handle::from_rgba(w, h, picture.into_raw())),
                icons,
            ))
        })
        .clone()
}

/// The ABILITY card (`small`: as the battle cards' list icons draw their
/// pictures, with the whole picture on hover; else the whole picture, 1
/// screen pixel per art pixel up to 150%, 2 from 175%, the owner's pick);
/// nothing when the cart has none.
pub(crate) fn ability_card<'a>(loaded: &OpenSave, cart: &rom::Assets, small: bool) -> Option<Element<'a, Action>> {
    let ((w, h, full), icons) = ability_art(cart)?;
    if small {
        let cell = folder::icon_cell(loaded, Some(folder::art_icon_handle(&icons)));
        return Some(folder::detail_popover_with_issue(cell, Some((w, h, full)), None, None, None));
    }
    let scale = widgets::pixel_scale();
    let times = if scale >= 1.75 - 1e-3 { 2.0 } else { 1.0 };
    Some(widgets::pixel_snap(
        iced::widget::image(full)
            .width(Length::Fixed(w as f32 * times / scale))
            .height(Length::Fixed(h as f32 * times / scale))
            .filter_method(iced::widget::image::FilterMethod::Nearest),
    ))
}

/// "Remaining" (white, as the title) and the Link Power the equipped
/// abilities leave (gray, #f30000 when they go over it: the owner's
/// colors).
fn remaining_part<'a>(lang: &LanguageIdentifier, save: &Save, cart: &rom::Assets) -> Element<'a, Action> {
    let used = total_p(cart, &packed(save)) as i64;
    let remaining = save.computed_link_power() as i64 - used;
    let number = text(t!(lang, "ability-remaining-value", remaining = remaining)).size(TEXT_CAPTION);
    let number = if remaining < 0 {
        number.color(iced::Color::from_rgb8(0xf3, 0x00, 0x00))
    } else {
        number.style(muted_text_style)
    };
    // As the title and its count beside it: the word at the body's size,
    // the number a caption on its baseline.
    baseline_row([
        text(t!(lang, "ability-remaining")).size(TEXT_BODY).into(),
        caption_on_baseline(number),
    ])
    .into()
}

/// The header's parts, each of which wraps to the next line whole: the
/// title with "n / 20", then the P values against the Link Power (red
/// when over).
fn title_parts<'a>(lang: &LanguageIdentifier, save: &Save, cart: &rom::Assets) -> [Element<'a, Action>; 2] {
    let equipped = packed(save);
    let used = total_p(cart, &equipped);
    let capacity = save.computed_link_power() as u32;
    let wave = limit_caption(
        t!(lang, "ability-wave", used = used as i64, capacity = capacity as i64),
        used > capacity,
    );
    let wave: Element<'a, Action> = if used > capacity {
        iced::widget::tooltip(
            wave,
            container(text(t!(
                lang,
                "ability-over-capacity",
                used = used as i64,
                capacity = capacity as i64
            )))
            .padding(8)
            .style(sango_gamesupport_common_ui::editor::view::tooltip_style),
            iced::widget::tooltip::Position::Bottom,
        )
        .into()
    } else {
        wave.into()
    };
    [
        baseline_row([
            text(t!(lang, "ability-edit-abilities")).size(TEXT_BODY).into(),
            caption_on_baseline(limit_caption(
                t!(
                    lang,
                    "ability-edit-count",
                    count = equipped.len() as i64,
                    limit = NUM_ABILITY_SLOTS as i64
                ),
                false,
            )),
        ])
        .into(),
        baseline_row([text(t!(lang, "ability-link-power")).size(TEXT_BODY).into(), caption_on_baseline(wave)])
            .spacing(6)
            .into(),
    ]
}

/// The read-only tab: the equipped abilities, one row each, the way the
/// folder lists its cards.
pub fn render<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave) -> Element<'a, Action> {
    let (Some(save), Some(cart)) = (save_of(loaded), cart_of(loaded)) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let header = container(
        sango_gamesupport_common_ui::editor::view::wrap_bar()
            .spacing(12.0)
            .extend(title_parts(lang, save, cart))
            .push(remaining_part(lang, save, cart)),
    )
    .width(Fill)
    .padding(style::HEADER_PADDING);
    let mut list = column![].spacing(widgets::row_gap());
    for (i, id) in packed(save).into_iter().enumerate() {
        let line = cells(cart, joker(save), id);
        let inner = row![line]
            .spacing(8)
            .height(Length::Fixed(ROW_HEIGHT))
            .align_y(Alignment::Center)
            .padding([3, 12]);
        let row = edit_row_wrap(container(inner).into(), accent(cart, id), i, None);
        list = list.push(with_description(cart, id, None, None, row));
    }
    // The Results screen's ABILITY card under the list.
    let card = ability_card(loaded, cart, false).map(|card| container(card).padding([10, 12]));
    container(column![header, widgets::hover_gaps(list)].push(card))
        .width(Fill)
        .style(widgets::pane)
        .round_clip()
        .into()
}

/// An edit that changes nothing: what a drag that didn't end in a drop
/// stages.
#[derive(Debug)]
struct Unchanged;

impl sango_gamesupport_common_ui::dataview::model::edit::GameEdit for Unchanged {
    fn apply(
        &self,
        _model: &mut sango_gamesupport_common_ui::dataview::model::SaveModel,
    ) -> sango_gamesupport_common_ui::dataview::model::edit::Invalidation {
        Default::default()
    }
}

fn set(abilities: Vec<u16>) -> Action {
    Action::Game(Arc::new(SetAbilities(abilities)))
}

/// The editor: the 20 slots (left) beside every ability the wave can
/// take (right). A slot's ability can be removed or dragged to another
/// place; a library row equips its ability the way the game does,
/// taking the place of the equipped one of its group. A row that would
/// overfill the slots or the Link Power is grayed out and says why.
pub fn render_edit<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, state: &'a State) -> Element<'a, Action> {
    let (Some(edit), Some(save), Some(cart)) = (state.editing.as_ref(), save_of(loaded), cart_of(loaded)) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let equipped = packed(save);
    let used = total_p(cart, &equipped);
    let capacity = save.computed_link_power() as u32;

    // ----- Left pane: the slots -----
    let mut rows: Vec<Element<'a, Action>> = Vec::with_capacity(NUM_ABILITY_SLOTS);
    for slot in 0..NUM_ABILITY_SLOTS {
        let row = match equipped.get(slot) {
            Some(&id) => {
                let mut rest = equipped.clone();
                rest.remove(slot);
                let line = cells(cart, joker(save), id);
                let inner = row![line, remove_button(set(rest))]
                    .spacing(8)
                    .height(Length::Fixed(ROW_HEIGHT))
                    .align_y(Alignment::Center)
                    .padding([3, 12]);
                let inner = with_description(cart, id, None, None, inner.into());
                edit_row_wrap(inner, accent(cart, id), slot, Some(drag_handle()))
            }
            None => {
                let inner = row![text("—").size(TEXT_BODY).style(muted_text_style).width(Fill)]
                    .height(Length::Fixed(ROW_HEIGHT))
                    .align_y(Alignment::Center)
                    .padding([3, 12]);
                edit_row_wrap(
                    inner.into(),
                    None,
                    slot,
                    Some(Space::new().width(Length::Fixed(16.0)).into()),
                )
            }
        };
        rows.push(row);
    }
    // A drop moves an ability; a drop on an empty slot moves it to the
    // end of the packed list, so no gap opens.
    let order = equipped.clone();
    let slots = reorder_list(rows, move |ev| match ev {
        DragEvent::Dropped { index, target_index } if index < order.len() => {
            let to = target_index.min(order.len() - 1);
            let mut moved = order.clone();
            let id = moved.remove(index);
            moved.insert(to, id);
            set(moved)
        }
        _ => Action::Game(Arc::new(Unchanged)),
    });
    let header = sango_gamesupport_common_ui::editor::view::wrap_bar()
        .spacing(12.0)
        .extend(title_parts(lang, save, cart))
        .push(remaining_part(lang, save, cart))
        // The Ace/Joker Program note is in the top bar, both modes.
        .push_end(clear_all_button(lang, set(vec![])));
    let slots_pane = editor_pane(container(header).width(Fill).padding(style::HEADER_PADDING), slots);

    // ----- Right pane: the library -----
    let filter = edit.ability_filter.to_lowercase();
    let mut library = column![].spacing(widgets::row_gap());
    let mut shown = 0usize;
    let joker = joker(save);
    for a in sorted_library(
        cart,
        joker,
        state.ability_sort,
        state.ability_descending,
        // What the save holds is listed whatever its P value.
        state.ability_cheapest_only && !state.ability_owned_only,
    ) {
        if !filter.is_empty() && !name(cart, joker, a.id).to_lowercase().contains(filter.as_str()) {
            continue;
        }
        // With "Show Abilities present on the save file", only what the
        // save holds beyond the equipped copies, with its count.
        let count = state.ability_owned_only.then(|| stock(save, &equipped, a.id));
        if count == Some(0) {
            continue;
        }
        let next = with_ability(&equipped, a.id, |id| group(cart, id));
        let replaced = (a.group != 0)
            .then(|| equipped.iter().copied().find(|&e| group(cart, e) == a.group))
            .flatten();
        let issue = match &next {
            None => Some(t!(lang, "ability-cannot-add-full")),
            Some(_) if replaced == Some(a.id) => Some(t!(lang, "ability-equipped")),
            // The Debug tab's "Ignore editor limits" lifts the game's rules
            // (one-only, copies, Link Power); a full list stays full.
            Some(_) if sango_gamesupport_common_ui::widgets::ignore_editor_limits() => None,
            Some(_) if UNIQUE.contains(&a.id) && equipped.contains(&a.id) => Some(t!(lang, "ability-unique-equipped")),
            Some(_) if equipped.iter().filter(|&&e| e == a.id).count() >= MAX_COPIES => {
                Some(t!(lang, "ability-max-copies", max = MAX_COPIES as i64))
            }
            Some(next) => {
                let cost = a.capacity as u32;
                let after = total_p(cart, next);
                (after > capacity && after > used).then(|| {
                    t!(
                        lang,
                        "ability-cannot-add-capacity",
                        cost = cost as i64,
                        free = capacity.saturating_sub(after - cost) as i64
                    )
                })
            }
        };
        let note = replaced.filter(|&r| r != a.id).map(|r| {
            t!(
                lang,
                "ability-replaces",
                ability = format!("{} ({}p)", name(cart, joker, r), p_value(cart, r))
            )
        });
        // All 20 slots taken, or too little Link Power left, is a full
        // list: not dimmed. Already equipped (and only one allowed) and
        // the copy rule dim.
        let dim = next.is_some()
            && issue.is_some()
            && (replaced == Some(a.id)
                || UNIQUE.contains(&a.id) && equipped.contains(&a.id)
                || equipped.iter().filter(|&&e| e == a.id).count() >= MAX_COPIES);
        let on_add = next.filter(|_| issue.is_none()).map(set);
        library = library.push(library_row(cart, joker, a.id, count, shown, on_add, note, issue, dim));
        shown += 1;
    }
    let library_header = sorted_library_header(
        lang,
        t!(lang, "ability-edit-search"),
        &edit.ability_filter,
        Action::AbilityFilterChanged,
        &AbilitySort::ALL,
        state.ability_sort,
        sort_label,
        Action::AbilitySortChanged,
        Some((state.ability_descending, Action::AbilityDescendingChanged)),
    );
    // The ABILITY card, then the two ticks (the owner's order).
    let cheapest_only = container(
        row![]
            .push(ability_card(loaded, cart, true))
            .push(
                iced::widget::checkbox(state.ability_cheapest_only)
                    .label(t!(lang, "ability-cheapest-only"))
                    .on_toggle(Action::ToggleAbilityCheapestOnly)
                    .size(TEXT_BODY)
                    .text_size(12)
                    .style(widgets::chunky_checkbox),
            )
            .push(owned_only_tick(lang, state.ability_owned_only))
            .spacing(12)
            .align_y(Alignment::Center),
    )
    .width(Fill)
    .padding(iced::Padding {
        top: 0.0,
        right: 12.0,
        bottom: 8.0,
        left: 12.0,
    });
    editor_panes(slots_pane, editor_pane(column![library_header, cheapest_only], widgets::hover_gaps(library)))
}

fn sort_label(sort: AbilitySort, lang: &LanguageIdentifier) -> String {
    match sort {
        AbilitySort::Id => t!(lang, "ability-sort-id"),
        AbilitySort::Hex => t!(lang, "ability-sort-hex"),
        AbilitySort::PValue => t!(lang, "ability-sort-p-value"),
        AbilitySort::Name => t!(lang, "ability-sort-name"),
    }
}

/// Every ability the wave can take, in `sort` order, back to front when
/// `descending`. `cheapest_only` keeps, of each ability, only its
/// cheapest P value ([`cheapest`]).
fn sorted_library(
    cart: &rom::Assets,
    joker: bool,
    sort: AbilitySort,
    descending: bool,
    cheapest_only: bool,
) -> Vec<&rom::Ability> {
    let all: Vec<&rom::Ability> = cart.abilities().iter().filter(|a| equippable(a)).collect();
    let mut list: Vec<&rom::Ability> = all
        .iter()
        .copied()
        .filter(|a| !cheapest_only || cheapest(&all, a))
        .collect();
    // The game's own orders: by ID is by each effect's sort key, then
    // level (the dearest first); by P value and by name ties go the
    // same way. Hex is the raw ability ID.
    let id = |a: &rom::Ability| (a.sort_key, a.level, a.id);
    let p = |a: &rom::Ability| (a.capacity, a.sort_key, a.level, a.id);
    match sort {
        AbilitySort::Id => list.sort_by_key(|a| id(a)),
        AbilitySort::Hex => list.sort_by_key(|a| a.id),
        AbilitySort::PValue => list.sort_by_key(|a| p(a)),
        AbilitySort::Name => list.sort_by_cached_key(|a| (name(cart, joker, a.id).to_lowercase(), id(a))),
    }
    if descending {
        list.reverse();
    }
    list
}

/// Whether `a` is the cheapest of its ability (the abilities of its
/// effect, one per P value) worth listing: the cheapest of the ones the
/// game gives more than once, and any unique one cheaper still, since it
/// can be had only once. With no unique one cheaper, the unique ones show
/// too.
fn cheapest(all: &[&rom::Ability], a: &rom::Ability) -> bool {
    let same: Vec<&rom::Ability> = all.iter().copied().filter(|b| b.effect == a.effect).collect();
    let min_overall = same.iter().map(|b| b.capacity).min().unwrap_or(a.capacity);
    let min_repeatable = same
        .iter()
        .filter(|b| !UNIQUE.contains(&b.id))
        .map(|b| b.capacity)
        .min()
        .unwrap_or(min_overall);
    if UNIQUE.contains(&a.id) {
        min_repeatable == min_overall || a.capacity < min_repeatable
    } else {
        a.capacity == min_repeatable
    }
}

/// One library row: the whole row equips the ability. One that can't be
/// equipped has a tooltip saying why, and is washed out like the folder
/// library's when `dim` (not when the list is just full).
fn library_row<'a>(
    cart: &rom::Assets,
    joker: bool,
    id: u16,
    count: Option<u8>,
    row_idx: usize,
    on_add: Option<Action>,
    note: Option<String>,
    issue: Option<String>,
    dim: bool,
) -> Element<'a, Action> {
    let accent = accent(cart, id);
    let line = cells(cart, joker, id);
    // The count column, as the folder's grouped rows have it: muted at 1.
    let count = count.map(|n| {
        text(format!("{n}×"))
            .size(TEXT_BODY)
            .width(Length::Fixed(22.0))
            .style(move |theme: &iced::Theme| text::Style {
                color: Some(if n == 1 {
                    widgets::muted_color(theme)
                } else {
                    theme.palette().text
                }),
            })
    });
    let inner = row![]
        .push(count)
        .push(line)
        .spacing(10)
        .height(Length::Fixed(ROW_HEIGHT))
        .align_y(Alignment::Center);
    let stripe: Element<'a, Action> = container(Space::new())
        .width(Length::Fixed(6.0))
        .height(Fill)
        .style(move |_theme: &iced::Theme| container::Style {
            background: accent.map(iced::Background::Color),
            ..Default::default()
        })
        .into();
    let content = row![stripe, container(inner).width(Fill).padding([3, 12])]
        .height(Length::Shrink)
        .align_y(Alignment::Center);
    let addable = on_add.is_some();
    let mut body = button(content)
        .width(Fill)
        .padding(0)
        .style(widgets::list_item(false, row_idx));
    if let Some(action) = on_add {
        body = body.on_press(action);
    }
    let row: Element<'a, Action> = if addable || !dim {
        body.into()
    } else {
        stack![
            body,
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
    };
    with_description(cart, id, note, issue, row)
}

/// The tab as text: an ability and its P value a line, then the total
/// against the Link Power.
pub fn as_text(loaded: &OpenSave) -> Option<String> {
    let (save, cart) = (save_of(loaded)?, cart_of(loaded)?);
    let equipped = packed(save);
    let mut out = String::new();
    for &id in &equipped {
        out.push_str(&format!("{}\t{}\n", name(cart, joker(save), id), p_value(cart, id)));
    }
    out.push_str(&format!("{} / {} P\n", total_p(cart, &equipped), save.computed_link_power()));
    Some(out)
}
