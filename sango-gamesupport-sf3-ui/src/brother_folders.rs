//! The Brother Folders tab's Simple mode: the six Brothers one after the
//! other, each with every Mega and Giga in their folder, the only cards a
//! Brother card takes from a folder that matter, listed in two columns
//! (Brothers 1-3 and 4-6) while the window is at least 16:10 and, in the
//! editor, the cards fit. A Brother with none of a class shows an empty
//! slot for it; in the editor, "+ Mega" / "+ Giga" add more empty slots
//! up to the legit limits ([`brother_can_add_class`]). Both modes show
//! Gigas from both editions and enable each exclusive Giga only for a
//! Brother of its edition.

use std::ops::Range;
use std::sync::Arc;

use iced::widget::{button, column, container, mouse_area, responsive, row, text, Space};
use iced::{Alignment, Element, Fill, Length};
use sango_gamesupport_common_ui::dataview::rom::ChipClass;
use sango_gamesupport_common_ui::editor::loaded::OpenSave;
use sango_gamesupport_common_ui::editor::view::{
    baseline_row, caption_on_baseline, clear_all_button, edit_row_wrap_maybe_danger_text, editor_pane, editor_panes, folder, limit_caption, placeholder, remove_button,
    remove_button_right, Action, State,
};
use sango_gamesupport_common_ui::dataview::legality::folder_limits;
use sango_gamesupport_common_ui::editor::view::folder::{BuildViolationKind, FolderUsage};
use sango_gamesupport_common_ui::model::edit::GameEdit;
use sango_gamesupport_common_ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use sango_gamesupport_common_ui::t;
use sango_gamesupport_common_ui::widgets::{self, muted_text_style};
use sango_gamesupport_sf3_dataview::edit::{
    brother_can_add_class, brother_can_hold, brother_class_cards, brother_opposing_gigas, AddBrotherClassCards,
    RemoveBrotherCards,
};
use sango_gamesupport_sf3_dataview::save::{Save, Version, FIRST_BROTHER_FOLDER, NUM_BROTHER_FOLDERS};
use unic_langid::LanguageIdentifier;

use crate::abilities::{cart_of, save_of};
use crate::brothers::version_label;
use crate::purpose::owner_label;

const CLASSES: [ChipClass; 2] = [ChipClass::Mega, ChipClass::Giga];
/// The first Brother of the wide layout's second column.
const SECOND_COLUMN: usize = 3;
/// An editor slot's width besides its icon, name and element: the stripe,
/// the padding, the gaps between cells, the attack and the remove button.
const SLOT_CHROME: f32 = 6.0 + 2.0 * 12.0 + 4.0 * 8.0 + 46.0 + 29.0;
/// The pane's scrollbar.
const SCROLLBAR_WIDTH: f32 = 12.0;
/// The share of the text size an average ASCII card name letter takes.
const LETTER_WIDTH: f32 = 0.6;

/// A class's index in [`State`]'s empty slot counts.
fn class_index(class: ChipClass) -> usize {
    if class == ChipClass::Mega {
        0
    } else {
        1
    }
}

/// Each Brother's Megas and Gigas, and the empty slots the editor added.
/// A Mega or Giga a package keeps out of the Brother Roulette isn't a
/// slot (Advanced mode still edits it): it only counts toward the
/// Brother's legit Mega and Giga limits.
struct Slots {
    cards: [[Vec<u16>; 2]; NUM_BROTHER_FOLDERS],
    /// The Megas and Gigas out of the Roulette, per class.
    outside: [[usize; 2]; NUM_BROTHER_FOLDERS],
    added: [[u8; 2]; NUM_BROTHER_FOLDERS],
}

impl Slots {
    fn new(loaded: &OpenSave, save: &Save, state: Option<&State>) -> Self {
        let assets = loaded.assets.as_ref();
        let mut added = [[0; 2]; NUM_BROTHER_FOLDERS];
        if let Some(edit) = state.and_then(|s| s.editing.as_ref()) {
            added.copy_from_slice(&edit.brother_empty_slots[..NUM_BROTHER_FOLDERS]);
        }
        let all: [[Vec<u16>; 2]; NUM_BROTHER_FOLDERS] =
            std::array::from_fn(|b| CLASSES.map(|class| brother_class_cards(save, assets, b, class)));
        Self {
            cards: std::array::from_fn(|b| {
                std::array::from_fn(|c| roulette_cards(loaded, &all[b][c]))
            }),
            outside: std::array::from_fn(|b| std::array::from_fn(|c| all[b][c].len() - roulette_cards(loaded, &all[b][c]).len())),
            added,
        }
    }

    fn cards(&self, brother: usize, class: ChipClass) -> &[u16] {
        &self.cards[brother][class_index(class)]
    }

    fn added(&self, brother: usize, class: ChipClass) -> usize {
        self.added[brother][class_index(class)] as usize
    }

    /// The Brother's empty slots of `class`: the one a class with no card
    /// shows, and the added ones. Whether one of the added is first.
    fn open(&self, brother: usize, class: ChipClass) -> Option<bool> {
        if self.cards(brother, class).is_empty() {
            Some(false)
        } else {
            (self.added(brother, class) > 0).then_some(true)
        }
    }

    /// Whether "+ Mega" / "+ Giga" can add another slot for the Brother.
    fn can_add(&self, brother: usize, class: ChipClass) -> bool {
        if widgets::ignore_editor_limits() {
            return true;
        }
        let count = |class| {
            let cards = self.cards(brother, class).len();
            cards.max(1) + self.added(brother, class) + self.outside[brother][class_index(class)]
        };
        brother_can_add_class(count(ChipClass::Mega), count(ChipClass::Giga), class)
    }

    /// The Brothers with an empty slot of `card`'s class who can hold it
    /// and don't yet; with the Debug tab's Ignore editor limits, every
    /// Brother with an empty slot of its class.
    fn takers(&self, loaded: &OpenSave, save: &Save, card: u16) -> Vec<usize> {
        let assets = loaded.assets.as_ref();
        let Some(class) = assets.chip(card as usize).map(|c| c.class()) else {
            return vec![];
        };
        let ignore = widgets::ignore_editor_limits();
        (0..NUM_BROTHER_FOLDERS)
            .filter(|&b| self.open(b, class).is_some())
            .filter(|&b| ignore || !self.cards(b, class).contains(&card))
            .filter(|&b| ignore || brother_can_hold(save, assets, b, card as usize))
            .collect()
    }

    /// `card` put in an empty slot of each of `brothers`, the added ones
    /// counted off.
    fn fill(&self, loaded: &OpenSave, brothers: &[usize], card: u16) -> Action {
        let class = loaded.assets.chip(card as usize).map(|c| c.class()).unwrap_or(ChipClass::Mega);
        let used = brothers
            .iter()
            .filter(|&&b| self.open(b, class) == Some(true))
            .map(|&b| (b, class_index(class), -1))
            .collect();
        let edit: Arc<dyn GameEdit> = Arc::new(AddBrotherClassCards {
            cards: brothers.iter().map(|&b| (b, card)).collect(),
            copies: widgets::ignore_editor_limits(),
        });
        Action::BrotherEmptySlots(used, Some(edit))
    }
}

/// Those of `cards` that can come up in the Brother Roulette.
fn roulette_cards(loaded: &OpenSave, cards: &[u16]) -> Vec<u16> {
    cards.iter().copied().filter(|&c| loaded.assets.in_brother_roulette(c as usize)).collect()
}

/// `card`'s legality issues in the Brother's folder, as Advanced Mode
/// shows them: too many copies, over the class limits, not for the game.
fn card_issues(loaded: &OpenSave, brother: usize, card: u16) -> Vec<BuildViolationKind> {
    let (save, assets) = (loaded.save.as_ref(), loaded.assets.as_ref());
    let folder = FIRST_BROTHER_FOLDER + brother;
    let limits = folder_limits(save, assets, folder);
    FolderUsage::scan(save, assets, folder).chip_issues(assets, card as usize, &limits, 0)
}

/// Whether the Brother's folder holds more copies of a Mega or Giga than
/// the folder rules allow (one, unless a package says otherwise): only an
/// outside save can, and it keeps the save from being saved.
fn has_extra_copies(loaded: &OpenSave, save: &Save, brother: usize) -> bool {
    CLASSES
        .into_iter()
        .flat_map(|class| brother_class_cards(save, loaded.assets.as_ref(), brother, class))
        .any(|card| {
            card_issues(loaded, brother, card)
                .iter()
                .any(|issue| matches!(issue, BuildViolationKind::TooManyCopiesOfChip { .. }))
        })
}

/// Whether the Brother's folder holds more cards of `class` than the
/// folder rules allow (the legit limits, 10 Megas and 5 Gigas traded off,
/// unless a package says otherwise): only an outside save can, and it
/// keeps the save from being saved.
fn over_class_limit(loaded: &OpenSave, save: &Save, brother: usize, class: ChipClass) -> bool {
    brother_class_cards(save, loaded.assets.as_ref(), brother, class).into_iter().any(|card| {
        card_issues(loaded, brother, card).iter().any(|issue| match class {
            ChipClass::Mega => matches!(issue, BuildViolationKind::TooManyMegaChips { .. }),
            _ => matches!(issue, BuildViolationKind::TooManyGigaChips { .. }),
        })
    })
}

/// What in the Brother's folder keeps the save from being saved: more
/// copies of a Mega or Giga than allowed, more Megas or Gigas than allowed.
fn save_problems(lang: &LanguageIdentifier, loaded: &OpenSave, save: &Save, brother: usize) -> Vec<String> {
    let mut problems = vec![];
    if has_extra_copies(loaded, save, brother) {
        problems.push(t!(lang, "sf3-brother-folders-extra-copies"));
    }
    if over_class_limit(loaded, save, brother, ChipClass::Mega) {
        problems.push(t!(lang, "sf3-brother-folders-too-many-megas"));
    }
    if over_class_limit(loaded, save, brother, ChipClass::Giga) {
        problems.push(t!(lang, "sf3-brother-folders-too-many-gigas"));
    }
    problems
}

/// What keeps the save from being saved on this tab ([`save_problems`]),
/// "Brother N: ...", one line per problem.
pub(crate) fn errors(lang: &LanguageIdentifier, loaded: &OpenSave) -> Vec<String> {
    let Some(save) = save_of(loaded) else {
        return vec![];
    };
    (0..NUM_BROTHER_FOLDERS)
        .flat_map(|b| {
            save_problems(lang, loaded, save, b)
                .into_iter()
                .map(move |problem| (b, problem))
        })
        .map(|(b, problem)| format!("{}: {}", owner_label(lang, b + 1), problem))
        .collect()
}

/// The warning about the Brother's folder, if it needs one: a Giga of the
/// version they don't play, and what keeps the save from being saved.
fn folder_warning(lang: &LanguageIdentifier, loaded: &OpenSave, save: &Save, brother: usize) -> Option<String> {
    let mut parts = vec![];
    if brother_opposing_gigas(save, loaded.assets.as_ref(), brother) > 0 {
        parts.push(t!(lang, "sf3-brother-folders-opposing-giga"));
    }
    parts.extend(save_problems(lang, loaded, save, brother));
    let sentence = parts.join(", ");
    let mut letters = sentence.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect())
}

/// A Brother's name over their slots, the warning if their folder needs
/// one ([`folder_warning`]) and, editing (`slots`), the "+ Mega" / "+ Giga"
/// buttons at the right end.
fn brother_label<'a>(
    lang: &LanguageIdentifier,
    loaded: &OpenSave,
    save: &Save,
    brother: usize,
    slots: Option<&Slots>,
) -> Element<'a, Action> {
    let mut label = row![text(owner_label(lang, brother + 1))
        .size(TEXT_CAPTION)
        .style(muted_text_style)]
    .spacing(8)
    .align_y(Alignment::Center);
    match folder_warning(lang, loaded, save, brother) {
        Some(warning) => {
            let icon = lucide_icons::Icon::TriangleAlert
                .widget()
                .size(TEXT_CAPTION)
                .style(|theme: &iced::Theme| text::Style { color: Some(theme.palette().danger) });
            label = label
                .push(row![icon, limit_caption(warning, true)].spacing(4).align_y(Alignment::Center).width(Fill));
        }
        None => label = label.push(Space::new().width(Fill)),
    }
    if let Some(slots) = slots {
        for class in CLASSES {
            let name = match class {
                ChipClass::Mega => t!(lang, "sf3-brother-folders-add-mega"),
                _ => t!(lang, "sf3-brother-folders-add-giga"),
            };
            let add = Action::BrotherEmptySlots(vec![(brother, class_index(class), 1)], None);
            label = label.push(
                button(
                    row![
                        lucide_icons::Icon::RectangleHorizontalPlus.widget().size(TEXT_CAPTION),
                        text(name).size(TEXT_CAPTION)
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([1, 8])
                    .style(widgets::neutral)
                    .on_press_maybe(slots.can_add(brother, class).then_some(add)),
            );
        }
    }
    container(label).padding([4, 12]).into()
}

/// The Brothers as `brother_column` lays out a run of them, in two
/// columns or one.
fn brother_columns<'a>(two: bool, brother_column: impl Fn(Range<usize>) -> Element<'a, Action>) -> Element<'a, Action> {
    if two {
        row![
            brother_column(0..SECOND_COLUMN),
            brother_column(SECOND_COLUMN..NUM_BROTHER_FOLDERS)
        ]
        .spacing(widgets::row_gap())
        .into()
    } else {
        brother_column(0..NUM_BROTHER_FOLDERS)
    }
}

pub fn render<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave) -> Element<'a, Action> {
    let Some(save) = save_of(loaded) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let slots = Slots::new(loaded, save, None);
    let list = brother_columns(widgets::window_is_wide(), |brothers| {
        let mut list = column![].spacing(widgets::row_gap()).width(Fill);
        let mut row_idx = 0;
        for brother in brothers {
            list = list.push(brother_label(lang, loaded, save, brother, None));
            for class in CLASSES {
                let cards = slots.cards(brother, class);
                let shown: Vec<Option<usize>> = match cards {
                    [] => vec![None],
                    cards => cards.iter().map(|&c| Some(c as usize)).collect(),
                };
                for card in shown {
                    list = list.push(folder::chip_row(
                        lang,
                        loaded,
                        card,
                        &folder::GroupedChip::default(),
                        false,
                        row_idx,
                        card.map(|c| card_issues(loaded, brother, c as u16)).unwrap_or_default(),
                        None,
                    ));
                    row_idx += 1;
                }
            }
        }
        // Its slots' stripes make it Fill as they go in, which would leave
        // the columns' row with no height to share in a scrolling pane.
        widgets::hover_gaps(list.height(Length::Shrink))
    });
    container(list).width(Fill).style(widgets::pane).round_clip().into()
}

/// One editor slot: the card with its remove button, or "—", under the
/// class's stripe. An empty slot `added` with "+ Mega" / "+ Giga" has a
/// remove button too. Like its library row, a card gives itself to the
/// first Brother with an empty slot for it who can hold it when clicked,
/// to every such Brother when right-clicked.
fn slot_row<'a>(
    lang: &LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &Save,
    slots: &Slots,
    brother: usize,
    class: ChipClass,
    card: Option<u16>,
    added: bool,
    row_idx: usize,
) -> Element<'a, Action> {
    let accent = folder::class_accent(Some(class));
    let id = card.map(|c| c as usize);
    let mut inner = row![folder::chip_icon(loaded, id)].spacing(8).align_y(Alignment::Center);
    match card {
        Some(card) => {
            let name = loaded.assets.chip(card as usize).and_then(|c| c.name()).unwrap_or_else(|| "???".to_string());
            let [element, atk] = folder::chip_stat_cells(loaded, None, card as usize);
            let holders = (0..NUM_BROTHER_FOLDERS).filter(|&b| slots.cards(b, class).contains(&card));
            let remove = |cards: Vec<(usize, u16)>, every_copy| Action::Game(Arc::new(RemoveBrotherCards { cards, every_copy }));
            inner = inner
                .push(text(name).size(TEXT_BODY).width(Fill))
                .push(element)
                .push(atk)
                // The ✕ takes this copy out; right-clicked, every copy from
                // every Brother holding it.
                .push(remove_button_right(
                    remove(vec![(brother, card)], false),
                    Some(remove(holders.map(|b| (b, card)).collect(), true)),
                ));
        }
        None => {
            inner = inner.push(text("—").size(TEXT_BODY).style(muted_text_style).width(Fill));
            if added {
                inner = inner.push(remove_button(Action::BrotherEmptySlots(
                    vec![(brother, class_index(class), -1)],
                    None,
                )));
            }
        }
    }
    let issues = card.map(|c| card_issues(loaded, brother, c)).unwrap_or_default();
    let reason = folder::render_build_violation_reasons(lang, loaded, &issues);
    let tipped = folder::with_chip_tooltip_issue(loaded, id, accent, reason, inner.padding([3, 12]).into());
    let row = edit_row_wrap_maybe_danger_text(tipped, accent, row_idx, None, !issues.is_empty());
    let Some(card) = card else {
        return row;
    };
    let takers = slots.takers(loaded, save, card);
    match takers.first() {
        Some(&first) => mouse_area(row)
            .on_press(slots.fill(loaded, &[first], card))
            .on_right_press(slots.fill(loaded, &takers, card))
            .interaction(iced::mouse::Interaction::Pointer)
            .into(),
        None => row,
    }
}

/// The list pane's width that fits two columns of editor slots, each
/// with room for the longest Mega or Giga name beside its element icons.
fn two_column_width(loaded: &OpenSave) -> f32 {
    let assets = loaded.assets.as_ref();
    // Folder cards only: not the server and Galaxy Advance cards from 0x500.
    let name_width = (0..assets.num_chips().min(0x500))
        .filter_map(|id| assets.chip(id))
        .filter(|c| CLASSES.contains(&c.class()))
        .filter_map(|c| c.name())
        .map(|name| {
            name.chars()
                .map(|c| if c.is_ascii() { LETTER_WIDTH } else { 1.0 })
                .sum::<f32>()
                * TEXT_BODY
        })
        .fold(0.0, f32::max);
    let icon = folder::chip_icon_box(loaded).0.max(28.0);
    let slot = SLOT_CHROME + icon + name_width + folder::element_cell_width(loaded);
    2.0 * slot + 1.0 + SCROLLBAR_WIDTH
}

/// The left pane: the Brothers' slots, under the class counts.
fn brothers_pane<'a>(
    lang: &'a LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &'a Save,
    slots: &Slots,
    two_columns: bool,
) -> Element<'a, Action> {
    let brothers = 0..NUM_BROTHER_FOLDERS;
    let list = brother_columns(two_columns, |brothers| {
        let mut list = column![].spacing(widgets::row_gap()).width(Fill);
        let mut row_idx = 0;
        for brother in brothers {
            list = list.push(brother_label(lang, loaded, save, brother, Some(slots)));
            for class in CLASSES {
                let cards = slots.cards(brother, class);
                let mut rows: Vec<(Option<u16>, bool)> = cards.iter().map(|&c| (Some(c), false)).collect();
                if cards.is_empty() {
                    rows.push((None, false));
                }
                rows.extend(std::iter::repeat_n((None, true), slots.added(brother, class)));
                for (card, added) in rows {
                    list = list.push(slot_row(lang, loaded, save, slots, brother, class, card, added, row_idx));
                    row_idx += 1;
                }
            }
        }
        // Its slots' stripes make it Fill as they go in, which would leave
        // the columns' row with no height to share in a scrolling pane.
        widgets::hover_gaps(list.height(Length::Shrink))
    });
    let count = |class: ChipClass| brothers.clone().filter(|&b| !slots.cards(b, class).is_empty()).count();
    // Every Mega and Giga out, and the added slots with them.
    let everything: Vec<(usize, u16)> = brothers
        .clone()
        .flat_map(|b| CLASSES.into_iter().flat_map(move |class| slots.cards(b, class).iter().map(move |&c| (b, c))))
        .collect();
    let clear_all = clear_all_button(
        lang,
        Action::BrotherEmptySlots(
            brothers.clone().flat_map(|b| [(b, 0, i8::MIN), (b, 1, i8::MIN)]).collect(),
            Some(Arc::new(RemoveBrotherCards { cards: everything, every_copy: true })),
        ),
    );
    let tally = |class: ChipClass| limit_caption(format!("{} / {}", count(class), brothers.len()), false);
    // The tip takes the spare width, its text wrapping there; under
    // TIP_MIN_WIDTH of it, it moves to a line of its own.
    const TIP_MIN_WIDTH: f32 = 140.0;
    let header = container(
        sango_gamesupport_common_ui::editor::view::wrap_bar()
            .push(baseline_row([
                text(t!(lang, "sf3-brother-folders-mega")).size(TEXT_BODY).into(),
                caption_on_baseline(tally(ChipClass::Mega)),
            ]))
            .push(baseline_row([
                text(t!(lang, "sf3-brother-folders-giga")).size(TEXT_BODY).into(),
                caption_on_baseline(tally(ChipClass::Giga)),
            ]))
            .push_stretch(
                text(t!(lang, "sf3-brother-folders-fill-tip"))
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
    editor_pane(header, list)
}

/// The editor: the Brothers' slots (left) beside the Mega and Giga cards
/// (right), the left pane down to one column before a card's element
/// icons reach its name. A card row gives the card to the first Brother
/// without one of its class; right-clicked, to every such Brother.
pub fn render_edit<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, state: &'a State) -> Element<'a, Action> {
    let Some(save) = save_of(loaded) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let needed = two_column_width(loaded);
    let brothers = responsive(move |size| {
        let slots = Slots::new(loaded, save, Some(state));
        brothers_pane(lang, loaded, save, &slots, widgets::window_is_wide() && size.width >= needed)
    });

    // ----- Right pane: the Mega and Giga cards -----
    let slots = Slots::new(loaded, save, Some(state));
    let assets = loaded.assets.as_ref();
    let cart = cart_of(loaded);
    let visible = |id| match cart {
        Some(cart) => {
            cart.card_is_legal_for(id, Version::BlackAce.byte()) || cart.card_is_legal_for(id, Version::RedJoker.byte())
        }
        None => assets.chip_is_legal(id),
    };
    let library = folder::library_pane(lang, loaded, state, visible, |id, name, shown| {
        let class = loaded.assets.chip(id)?.class();
        if !CLASSES.contains(&class) {
            return None;
        }
        let never = cart.is_some_and(|cart| cart.never_obtainable(id));
        // A package may keep a Mega or Giga out of the Brother Roulette.
        let no_roulette = !assets.in_brother_roulette(id);
        let card = id as u16;
        let takers = if never || no_roulette { vec![] } else { slots.takers(loaded, save, card) };
        // No empty slot left for it is a full list, not dimmed.
        let mut full = false;
        let issue = takers.is_empty().then(|| {
            if never {
                return t!(lang, "sf3-card-never-obtainable");
            }
            if no_roulette {
                return t!(lang, "sf3-card-no-brother-roulette");
            }
            let can_hold = |brother| brother_can_hold(save, assets, brother, id);
            // Every Brother who can hold it has it: dimmed, like a card
            // nobody can take.
            let holders: Vec<usize> = (0..NUM_BROTHER_FOLDERS).filter(|&b| can_hold(b)).collect();
            if !holders.is_empty() && holders.iter().all(|&b| slots.cards(b, class).contains(&card)) {
                return t!(lang, "sf3-brother-folders-cannot-add-every-brother-has-it");
            }
            let open_elsewhere = (0..NUM_BROTHER_FOLDERS).any(|b| slots.open(b, class).is_some() && !can_hold(b));
            match cart.and_then(|cart| cart.exclusive_giga_version(id)) {
                Some(version) if !(0..NUM_BROTHER_FOLDERS).any(can_hold) => required_brother(lang, version),
                Some(version) if open_elsewhere => {
                    t!(lang, "sf3-brother-folders-cannot-add-version", version = version_label(lang, version))
                }
                _ => {
                    full = true;
                    t!(lang, "sf3-brother-folders-cannot-add-full")
                }
            }
        });
        let on_press = takers.first().map(|&b| slots.fill(loaded, &[b], card));
        let on_right = (!takers.is_empty()).then(|| slots.fill(loaded, &takers, card));
        Some(folder::library_row(loaded, None, id, name, shown, issue, on_press, on_right, !full))
    });
    editor_panes(brothers.into(), library)
}

fn required_brother(lang: &LanguageIdentifier, version: Version) -> String {
    t!(lang, "sf3-brother-folders-version-required", version = version_label(lang, version))
}

pub fn render_advanced_edit<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, state: &'a State) -> Element<'a, Action> {
    let save = save_of(loaded);
    let cart = cart_of(loaded);
    folder::render_folder_edit(lang, loaded, state, |folder_idx, id| {
        if cart.is_some_and(|cart| cart.never_obtainable(id)) {
            return Some(t!(lang, "sf3-card-never-obtainable"));
        }
        let brother = folder_idx.checked_sub(FIRST_BROTHER_FOLDER).filter(|&b| b < NUM_BROTHER_FOLDERS)?;
        let version = cart?.exclusive_giga_version(id)?;
        (!brother_can_hold(save?, loaded.assets.as_ref(), brother, id)).then(|| required_brother(lang, version))
    }, vec![], false)
}

/// The tab as text: a Brother a line, "Brother 1: Megas, Gigas", "---"
/// for a class they have none of.
pub fn as_text(lang: &LanguageIdentifier, loaded: &OpenSave) -> Option<String> {
    let save = save_of(loaded)?;
    let assets = loaded.assets.as_ref();
    let names = |brother: usize, class: ChipClass| {
        let names: Vec<String> = brother_class_cards(save, assets, brother, class)
            .into_iter()
            .filter(|&c| assets.in_brother_roulette(c as usize))
            .map(|c| assets.chip(c as usize).and_then(|c| c.name()).unwrap_or_else(|| "???".to_string()))
            .collect();
        if names.is_empty() {
            "---".to_string()
        } else {
            names.join(", ")
        }
    };
    let mut out = String::new();
    for brother in 0..NUM_BROTHER_FOLDERS {
        let [mega, giga] = CLASSES.map(|class| names(brother, class));
        out.push_str(&format!("{}: {mega}, {giga}\n", owner_label(lang, brother + 1)));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_brother_reason_names_the_required_edition() {
        let lang = "en-US".parse().unwrap();
        assert_eq!(required_brother(&lang, Version::RedJoker), "Cannot add: a Red Joker brother is required");
        assert_eq!(required_brother(&lang, Version::BlackAce), "Cannot add: a Black Ace brother is required");
    }
}
