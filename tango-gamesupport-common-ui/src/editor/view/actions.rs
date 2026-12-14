//! Save-editor inputs and effects returned to the host.

use super::{
    AbilitySort, LibrarySort, NoiseCardSort, Tab, WhiteCardSort,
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
    /// Write every staged edit to the .sav on disk in one shot, first
    /// arranging the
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
    /// The Folder tab's view leaves out the White Cards after the folder's
    /// cards (Star Force 3's "Hide White Cards" tick).
    ToggleFolderHideWhiteCards(bool),
    /// The Folder tab's view leaves out the Brother cards after the
    /// folder's cards (Star Force 3's "Hide Brother Access Point" tick).
    ToggleFolderHideBrotherCards(bool),
    /// Show (and edit) this folder instead of the equipped one. Only a
    /// game that offers a folder pick (Star Force 3) sends it.
    ShowFolder(usize),
    /// Switch the Brother Folders tab between Simple and Advanced.
    SetBrotherFoldersAdvanced(bool),
    /// Star Force 3's Brother Folders editor, Simple mode: change the
    /// empty slots under Brothers, (Brother, class 0 Mega / 1 Giga, how
    /// many more or fewer) ([`super::EditState::brother_empty_slots`]),
    /// with the game edit that goes with it, if any (a card put in one).
    BrotherEmptySlots(Vec<(usize, usize, i8)>, Option<std::sync::Arc<dyn crate::model::edit::GameEdit>>),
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
    /// Finish editing: commit the staged folder to the save file on
    /// disk, then leave edit mode.
    SaveEdit,
    /// Discard all staged edits (reverts the loaded save to the
    /// on-disk original) and leave edit mode.
    CancelEdit,
    /// Library pane: put this card in the first empty folder slot.
    AddChip {
        chip_id: usize,
    },
    /// Library pane: add this card until the folder holds `copies` of it
    /// or is full.
    AddChipCopies {
        chip_id: usize,
        copies: usize,
    },
    /// Folder pane: empty `slot`.
    RemoveChip {
        slot: usize,
    },
    /// Folder pane: empty every slot in `slots` (a card's ✕ right-clicked
    /// takes out all its copies, the reverse of its row's right-click).
    RemoveChips {
        slots: Vec<usize>,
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
    /// Library pane: the filter text changed.
    LibraryFilterChanged(String),
    /// Library pane: the sort order changed.
    LibrarySortChanged(LibrarySort),
    /// Library pane: list the sort order back to front, or not.
    LibraryDescendingChanged(bool),
    // ----- Game-specific editors (only emitted when `editable` is set) -----
    /// A staged edit whose model belongs to one game: the game's UI crate builds a [`crate::model::edit::GameEdit`]
    /// and this carries it to the host unchanged. `Arc` keeps the
    /// message `Clone`.
    Game(std::sync::Arc<dyn crate::model::edit::GameEdit>),
    // ----- Star Force ability editor (only emitted when `editable` is set) -----
    /// Library pane: the filter text changed.
    AbilityFilterChanged(String),
    /// Library pane: the sort order changed.
    AbilitySortChanged(AbilitySort),
    /// Library pane: list the sort order back to front, or not.
    AbilityDescendingChanged(bool),
    /// Library pane: list only each ability's cheapest P value, or all.
    ToggleAbilityCheapestOnly(bool),
    /// Star Force 3 Purpose editor: draw the Purposes' pictures at half
    /// size, their rows shorter, or at full size.
    TogglePurposeCompactImages(bool),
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
