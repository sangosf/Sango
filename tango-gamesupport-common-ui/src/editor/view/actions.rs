//! Save-editor inputs and effects returned to the host.

use super::{
    AbilitySort, AutoBattleDataSort, LibrarySort, NavicustSort, NoiseCardSort, PatchCard56Sort, Tab, WhiteCardSort,
};

/// What the host must do in response to an applied [`Action`] —
/// everything the save view can't do itself because it needs App-level
/// collaborators (the in-memory loaded save, the clipboard, the
/// session host).
pub enum Outcome {
    /// Stage one edit into the loaded save in memory (the UI reads it
    /// live; nothing hits disk until [`Outcome::Commit`]).
    Edit(crate::model::edit::Edit),
    /// Copy plain text to the clipboard.
    CopyText(String),
    /// Copy HTML to the clipboard with a plain-text alternative.
    CopyHtml { text: String, html: String },
    /// Copy a raster image to the clipboard.
    CopyImage(image::RgbaImage),
    /// The embedder-defined Play button was pressed.
    Play,
    /// The embedder-defined Training button was pressed.
    Training,
    /// The embedder-defined widen button was pressed.
    Widen,
    /// Write every staged edit (folder + navicust + patch cards + auto
    /// battle data) to the .sav on disk in one shot, first arranging the
    /// game's Card Box in the order given, if any.
    Commit { box_order: Option<Vec<usize>> },
    /// Discard all staged edits, reloading the on-disk original.
    Cancel,
}

/// User-driven changes the embedded save view wants to surface. The
/// caller `.map`s its top-level Message onto this and dispatches:
/// most variants just need `state.apply(&action)`; the Copy
/// variants need the caller's `tab_as_text` / `tab_as_image` plus
/// a clipboard write.
#[derive(Debug, Clone)]
pub enum Action {
    /// Leave the streamer-mode cover and reveal the regular save viewer.
    Review,
    SelectTab(Tab),
    /// The sub-tab strip was scrolled; carries the new relative x offset
    /// (0..=1), used only to drive the strip's edge fades.
    TabScrolled(f32),
    /// The sub-tab strip's arrow buttons: -1 scrolls left, 1 right.
    TabScrollStep(i8),
    /// Width of the whole sub-tab strip (arrows included), from its sensor.
    TabStripSized(f32),
    /// Natural width of the tab buttons row, from its sensor.
    TabContentSized(f32),
    ToggleFolderGrouped(bool),
    /// Show (and edit) this folder instead of the equipped one. Only a
    /// game that offers a folder pick (Star Force 3) sends it.
    ShowFolder(usize),
    /// Switch the Brother Folders tab between Simple and Advanced.
    SetBrotherFoldersAdvanced(bool),
    /// Switch Star Force 3's Miscellaneous tab between its sections
    /// ([`super::State::misc_section`]).
    SetMiscSection(u8),
    /// Show or hide Star Force 3's Overview ability list
    /// ([`super::State::overview_abilities_shown`]).
    SetOverviewAbilitiesShown(bool),
    /// Hide (true) or show one of Star Force 3's Overview sections, by
    /// its bit ([`super::State::overview_collapsed`]).
    SetOverviewCollapsed(u8, bool),
    /// Pick the boss whose Brother Rankings Star Force 3's Records section
    /// shows ([`super::State::misc_boss`]).
    SelectMiscBoss(usize),
    CopyTab(Tab),
    CopyTabImage(Tab),
    /// Embedder-defined "start single-player here" action.
    /// Emitted by the Play button rendered in the editor tab
    /// strip when [`super::view`] is called with `play_button = Some(_)`.
    /// The play tab routes this to `Effect::StartSinglePlayer`;
    /// other embedders (replay, opponent panel) pass `None` and
    /// the button isn't rendered.
    PlayClicked,
    /// Embedder-defined "give the save view more room" action, from
    /// the widen button [`super::view`] renders when called with
    /// `widen_button = Some(_)` (the replay viewer).
    WidenClicked,
    /// Embedder-defined "start training here" action, routed by the
    /// play tab to `Effect::StartTraining`. Nothing raises it while the
    /// Training button is hidden (see the actions row in [`super::view`]); the
    /// route stays wired so restoring the button is a local change.
    #[allow(dead_code)]
    TrainingClicked,
    // ----- Folder editor (only emitted when `view`'s `editable` is set) -----
    /// Enter folder edit mode. The play tab seeds tag state via
    /// [`super::State::enter_edit`]; the rest is handled in [`super::State::apply`].
    /// Edits are staged live in the loaded save but not written to disk
    /// until [`Action::SaveEdit`].
    EnterEdit,
    /// Focus the navi picker as the edit body — fired by clicking the navi
    /// strip's card, which is only a button while the global edit session is
    /// open. The navi has no tab of its own, so this points the body at the
    /// picker (handled in [`super::State::apply`]); the host opens the session if it
    /// somehow isn't already (it needs `&OpenSave`, like [`Action::EnterEdit`]).
    EnterEditNavi,
    /// Finish editing: commit the staged folder to the save file on
    /// disk, then leave edit mode.
    SaveEdit,
    /// Discard all staged edits (reverts the loaded save to the
    /// on-disk original) and leave edit mode.
    CancelEdit,
    /// Library pane: add this chip+code to the first empty folder slot.
    AddChip {
        chip_id: usize,
        code: crate::dataview::save::ChipCode,
    },
    /// Library pane: add this chip+code until the folder holds `copies`
    /// of it or is full.
    AddChipCopies {
        chip_id: usize,
        code: crate::dataview::save::ChipCode,
        copies: usize,
    },
    /// Folder pane: empty `slot`.
    RemoveChip {
        slot: usize,
    },
    /// Folder pane: a drag-reorder gesture from the draggable folder list
    /// (carries sweeten's raw [`sweeten::widget::drag::DragEvent`]; only a completed drop between two
    /// filled slots actually moves a chip — see the play tab's handler).
    ReorderChips(sweeten::widget::drag::DragEvent),
    /// Folder pane: empty every slot (and clear REG/TAG).
    ClearFolder,
    /// Folder pane: re-order the folder by this sort.
    FolderSortChanged(LibrarySort),
    /// Folder pane: re-order the folder back to front of its sort, or not.
    FolderDescendingChanged(bool),
    /// Toggle `slot` as the folder's Regular chip — set it, or clear it
    /// if it's already the regular chip.
    ToggleRegular {
        slot: usize,
    },
    /// Toggle `slot`'s membership in the Tag chip pair.
    ToggleTag {
        slot: usize,
    },
    // ----- Slot-targeted deck editor (BCC program deck; only emitted
    // when `editable` is set) -----
    /// Board pane: aim the library at this deck slot (`None` clears the
    /// selection).
    SelectDeckSlot(Option<usize>),
    /// Library pane: install this chip into deck slot `slot`, replacing
    /// whatever occupied it.
    SetDeckChip {
        slot: usize,
        chip_id: usize,
        code: crate::dataview::save::ChipCode,
    },
    /// Board pane: empty deck slot `slot`.
    ClearDeckChip {
        slot: usize,
    },
    /// Library pane: the filter text changed.
    LibraryFilterChanged(String),
    /// Library pane: the sort order changed.
    LibrarySortChanged(LibrarySort),
    /// Library pane: list the sort order back to front, or not.
    LibraryDescendingChanged(bool),
    // ----- Navicust editor (only emitted when `editable` is set) -----
    /// Palette: pick up part `id` in the orientation shown in the picker.
    PickUpPalettePart {
        id: usize,
    },
    /// Rotate the held part 90° clockwise (grid scroll-wheel).
    RotateHeld,
    /// Palette: rotate this part's picker entry 90° clockwise.
    RotatePart {
        id: usize,
    },
    /// Palette: toggle this part's picker entry between its compressed
    /// and uncompressed shape.
    ToggleCompressPart {
        id: usize,
    },
    /// Drop the held part without placing it.
    ClearHeld,
    /// Place the held part with its center on grid cell `(col, row)`.
    PlaceHeld {
        col: u8,
        row: u8,
    },
    /// Pick an installed part back up — it's removed and becomes held.
    /// `(col, row)` is the cell that was clicked, so the part can be
    /// grabbed at that point rather than re-centered on the cursor.
    PickUpInstalledPart {
        slot: usize,
        col: u8,
        row: u8,
    },
    /// Remove every installed part.
    ClearNavicust,
    // ----- Navi editor (only emitted when `editable` is set) -----
    /// Set the equipped navi to this index.
    SetNavi(usize),
    /// Palette: the filter text changed.
    NavicustFilterChanged(String),
    /// Palette: the sort order changed.
    NavicustSortChanged(NavicustSort),
    // ----- BN5/BN6 patch-card editor (only emitted when `editable` is set) -----
    /// Library pane: register patch card `id` (appended to the list,
    /// enabled).
    AddPatchCard56 {
        id: usize,
    },
    /// List pane: unregister the patch card in `slot`.
    RemovePatchCard56 {
        slot: usize,
    },
    /// List pane: a drag-reorder gesture (carries sweeten's raw [`sweeten::widget::drag::DragEvent`];
    /// only a completed drop reorders — see the play tab's handler).
    ReorderPatchCard56s(sweeten::widget::drag::DragEvent),
    /// List pane: unregister every patch card.
    ClearPatchCard56s,
    /// Library pane: the filter text changed.
    PatchCard56FilterChanged(String),
    /// Library pane: the sort order changed.
    PatchCard56SortChanged(PatchCard56Sort),
    // ----- Game-specific editors (only emitted when `editable` is set) -----
    /// A staged edit whose model belongs to one game (BN4's Mod Cards):
    /// the game's UI crate builds a [`crate::model::edit::GameEdit`]
    /// and this carries it to the host unchanged. `Arc` keeps the
    /// message `Clone`.
    Game(std::sync::Arc<dyn crate::model::edit::GameEdit>),
    // ----- Auto Battle Data editor (only emitted when `editable` is set) -----
    /// Library pane: set chip `id`'s primary use count (the count that
    /// drives the materialized deck for every section).
    SetChipUseCount {
        id: usize,
        count: usize,
    },
    /// Library pane: set chip `id`'s secondary use count (drives the
    /// secondary-standard section — only meaningful for Standard chips).
    SetSecondaryChipUseCount {
        id: usize,
        count: usize,
    },
    /// Deck pane: zero every chip's use counts, emptying the deck.
    ClearAutoBattleData,
    /// Library pane: the filter text changed.
    AutoBattleDataFilterChanged(String),
    /// Library pane: the sort order changed.
    AutoBattleDataSortChanged(AutoBattleDataSort),
    // ----- Star Force ability editor (only emitted when `editable` is set) -----
    /// Library pane: the filter text changed.
    AbilityFilterChanged(String),
    /// Library pane: the sort order changed.
    AbilitySortChanged(AbilitySort),
    /// Library pane: list the sort order back to front, or not.
    AbilityDescendingChanged(bool),
    /// Library pane: list only each ability's cheapest P value, or all.
    ToggleAbilityCheapestOnly(bool),
    /// Library pane: list only the abilities the save holds unequipped,
    /// each with its count, or all.
    ToggleAbilityOwnedOnly(bool),
    // ----- Star Force 3 Noise Card editor (only emitted when `editable` is set) -----
    /// Library pane: the filter text changed.
    NoiseCardFilterChanged(String),
    /// Library pane: the sort order changed.
    NoiseCardSortChanged(NoiseCardSort),
    /// Library pane: list the sort order back to front, or not.
    NoiseCardDescendingChanged(bool),
    /// Show each Noise Card's effect first and its name small and gray
    /// after it, or the other way round.
    ToggleNoiseCardInverted(bool),
    /// Star Force 3 Noise Card editor: the preset picked in the Presets
    /// dropdown (its index in the game crate's list).
    NoiseCardPresetPicked(usize),
    /// Star Force 3 Noise Card editor: the Flush preset's suit.
    NoiseCardPresetSuitPicked(usize),
    /// Star Force 3 Overview editor: open the HP Memory screen, or go back
    /// to the Overview with `false`.
    OverviewHpMemory(bool),
    /// Open the Star Force 3 Link Power screen (NPC Brothers, Brother
    /// battles) from the Overview or Mega Man's page, or close it.
    LinkPowerPage(bool),
    // ----- Star Force 3 Brother editor (only emitted when `editable` is set) -----
    /// Open a profile's page (0 Mega Man's, 1-6 a Brother slot's), or go
    /// back to the Brother screen with `None`.
    SelectBrother(Option<usize>),
    /// A profile page's Team logo warning (why an import or export
    /// failed), or `None` to clear it. Carries the profile and its logo
    /// bytes at the time, so the warning goes once the logo changes.
    BrotherLogoNotice(Option<(usize, Vec<u8>, String)>),
    /// A server slot's page: show its cards on a screen of their own at
    /// twice the size, or go back to the page.
    ZoomServerCards(bool),
    /// Open a Brother card's right-click menu (0 Mega Man's, 1-6 a Brother
    /// slot's), or close it with `None`.
    BrotherMenu(Option<usize>),
    /// Keep a Brother's copy (the game's own format) for pasting, in this
    /// save or another one, until Sango closes.
    CopyBrother(std::sync::Arc<Vec<u8>>),
    // ----- Star Force 3 White Card editor (only emitted when `editable` is set) -----
    /// Library pane: the filter text changed.
    WhiteCardFilterChanged(String),
    /// Library pane: the sort order changed.
    WhiteCardSortChanged(WhiteCardSort),
    /// Library pane: list the sort order back to front, or not.
    WhiteCardDescendingChanged(bool),
    /// A game editor's number field was emptied (its key), or `None`
    /// ([`super::edit_number_field`]).
    EmptyField(Option<u32>),
    /// Text typed in a game editor's field that keeps it as typed (its
    /// key, the text, [`super::EditState::field_draft`]), with the edit
    /// it makes, if any.
    TypeField(u32, String, Option<std::sync::Arc<dyn crate::model::edit::GameEdit>>),
    /// That field (its key) lost focus, writing an edit first if it has
    /// one (the 0 an emptied field takes).
    FieldBlurred(u32, Option<std::sync::Arc<dyn crate::model::edit::GameEdit>>),
}
