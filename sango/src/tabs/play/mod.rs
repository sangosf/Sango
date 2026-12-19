//! The Play tab: everything in one place. The full loadout selector
//! (family / save / patch pickers + save management, the latter in
//! [`save_manage`]) and the save viewer/editor fill the body, and a
//! netplay band rides the bottom —
//! the link-code strip and Search button when idle, the full lobby
//! ([`lobby`]) once a connection attempt is in flight. The save view
//! stays on screen through it all, so what you're bringing to the
//! match is always visible (and switchable) even mid-lobby. The
//! selection state itself is App-level ([`Selection`])
//! so the lobby settings-resend sees every change made here live.

pub mod loadout_strip;
mod lobby;
mod patches_screen;
mod save_manage;

pub use save_manage::SaveAction;

use crate::i18n::t;
use crate::library::Catalog;
use crate::library::{game, rom};
use crate::ui::style::{self, STANDARD_PADDING, TEXT_BODY, TEXT_CAPTION, TEXT_TITLE};
use crate::ui::widgets;
use crate::{config, selection};
use iced::widget::{button, container, text, Space};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use sweeten::widget::{column, row, text_input};
use sango_library::loadout::Selection;
use unic_langid::LanguageIdentifier;

fn mods_problem_text(lang: &LanguageIdentifier, error: &crate::library::mods::Error) -> String {
    use crate::library::mods::Error;
    match error {
        Error::Unknown(name, version) =>
            t!(lang, "mod-error-unavailable", name = name.as_str(), version = version.to_string()),
        Error::UnsupportedVersion(name) => t!(lang, "mod-error-unsupported-version", name = name.as_str()),
        Error::MissingRom => t!(lang, "mod-error-missing-rom"),
        Error::Build(issue) => mod_build_problem_text(lang, issue),
    }
}

pub(crate) fn mod_build_problem_text(lang: &LanguageIdentifier, issue: &crate::library::mods::BuildError) -> String {
    use crate::library::mods::{BuildCollision as Collision, BuildError as Error};
    match issue {
        Error::Invalid(details) => t!(lang, "mod-error-check", details = details.as_str()),
        Error::BadRom(details) => t!(lang, "mod-error-rom-image", details = details.as_str()),
        Error::NoSuchRegion(region) => t!(lang, "mod-error-missing-region", region = region.to_string()),
        Error::NotForGame { package, target } =>
            t!(lang, "mod-error-not-for-game", package = package.as_str(), target = target.to_string()),
        Error::TwoMods(first, second) =>
            t!(lang, "mod-error-two-mods", first = first.as_str(), second = second.as_str()),
        Error::Duplicate(package) => t!(lang, "mod-error-duplicate", package = package.as_str()),
        Error::Incompatible { package, other } =>
            t!(lang, "mod-error-incompatible", package = package.as_str(), other = other.as_str()),
        Error::MissingSourceRom { package, games } =>
            t!(lang, "mod-error-missing-source", package = package.as_str(), games = games.as_str()),
        Error::MissingPackageFile { package, file } =>
            t!(lang, "mod-error-missing-file", package = package.as_str(), file = file.as_str()),
        Error::EditOutOfRange { package, region, offset } =>
            t!(lang, "mod-error-out-of-range", package = package.as_str(), region = region.to_string(), offset = format!("{offset:#x}")),
        Error::OriginalMismatch { package, region, offset } =>
            t!(lang, "mod-error-original-mismatch", package = package.as_str(), region = region.to_string(), offset = format!("{offset:#x}")),
        Error::Conflict { first, second, why } => {
            let reason = match why {
                Collision::SameRegion(region) => t!(lang, "mod-error-conflict-region", region = region.to_string()),
                Collision::CodeLayout { resized, other } => t!(lang, "mod-error-conflict-layout", resized = resized.to_string(), other = other.to_string()),
                Collision::FileTable => t!(lang, "mod-error-conflict-files"),
            };
            t!(lang, "mod-error-conflict", first = first.as_str(), second = second.as_str(), reason = reason)
        }
        Error::Bps(package, details) => t!(lang, "mod-error-bps", package = package.as_str(), details = details.as_str()),
        Error::BpsNeedsPlainRom(package) => t!(lang, "mod-error-bps-plain", package = package.as_str()),
    }
}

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

// ---------- Play tab state ----------

pub struct State {
    link_code: String,
    /// Inline state for the save-management actions (rename / delete).
    save_action: SaveAction,
    /// Entrance glide for the whole save-view pane under the selector
    /// strip, played by the App when the *family* changes — a family
    /// switch replaces the entire bottom of the tab. A save switch
    /// within the family plays the smaller entrance the save view
    /// itself owns instead, which only moves the panes under its
    /// sub-tab strip.
    save_body_enter: crate::ui::anim::Enter,
    /// Fade-through swap for the save-action row: the picker row
    /// morphs into whichever rename / delete / create form opens
    /// ([`State::save_action`]) and back.
    save_form: crate::ui::anim::Transition,
    /// The form that was open before `save_action` reset to
    /// `None`, frozen so the swap's exit half has something to
    /// render (the live form — including the rename draft — is
    /// already gone).
    save_action_exit: SaveAction,
    /// Why the last Mods & Patches pick was refused, until the next one.
    mods_error: Option<crate::library::mods::Error>,
    /// The Patches Selection screen is showing in the save view's place.
    patches_open: bool,
    /// The logo was clicked 7 times: the next Search of "debug" shows or
    /// hides the Debug tab instead of searching.
    debug_armed: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            link_code: String::new(),
            save_action: SaveAction::None,
            save_body_enter: crate::ui::anim::Enter::default(),
            save_form: crate::ui::anim::Transition::swap(false),
            save_action_exit: SaveAction::None,
            mods_error: None,
            patches_open: false,
            debug_armed: false,
        }
    }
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

impl State {
    /// Open or close the Patches Selection screen.
    pub fn toggle_patches_screen(&mut self) {
        self.patches_open = !self.patches_open;
        self.mods_error = None;
    }

    /// Record why a Mods & Patches pick was refused (`None` once one
    /// goes through).
    pub fn set_mods_error(&mut self, error: Option<crate::library::mods::Error>) {
        self.mods_error = error;
    }

    /// Apply a tab message. See [`crate::tabs::replays::Effect`]
    /// for the side-effect surface convention.
    pub fn update(
        &mut self,
        msg: Message,
        scanners: &Catalog,
        config: &config::Config,
        loaded: Option<&mut selection::LoadedSave>,
        loadout: &Selection,
    ) -> Option<Effect> {
        let action_before = self.save_action.clone();
        let effect = self.update_inner(msg, scanners, config, loaded, loadout);
        let now = iced::time::Instant::now();
        // Freeze the closing form (with its draft) for the
        // save-action swap's exit half to render.
        if self.save_action == SaveAction::None && action_before != SaveAction::None {
            self.save_action_exit = action_before;
        }
        self.save_form.set(self.save_action != SaveAction::None, now);
        effect
    }

    fn search_link_ident(&self) -> Option<crate::netplay::LinkIdent> {
        let code = self.link_code.trim();
        let code = if code.is_empty() { "sango" } else { code };
        crate::netplay::LinkIdent::parse(code)
    }

    /// Arm the Debug tab switch (the logo was clicked 7 times).
    pub fn arm_debug(&mut self) {
        self.debug_armed = true;
    }

    /// Search would show or hide the Debug tab instead of searching.
    fn debug_search(&self) -> bool {
        self.debug_armed && self.link_code.trim() == "debug"
    }

    /// Prefill the link-code input from an external source — the CLI
    /// `Join <code>` argument or a Discord join secret.
    pub fn adopt_link_code(&mut self, code: String) {
        self.link_code = code;
    }

    /// Play the family-switch entrance: a family change replaces the
    /// entire bottom of the tab, so the whole save-view pane under the
    /// selector strip glides in.
    pub fn animate_family_switch(&mut self, now: iced::time::Instant) {
        self.save_body_enter.start(now);
    }

    fn update_inner(
        &mut self,
        msg: Message,
        scanners: &Catalog,
        config: &config::Config,
        loaded: Option<&mut selection::LoadedSave>,
        loadout: &Selection,
    ) -> Option<Effect> {
        match msg {
            // Routed to the shared Selection at App level before this
            // dispatch is reached.
            Message::Loadout(_) => None,
            // A play link pasted whole (`sango://play/...` or its
            // https://sango.f-00.xyz/play/... page): its link code.
            Message::LinkCodeChanged(s) if crate::spectate_link::parse_play(&s).is_some() => {
                self.link_code = crate::spectate_link::parse_play(&s).unwrap_or_default();
                None
            }
            Message::LinkCodeChanged(s) => {
                // Direct-TCP commands (/host, /connect) need slashes,
                // spaces, dots, colons, brackets — pass them through.
                // Link codes are lowercased as typed: matchmaking is
                // case-sensitive, so this keeps a code read aloud or
                // retyped from a screenshot from missing its lobby.
                // Codes stop at MAX_LINK_CODE_LEN; a command keeps the
                // room an address needs.
                self.link_code = if s.starts_with('/') {
                    s.chars().take(100).collect()
                } else {
                    s.chars()
                        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                        .map(|c| c.to_ascii_lowercase())
                        .take(crate::spectate_link::MAX_LINK_CODE_LEN)
                        .collect()
                };
                None
            }
            Message::CopyText(s) => {
                // The lobby's copy-link-code button is the only
                // sender — light its "Copied!" flash as the text
                // heads for the clipboard.
                crate::ui::copy_feedback::flash(lobby::LINK_CODE_FLASH_KEY);
                Some(Effect::CopyText(s))
            }
            Message::SearchPressed if self.debug_search() => {
                self.debug_armed = false;
                self.link_code.clear();
                Some(Effect::ToggleDebugTab)
            }
            Message::SearchPressed => self.search_link_ident().map(Effect::Connect),
            Message::Noop => None,
            Message::Disconnect => Some(Effect::Disconnect),
            Message::SetMatchType(mt) => Some(Effect::SetMatchType(mt)),
            Message::SetFrameDelay(d) => Some(Effect::SetFrameDelay(d)),
            Message::SetBlindSetup(v) => Some(Effect::SetBlindSetup(v)),
            Message::SetDontAllowSpectators(v) => Some(Effect::SetDontAllowSpectators(v)),
            Message::Ready => Some(Effect::ReadyWithSave),
            Message::Unready => Some(Effect::Unready),
            Message::SaveEditor(msg) => {
                // `ui.update` folds the message into save-view state —
                // staging edits straight into the loaded data — and
                // hands back what's left for the App: clipboard copies,
                // launches, the committed SRAM. Everything else flows
                // through as a generic save-view-internal task.
                let data = loaded?;
                let (sv_task, outcome) = data.editor.update(&config.language, data, &*msg);
                match outcome {
                    Some(sango_gamesupport::SaveEditorEvent::CopyText(s)) => Some(Effect::CopyText(s)),
                    Some(sango_gamesupport::SaveEditorEvent::CopyHtml { text, html }) => {
                        Some(Effect::CopyHtml { text, html })
                    }
                    Some(sango_gamesupport::SaveEditorEvent::CopyImage(img)) => Some(Effect::CopyImage(img)),
                    Some(sango_gamesupport::SaveEditorEvent::Play) => Some(Effect::StartSinglePlayer),
                    Some(sango_gamesupport::SaveEditorEvent::Training) => Some(Effect::StartTraining),
                    Some(sango_gamesupport::SaveEditorEvent::Commit { sram }) => Some(Effect::SaveEditCommit { sram }),
                    Some(sango_gamesupport::SaveEditorEvent::Cancel) => Some(Effect::SaveEditCancel),
                    // The Play tab renders no widen button.
                    Some(sango_gamesupport::SaveEditorEvent::Widen) => None,
                    None => Some(Effect::SaveEditorTask(sv_task.map(Message::SaveEditor))),
                }
            }
            m @ (Message::SaveOpenFolder
            | Message::OpenSavesFolder(_)
            | Message::SaveDuplicateStart
            | Message::SaveDuplicateDraftChanged(_)
            | Message::SaveDuplicateConfirm
            | Message::SaveConvertStart
            | Message::SaveConvertConfirm
            | Message::SaveRenameStart
            | Message::SaveRenameDraftChanged(_)
            | Message::SaveRenameConfirm
            | Message::SaveDeleteStart
            | Message::SaveDeleteConfirm
            | Message::SaveDeleteFileStart(_)
            | Message::SaveDeleteFileConfirm
            | Message::SaveCopyFileStart(_)
            | Message::SaveCopyFileSavePicked(_)
            | Message::SaveCopyFileSlotPicked(_)
            | Message::SaveCopyFileConfirm
            | Message::SaveActionCancel
            | Message::SaveNewStart
            | Message::SaveNewDraftChanged(_)
            | Message::SaveNewTemplateSelected(..)
            | Message::SaveNewConfirm) => self.update_save_manage(m, scanners, config, loadout),
        }
    }
}

/// The netplay-side inputs the Play tab needs to render its bottom
/// band, bundled so [`State::view`] doesn't take the App's netplay
/// internals as loose positional arguments.
pub struct LobbyBandCtx<'a> {
    pub phase: &'a crate::netplay::Phase,
    pub lobby: &'a crate::netplay::LobbyState,
    /// Derived ready-ladder projection (who's committed / match
    /// starting), same per-frame vintage as `lobby`.
    pub ready: crate::netplay::ReadyView,
    /// True between "both sides exchanged StartMatch" and the PvP
    /// session taking over: the selector strip goes inert and the
    /// lobby shows its "Starting match…" chrome.
    pub handoff_pending: bool,
    /// Two-phase swap between the bottom bands (link-code strip ↔
    /// lobby), driven by the App (which sees the netplay phase
    /// flip): first half sinks + dissolves the outgoing band,
    /// second half rises the incoming one out of the page surface.
    pub swap: &'a crate::ui::anim::Transition,
    /// The lobby's last live state, frozen by the App on the
    /// frame the band left — the exiting band renders from
    /// this so the verdict (e.g. the failure banner) doesn't
    /// flash to the idle handshake line mid-dissolve.
    pub exit_snapshot: Option<&'a (
        crate::netplay::Phase,
        crate::netplay::LobbyState,
        crate::netplay::ReadyView,
    )>,
}

impl State {
    pub fn view<'a>(
        &'a self,
        lang: &'a LanguageIdentifier,
        scanners: &'a Catalog,
        loadout: &'a Selection,
        loaded: Option<&'a selection::LoadedSave>,
        // The pick's save is still being built: `loaded` is an earlier
        // pick's (or none), so nothing plays it.
        save_loading: bool,
        streamer_mode: bool,
        config: &'a config::Config,
        downloads: &'a crate::library::download::Downloads,
        // The startup scan hasn't landed yet, so empty scanners mean
        // "not read yet" rather than "nothing installed".
        scanning: bool,
        band: LobbyBandCtx<'a>,
    ) -> Element<'a, Message> {
        let now = iced::time::Instant::now();
        let mut save_body = self.body(
            lang,
            scanners,
            loadout,
            loaded,
            save_loading,
            streamer_mode,
            config,
            scanning,
            band.phase,
        );
        // A family switch replaces the entire bottom of the tab, so
        // the whole pane glides in (the App starts `save_body_enter`
        // when `loadout.family()` flips); save switches within the
        // family animate inside the save view instead.
        if let Some(p) = self.save_body_enter.progress(now) {
            save_body = crate::ui::anim::slide_in(save_body, p, iced::Vector::new(0.0, 20.0));
        }

        // Selector strip + save-view body live inside a single
        // PANE_GAP-padded column so every pane in that area shares
        // the same inset from the window edges and gap from one
        // another. The hud_scanline_bottom + bottom band sit OUTSIDE
        // that padding so they remain edge-to-edge bottom bars.
        // The strip goes inert during the handoff window: the PvP
        // session is being built from the committed state and
        // selection changes would only confuse.
        //
        // It's absent entirely until the startup scan lands: there is
        // nothing to select from yet, so the pickers would offer empty
        // lists and then have the restored selection replace them under
        // the user. The scanning card holds the pane on its own.
        let mut inner = column![].spacing(style::PANE_GAP).padding(style::PANE_GAP).height(Fill);
        if !scanning {
            inner = inner.push(self.selector_strip(lang, scanners, loadout, config, band.handoff_pending));
        }
        let inner = inner.push(save_body);

        let mut col = column![].width(Fill).height(Fill);
        col = col.push(inner);
        // While a netplay attempt is in flight (Connecting /
        // Negotiating / Lobby, sticky Failed, handoff) the lobby IS
        // the bottom band — it carries the versus cards, match
        // settings, and the verdict/cancel/ready chrome, while the
        // save view above stays visible. Otherwise the normal bottom
        // strip handles the link code and Search button.
        //
        // The swap between them is a two-phase morph on
        // `bottom_swap`'s unified timeline: the outgoing band sinks
        // while dissolving into the page surface, then the incoming
        // one rises out of it — so the code strip reads as turning
        // into the lobby and back, rather than one vanishing and the
        // other arriving. The bottom HUD scanline is grouped into the
        // moving band so it rides the motion instead of staying
        // pinned above it.
        let (render_lobby, swap) = crate::ui::anim::swap_phase(band.swap, now);
        let bottom: Element<'a, Message> = if render_lobby {
            // While the band is on its way OUT, the live phase has
            // already gone Idle (and the lobby may be wiped) — use
            // the snapshot the App froze on the band's last live
            // frame so the verdict doesn't flash mid-dissolve.
            let (band_phase, band_lobby, band_ready) = if !band.swap.shown() {
                band.exit_snapshot
                    .map(|(p, l, r)| (p, l, *r))
                    .unwrap_or((band.phase, band.lobby, band.ready))
            } else {
                (band.phase, band.lobby, band.ready)
            };
            // Synthesize the local side's Settings from the current
            // loadout so the "You" slot fills in immediately —
            // pre-Lobby phases haven't populated `lobby.local` yet,
            // but everything it needs is already on hand locally.
            // Use the same lobby state as the cards, including the exit
            // snapshot, so the indicators stay stable through the swap.
            let local_fallback = loadout_strip::local_settings(loadout, config, band_lobby);
            lobby::Lobby {
                lang,
                state: band_lobby,
                ready: band_ready,
                phase: band_phase,
                local_game: loadout.game(),
                scanners,
                has_save: loadout.is_playable() && !save_loading,
                local_fallback,
                streamer_mode,
                handoff_pending: band.handoff_pending,
                frame_delay: config.frame_delay,
                sf3_direct_input: config.sf3_direct_input,
                downloads,
            }
            .view()
        } else {
            // What keeps the save from being saved keeps it from a
            // match too (the game wouldn't start with it).
            let blocking = loaded.map(|l| l.editor.blocking_errors(lang, l)).unwrap_or_default();
            // Matches need both versions of the region (either player
            // may pick either one): without the other, say which and
            // where it goes.
            let pair_missing = loadout.game().and_then(|game| scanners.region_partner_missing(game)).map(|other| {
                t!(
                    lang,
                    "play-search-pair-missing",
                    game = crate::library::game::display_name(lang, other),
                    folder = config.roms_path().display().to_string()
                )
            });
            self.bottom_strip(lang, streamer_mode, blocking, pair_missing, save_loading)
        };
        let mut group: Element<'a, Message> = column![widgets::hud_scanline_bottom(), bottom].width(Fill).into();
        if let Some(phase) = swap {
            let dist = if render_lobby { 48.0 } else { 24.0 };
            group =
                crate::ui::anim::swap_transform(group, phase, iced::Vector::new(0.0, dist), |theme: &iced::Theme| {
                    theme.palette().background
                });
        }
        col = col.push(group);
        col.into()
    }

    /// Picks between the save view, an empty-state hint, or a "pick a
    /// save" hint based on what the user has installed and selected.
    fn body<'a>(
        &'a self,
        lang: &'a LanguageIdentifier,
        scanners: &'a Catalog,
        loadout: &'a Selection,
        loaded: Option<&'a selection::LoadedSave>,
        save_loading: bool,
        streamer_mode: bool,
        config: &'a config::Config,
        scanning: bool,
        netplay_phase: &'a crate::netplay::Phase,
    ) -> Element<'a, Message> {
        // The startup scan is still running. Gated on the scan itself,
        // not on any one scanner being empty: the four phases publish as
        // they finish, so between ROMs landing and saves landing an
        // emptiness test reads as "you own games but no saves" — and
        // with the strip hidden there'd be nothing on screen to fix it
        // with. One state until the whole scan is in. Same card shape as
        // the empty states below, so landing on the real one doesn't
        // move anything.
        if scanning {
            return empty_state_card(
                t!(lang, "empty-scanning-title"),
                vec![t!(lang, "empty-scanning-body")],
                None,
            );
        }
        // No ROMs at all: explain where to put them.
        if scanners.roms.read().is_empty() {
            let roms_path = config.roms_path();
            return empty_state_card(
                t!(lang, "empty-no-roms-title"),
                vec![t!(lang, "empty-no-roms-body"), roms_path.display().to_string()],
                Some((t!(lang, "save-open-folder"), roms_path)),
            );
        }
        // Family selected but no save files anywhere in it.
        if let Some(family) = loadout.family() {
            let saves = scanners.saves.read();
            let has_saves =
                game::games_in_family(family).any(|g| saves.get(&g).map(|v| !v.is_empty()).unwrap_or(false));
            if !has_saves && loadout.save().is_none() {
                let saves_path = config.saves_path();
                return empty_state_card(
                    t!(lang, "empty-no-saves-title"),
                    vec![t!(lang, "empty-no-saves-body"), saves_path.display().to_string()],
                    Some((t!(lang, "save-open-folder"), saves_path)),
                );
            }
        }
        // The Patches Selection screen takes the save view's place.
        if self.patches_open && loadout.game().is_some() {
            return patches_screen::view(loadout, lang, self.mods_error.as_ref()).map(Message::Loadout);
        }
        // The picked DATA file of the save is empty: nothing to show.
        if loaded.is_none() {
            if let Some(files) = loadout_strip::data_files(loadout, scanners, config).filter(|f| !f.picked_reads()) {
                return empty_state_card(
                    t!(lang, "empty-data-slot-title", data = files.option(files.picked).to_string()),
                    vec![t!(lang, "empty-data-slot-body")],
                    None,
                );
            }
        }
        self.save_editor(lang, loaded, save_loading, streamer_mode, netplay_phase)
    }

    fn selector_strip<'a>(
        &'a self,
        lang: &'a LanguageIdentifier,
        scanners: &'a Catalog,
        loadout: &'a Selection,
        config: &'a config::Config,
        inert: bool,
    ) -> Element<'a, Message> {
        // Inert during the PvP handoff window — the loadout pickers
        // reroute to Noop so a mid-spawn selection change can't
        // contradict the committed state, without the strip changing
        // shape.
        let gate = move |m: loadout_strip::Message| if inert { Message::Noop } else { Message::Loadout(m) };
        let game_row: Element<'a, Message> =
            loadout_strip::game_row(loadout, lang, scanners, config, self.patches_open).map(gate);
        // Why the last Mod or Patch pick was refused, or why the current
        // stack no longer builds.
        let mods_problem: Option<Element<'a, Message>> = self
            .mods_error
            .as_ref()
            .map(|error| mods_problem_text(lang, error))
            .or_else(|| {
                loadout.game().and_then(|game| crate::library::mods::problem(game, loadout.mods()))
                    .map(|error| mods_problem_text(lang, &error))
            })
            .map(|problem| {
                row![
                    lucide_icons::Icon::AlertTriangle
                        .widget()
                        .size(crate::ui::style::TEXT_CAPTION)
                        .style(widgets::danger_text_style),
                    text(problem)
                        .size(crate::ui::style::TEXT_CAPTION)
                        .style(widgets::danger_text_style),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into()
            });
        let mut save_picker: Element<'a, Message> =
            loadout_strip::save_picker(loadout, lang, scanners, config).map(gate);
        // A dump with more than one file gets its file picker beside it.
        if let Some(files) = loadout_strip::data_file_picker(loadout, scanners, config) {
            save_picker = row![save_picker, files.map(gate)]
                .spacing(8)
                .width(Length::Fill)
                .align_y(Alignment::Center)
                .into();
        }
        let save_row = self.save_action_row(lang, scanners, loadout, config, save_picker);

        container(column![game_row].push_maybe(mods_problem).push(save_row).spacing(6))
            .padding(style::PANE_PADDING)
            .width(Fill)
            .style(widgets::pane)
            .into()
    }

    fn save_editor<'a>(
        &'a self,
        lang: &'a LanguageIdentifier,
        loaded: Option<&'a selection::LoadedSave>,
        save_loading: bool,
        streamer_mode: bool,
        netplay_phase: &'a crate::netplay::Phase,
    ) -> Element<'a, Message> {
        let playable = matches!(netplay_phase, crate::netplay::Phase::Idle);
        let Some(loaded) = loaded else {
            // The first save comes in a moment: nothing in its place.
            if save_loading {
                return container(text("")).center(Fill).into();
            }
            return container(text(t!(lang, "play-no-selection")).size(TEXT_BODY))
                .center(Fill)
                .into();
        };
        // Play button is the singleplayer entry point — disabled
        // whenever a netplay attempt is anywhere in flight so it
        // can't fight with the lobby for the same save/emulator slot,
        // and while the editor shown is an earlier pick's.
        let play_button = Some(playable && !save_loading);
        loaded
            .editor
            .view(
                lang,
                loaded,
                streamer_mode,
                play_button,
                None,
                true,
                // The save editor is always available (no longer experimental).
                true,
            )
            .map(Message::SaveEditor)
    }

    /// The idle bottom band with the link-code input and Search button.
    /// An empty input searches with the shared code. Streamer mode masks
    /// the input so typed and pasted codes stay hidden.
    ///
    /// `blocking` is what keeps the loaded save from being saved (see
    /// `SaveEditor::blocking_errors`): while there is any, Search is
    /// greyed out and hovering it lists why. It's greyed out too while
    /// the pick's save is still being built (`save_loading`), as what
    /// keeps it from a match isn't known yet.
    fn bottom_strip<'a>(
        &'a self,
        lang: &'a LanguageIdentifier,
        streamer_mode: bool,
        blocking: Vec<String>,
        pair_missing: Option<String>,
        save_loading: bool,
    ) -> Element<'a, Message> {
        const BOTTOM_SIZE: f32 = 15.0;
        const BOTTOM_PAD: [f32; 2] = [10.0, 16.0];
        const BOTTOM_CTA_PAD: [f32; 2] = [10.0, 22.0];
        let can_submit = self.debug_search()
            || (blocking.is_empty() && pair_missing.is_none() && !save_loading && self.search_link_ident().is_some());
        let search_button: Element<'a, Message> = {
            let label = row![
                Icon::UserSearch.widget().size(BOTTOM_SIZE),
                text(t!(lang, "play-search")).size(BOTTOM_SIZE),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            let mut btn = button(label)
                .padding(BOTTOM_CTA_PAD)
                .height(Length::Fixed(crate::ui::style::BAR_CONTROL_HEIGHT))
                .style(|theme: &iced::Theme, status| ready_button_style(theme, status, ReadyPalette::Idle));
            if can_submit {
                btn = btn.on_press(Message::SearchPressed);
            }
            if self.debug_search() || (blocking.is_empty() && pair_missing.is_none()) {
                btn.into()
            } else {
                let mut reasons = Vec::new();
                if let Some(why) = pair_missing {
                    reasons.push(why);
                }
                if !blocking.is_empty() {
                    reasons.push(t!(lang, "play-fight-blocked"));
                    reasons.extend(blocking.iter().map(|e| format!("• {e}")));
                }
                iced::widget::tooltip(
                    btn,
                    widgets::tooltip_bubble(reasons.join("\n")),
                    iced::widget::tooltip::Position::Top,
                )
                .gap(4)
                .into()
            }
        };
        // Link-code input fills all the slack to the left of the
        // Search button. text_input doesn't expose a `.height()` method,
        // so we wrap it in a fixed-height container to match the
        // surrounding controls.
        let link_input: Element<'a, Message> = container(
            text_input(&t!(lang, "play-link-code"), &self.link_code)
                .secure(streamer_mode)
                .on_input(Message::LinkCodeChanged)
                .on_submit_maybe(can_submit.then_some(Message::SearchPressed))
                .size(BOTTOM_SIZE)
                .padding(BOTTOM_PAD)
                .width(Length::Fill)
                .style(widgets::chunky_text_input),
        )
        .height(Length::Fixed(crate::ui::style::BAR_CONTROL_HEIGHT))
        .width(Length::Fill)
        .into();

        container(
            row![link_input, search_button]
                .spacing(10)
                .align_y(Alignment::Center)
                .padding([10, 8]),
        )
        .width(Fill)
        .style(widgets::hud_bar)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netplay::{DirectRole, LinkIdent};

    #[test]
    fn search_uses_shared_code_only_for_blank_input() {
        let mut state = State::default();
        let catalog = Catalog::default();
        let config = config::Config::default();
        let loadout = Selection::default();
        let mut search = |input: &str| {
            state.adopt_link_code(input.to_owned());
            state.update(Message::SearchPressed, &catalog, &config, None, &loadout)
        };

        for (input, expected) in [("", "sango"), (" \t\u{2003}", "sango"), (" friend-code ", "friend-code")] {
            assert!(matches!(
                search(input),
                Some(Effect::Connect(LinkIdent::Matchmaking(code))) if code == expected
            ));
        }
        assert!(matches!(
            search(" /host 1234 "),
            Some(Effect::Connect(LinkIdent::Direct(DirectRole::Host { port: 1234 })))
        ));
        assert!(matches!(
            search("/connect [::1]:1234"),
            Some(Effect::Connect(LinkIdent::Direct(DirectRole::Connect { addr }))) if addr == "[::1]:1234"
        ));
        assert!(search("/host nope").is_none());
    }

    #[test]
    fn leaving_a_search_preserves_lobby_indicators() {
        use crate::netplay::{LobbyState, Phase, ReadyView};
        use iced::advanced::widget::{tree::Tag, Tree};
        use iced::widget::tooltip;

        fn count_tooltips(tree: &Tree, tooltip_tag: Tag) -> usize {
            let children = tree.children.iter().map(|child| count_tooltips(child, tooltip_tag));
            usize::from(tree.tag == tooltip_tag) + children.sum::<usize>()
        }

        let tooltip: Element<'_, Message> = tooltip(text(""), text(""), tooltip::Position::Top).into();
        let tooltip_tag = tooltip.as_widget().tag();
        let state = State::default();
        let lang = "en-US".parse().unwrap();
        let catalog = Catalog::default();
        let loadout = Selection::default();
        let config = config::Config::default();
        let downloads = crate::library::download::Downloads::default();
        let searching = Phase::Connecting {
            ident: LinkIdent::Matchmaking("sango".into()),
            waiting_for_opponent: true,
        };
        let ready = ReadyView::default();
        let reset_lobby = LobbyState::default();
        let count = |blind_setup, hidden, leaving: bool| {
            let mut swap = crate::ui::anim::Transition::swap(true);
            let mut lobby = LobbyState {
                blind_setup,
                ..LobbyState::default()
            };
            lobby.spectators.hidden = hidden;
            let snapshot = (searching.clone(), lobby, ready);
            swap.set(!leaving, iced::time::Instant::now());
            let band = LobbyBandCtx {
                phase: if leaving { &Phase::Idle } else { &searching },
                lobby: if leaving { &reset_lobby } else { &snapshot.1 },
                ready,
                handoff_pending: false,
                swap: &swap,
                exit_snapshot: leaving.then_some(&snapshot),
            };
            let view = state.view(&lang, &catalog, &loadout, None, false, false, &config, &downloads, true, band);
            count_tooltips(&Tree::new(view.as_widget()), tooltip_tag)
        };
        let baseline = count(true, false, false);
        let cases = [(true, false, 0), (true, true, 1), (false, false, 1), (false, true, 2)];
        for (blind_setup, hidden, expected) in cases {
            assert_eq!(count(blind_setup, hidden, false), baseline + expected);
            assert_eq!(count(blind_setup, hidden, true), baseline + expected);
        }
    }
}

// ---------- Save-action form helpers ----------

/// Centered card used for the no-roms / no-saves hints. Title is
/// rendered larger, body lines stack underneath in muted text.
/// When `folder` is provided, appends an "Open Folder" button —
/// usually the same path as the body's last line, so the user
/// can click straight through instead of copy-pasting it into
/// their file manager.
fn empty_state_card(
    title: String,
    body_lines: Vec<String>,
    open_folder: Option<(String, std::path::PathBuf)>,
) -> Element<'static, Message> {
    let mut col = column![
        // Lucide "info" glyph sized up so the card has a clear
        // visual anchor — without it the empty state was just a
        // floating title + paragraph, which read as a flash of
        // text rather than a deliberate placeholder.
        Icon::Info.widget().size(28.0),
        text(title).size(TEXT_TITLE),
    ]
    .spacing(10)
    .align_x(Alignment::Center);
    for line in body_lines {
        col = col.push(text(line).size(TEXT_CAPTION).style(widgets::muted_text_style));
    }
    if let Some((label, path)) = open_folder {
        col = col.push(Space::new().height(4)).push(widgets::labeled_icon_button(
            Icon::Folder,
            label,
            Message::OpenSavesFolder(path),
            STANDARD_PADDING,
            widgets::neutral,
        ));
    }
    container(container(col.padding(28).max_width(520)).style(widgets::panel))
        .padding(24)
        .center(Fill)
        .into()
}

// ---------- Search and Ready button styling ----------

/// Which ready-button state we're painting. Drives
/// [`ready_button_style`]'s color choice.
#[derive(Clone, Copy)]
pub(crate) enum ReadyPalette {
    /// Pre-commit; the action is "ready up". Accent (primary) so
    /// it reads as the call-to-action in the strip.
    Idle,
    /// Locally committed; the action is "unready". Neutral / gray —
    /// the commitment isn't a celebration to surface in green;
    /// what matters is the user can un-commit.
    Committed,
    /// Both committed; match is spinning up. Rendered as a passive
    /// indicator: muted background, no click target, no border.
    /// Caller sets `on_press = None` to match the disabled look.
    Starting,
}

/// Custom style for the lobby's Ready toggle. Three discrete
/// moods — each one its own visual register so a glance at the
/// button tells the whole story of "where are we in the
/// handshake".
///
/// * Idle — primary_button on steroids: brighter gradient, huge
///   primary glow, chunky 2 px border. This is the moment the user is
///   supposed to slam the button, so it has to feel hot.
/// * Committed — neutral beveled plate. We've ack'd locally and are
///   waiting on the peer; the only useful action is to take it back,
///   which is not a celebration.
/// * Starting — flat muted badge. Both sides committed; the button is
///   now purely a status indicator with no click target.
pub(crate) fn ready_button_style(theme: &iced::Theme, status: button::Status, palette: ReadyPalette) -> button::Style {
    let p = theme.extended_palette();
    let primary = theme.palette().primary;
    match palette {
        ReadyPalette::Starting => button::Style {
            background: Some(iced::Background::Color(p.background.weak.color)),
            text_color: widgets::muted_color(theme),
            border: iced::Border {
                radius: widgets::tech_radius(10.0),
                width: 1.0,
                color: p.background.strong.color,
            },
            ..Default::default()
        },
        ReadyPalette::Committed => {
            // Defer to the shared beveled neutral so the
            // un-ready toggle looks like a sibling of the other
            // chunky neutral buttons in the lobby strip.
            crate::ui::widgets::neutral(theme, status)
        }
        ReadyPalette::Idle => {
            // Disabled state defers to the standard neutral
            // button so it reads as a plainly-greyed-out button
            // — the dim-primary-fill version this used to
            // render looked like a corrupted variant of the
            // lit-up state rather than a disabled affordance.
            if matches!(status, button::Status::Disabled) {
                return crate::ui::widgets::neutral(theme, status);
            }
            // Inline expansion of the battle-button kernel with
            // every dial cranked: bigger glow, brighter top stop,
            // 2 px border so the button reads as a console
            // affordance rather than a CSS rectangle.
            let lighter = widgets::mix(primary, iced::Color::WHITE, 0.30);
            let darker = widgets::mix(primary, iced::Color::BLACK, 0.25);
            let (top, bottom, glow_alpha, offset_y, blur) = match status {
                button::Status::Hovered => (
                    widgets::mix(lighter, iced::Color::WHITE, 0.18),
                    widgets::mix(primary, iced::Color::WHITE, 0.05),
                    0.95,
                    8.0,
                    28.0,
                ),
                button::Status::Pressed => (darker, widgets::mix(darker, iced::Color::BLACK, 0.12), 0.35, 2.0, 14.0),
                button::Status::Disabled => unreachable!("handled above"),
                button::Status::Active => (lighter, darker, 0.75, 6.0, 22.0),
            };
            button::Style {
                background: Some(iced::Background::Gradient(iced::Gradient::Linear(
                    iced::gradient::Linear::new(0.0)
                        .add_stop(0.0, top)
                        .add_stop(1.0, bottom),
                ))),
                text_color: widgets::on_accent(primary),
                border: iced::Border {
                    radius: widgets::tech_radius(10.0),
                    width: 2.0,
                    color: widgets::mix(primary, iced::Color::WHITE, 0.45),
                },
                shadow: iced::Shadow {
                    color: iced::Color {
                        a: glow_alpha,
                        ..primary
                    },
                    offset: iced::Vector::new(0.0, offset_y),
                    blur_radius: blur,
                },
                snap: false,
            }
        }
    }
}
