//! Persistent preferences, edit scratch state, and action handling.

use super::{
    available_tabs, copy_flash_key, folder, loaded_save_has_build_issue, tab_as_image, tab_as_text, Action, Outcome,
};
use crate::editor::loaded::OpenSave;
use unic_langid::LanguageIdentifier;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tab {
    Cover,
    /// Star Force 3's summary of Mega Man, his Brothers and the cards they
    /// bring, like the game's Mega Man screen; answered by its editor crate
    /// like [`Tab::Abilities`].
    Overview,
    Folder,
    /// Star Force's equipped abilities (the Ability Wave). The section is
    /// that game's alone, so its editability is answered by its editor crate
    /// ([`crate::editor::GameSaveEditor::tab_editable`]), not the shared
    /// model.
    Abilities,
    /// Star Force 3's five equipped Noise Cards, answered by its editor crate
    /// like [`Tab::Abilities`].
    NoiseCards,
    /// Star Force 3's Brother Band: Mega Man's profile and the six
    /// Brothers', answered by its editor crate like [`Tab::Abilities`].
    Brothers,
    /// Star Force 3's Purpose Card: each profile's Purpose and their
    /// order, answered by its editor crate like [`Tab::Abilities`].
    Purpose,
    /// Star Force 3's White Cards: each profile's White Card set,
    /// answered by its editor crate like [`Tab::Abilities`].
    WhiteCards,
    /// Star Force 3's Brothers' folders: the Folder tab's views over each
    /// Brother's saved folder, answered by its editor crate like
    /// [`Tab::Abilities`].
    BrotherFolders,
    /// Star Force 3's other save settings, answered by its editor crate like
    /// [`Tab::Abilities`].
    Miscellaneous,
}

impl Tab {
    /// Which [`crate::model::Editability`] section gates this tab's
    /// editor body (and its inclusion in the one global edit session) —
    /// the default answer for [`crate::editor::GameSaveEditor::tab_editable`];
    /// games whose section lives outside the shared model override it
    /// there.
    pub fn editable_on(self, e: &crate::model::Editability) -> bool {
        match self {
            Tab::Cover
            | Tab::Overview
            | Tab::Abilities
            | Tab::NoiseCards
            | Tab::Brothers
            | Tab::Purpose
            | Tab::WhiteCards
            | Tab::BrotherFolders
            | Tab::Miscellaneous => false,
            Tab::Folder => e.folder,
        }
    }
}

/// Star Force 3's first Brother folder index: its saves number them after
/// their own four folders.
const FIRST_BROTHER_FOLDER: usize = 4;

#[derive(Default, Clone, Copy)]
pub struct RenderOpts {
    pub folder_grouped: bool,
    /// [`State::folder_show_white_cards`].
    pub folder_show_white_cards: bool,
    /// [`State::folder_show_brother_cards`].
    pub folder_show_brother_cards: bool,
    /// The Brother Folders tab's mode ([`State::brother_folders_advanced`]).
    pub brother_folders_advanced: bool,
    /// The Miscellaneous tab's section ([`State::misc_section`]).
    pub misc_section: u8,
    /// The Records section's picked boss ([`State::misc_boss`]).
    pub misc_boss: usize,
    /// [`State::overview_abilities_shown`].
    pub overview_abilities_shown: bool,
    /// [`State::overview_collapsed`].
    pub overview_collapsed: u8,
    /// The folder shown ([`State::folder`]).
    pub folder: Option<usize>,
    /// [`State::noise_card_inverted`].
    pub noise_card_inverted: bool,
}

/// Persistent UI state for [`super::view`]. The active tab + folder
/// grouping live here so callers don't have to mirror the fields
/// themselves; apply incoming [`Action`]s via [`State::apply`].
/// The `body_scroll_id` is per-instance unique so multiple
/// save editors on screen at once (e.g. play tab + in-session
/// opponent panel) have distinct scrollable identities.
#[derive(Clone)]
pub struct State {
    pub active_tab: Option<Tab>,
    /// Streamer-mode privacy gate. A new loaded save starts covered; Review
    /// reveals the normal viewer without turning Cover into a section tab.
    pub reviewing: bool,
    pub folder_grouped: bool,
    /// The Folder tab's view lists the White Cards a game puts after the
    /// folder's cards ([`Action::ToggleFolderShowWhiteCards`]), on at
    /// first (owner, 2026-12-14).
    pub folder_show_white_cards: bool,
    /// And the Brother cards ([`Action::ToggleFolderShowBrotherCards`]).
    pub folder_show_brother_cards: bool,
    /// The folder the Folder tab shows and edits, `None` the equipped
    /// one ([`Action::ShowFolder`]). On [`Tab::BrotherFolders`], the
    /// Brother folder shown.
    pub folder: Option<usize>,
    /// The other side's folder pick: the Brother folder on every tab but
    /// [`Tab::BrotherFolders`], where it holds the Folder tab's pick.
    pub parked_folder: Option<usize>,
    /// The Brother Folders tab shows whole folders, one at a time, instead
    /// of its Simple list of each Brother's Mega and Giga.
    pub brother_folders_advanced: bool,
    /// The section Star Force 3's Miscellaneous tab shows: 0 Records,
    /// 1 Items, 2 Cheat Flags, 3 Transformation Archive, 4 Camera.
    pub misc_section: u8,
    /// The row of Star Force 3's Records section whose Brother Rankings
    /// are shown.
    pub misc_boss: usize,
    /// Whether Star Force 3's Overview lists its ability effects (the
    /// game's Param box list), hidden behind a button at first.
    pub overview_abilities_shown: bool,
    /// Star Force 3's Overview sections hidden by their header buttons,
    /// one bit each (Player can't be hidden).
    pub overview_collapsed: u8,
    pub body_scroll_id: iced::widget::Id,
    /// Id of the sub-tab strip scrollable, so [`Action::SelectTab`] can
    /// `snap_to` it (resetting its horizontal scroll to the start, in lockstep
    /// with the [`State::tab_scroll`] fade mirror) the same way it resets the body.
    pub tab_scroll_id: iced::widget::Id,
    /// The in-progress save edit, or `None` when not editing. It's one
    /// global toggle for the whole save: while `Some`, every editable tab
    /// shows its editor, and one Save / Cancel commits / discards them all.
    /// Bundling every editor's scratch state here means leaving edit mode
    /// (or swapping saves) is a single `editing = None`.
    pub editing: Option<EditState>,
    /// Sort order for the chip library pane. A persistent UI preference
    /// (kept across edit sessions), so it lives outside [`EditState`].
    pub library_sort: LibrarySort,
    /// The chip library pane lists its sort order back to front
    /// (persistent preference; only Star Force shows the toggle).
    pub library_descending: bool,
    /// A library sort or direction was picked in this edit session, so
    /// Save arranges Star Force's Card Box to match.
    pub library_sort_picked: bool,
    /// The sort last used to re-order the folder (persistent preference;
    /// only Star Force shows the control).
    pub folder_sort: LibrarySort,
    /// That sort ran back to front.
    pub folder_descending: bool,
    /// Sort order for the Star Force ability library pane (persistent
    /// preference).
    pub ability_sort: AbilitySort,
    /// The ability library pane lists its sort order back to front
    /// (persistent preference).
    pub ability_descending: bool,
    /// Star Force ability library: list only each ability's cheapest P
    /// value (persistent preference).
    pub ability_cheapest_only: bool,
    /// Star Force 3 Purpose editor: pictures at half size, rows shorter
    /// (persistent preference).
    pub purpose_compact_images: bool,
    /// Star Force 3 ability library: list only the abilities the save
    /// holds unequipped, with their counts (persistent preference).
    pub ability_owned_only: bool,
    /// Sort order for the Star Force 3 Noise Card library pane
    /// (persistent preference).
    pub noise_card_sort: NoiseCardSort,
    /// The Noise Card library pane lists its sort order back to front
    /// (persistent preference).
    pub noise_card_descending: bool,
    /// Noise Card rows show the effect first and the card's name small
    /// and gray after it, instead of the other way round (persistent
    /// preference).
    pub noise_card_inverted: bool,
    /// Sort order for the Star Force 3 White Card set library pane
    /// (persistent preference).
    pub white_card_sort: WhiteCardSort,
    /// The White Card set library pane lists its sort order back to
    /// front (persistent preference).
    pub white_card_descending: bool,
    /// Entrance restarted on each sub-tab switch — the tab body
    /// (and the per-tab extras in the strip's tail) slides in,
    /// direction following the strip's order like the app's
    /// top-level tabs.
    pub enter: crate::anim::Enter,
    /// Starting offset for `enter`. Horizontal (sign following
    /// the direction of travel along the strip) for sub-tab
    /// switches; vertical for whole-body swaps (edit mode toggles,
    /// a different game/save selected).
    pub enter_from: iced::Vector,
    /// The sub-tab that was active before the last [`Action::SelectTab`].
    /// Lets the view tell whether a control in the strip's tail (the
    /// Edit affordance) was already on screen on the previous tab and
    /// skip re-animating it.
    pub prev_tab: Option<Tab>,
    /// Show/hide transition for the edit-mode Save / Cancel pair
    /// in the strip's tail. They slide in horizontally when edit
    /// mode opens and back out when it closes — and because this
    /// is keyed on the mode (not the sub-tab), they stay planted
    /// while the user flips between editor tabs.
    pub edit_anim: crate::anim::Transition,
    /// Horizontal scroll offset of the sub-tab strip (relative, 0..=1). Tracked
    /// so the strip's edge fades only appear on the side that has hidden tabs.
    pub tab_scroll: f32,
    /// Width of the whole sub-tab strip, arrows included.
    pub tab_strip_w: f32,
    /// Natural width of the tab buttons. Wider than [`State::tab_strip_w`]
    /// means the tabs overflow and the strip shows its arrow buttons.
    pub tab_content_w: f32,
    /// The arrow buttons' glide request: a counter bumped per click, and the
    /// distance. See `smooth_scroll`.
    pub tab_scroll_nudge: (u32, f32),
}

/// Everything an in-progress save edit needs that's thrown away when the
/// edit ends. Held as [`State::editing`]'s `Option` payload so one
/// assignment clears it all.
#[derive(Clone, Default)]
pub struct EditState {
    /// Folder editor: in-progress tag-chip selection (≤2 raw slot
    /// indexes). Seeded from the equipped folder's tag pair on entering
    /// edit mode; a committed pair is written to the save only when
    /// exactly two are selected (see [`State::toggle_tag`]).
    pub tags: Vec<usize>,
    /// Folder editor: chip library filter text.
    pub library_filter: String,
    /// Star Force ability editor: library filter text.
    pub ability_filter: String,
    /// Star Force 3 Noise Card editor: library filter text.
    pub noise_card_filter: String,
    /// Star Force 3 Noise Card editor: the preset picked in the Presets
    /// dropdown, if any, and the Flush preset's suit.
    pub noise_card_preset: Option<usize>,
    pub noise_card_preset_suit: usize,
    /// Star Force 3 Overview editor: the HP Memory screen is open.
    pub overview_hp_memory: bool,
    /// Star Force 3 Overview and Brother editors: the Link Power screen
    /// (NPC Brothers, Brother battles) is open.
    pub link_power_page: bool,
    /// Star Force 3 Brother editor: the profile whose page is open (0
    /// Mega Man's, 1-6 a Brother slot's), or `None` for the Brother
    /// screen.
    pub selected_brother: Option<usize>,
    /// Star Force 3 Brother editor: the open server slot page's cards are
    /// shown on a screen of their own, twice the size.
    pub zoomed_server_cards: bool,
    /// Star Force 3 Brother editor: the Team logo warning on a profile
    /// page ([`Action::BrotherLogoNotice`]).
    pub brother_logo_notice: Option<(usize, Vec<u8>, String)>,
    /// Star Force 3 White Card editor: set library filter text.
    pub white_card_filter: String,
    /// Star Force 3 Brother Folders editor, Simple mode: the empty slots
    /// a "+ Mega" / "+ Giga" button added under each Brother, [Mega,
    /// Giga] counts. They're the editor's only: the save has no empty
    /// Mega slot, so an unfilled one goes with the edit session.
    pub brother_empty_slots: [[u8; 2]; 6],
    /// A game editor's number field emptied while it has focus: its key
    /// ([`super::edit_number_field`]). It shows empty instead of 0 until
    /// a digit is typed or the field loses focus.
    pub emptied_field: Option<u32>,
    /// A game editor's field being typed in that shows its text exactly
    /// as typed ("0", "01"), not the value it wrote: its key and text.
    /// Dropped when it loses focus.
    pub field_draft: Option<(u32, String)>,
}

impl EditState {
}

/// The Brother last copied ([`Action::CopyBrother`]), shared by every open
/// save while Sango runs.
static BROTHER_CLIPBOARD: std::sync::Mutex<Option<std::sync::Arc<Vec<u8>>>> = std::sync::Mutex::new(None);

/// The Brother last copied, if any.
pub fn brother_clipboard() -> Option<std::sync::Arc<Vec<u8>>> {
    BROTHER_CLIPBOARD.lock().unwrap().clone()
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

impl State {
    pub fn new() -> Self {
        let mut state = Self {
            active_tab: None,
            reviewing: false,
            folder_grouped: true,
            folder_show_white_cards: true,
            folder_show_brother_cards: true,
            folder: None,
            parked_folder: Some(FIRST_BROTHER_FOLDER),
            brother_folders_advanced: false,
            misc_section: 0,
            misc_boss: 0,
            overview_abilities_shown: false,
            overview_collapsed: 0,
            body_scroll_id: iced::widget::Id::unique(),
            tab_scroll_id: iced::widget::Id::unique(),
            editing: None,
            library_sort: LibrarySort::Id,
            library_descending: false,
            library_sort_picked: false,
            folder_sort: LibrarySort::Id,
            folder_descending: false,
            ability_sort: AbilitySort::Id,
            ability_descending: false,
            ability_cheapest_only: true,
            purpose_compact_images: false,
            ability_owned_only: false,
            noise_card_sort: NoiseCardSort::Suit,
            noise_card_descending: false,
            noise_card_inverted: false,
            white_card_sort: WhiteCardSort::Hex,
            white_card_descending: false,
            enter: crate::anim::Enter::default(),
            // Vertical: the entrance below is a save arriving. Sub-tab
            // switches re-aim it horizontally as they fold.
            enter_from: iced::Vector::new(0.0, 20.0),
            prev_tab: None,
            edit_anim: crate::anim::Transition::swap(false),
            tab_scroll: 0.0,
            tab_strip_w: 0.0,
            tab_content_w: 0.0,
            tab_scroll_nudge: (0, 0.0),
        };
        // A state is minted with the save it draws, so its own birth is
        // the save-switch entrance: the body rises in, the sub-tab strip
        // above it stays planted. Clock-reading here rather than taking a
        // `now`, because loading is not part of anyone's animation
        // bookkeeping — it happens mid-update, a frame before the draw
        // this animates.
        state.enter.start_after_first_frame(iced::time::Instant::now());
        state
    }

    /// Replay the vertical save-switch entrance for an already-loaded view.
    pub fn restart_entrance(&mut self) {
        self.enter_from = iced::Vector::new(0.0, 20.0);
        self.enter.start_after_first_frame(iced::time::Instant::now());
    }
}

// ---------------------------------------------------------------------
// Editor scratch/preference types referenced by [`State`] and
// [`Action`]. They live here (not with the components that render them)
// because they're state the shell carries; the label strings for the
// sort pickers stay with the components, which own the i18n bundle.

/// Sort order for the folder editor's card-library (right) pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibrarySort {
    /// The game's own Card Box order.
    Id,
    Name,
    Attack,
    Element,
    /// The raw card index.
    Hex,
    /// The game's own name order.
    Abcd,
    /// White, Standard, Mega, Giga.
    Color,
    /// Copies in the Card Box.
    Number,
}

impl LibrarySort {
    /// The orders Star Force's Card Box offers, with Hex after ID.
    pub const CARDS: [LibrarySort; 7] = [
        LibrarySort::Id,
        LibrarySort::Hex,
        LibrarySort::Abcd,
        LibrarySort::Color,
        LibrarySort::Attack,
        LibrarySort::Element,
        LibrarySort::Number,
    ];

    /// The game starts these orders high to low.
    pub fn starts_descending(self) -> bool {
        matches!(self, LibrarySort::Attack | LibrarySort::Number)
    }
}

/// Sort order for the Star Force ability editor's library pane: by ID
/// (the game's own order), by raw ID, by P value (what an ability takes
/// of the Ability Wave) or by name. The direction is a separate toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbilitySort {
    Id,
    Hex,
    PValue,
    Name,
}

impl AbilitySort {
    pub const ALL: [AbilitySort; 4] = [
        AbilitySort::Id,
        AbilitySort::Hex,
        AbilitySort::PValue,
        AbilitySort::Name,
    ];
}

/// Sort order for the Star Force 3 Noise Card editor's library pane:
/// by suit (each suit by rank), by number (each rank in suit order),
/// by raw ID, by name, or by effect. The direction is a separate toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoiseCardSort {
    Suit,
    Number,
    Hex,
    Name,
    Effect,
}

impl NoiseCardSort {
    pub const ALL: [NoiseCardSort; 5] = [
        NoiseCardSort::Suit,
        NoiseCardSort::Number,
        NoiseCardSort::Hex,
        NoiseCardSort::Name,
        NoiseCardSort::Effect,
    ];
}

/// Sort order for the Star Force 3 White Card editor's set library
/// pane: by set number, or by the name of each set's first card. The
/// direction is a separate toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhiteCardSort {
    Hex,
    Name,
}

impl WhiteCardSort {
    pub const ALL: [WhiteCardSort; 2] = [WhiteCardSort::Hex, WhiteCardSort::Name];
}

impl State {
    /// The page `tab` shows now, as [`remember_scroll`] tells them apart:
    /// each tab, and each page inside one, keeps its own scroll. Another
    /// save's state has another id, so its pages start at the top.
    ///
    /// [`remember_scroll`]: sango_ui::scroll_memory::remember_scroll
    pub(super) fn scroll_key(&self, tab: Tab) -> impl std::hash::Hash {
        let edit = self.editing.as_ref();
        // These edit on the page they show, so Edit leaves it where it is.
        // The others edit in lists of their own.
        let same_page = matches!(tab, Tab::Overview | Tab::Brothers | Tab::Miscellaneous);
        let page = match tab {
            Tab::Overview => edit.is_some_and(|e| e.overview_hp_memory) as usize,
            // The Brother screen, a profile's page, or its zoomed cards.
            Tab::Brothers => edit
                .and_then(|e| Some(1 + 2 * e.selected_brother? + e.zoomed_server_cards as usize))
                .unwrap_or(0),
            Tab::BrotherFolders => self.brother_folders_advanced as usize,
            Tab::Miscellaneous => self.misc_section as usize,
            _ => 0,
        };
        (self.body_scroll_id.clone(), tab, edit.is_some() && !same_page, page)
    }

    /// Take where `other` was looking: the open tab and the sort
    /// preferences a reader chose, which outlive the save they were
    /// chosen over.
    ///
    /// Everything else stays this state's own — the animations belong
    /// to the body coming in, and an edit session never crosses over
    /// (the rebuild this exists for is what ends one).
    pub fn carry_position_from(&mut self, other: &Self) {
        self.active_tab = other.active_tab;
        // How far down the panes are scrolled is kept under this id while
        // the editor is off screen (see `keep_state`).
        self.body_scroll_id = other.body_scroll_id.clone();
        self.reviewing = other.reviewing;
        self.prev_tab = other.prev_tab;
        self.folder_grouped = other.folder_grouped;
        self.folder_show_white_cards = other.folder_show_white_cards;
        self.folder_show_brother_cards = other.folder_show_brother_cards;
        self.folder = other.folder;
        self.parked_folder = other.parked_folder;
        self.brother_folders_advanced = other.brother_folders_advanced;
        self.misc_section = other.misc_section;
        self.misc_boss = other.misc_boss;
        self.overview_abilities_shown = other.overview_abilities_shown;
        self.overview_collapsed = other.overview_collapsed;
        self.library_sort = other.library_sort;
        self.ability_sort = other.ability_sort;
        self.noise_card_sort = other.noise_card_sort;
        self.library_descending = other.library_descending;
        self.folder_sort = other.folder_sort;
        self.folder_descending = other.folder_descending;
        self.ability_descending = other.ability_descending;
        self.noise_card_descending = other.noise_card_descending;
        self.noise_card_inverted = other.noise_card_inverted;
        self.white_card_sort = other.white_card_sort;
        self.white_card_descending = other.white_card_descending;
        self.ability_cheapest_only = other.ability_cheapest_only;
        self.purpose_compact_images = other.purpose_compact_images;
        self.ability_owned_only = other.ability_owned_only;
        // The tab strip's measurements and scroll. The strip's widgets
        // survive the swap, so their sensors don't report again (they only
        // report a size that changed); without these the new state would
        // read 0 wide and never show the arrow buttons.
        self.tab_scroll_id = other.tab_scroll_id.clone();
        self.tab_scroll = other.tab_scroll;
        self.tab_strip_w = other.tab_strip_w;
        self.tab_content_w = other.tab_content_w;
        self.tab_scroll_nudge = other.tab_scroll_nudge;
    }

    /// Enter the global save edit mode. It's a single toggle for the whole
    /// save: every editable tab (Folder, Navi, Patch Cards) shows its
    /// editor while set, and one Save / Cancel commits / discards them all.
    /// Seeds the tag toggles from the equipped folder's current tag pair so
    /// they start in the right state. Needs `loaded` (the read view), so
    /// the play tab calls this rather than routing through [`Self::apply`].
    pub fn enter_edit(&mut self, loaded: &OpenSave) {
        // A fresh EditState — every editor opens with clean scratch state.
        self.editing = Some(EditState {
            // Seed the tag toggles from the equipped folder's tag pair, if
            // the game has tag chips and a pair is set.
            tags: self.shown_folder_tags(Some(loaded)),
            ..Default::default()
        });
        self.library_sort_picked = false;
        // Mode change, not navigation — the editor body rises in
        // while the Save / Cancel pair slides into the tail.
        let now = iced::time::Instant::now();
        self.enter_from = iced::Vector::new(0.0, 20.0);
        self.enter.start(now);
        self.edit_anim.set(true, now);
    }

    /// The shown folder's tag pair, as the staged toggles hold it.
    fn shown_folder_tags(&self, loaded: Option<&OpenSave>) -> Vec<usize> {
        loaded
            .and_then(|l| l.save.view_chips(l.assets.as_ref()))
            .and_then(|v| v.tag_chip_indexes(crate::dataview::save::shown_folder(&*v, self.folder)))
            .flatten()
            .map(|[a, b]| vec![a, b])
            .unwrap_or_default()
    }

    /// Drop any in-progress edit without animation bookkeeping
    /// beyond the exit transition — used by hosts that reset the
    /// edit state out-of-band (e.g. the App when the loaded save
    /// is swapped out from under the view).
    pub fn clear_editing(&mut self) {
        self.editing = None;
        self.edit_anim.set(false, iced::time::Instant::now());
    }

    /// Toggle `slot` in the in-progress tag selection (capped at two).
    /// Returns the pair to commit to the save: `Some([a, b])` once two
    /// slots are selected, else `None` (which clears the tag pairing —
    /// a lone tag chip isn't a valid state in-game).
    /// Whether the shown folder has exactly one TAG card staged. The game
    /// only lets Folder edit close with none or two, so Save waits too
    /// (owner, 2026-12-29), unless the Debug tab's "Ignore editor limits"
    /// is on.
    pub fn lone_tag(&self) -> bool {
        !sango_ui::widgets::ignore_editor_limits() && self.editing.as_ref().is_some_and(|e| e.tags.len() == 1)
    }

    pub fn toggle_tag(&mut self, slot: usize) -> Option<[usize; 2]> {
        let edit = self.editing.as_mut()?;
        if let Some(pos) = edit.tags.iter().position(|&s| s == slot) {
            edit.tags.remove(pos);
        } else if edit.tags.len() < 2 {
            edit.tags.push(slot);
        }
        match edit.tags.as_slice() {
            [a, b] => Some([*a, *b]),
            _ => None,
        }
    }

    /// Remap the in-progress tag selection when `removed_slot`'s chip is
    /// removed and the chips below it shift up one: drop that slot and
    /// shift any higher selected slots down, mirroring the save-side
    /// compaction.
    pub fn compact_tags(&mut self, removed_slot: usize) {
        let Some(edit) = self.editing.as_mut() else { return };
        edit.tags.retain(|&s| s != removed_slot);
        for s in edit.tags.iter_mut() {
            if *s > removed_slot {
                *s -= 1;
            }
        }
    }

    /// Remap the in-progress tag selection through a chip reorder (ordered
    /// move from `from` to `to`), so the staged TAG toggles keep pointing at
    /// the same chips after a drag — the mirror of [`Self::compact_tags`] for moves.
    pub fn move_tags(&mut self, from: usize, to: usize) {
        let Some(edit) = self.editing.as_mut() else { return };
        for s in edit.tags.iter_mut() {
            *s = crate::model::rules::reorder_index(*s, from, to);
        }
    }

    /// [`Self::move_tags`] for a whole-folder re-order (slot `i` takes what
    /// slot `order[i]` held).
    fn arrange_tags(&mut self, order: &[usize]) {
        let Some(edit) = self.editing.as_mut() else { return };
        for s in edit.tags.iter_mut() {
            *s = order.iter().position(|&from| from == *s).unwrap_or(*s);
        }
    }

    /// Shift the staged tag selection when a chip is added at the top: the run
    /// of chips above the first empty slot (`gap`) slides down one, so any
    /// staged tag in that run moves down with it.
    pub fn shift_tags_for_top_insert(&mut self, gap: usize) {
        let Some(edit) = self.editing.as_mut() else { return };
        for s in edit.tags.iter_mut() {
            if *s < gap {
                *s += 1;
            }
        }
    }

    /// Fold an `Action` into view-local state. Returns a Task the
    /// caller should run — used for save-view-internal side
    /// effects (notably the scroll-to-top snap on a tab change)
    /// so hosts don't have to know about them. Read-only embedders
    /// (the session setup drawers) call this directly; embedders
    /// that surface edits / copies / launches call
    /// [`apply`](Self::apply), which also computes the host-side
    /// [`Outcome`].
    pub fn fold(&mut self, action: &Action, loaded: Option<&OpenSave>) -> iced::Task<Action> {
        match action {
            Action::Review => {
                self.reviewing = true;
                self.restart_entrance();
                iced::Task::none()
            }
            Action::SelectTab(t) => {
                let changed = self.active_tab != Some(*t);
                if changed {
                    // Which way the body slides is which way along the
                    // strip the pick moved: leftwards enters from the
                    // left, rightwards from the right. That is the
                    // *strip's* order — the game's own tab list, which
                    // need not run in the enum's declaration order (a
                    // game whose section was added late has a late
                    // discriminant wherever the strip shows it, and
                    // comparing those slid the wrong way).
                    //
                    // With no strip to place a tab in — the first pick
                    // after a load, where the strip is showing its
                    // default — enter from the right, so the pick reads
                    // as a sideways tab move rather than replaying the
                    // load's vertical rise.
                    let strip = loaded.map(|l| available_tabs(l, true)).unwrap_or_default();
                    let at = |tab: Tab| strip.iter().position(|&other| other == tab);
                    let dx = match (self.active_tab.and_then(at), at(*t)) {
                        (Some(from), Some(to)) if to < from => -24.0,
                        _ => 24.0,
                    };
                    self.enter_from = iced::Vector::new(dx, 0.0);
                    // The Brother Folders tab keeps its own folder pick.
                    if (self.active_tab == Some(Tab::BrotherFolders)) != (*t == Tab::BrotherFolders) {
                        std::mem::swap(&mut self.folder, &mut self.parked_folder);
                        let tags = self.shown_folder_tags(loaded);
                        if let Some(edit) = self.editing.as_mut() {
                            edit.tags = tags;
                        }
                    }
                    self.prev_tab = self.active_tab;
                    self.active_tab = Some(*t);
                    self.enter.start(iced::time::Instant::now());
                }
                // Another tab comes up where it was left ([`State::scroll_key`]).
                if changed {
                    return iced::Task::none();
                }
                // Clicking the open tab goes to its top. The sub-tab strip
                // keeps its scroll: the clicked tab is on screen, and
                // jumping back to the start would hide it.
                iced::widget::operation::snap_to(
                    self.body_scroll_id.clone(),
                    iced::widget::scrollable::RelativeOffset::START,
                )
            }
            Action::ToggleFolderGrouped(g) => {
                self.folder_grouped = *g;
                iced::Task::none()
            }
            Action::ToggleFolderShowWhiteCards(h) => {
                self.folder_show_white_cards = *h;
                iced::Task::none()
            }
            Action::ToggleFolderShowBrotherCards(h) => {
                self.folder_show_brother_cards = *h;
                iced::Task::none()
            }
            // Another folder's tag pair is its own: an open edit session
            // re-seeds the staged toggles from it.
            Action::ShowFolder(folder) => {
                self.folder = Some(*folder);
                let tags = self.shown_folder_tags(loaded);
                if let Some(edit) = self.editing.as_mut() {
                    edit.tags = tags;
                }
                iced::Task::none()
            }
            Action::SetBrotherFoldersAdvanced(advanced) => {
                self.brother_folders_advanced = *advanced;
                iced::Task::none()
            }
            Action::BrotherEmptySlots(changes, _) => {
                if let Some(e) = self.editing.as_mut() {
                    for &(brother, class, delta) in changes {
                        if let Some(count) = e.brother_empty_slots.get_mut(brother).and_then(|b| b.get_mut(class)) {
                            *count = count.saturating_add_signed(delta);
                        }
                    }
                }
                iced::Task::none()
            }
            Action::SetMiscSection(section) => {
                self.misc_section = *section;
                iced::Task::none()
            }
            Action::SetOverviewAbilitiesShown(shown) => {
                self.overview_abilities_shown = *shown;
                iced::Task::none()
            }
            Action::SetOverviewCollapsed(bit, collapsed) => {
                if *collapsed {
                    self.overview_collapsed |= bit;
                } else {
                    self.overview_collapsed &= !bit;
                }
                iced::Task::none()
            }
            Action::SelectMiscBoss(boss) => {
                self.misc_boss = *boss;
                iced::Task::none()
            }
            Action::TabScrolled(x) => {
                self.tab_scroll = *x;
                iced::Task::none()
            }
            Action::TabScrollStep(dir) => {
                // Most of a strip's width a click, so a tab cut at the edge
                // comes fully into view without skipping the next one.
                // The strip glides there itself (`smooth_scroll`).
                let step = (self.tab_strip_w * 0.6).max(120.0);
                self.tab_scroll_nudge = (self.tab_scroll_nudge.0.wrapping_add(1), step * f32::from(*dir));
                iced::Task::none()
            }
            Action::TabStripSized(w) => {
                self.tab_strip_w = *w;
                iced::Task::none()
            }
            Action::TabContentSized(w) => {
                self.tab_content_w = *w;
                iced::Task::none()
            }
            // Save and Cancel both leave the global edit mode; the host
            // runs the commit/discard side effect (covering every tab).
            // Dropping the whole EditState clears every editor's scratch.
            Action::SaveEdit if loaded.is_some_and(loaded_save_has_build_issue) || self.lone_tag() => {
                iced::Task::none()
            }
            Action::SaveEdit | Action::CancelEdit => {
                self.editing = None;
                // Follow the equipped player folder. On Brother Folders,
                // the player's pick is parked while the Brother's is shown.
                if self.active_tab == Some(Tab::BrotherFolders) {
                    self.parked_folder = None;
                } else {
                    self.folder = None;
                }
                // Returning read-only body rises in (mirroring
                // `enter_edit`) while Save / Cancel slide back out.
                let now = iced::time::Instant::now();
                self.enter_from = iced::Vector::new(0.0, 20.0);
                self.enter.start(now);
                self.edit_anim.set(false, now);
                iced::Task::none()
            }
            Action::LibraryFilterChanged(s) => {
                if let Some(e) = self.editing.as_mut() {
                    e.library_filter = s.clone();
                }
                iced::Task::none()
            }
            Action::LibrarySortChanged(s) => {
                self.library_sort_picked = true;
                if self.library_sort != *s {
                    self.library_sort = *s;
                    self.library_descending = s.starts_descending();
                }
                iced::Task::none()
            }
            Action::LibraryDescendingChanged(d) => {
                self.library_sort_picked = true;
                self.library_descending = *d;
                iced::Task::none()
            }
            Action::FolderSortChanged(s) => {
                if self.folder_sort != *s {
                    self.folder_sort = *s;
                    self.folder_descending = s.starts_descending();
                }
                iced::Task::none()
            }
            Action::FolderDescendingChanged(d) => {
                self.folder_descending = *d;
                iced::Task::none()
            }
            Action::NoiseCardPresetPicked(preset) => {
                if let Some(e) = self.editing.as_mut() {
                    e.noise_card_preset = Some(*preset);
                }
                iced::Task::none()
            }
            Action::NoiseCardPresetSuitPicked(suit) => {
                if let Some(e) = self.editing.as_mut() {
                    e.noise_card_preset_suit = *suit;
                }
                iced::Task::none()
            }
            // ----- Star Force ability editor: state-local folds -----
            Action::AbilityFilterChanged(s) => {
                if let Some(e) = self.editing.as_mut() {
                    e.ability_filter = s.clone();
                }
                iced::Task::none()
            }
            Action::AbilitySortChanged(s) => {
                self.ability_sort = *s;
                iced::Task::none()
            }
            Action::AbilityDescendingChanged(d) => {
                self.ability_descending = *d;
                iced::Task::none()
            }
            Action::ToggleAbilityCheapestOnly(on) => {
                self.ability_cheapest_only = *on;
                iced::Task::none()
            }
            Action::TogglePurposeCompactImages(on) => {
                self.purpose_compact_images = *on;
                iced::Task::none()
            }
            Action::ToggleAbilityOwnedOnly(on) => {
                self.ability_owned_only = *on;
                iced::Task::none()
            }
            // ----- Star Force 3 Noise Card editor: state-local folds -----
            Action::NoiseCardFilterChanged(s) => {
                if let Some(e) = self.editing.as_mut() {
                    e.noise_card_filter = s.clone();
                }
                iced::Task::none()
            }
            Action::NoiseCardSortChanged(s) => {
                self.noise_card_sort = *s;
                iced::Task::none()
            }
            Action::ToggleNoiseCardInverted(on) => {
                self.noise_card_inverted = *on;
                iced::Task::none()
            }
            Action::NoiseCardDescendingChanged(d) => {
                self.noise_card_descending = *d;
                iced::Task::none()
            }
            // The Overview's HP Memory screen is view-local too.
            Action::OverviewHpMemory(open) => {
                if let Some(e) = self.editing.as_mut() {
                    e.overview_hp_memory = *open;
                }
                iced::Task::none()
            }
            Action::LinkPowerPage(open) => {
                if let Some(e) = self.editing.as_mut() {
                    e.link_power_page = *open;
                }
                iced::Task::none()
            }
            // The Brother editor: opening a profile's page is view-local.
            Action::SelectBrother(profile) => {
                if let Some(e) = self.editing.as_mut() {
                    e.selected_brother = *profile;
                    e.zoomed_server_cards = false;
                    e.link_power_page = false;
                    e.brother_logo_notice = None;
                }
                iced::Task::none()
            }
            Action::BrotherLogoNotice(notice) => {
                if let Some(e) = self.editing.as_mut() {
                    e.brother_logo_notice = notice.clone();
                }
                iced::Task::none()
            }
            Action::CopyBrother(copy) => {
                *BROTHER_CLIPBOARD.lock().unwrap() = Some(copy.clone());
                iced::Task::none()
            }
            Action::ZoomServerCards(zoomed) => {
                if let Some(e) = self.editing.as_mut() {
                    e.zoomed_server_cards = *zoomed;
                }
                iced::Task::none()
            }
            Action::WhiteCardFilterChanged(s) => {
                if let Some(e) = self.editing.as_mut() {
                    e.white_card_filter = s.clone();
                }
                iced::Task::none()
            }
            Action::WhiteCardSortChanged(s) => {
                self.white_card_sort = *s;
                iced::Task::none()
            }
            Action::WhiteCardDescendingChanged(d) => {
                self.white_card_descending = *d;
                iced::Task::none()
            }
            Action::EmptyField(key) => {
                if let Some(e) = self.editing.as_mut() {
                    e.emptied_field = *key;
                }
                iced::Task::none()
            }
            // The edit, if any, is the outcome's.
            Action::TypeField(key, typed, _) => {
                if let Some(e) = self.editing.as_mut() {
                    e.field_draft = Some((*key, typed.clone()));
                }
                iced::Task::none()
            }
            // The edit, if any, is the outcome's.
            // Only that field's marks: the next field may have taken focus first.
            Action::FieldBlurred(key, _) => {
                if let Some(e) = self.editing.as_mut() {
                    if e.field_draft.as_ref().is_some_and(|(k, _)| k == key) {
                        e.field_draft = None;
                    }
                    if e.emptied_field == Some(*key) {
                        e.emptied_field = None;
                    }
                }
                iced::Task::none()
            }
            // A game edit (a digit typed, or the 0 a blur writes) ends an
            // emptied field; the edit itself is the outcome's.
            Action::Game(_) => {
                if let Some(e) = self.editing.as_mut() {
                    e.emptied_field = None;
                }
                iced::Task::none()
            }
            // EnterEdit needs `&OpenSave` (to seed tag state), and the
            // mutation / copy actions surface as host [`Outcome`]s —
            // all are computed in `outcome`, so they're no-ops here.
            Action::EnterEdit
            | Action::AddChip { .. }
            | Action::AddChipCopies { .. }
            | Action::RemoveChip { .. }
            | Action::RemoveChips { .. }
            | Action::ReorderChips(_)
            | Action::ClearFolder
            | Action::ToggleRegular { .. }
            | Action::ToggleTag { .. }
            | Action::CopyTab(_)
            | Action::CopyTabImage(_)
            | Action::PlayClicked
            | Action::WidenClicked
            | Action::TrainingClicked => iced::Task::none(),
        }
    }

    /// Apply an `Action`: fold it into view-local state, then translate
    /// it into the [`Outcome`] the host must act on. `loaded` feeds the
    /// arms that read the save (copy rendering, edit-session seeding,
    /// drop-target resolution); `lang` the ones that render text.
    pub fn apply(
        &mut self,
        lang: &LanguageIdentifier,
        action: &Action,
        loaded: Option<&OpenSave>,
    ) -> (iced::Task<Action>, Option<Outcome>) {
        let task = self.fold(action, loaded);
        let outcome = self.outcome(lang, action, loaded);
        (task, outcome)
    }

    /// The host-side work an action implies — staged edits, clipboard
    /// copies, session launches — plus the edit-session scratch updates
    /// (staged tags) that must stay aligned with the edit.
    /// `None` means the action was fully folded into view state; hosts
    /// forward [`fold`](Self::fold)'s task instead.
    fn outcome(&mut self, lang: &LanguageIdentifier, action: &Action, loaded: Option<&OpenSave>) -> Option<Outcome> {
        use crate::model::{ChipEdit, Edit};
        match action {
            Action::CopyTab(tab) => {
                let opts = RenderOpts {
                    folder_grouped: self.folder_grouped,
                    folder_show_white_cards: self.folder_show_white_cards,
                    folder_show_brother_cards: self.folder_show_brother_cards,
                    brother_folders_advanced: self.brother_folders_advanced,
                    misc_section: self.misc_section,
                    misc_boss: self.misc_boss,
                    overview_abilities_shown: self.overview_abilities_shown,
                    overview_collapsed: self.overview_collapsed,
                    folder: self.folder,
                    noise_card_inverted: self.noise_card_inverted,
                };
                // Only a copy that actually produced text earns the
                // "Copied!" flash.
                let text = loaded.and_then(|l| tab_as_text(lang, *tab, l, opts))?;
                let html = if matches!(tab, Tab::Folder | Tab::BrotherFolders) {
                    Some(loaded.and_then(|l| folder::as_html(l, opts))?)
                } else {
                    None
                };
                crate::copy_feedback::flash(&copy_flash_key(*tab, false));
                if let Some(html) = html {
                    Some(Outcome::CopyHtml { text, html })
                } else {
                    Some(Outcome::CopyText(text))
                }
            }
            Action::CopyTabImage(tab) => {
                let img = loaded.and_then(|l| tab_as_image(*tab, l))?;
                crate::copy_feedback::flash(&copy_flash_key(*tab, true));
                Some(Outcome::CopyImage(img))
            }
            Action::PlayClicked => Some(Outcome::Play),
            Action::WidenClicked => Some(Outcome::Widen),
            Action::TrainingClicked => Some(Outcome::Training),
            // ----- Folder editor -----
            // EnterEdit needs the read view to seed tag state + build the
            // per-slot chip pickers, so it can't be folded without `loaded`.
            Action::EnterEdit => {
                if let Some(l) = loaded {
                    self.enter_edit(l);
                }
                None
            }
            // One global Save / Cancel for the whole save.
            Action::SaveEdit => loaded
                .filter(|loaded| !loaded_save_has_build_issue(loaded) && !self.lone_tag())
                .map(|loaded| Outcome::Commit {
                    box_order: self.library_sort_picked
                        .then(|| folder::library_order(loaded, self.library_sort, self.library_descending)),
                }),
            Action::CancelEdit => Some(Outcome::Cancel),
            // A card fills the first gap in place, so the staged TAG
            // selection stays put.
            Action::AddChip { chip_id } => {
                Some(Outcome::Edit(Edit::Chips(self.folder, ChipEdit::AddChip { chip_id: *chip_id })))
            }
            Action::AddChipCopies { chip_id, copies } => {
                Some(Outcome::Edit(Edit::Chips(self.folder, ChipEdit::AddChipCopies {
                    chip_id: *chip_id,
                    copies: *copies,
                })))
            }
            Action::RemoveChip { slot } => {
                // The slot empties in place, so only its tag goes.
                if let Some(e) = self.editing.as_mut() {
                    e.tags.retain(|&s| s != *slot);
                }
                Some(Outcome::Edit(Edit::Chips(self.folder, ChipEdit::RemoveChip { slot: *slot })))
            }
            Action::RemoveChips { slots } => {
                // Each slot empties in place, so only their tags go.
                if let Some(e) = self.editing.as_mut() {
                    e.tags.retain(|s| !slots.contains(s));
                }
                Some(Outcome::Edit(Edit::Chips(self.folder, ChipEdit::RemoveChips { slots: slots.clone() })))
            }
            Action::ReorderChips(ev) => {
                // Only a completed drop reorders; pick-up / cancel are
                // visual-only.
                use sweeten::widget::drag::DragEvent;
                let DragEvent::Dropped { index, target_index } = *ev else {
                    return None;
                };
                let from = index;
                // An empty slot holds its place like a card: it can be
                // dragged, and a drop lands right on it.
                let to = target_index;
                if from == to {
                    return None;
                }
                // Keep the staged TAG selection aligned with the move.
                self.move_tags(from, to);
                Some(Outcome::Edit(Edit::Chips(self.folder, ChipEdit::MoveChip { from, to })))
            }
            Action::FolderSortChanged(_) | Action::FolderDescendingChanged(_) => {
                let order = folder::folder_order(loaded?, self.folder, self.folder_sort, self.folder_descending);
                // Keep the staged TAG selection on its chips.
                self.arrange_tags(&order);
                Some(Outcome::Edit(Edit::Chips(self.folder, ChipEdit::ArrangeChips { order })))
            }
            Action::ClearFolder => {
                if let Some(e) = self.editing.as_mut() {
                    e.tags.clear();
                }
                Some(Outcome::Edit(Edit::Chips(self.folder, ChipEdit::ClearFolder)))
            }
            Action::ToggleRegular { slot } => Some(Outcome::Edit(Edit::Chips(self.folder, ChipEdit::ToggleRegular { slot: *slot }))),
            Action::ToggleTag { slot } => {
                // `toggle_tag` updates the in-progress UI selection and
                // hands back the pair to commit (Some([a,b]) at two, else
                // None to clear).
                let pair = self.toggle_tag(*slot);
                Some(Outcome::Edit(Edit::Chips(self.folder, ChipEdit::SetTags(pair))))
            }
            // ----- Game-specific editors -----
            Action::Game(e) => Some(Outcome::Edit(Edit::Game(e.clone()))),
            Action::BrotherEmptySlots(_, Some(e)) => Some(Outcome::Edit(Edit::Game(e.clone()))),
            Action::FieldBlurred(_, Some(e)) => Some(Outcome::Edit(Edit::Game(e.clone()))),
            Action::TypeField(_, _, Some(e)) => Some(Outcome::Edit(Edit::Game(e.clone()))),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_edit_exit_restores_equipped_folder_selection() {
        for action in [Action::SaveEdit, Action::CancelEdit] {
            for tab in [Tab::Folder, Tab::BrotherFolders] {
                let mut state = State::new();
                let _ = state.fold(&Action::SelectTab(Tab::Folder), None);
                let _ = state.fold(&Action::ShowFolder(2), None);
                let _ = state.fold(&Action::SelectTab(Tab::BrotherFolders), None);
                let brother_folder = FIRST_BROTHER_FOLDER + 1;
                let _ = state.fold(&Action::ShowFolder(brother_folder), None);
                let _ = state.fold(&Action::SelectTab(tab), None);

                let _ = state.fold(&action, None);
                if matches!(action, Action::CancelEdit) {
                    let mut reloaded = State::new();
                    reloaded.carry_position_from(&state);
                    state = reloaded;
                }

                let _ = state.fold(&Action::SelectTab(Tab::Folder), None);
                assert_eq!(state.folder, None, "{action:?} from {tab:?}");
                let _ = state.fold(&Action::SelectTab(Tab::BrotherFolders), None);
                assert_eq!(state.folder, Some(brother_folder), "{action:?} from {tab:?}");
            }
        }
    }
}
