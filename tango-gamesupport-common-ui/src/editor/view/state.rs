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
    /// bring, like the game's Mega Man screen; answered by its UI crate
    /// like [`Tab::Abilities`].
    Overview,
    Navicust,
    Folder,
    PatchCards,
    AutoBattleData,
    /// Battle Chip Challenge's wired deck board — BCC's replacement for
    /// the flat Folder list.
    ProgramDeck,
    /// The navis brought into battle beside the player's own — BN5DS's
    /// NAVI CHANGE pair. The section is that game's alone, so its
    /// editability is answered by its UI crate
    /// ([`crate::editor::GameSaveEditor::tab_editable`]), not the
    /// shared model.
    Party,
    /// Star Force's equipped abilities (the Ability Wave). That game's
    /// alone, answered by its UI crate like [`Tab::Party`].
    Abilities,
    /// Star Force 3's five equipped Noise Cards, answered by its UI crate
    /// like [`Tab::Abilities`].
    NoiseCards,
    /// Star Force 3's Brother Band: Mega Man's profile and the six
    /// Brothers', answered by its UI crate like [`Tab::Abilities`].
    Brothers,
    /// Star Force 3's Purpose Card: each profile's Purpose and their
    /// order, answered by its UI crate like [`Tab::Abilities`].
    Purpose,
    /// Star Force 3's White Cards: each profile's White Card set,
    /// answered by its UI crate like [`Tab::Abilities`].
    WhiteCards,
    /// Star Force 3's Brothers' folders: the Folder tab's views over each
    /// Brother's saved folder, answered by its UI crate like
    /// [`Tab::Abilities`].
    BrotherFolders,
    /// Star Force 3's other save settings, answered by its UI crate like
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
            Tab::Cover | Tab::Overview | Tab::Party | Tab::Abilities | Tab::NoiseCards | Tab::Brothers
            | Tab::Purpose
            | Tab::WhiteCards
            | Tab::BrotherFolders
            | Tab::Miscellaneous => false,
            Tab::Navicust => e.navicust,
            Tab::Folder | Tab::ProgramDeck => e.folder,
            Tab::PatchCards => e.patch_cards,
            Tab::AutoBattleData => e.auto_battle_data,
        }
    }
}

/// Star Force 3's first Brother folder index: its saves number them after
/// their own four folders.
const FIRST_BROTHER_FOLDER: usize = 4;

#[derive(Default, Clone, Copy)]
pub struct RenderOpts {
    pub folder_grouped: bool,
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
    /// 1 Items, 2 Cheat Flags.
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
    /// Sort order for the navicust palette pane (persistent preference).
    pub navicust_sort: NavicustSort,
    /// Sort order for the BN5/BN6 patch-card library pane (persistent
    /// preference).
    pub patch_card56_sort: PatchCard56Sort,
    /// Sort order for the auto-battle-data chip library pane (persistent
    /// preference).
    pub auto_battle_data_sort: AutoBattleDataSort,
    /// Sort order for the Star Force ability library pane (persistent
    /// preference).
    pub ability_sort: AbilitySort,
    /// The ability library pane lists its sort order back to front
    /// (persistent preference).
    pub ability_descending: bool,
    /// Star Force ability library: list only each ability's cheapest P
    /// value (persistent preference).
    pub ability_cheapest_only: bool,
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
    /// Show/hide transition for the navi picker over the [tab strip + body]
    /// region, and the authority on whether the picker is open at all — the
    /// change-navi card toggles it, and `active_tab` stays put underneath (the
    /// picker isn't a tab). The incoming side (the picker on open, the tab
    /// strip + body on dismiss) slides up into place — a plain vertical slide,
    /// matching every other screen/tab transition (no fade).
    pub navi_select: crate::anim::Transition,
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
    /// Navicust editor: the part currently picked up from the palette
    /// (id + orientation + compression), drawn as a ghost under the cursor.
    pub held_part: Option<HeldPart>,
    /// Navicust editor: per-part picker orientation (`id -> (rot,
    /// compressed)`). Each palette row's rotate / (de)compress buttons edit
    /// this; picking a part up keeps it in sync, so a part is always picked
    /// up in the orientation shown. Missing id = default (rot 0, compressed).
    pub part_orient: std::collections::HashMap<usize, (u8, bool)>,
    /// Navicust editor: palette filter text.
    pub navicust_filter: String,
    /// BN5/BN6 patch-card editor: library filter text.
    pub patch_card56_filter: String,
    /// Auto-battle-data editor: chip library filter text.
    pub auto_battle_data_filter: String,
    /// Star Force ability editor: library filter text.
    pub ability_filter: String,
    /// Star Force 3 Noise Card editor: library filter text.
    pub noise_card_filter: String,
    /// Star Force 3 Noise Card editor: the preset picked in the Presets
    /// dropdown, if any, and the Flush preset's suit.
    pub noise_card_preset: Option<usize>,
    pub noise_card_preset_suit: usize,
    /// Slot-targeted editors (BCC's program deck board): the deck slot
    /// the library pane is currently aimed at, or `None` when no slot is
    /// picked. Slot indexes are the game's `ChipsView` slot indexes.
    pub selected_deck_slot: Option<usize>,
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
    /// Star Force 3 Brother editor: the card whose right-click menu is
    /// open.
    pub brother_menu: Option<usize>,
    /// Star Force 3 Brother editor: the Team logo warning on a profile
    /// page ([`Action::BrotherLogoNotice`]).
    pub brother_logo_notice: Option<(usize, Vec<u8>, String)>,
    /// Star Force 3 White Card editor: set library filter text.
    pub white_card_filter: String,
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
    /// The orientation a palette part is shown / picked up in: an explicit
    /// per-part override, else the default (rotation 0, compressed — the
    /// smaller shape parts are usually placed in).
    pub fn orient_of(&self, id: usize) -> (u8, bool) {
        self.part_orient.get(&id).copied().unwrap_or((0, true))
    }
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
            navicust_sort: NavicustSort::Id,
            patch_card56_sort: PatchCard56Sort::Id,
            auto_battle_data_sort: AutoBattleDataSort::Id,
            ability_sort: AbilitySort::Id,
            ability_descending: false,
            ability_cheapest_only: true,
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
            navi_select: crate::anim::Transition::new(false),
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
        state.enter.start(iced::time::Instant::now());
        state
    }

    /// Replay the vertical save-switch entrance for an already-loaded view.
    pub fn restart_entrance(&mut self) {
        self.enter_from = iced::Vector::new(0.0, 20.0);
        self.enter.start(iced::time::Instant::now());
    }
}

// ---------------------------------------------------------------------
// Editor scratch/preference types referenced by [`State`] and
// [`Action`]. They live here (not with the components that render them)
// because they're state the shell carries; the label strings for the
// sort pickers stay with the components, which own the i18n bundle.

/// Sort order for the folder editor's chip-library (right) pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibrarySort {
    Id,
    Name,
    Code,
    Attack,
    Element,
    Mb,
    /// Chip HP — only the games whose chips carry one (BCC) offer it.
    Hp,
    /// The raw chip index, where [`LibrarySort::Id`] is the game's own
    /// library order — only Star Force's cards offer it.
    Hex,
    /// The game's own name order — only Star Force's cards.
    Abcd,
    /// White, Standard, Mega, Giga — only Star Force's cards.
    Color,
    /// Copies in the Card Box — only Star Force's cards.
    Number,
}

impl LibrarySort {
    /// The orders a chip folder offers. [`LibrarySort::Hp`] is not
    /// among them: only BCC's chips carry HP, and its deck editor
    /// names the orders it offers itself.
    pub const ALL: [LibrarySort; 6] = [
        LibrarySort::Id,
        LibrarySort::Name,
        LibrarySort::Code,
        LibrarySort::Attack,
        LibrarySort::Element,
        LibrarySort::Mb,
    ];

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

/// Sort order for the navicust editor's palette pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavicustSort {
    Id,
    Name,
    Color,
}

impl NavicustSort {
    pub const ALL: [NavicustSort; 3] = [NavicustSort::Id, NavicustSort::Name, NavicustSort::Color];
}

/// Sort order for the BN5/BN6 patch-card editor's library pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchCard56Sort {
    Id,
    Name,
    Mb,
}

impl PatchCard56Sort {
    pub const ALL: [PatchCard56Sort; 3] = [PatchCard56Sort::Id, PatchCard56Sort::Name, PatchCard56Sort::Mb];
}

/// Sort order for the auto-battle-data editor's chip library pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoBattleDataSort {
    Id,
    Name,
    Used,
}

impl AutoBattleDataSort {
    pub const ALL: [AutoBattleDataSort; 3] = [
        AutoBattleDataSort::Id,
        AutoBattleDataSort::Name,
        AutoBattleDataSort::Used,
    ];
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

/// A navicust part picked up from the palette: its id plus the
/// orientation + compression it'll be dropped with. Lives in the
/// save-view state because the palette (which sets it) and the editor
/// canvas (which draws its ghost) are separate widgets.
#[derive(Debug, Clone, Copy)]
pub struct HeldPart {
    pub id: usize,
    pub rot: u8,
    pub compressed: bool,
    /// Where on the part it was grabbed: the offset (in the *current*
    /// orientation) of the grabbed cell from the part's center anchor,
    /// as `(row, col)`. Keeps that cell under the cursor as it's dragged
    /// instead of snapping the center there. `(0, 0)` for palette
    /// pick-ups (no meaningful grab point).
    pub grab_row: i8,
    pub grab_col: i8,
}

impl HeldPart {
    /// Rotate the grab point 90° clockwise to track [`Self::rot`] being
    /// advanced — keeps the grabbed cell under the cursor through a
    /// rotate. Mirrors the clockwise cell map in the navicust editor's
    /// `rotated_offsets`: `(dy, dx) -> (dx, -dy)`.
    pub fn rotate_grab_cw(&mut self) {
        let (r, c) = (self.grab_row, self.grab_col);
        self.grab_row = c;
        self.grab_col = -r;
    }
}

impl State {
    /// Take where `other` was looking: the open tab and the sort
    /// preferences a reader chose, which outlive the save they were
    /// chosen over.
    ///
    /// Everything else stays this state's own — the scroll ids are
    /// per-instance identities, the animations belong to the body
    /// coming in, and an edit session never crosses over (the rebuild
    /// this exists for is what ends one).
    pub fn carry_position_from(&mut self, other: &Self) {
        self.active_tab = other.active_tab;
        self.reviewing = other.reviewing;
        self.prev_tab = other.prev_tab;
        self.folder_grouped = other.folder_grouped;
        self.folder = other.folder;
        self.parked_folder = other.parked_folder;
        self.brother_folders_advanced = other.brother_folders_advanced;
        self.misc_section = other.misc_section;
        self.misc_boss = other.misc_boss;
        self.overview_abilities_shown = other.overview_abilities_shown;
        self.overview_collapsed = other.overview_collapsed;
        self.library_sort = other.library_sort;
        self.navicust_sort = other.navicust_sort;
        self.patch_card56_sort = other.patch_card56_sort;
        self.auto_battle_data_sort = other.auto_battle_data_sort;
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
            .and_then(|l| l.save.view_chips())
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
                if self.active_tab != Some(*t) {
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
                    // Picking a real tab is never the navi picker; keep the swap
                    // in lockstep with `active_tab`.
                    self.navi_select.set(false, iced::time::Instant::now());
                }
                // Reset the body scroll to the top. The sub-tab strip keeps
                // its scroll: the clicked tab is on screen, and jumping back
                // to the start would hide it.
                iced::widget::operation::snap_to(
                    self.body_scroll_id.clone(),
                    iced::widget::scrollable::RelativeOffset::START,
                )
            }
            Action::ToggleFolderGrouped(g) => {
                self.folder_grouped = *g;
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
            Action::SaveEdit if loaded.is_some_and(loaded_save_has_build_issue) => iced::Task::none(),
            Action::SaveEdit | Action::CancelEdit => {
                self.editing = None;
                // Returning read-only body rises in (mirroring
                // `enter_edit`) while Save / Cancel slide back out.
                let now = iced::time::Instant::now();
                self.enter_from = iced::Vector::new(0.0, 20.0);
                self.enter.start(now);
                self.edit_anim.set(false, now);
                // Leaving edit mode closes the navi picker too (the whole edit
                // session is ending, so this snaps rather than swaps).
                self.navi_select.set(false, now);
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
            // ----- Navicust editor: state-local folds -----
            Action::PickUpPalettePart { id } => {
                if let Some(e) = self.editing.as_mut() {
                    // Toggle: clicking the held part deselects it; otherwise
                    // pick it up in the orientation set in the picker.
                    if e.held_part.is_some_and(|h| h.id == *id) {
                        e.held_part = None;
                    } else {
                        let (rot, compressed) = e.orient_of(*id);
                        e.held_part = Some(HeldPart {
                            id: *id,
                            rot,
                            compressed,
                            grab_row: 0,
                            grab_col: 0,
                        });
                    }
                }
                iced::Task::none()
            }
            Action::RotateHeld => {
                // Scroll-wheel rotate over the grid: rotates the held part
                // and the picker entry together (so they stay in sync).
                if let Some(e) = self.editing.as_mut() {
                    if let Some(mut h) = e.held_part {
                        h.rot = (h.rot + 1) % 4;
                        h.rotate_grab_cw();
                        e.held_part = Some(h);
                        e.part_orient.insert(h.id, (h.rot, h.compressed));
                    }
                }
                iced::Task::none()
            }
            Action::RotatePart { id } => {
                if let Some(e) = self.editing.as_mut() {
                    let (rot, compressed) = e.orient_of(*id);
                    let rot = (rot + 1) % 4;
                    e.part_orient.insert(*id, (rot, compressed));
                    if let Some(h) = e.held_part.as_mut() {
                        if h.id == *id {
                            h.rot = rot;
                            h.rotate_grab_cw();
                        }
                    }
                }
                iced::Task::none()
            }
            Action::ToggleCompressPart { id } => {
                if let Some(e) = self.editing.as_mut() {
                    let (rot, compressed) = e.orient_of(*id);
                    let compressed = !compressed;
                    e.part_orient.insert(*id, (rot, compressed));
                    if let Some(h) = e.held_part.as_mut() {
                        if h.id == *id {
                            h.compressed = compressed;
                            // The shape changes entirely, so the old grab
                            // point no longer maps to a cell — re-center.
                            h.grab_row = 0;
                            h.grab_col = 0;
                        }
                    }
                }
                iced::Task::none()
            }
            Action::ClearHeld => {
                if let Some(e) = self.editing.as_mut() {
                    e.held_part = None;
                }
                iced::Task::none()
            }
            Action::NavicustFilterChanged(s) => {
                if let Some(e) = self.editing.as_mut() {
                    e.navicust_filter = s.clone();
                }
                iced::Task::none()
            }
            Action::NavicustSortChanged(s) => {
                self.navicust_sort = *s;
                iced::Task::none()
            }
            // ----- BN5/BN6 patch-card editor: state-local folds -----
            Action::PatchCard56FilterChanged(s) => {
                if let Some(e) = self.editing.as_mut() {
                    e.patch_card56_filter = s.clone();
                }
                iced::Task::none()
            }
            Action::PatchCard56SortChanged(s) => {
                self.patch_card56_sort = *s;
                iced::Task::none()
            }
            // ----- Auto-battle-data editor: state-local folds -----
            Action::AutoBattleDataFilterChanged(s) => {
                if let Some(e) = self.editing.as_mut() {
                    e.auto_battle_data_filter = s.clone();
                }
                iced::Task::none()
            }
            Action::AutoBattleDataSortChanged(s) => {
                self.auto_battle_data_sort = *s;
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
            // Toggle the navi picker, which shows over the [tab strip + body]
            // region: it slides up while the tab content drops, and clicking
            // the card again drops it back to the tab underneath — `active_tab`
            // never moves, the picker just covers it. The host opens the edit
            // session on the way in — it needs `&OpenSave` to seed tag state,
            // same as `EnterEdit`.
            Action::EnterEditNavi => {
                let now = iced::time::Instant::now();
                self.navi_select.set(!self.navi_select.shown(), now);
                iced::Task::none()
            }
            // Picking a navi closes the picker (still inside the edit session):
            // it drops away while the tab strip + body rise back in. The host
            // stages the chosen navi via its own Effect.
            Action::SetNavi(_) => {
                self.navi_select.set(false, iced::time::Instant::now());
                iced::Task::none()
            }
            // Slot-targeted editors (the BCC program deck board): picking a
            // slot is view-local — the library pane re-aims at it.
            Action::SelectDeckSlot(slot) => {
                if let Some(e) = self.editing.as_mut() {
                    e.selected_deck_slot = *slot;
                }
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
                    e.brother_menu = None;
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
            Action::BrotherMenu(profile) => {
                if let Some(e) = self.editing.as_mut() {
                    e.brother_menu = *profile;
                }
                iced::Task::none()
            }
            Action::CopyBrother(copy) => {
                *BROTHER_CLIPBOARD.lock().unwrap() = Some(copy.clone());
                if let Some(e) = self.editing.as_mut() {
                    e.brother_menu = None;
                }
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
                    e.brother_menu = None;
                }
                iced::Task::none()
            }
            // EnterEdit needs `&OpenSave` (to seed tag state), and the
            // mutation / copy actions surface as host [`Outcome`]s —
            // all are computed in `outcome`, so they're no-ops here.
            Action::EnterEdit
            | Action::SetDeckChip { .. }
            | Action::ClearDeckChip { .. }
            | Action::AddChip { .. }
            | Action::AddChipCopies { .. }
            | Action::RemoveChip { .. }
            | Action::ReorderChips(_)
            | Action::ClearFolder
            | Action::ToggleRegular { .. }
            | Action::ToggleTag { .. }
            | Action::PlaceHeld { .. }
            | Action::PickUpInstalledPart { .. }
            | Action::ClearNavicust
            | Action::AddPatchCard56 { .. }
            | Action::RemovePatchCard56 { .. }
            | Action::ReorderPatchCard56s(_)
            | Action::ClearPatchCard56s
            | Action::SetChipUseCount { .. }
            | Action::SetSecondaryChipUseCount { .. }
            | Action::ClearAutoBattleData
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
    /// (staged tags, held part) that must stay aligned with the edit.
    /// `None` means the action was fully folded into view state; hosts
    /// forward [`fold`](Self::fold)'s task instead.
    fn outcome(&mut self, lang: &LanguageIdentifier, action: &Action, loaded: Option<&OpenSave>) -> Option<Outcome> {
        use crate::model::{AutoBattleDataEdit, ChipEdit, Edit, NaviEdit, NavicustEdit, PatchCard56Edit};
        match action {
            Action::CopyTab(tab) => {
                let opts = RenderOpts {
                    folder_grouped: self.folder_grouped,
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
            // Same global edit session as EnterEdit, but reached from the
            // navi strip's change-navi button (`fold` already pointed the
            // body at the picker). Don't re-seed if a session is already
            // open — that would wipe in-progress scratch (staged tags, a
            // held navicust part); the user is just hopping to the navi.
            Action::EnterEditNavi => {
                if self.editing.is_none() {
                    if let Some(l) = loaded {
                        self.enter_edit(l);
                    }
                }
                None
            }
            // One global Save / Cancel for the whole save.
            Action::SaveEdit => loaded
                .filter(|loaded| !loaded_save_has_build_issue(loaded))
                .map(|loaded| Outcome::Commit {
                    box_order: (self.library_sort_picked && loaded.assets.chips_are_cards())
                        .then(|| folder::library_order(loaded, self.library_sort, self.library_descending)),
                }),
            Action::CancelEdit => Some(Outcome::Cancel),
            Action::AddChip { chip_id, code } => {
                // New chips are inserted at the top, sliding the existing
                // run down into the first empty slot — so shift the staged
                // TAG selection to match. A fixed-slot folder fills the gap
                // in place, so nothing moves.
                if let Some(gap) = loaded.and_then(|l| l.save.view_chips()).and_then(|v| {
                    let fi = crate::dataview::save::shown_folder(&*v, self.folder);
                    (!v.fixed_slots())
                        .then(|| (0..v.folder_size()).find(|&i| v.chip(fi, i).is_none()))
                        .flatten()
                }) {
                    self.shift_tags_for_top_insert(gap);
                }
                Some(Outcome::Edit(Edit::Chips(self.folder, ChipEdit::AddChip {
                    chip_id: *chip_id,
                    code: *code,
                })))
            }
            Action::AddChipCopies { chip_id, code, copies } => {
                Some(Outcome::Edit(Edit::Chips(self.folder, ChipEdit::AddChipCopies {
                    chip_id: *chip_id,
                    code: *code,
                    copies: *copies,
                })))
            }
            Action::RemoveChip { slot } => {
                // Mirror the save-side compaction in the in-progress tag
                // selection (drop + shift), so the TAG toggles stay
                // aligned with the shifted chips. A fixed-slot folder only
                // empties the slot, so only its tag goes.
                let fixed = loaded
                    .and_then(|l| l.save.view_chips())
                    .is_some_and(|v| v.fixed_slots());
                if fixed {
                    if let Some(e) = self.editing.as_mut() {
                        e.tags.retain(|&s| s != *slot);
                    }
                } else {
                    self.compact_tags(*slot);
                }
                Some(Outcome::Edit(Edit::Chips(self.folder, ChipEdit::RemoveChip { slot: *slot })))
            }
            Action::ReorderChips(ev) => {
                // Only a completed drop reorders; pick-up / cancel are
                // visual-only.
                use sweeten::widget::drag::DragEvent;
                let DragEvent::Dropped { index, target_index } = *ev else {
                    return None;
                };
                let from = index;
                // Live folder occupancy, to validate + resolve the drop.
                let (fixed, filled) = loaded.and_then(|l| l.save.view_chips()).map(|v| {
                    let fi = crate::dataview::save::shown_folder(&*v, self.folder);
                    let filled = (0..v.folder_size())
                        .map(|i| v.chip(fi, i).is_some())
                        .collect::<Vec<bool>>();
                    (v.fixed_slots(), filled)
                })?;
                // In a fixed-slot folder an empty slot holds its place like a
                // chip: it can be dragged, and a drop lands right on it.
                let to = if fixed {
                    target_index
                } else if !filled.get(from).copied().unwrap_or(false) {
                    // Can't drag an empty slot.
                    return None;
                } else if filled.get(target_index).copied().unwrap_or(false) {
                    target_index
                } else {
                    // Dropping onto an empty slot drops the chip in at the end
                    // of the packed list (the first empty slot above the target
                    // = right after the last chip), never leaving a gap.
                    filled.iter().rposition(|&f| f)?
                };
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
            // ----- Slot-targeted deck editor (BCC program deck) -----
            Action::SetDeckChip { slot, chip_id, code } => Some(Outcome::Edit(Edit::Chips(self.folder, ChipEdit::SetChip {
                slot: *slot,
                chip: Some(crate::dataview::save::Chip {
                    id: *chip_id,
                    code: *code,
                }),
            }))),
            Action::ClearDeckChip { slot } => Some(Outcome::Edit(Edit::Chips(self.folder, ChipEdit::SetChip {
                slot: *slot,
                chip: None,
            }))),
            Action::ToggleRegular { slot } => Some(Outcome::Edit(Edit::Chips(self.folder, ChipEdit::ToggleRegular { slot: *slot }))),
            Action::ToggleTag { slot } => {
                // `toggle_tag` updates the in-progress UI selection and
                // hands back the pair to commit (Some([a,b]) at two, else
                // None to clear).
                let pair = self.toggle_tag(*slot);
                Some(Outcome::Edit(Edit::Chips(self.folder, ChipEdit::SetTags(pair))))
            }
            // ----- Navicust editor -----
            Action::PlaceHeld { col, row } => {
                // Build the part from the held state (already folded), then
                // drop it so the cursor is free again.
                let edit = self.editing.as_mut();
                let part = edit.and_then(|e| {
                    let p = e.held_part.map(|h| crate::dataview::save::NavicustPart {
                        id: h.id,
                        col: *col,
                        row: *row,
                        rot: h.rot,
                        compressed: h.compressed,
                    });
                    e.held_part = None;
                    p
                });
                part.map(|p| Outcome::Edit(Edit::Navicust(NavicustEdit::AddPart(p))))
            }
            Action::PickUpInstalledPart { slot, col, row } => {
                // Read the part being removed so it becomes the held part —
                // the user can re-place / rotate it.
                let held = loaded.and_then(|l| {
                    if let Some(v) = l.save.view_navicust() {
                        v.navicust_part(*slot)
                    } else {
                        None
                    }
                });
                if let (Some(p), Some(e)) = (held, self.editing.as_mut()) {
                    // Grab the part at the clicked cell: store that cell's
                    // offset from the part's center anchor so it stays
                    // under the cursor while dragging.
                    e.held_part = Some(HeldPart {
                        id: p.id,
                        rot: p.rot,
                        compressed: p.compressed,
                        grab_row: *row as i8 - p.row as i8,
                        grab_col: *col as i8 - p.col as i8,
                    });
                    // Keep the picker entry in sync so picking is
                    // consistent: the part now shows this rotation /
                    // compression in the palette too.
                    e.part_orient.insert(p.id, (p.rot, p.compressed));
                }
                Some(Outcome::Edit(Edit::Navicust(NavicustEdit::RemovePart { slot: *slot })))
            }
            Action::ClearNavicust => {
                if let Some(e) = self.editing.as_mut() {
                    e.held_part = None;
                }
                Some(Outcome::Edit(Edit::Navicust(NavicustEdit::ClearAll)))
            }
            // ----- BN5/BN6 patch-card editor -----
            Action::AddPatchCard56 { id } => {
                Some(Outcome::Edit(Edit::PatchCard56s(PatchCard56Edit::AddCard { id: *id })))
            }
            Action::RemovePatchCard56 { slot } => {
                Some(Outcome::Edit(Edit::PatchCard56s(PatchCard56Edit::RemoveCard {
                    slot: *slot,
                })))
            }
            Action::ClearPatchCard56s => Some(Outcome::Edit(Edit::PatchCard56s(PatchCard56Edit::ClearAll))),
            Action::ReorderPatchCard56s(ev) => {
                // Registered list is dense, so any drop is a valid ordered
                // move; pick-up / cancel are visual-only.
                use sweeten::widget::drag::DragEvent;
                match ev {
                    DragEvent::Dropped { index, target_index } if index != target_index => {
                        Some(Outcome::Edit(Edit::PatchCard56s(PatchCard56Edit::MoveCard {
                            from: *index,
                            to: *target_index,
                        })))
                    }
                    _ => None,
                }
            }
            // ----- Game-specific editors -----
            Action::Game(e) => Some(Outcome::Edit(Edit::Game(e.clone()))),
            Action::FieldBlurred(_, Some(e)) => Some(Outcome::Edit(Edit::Game(e.clone()))),
            Action::TypeField(_, _, Some(e)) => Some(Outcome::Edit(Edit::Game(e.clone()))),
            // ----- Auto Battle Data editor -----
            Action::SetChipUseCount { id, count } => {
                Some(Outcome::Edit(Edit::AutoBattleData(AutoBattleDataEdit::SetUseCount {
                    id: *id,
                    count: *count,
                })))
            }
            Action::SetSecondaryChipUseCount { id, count } => Some(Outcome::Edit(Edit::AutoBattleData(
                AutoBattleDataEdit::SetSecondaryUseCount { id: *id, count: *count },
            ))),
            Action::ClearAutoBattleData => Some(Outcome::Edit(Edit::AutoBattleData(AutoBattleDataEdit::ClearAll))),
            // ----- Navi editor -----
            Action::SetNavi(navi) => Some(Outcome::Edit(Edit::Navi(NaviEdit::SetNavi(*navi)))),
            _ => None,
        }
    }
}
