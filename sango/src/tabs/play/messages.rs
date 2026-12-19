//! The Play tab's [`Message`]s, and the [`Effect`]s it hands the App.

use super::*;

// ---------- Messages ----------

#[derive(Debug, Clone)]
pub enum Message {
    /// Loadout strip interaction. Routed by the App to the shared
    /// [`Selection`] — never reaches [`State::update`].
    Loadout(loadout_strip::Message),
    SaveEditor(std::sync::Arc<dyn sango_gamesupport::SaveEditorMessage>),

    LinkCodeChanged(String),
    /// Copy plain text to the clipboard — the lobby's copy-link-code
    /// button. Carries the real code even when streamer mode masks it
    /// on screen.
    CopyText(String),
    SearchPressed,
    Disconnect,
    /// Lobby UI: user picked a different match type. App routes
    /// this through Effect::SetMatchType so the resend
    /// machinery picks it up.
    SetMatchType((u8, u8)),
    /// Lobby UI: user dragged the frame-delay slider, OR pressed
    /// the "suggest" button (which dispatches a value computed from the
    /// `lobby.latency_counter` median). Routes to the shared `config.frame_delay`
    /// (same store the Settings-tab slider writes), not lobby-local state.
    SetFrameDelay(u32),
    /// Lobby UI: user toggled the blind-setup checkbox.
    SetBlindSetup(bool),
    /// Lobby UI: "Don't allow spectators" (the Spectate tab's setting).
    SetDontAllowSpectators(bool),
    /// Lobby UI: user pressed Ready. App loads the local
    /// save's raw SRAM, builds a NegotiatedState, and
    /// commits the local save.
    Ready,
    /// Lobby UI: user pressed Unready (Ready button while
    /// already committed). Sends an Uncommit packet.
    Unready,
    /// Soft-disable sentinel for widgets that don't accept a
    /// `None` handler in iced 0.14 (pick_list). The lobby
    /// reroutes match-type changes here while the committed
    /// terms are locked (failure / handoff), and the selector
    /// strip does the same during handoff, so the controls
    /// render inert without touching layout. The update handler
    /// drops it.
    Noop,

    SaveOpenFolder,
    /// Open an arbitrary folder in the OS file manager. Used by
    /// the no-saves / no-roms empty-state cards to give the user
    /// a one-click jump into the right directory.
    OpenSavesFolder(std::path::PathBuf),
    SaveDuplicateStart,
    SaveDuplicateDraftChanged(String),
    SaveDuplicateConfirm,
    /// Make the selected save the other version's, in place: ask, then do.
    SaveConvertStart,
    SaveConvertConfirm,
    SaveRenameStart,
    SaveRenameDraftChanged(String),
    SaveRenameConfirm,
    SaveDeleteStart,
    SaveDeleteConfirm,
    /// Erase one file of a multi-file dump (DATA01 / DATA02): ask, then do.
    SaveDeleteFileStart(u8),
    SaveDeleteFileConfirm,
    /// Copy one file of the selected save over a file of it or of
    /// another save of the same version: pick where, then do.
    SaveCopyFileStart(u8),
    SaveCopyFileSavePicked(save_manage::CopySave),
    SaveCopyFileSlotPicked(loadout_strip::DataFileOption),
    SaveCopyFileConfirm,
    SaveActionCancel,
    SaveNewStart,
    SaveNewDraftChanged(String),
    /// (target variant, template name) — a template option fixes both,
    /// since the family's variants each ship their own templates.
    SaveNewTemplateSelected(rom::GameRef, String),
    SaveNewConfirm,
}

/// Side-effects bubble-up. Mirrors the [`crate::tabs::replays::Effect`]
/// convention: pure UI-state mutations happen inside
/// [`State::update`]; anything that requires App-level
/// collaborators (session host, file system, clipboard) comes back
/// as an `Effect` for the caller to interpret.
#[derive(Debug)]
pub enum Effect {
    /// Kick off netplay. The `LinkIdent` variant tells the app
    /// handler whether to route via matchmaking signaling or direct
    /// TCP transport.
    Connect(crate::netplay::LinkIdent),
    /// Leave the lobby / cancel a connection attempt.
    Disconnect,
    /// Show or hide the Debug tab (armed logo clicks, then "debug").
    ToggleDebugTab,
    /// Lobby match-type picker moved. App records it and resends Settings.
    SetMatchType((u8, u8)),
    /// Lobby "blind my setup" toggled. App records it, persists the
    /// choice, and resends Settings.
    SetBlindSetup(bool),
    /// "Don't allow spectators" toggled: the Spectate tab's setting, kept
    /// and resent the same way.
    SetDontAllowSpectators(bool),
    /// Lobby Un-ready — drop our commitment and tell the peer.
    Unready,
    /// Lobby frame-delay slider moved. App persists `config.frame_delay`; it's
    /// this side's local frame delay (snapshotted into the match at
    /// start, not negotiated with the peer), so there's nothing live to update.
    SetFrameDelay(u32),
    /// Lobby Ready — App reads the local save SRAM and commits it.
    ReadyWithSave,
    /// `open::that(_)` on a file or folder.
    OpenPath(std::path::PathBuf),
    /// Reveal in the OS file manager with the file selected.
    RevealPath(std::path::PathBuf),
    /// Copy plain text to the clipboard.
    CopyText(String),
    /// Copy HTML to the clipboard with a plain-text alternative.
    CopyHtml { text: String, html: String },
    /// Copy a raster image to the clipboard.
    CopyImage(image::RgbaImage),
    /// User pressed Play → start a single-player session from the
    /// current selection.
    StartSinglePlayer,
    /// User pressed Training → start a training session (single-player
    /// ride + do-nothing dummy controller) from the current selection.
    StartTraining,
    /// Duplicate the currently-selected save file as `new_stem` (no
    /// extension; the handler keeps the source's).
    SaveDuplicate { new_stem: String },
    /// Make the currently-selected save the family's other variant's,
    /// in place, after backing it up.
    SaveConvert,
    /// Rename the currently-selected save to `new_stem` (no
    /// extension; rename_save adds `.sav`).
    SaveRename { new_stem: String },
    /// Delete the currently-selected save file.
    SaveDelete,
    /// Erase one file of the currently-selected save, after backing the
    /// save up.
    SaveDeleteFile(u8),
    /// Copy file `file` of the currently-selected save over file
    /// `dst_file` of the save at `dst`, after backing `dst` up.
    SaveCopyFile {
        file: u8,
        dst: std::path::PathBuf,
        dst_file: u8,
    },
    /// Create a fresh save in the saves dir from a bundled
    /// template.
    SaveNew {
        name: String,
        template: String,
        /// The concrete variant to create the save for (a family can
        /// have several owned-ROM variants). The handler looks up this
        /// game's template and adopts it as the loadout's game.
        game: rom::GameRef,
    },
    /// Task returned from the save view's `ui.update`. Generic pipe
    /// so save_editor-internal side effects (e.g. the scroll-to-top
    /// snap on tab change) flow through without per-feature
    /// Effect variants.
    SaveEditorTask(iced::Task<Message>),
    /// Global save editor committed: the edit session already staged
    /// everything into the in-memory save and serialized it — write
    /// `sram` to the loaded save's path on disk.
    SaveEditCommit { sram: Vec<u8> },
    /// Global save editor: discard all staged edits, reloading the on-disk
    /// original.
    SaveEditCancel,
}
