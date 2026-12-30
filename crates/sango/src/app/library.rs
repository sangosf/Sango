//! Library scans and reconstruction of the selected save.

use super::preview_load::{AfterLoad, BuiltPreview, Landed, PreviewKey, PreviewToken};
use super::{App, LibraryScan, Message, RescanFollowup, RomAction, Tab};
use crate::library::{rom, Catalog};
use crate::selection;

/// How [`App::refresh_loaded`] treats the save already open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reload {
    /// Rebuild only for another game or save, or a Mod that asks for it.
    IfChanged,
    /// Rebuild the same pick too (another DATA file of it was picked).
    Fresh,
    /// Rebuild the same pick too, keeping the view where it was (tab,
    /// sections, sorts, the tab strip's measurements), as a cancelled
    /// edit does, so the page doesn't jump back to its defaults.
    KeepView,
}

impl App {
    /// Check the source files once, off the UI thread, before the queued
    /// actions open ROMs (a file isn't read again while its size and date
    /// are the ones it last passed with). If a source changed, rescan the folder
    /// so a different clean copy can take its place and setup can show
    /// the current diagnostics.
    pub(super) fn verify_roms_then(&mut self, action: RomAction) -> iced::Task<Message> {
        if !self.sf3_roms_ready() {
            return iced::Task::none();
        }
        let start = self.rom_actions.is_empty();
        self.rom_actions.push(action);
        if !start {
            return iced::Task::none();
        }

        let root = self.config.roms_path();
        let scanners = self.scanners.clone();
        let sources = scanners.roms.read().sf3_sources();
        iced::Task::perform(
            async move {
                let storage = crate::library::storage();
                let paths: Vec<std::path::PathBuf> = sources.iter().flatten().cloned().collect();
                let listing = storage.list(&paths).await;
                if tokio::task::spawn_blocking(move || rom::verify_sf3_sources_if_changed(storage, &sources, &listing))
                    .await
                    .unwrap_or(false)
                {
                    return (root, true);
                }
                let listing = storage.list(&rom::scan_roots(&root)).await;
                let scan_root = root.clone();
                let ready = tokio::task::spawn_blocking(move || {
                    scanners.rescan_roms(storage, &listing, true);
                    scanners.roms.read().sf3_complete(&scan_root)
                })
                .await
                .unwrap_or(false);
                (root, ready)
            },
            |(root, ready)| Message::RomCheckFinished(root, ready),
        )
    }

    pub(super) fn finish_rom_check(&mut self, root: std::path::PathBuf, ready: bool) -> iced::Task<Message> {
        let actions = std::mem::take(&mut self.rom_actions);
        if root != self.config.roms_path() {
            return iced::Task::none();
        }
        let current_ready = self.sf3_roms_ready();
        if !ready || !current_ready {
            if !ready && current_ready {
                self.library_scan = LibraryScan::Failed;
            }
            self.stop_pending_rom_activity();
            return iced::Task::none();
        }
        iced::Task::batch(actions.into_iter().map(|action| match action {
            RomAction::Dispatch(message) => self.update_inner(*message),
            _ if !self.main_ready() => iced::Task::none(),
            RomAction::SinglePlayer => self.launch_verified_solo(false),
            RomAction::Training => self.launch_verified_solo(true),
            RomAction::StartMatch => self.start_verified_pvp_handoff(),
            RomAction::WatchReplay(path) => self.open_verified_replay(path),
            RomAction::JoinSpectate { code, password } => self.join_verified_watch(code, password),
            RomAction::OpenLivePlayback => self.live_tick(true),
        }))
    }

    /// The startup scan, in two stages: first everything the play tab
    /// is built from, then the replay index. They're separate because
    /// they're waited on separately — the play tab has no reason to sit
    /// behind a replay collection that can run to thousands of files,
    /// and the replays tab is the only screen that does.
    ///
    /// Each stage lands as its own `Rescanned` message, so the counter
    /// takes two.
    pub(super) fn boot_scan(&mut self) -> iced::Task<Message> {
        self.rescans_in_flight += 2;
        let scanners = self.scanners.clone();
        let config = self.config.clone();
        // One enumeration feeds both stages: it covers all four roots
        // and costs metadata only, so the first stage hands the replays
        // listing to the second rather than walking that tree twice.
        iced::Task::perform(
            async move {
                // A remote mod list is brought up to date first (a 304
                // when nothing changed), so the scan reads it.
                if let Err(e) =
                    crate::library::mods::fetch_remote(crate::library::http(), crate::library::storage(), &config).await
                {
                    log::warn!("mod list fetch failed: {e}");
                }
                let listings = Catalog::list(crate::library::storage(), &config).await;
                let replays = listings.replays.clone();
                let succeeded = tokio::task::spawn_blocking(move || {
                    scanners.rescan_library(crate::library::storage(), &config, &listings)
                })
                .await
                .inspect_err(|e| log::error!("initial library scan failed: {e}"))
                .is_ok();
                (replays, succeeded)
            },
            |result| result,
        )
        .then({
            let scanners = self.scanners.clone();
            move |(listing, succeeded)| {
                let scanners = scanners.clone();
                // The play tab is live from here; the replay index
                // lands whenever it lands.
                iced::Task::done(Message::Rescanned(RescanFollowup::Boot, succeeded)).chain(iced::Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            scanners.rescan_replays(crate::library::storage(), &listing)
                        })
                        .await
                        .inspect_err(|e| log::error!("initial replay scan failed: {e}"))
                        .is_ok()
                    },
                    |succeeded| Message::Rescanned(RescanFollowup::BootReplays, succeeded),
                ))
            }
        })
    }

    /// Run a full [`Catalog::rescan`] on a tokio blocking worker so
    /// the disk walk + TOML parse for patches (the slowest of the
    /// four) doesn't stall iced's update loop. Returns a task that
    /// emits `Message::Rescanned` once the worker is
    /// done; the followup tells the handler which post-scan work to
    /// chain (refresh `self.loaded`, warm stats, auto-pick a save).
    ///
    /// Bumps `rescans_in_flight` synchronously so the very next
    /// `view` call (and auto-rescan trigger) sees the rescan as
    /// live — without this, back-to-back triggers would stack
    /// workers until the first one actually gets scheduled.
    pub(super) fn rescan_off_thread(&mut self, followup: RescanFollowup) -> iced::Task<Message> {
        self.rescans_in_flight += 1;
        let scanners = self.scanners.clone();
        let config = self.config.clone();
        iced::Task::perform(
            async move {
                // Enumerate here (cheap, metadata only), then read and
                // parse on a blocking worker so the walk-and-parse of
                // every ROM and save doesn't stall iced's update loop.
                // A remote mod list is brought up to date first (a 304
                // when nothing changed), so the scan reads it.
                if let Err(e) =
                    crate::library::mods::fetch_remote(crate::library::http(), crate::library::storage(), &config).await
                {
                    log::warn!("mod list fetch failed: {e}");
                }
                let listings = Catalog::list(crate::library::storage(), &config).await;
                tokio::task::spawn_blocking(move || {
                    let storage = crate::library::storage();
                    if followup == RescanFollowup::Welcome {
                        scanners.rescan_roms(storage, &listings.roms, true);
                    }
                    scanners.rescan(storage, &config, &listings);
                })
                .await
                .inspect_err(|e| log::error!("library rescan failed: {e}"))
                .is_ok()
            },
            move |succeeded| Message::Rescanned(followup, succeeded),
        )
    }

    /// Which folders scan themselves on the screen showing, as (ROMs,
    /// saves): the welcome screen's ROMs page its ROMs, its Saves page
    /// its saves, and the Play tab its saves while no game runs.
    pub(super) fn auto_scan_targets(&self) -> (bool, bool) {
        use crate::tabs::welcome::Page;
        if self.shows_welcome() {
            let page = self
                .welcome
                .visible_page(self.sf3_roms_ready(), !self.config.shows_first_launch());
            return (page == Page::Roms, page == Page::Saves);
        }
        (false, self.main_ready() && self.tab == Tab::Play && !self.session.is_active())
    }

    /// The automatic look at those folders: list them and reread only
    /// when files were added, removed or changed (the listing gate), so
    /// an unchanged folder costs a directory walk. No mod list fetch and
    /// no forced reread, unlike Rescan. Skipped while a rescan or a ROM
    /// check runs.
    pub(super) fn auto_scan(&mut self) -> iced::Task<Message> {
        let (roms, saves) = self.auto_scan_targets();
        if !(roms || saves) || self.auto_scan_in_flight || self.is_rescanning() || !self.rom_actions.is_empty() {
            return iced::Task::none();
        }
        self.auto_scan_in_flight = true;
        let scanners = self.scanners.clone();
        let rom_roots = roms.then(|| rom::scan_roots(&self.config.roms_path()));
        let saves_root = saves.then(|| self.config.saves_path());
        iced::Task::perform(
            async move {
                let storage = crate::library::storage();
                let rom_listing = match rom_roots {
                    Some(roots) => Some(storage.list(&roots).await),
                    None => None,
                };
                let save_listing = match saves_root {
                    Some(root) => Some(storage.list(&[root]).await),
                    None => None,
                };
                tokio::task::spawn_blocking(move || {
                    if let Some(listing) = rom_listing {
                        scanners.rescan_roms(storage, &listing, false);
                    }
                    if let Some(listing) = save_listing {
                        scanners.rescan_saves(storage, &listing);
                    }
                })
                .await
                .inspect_err(|e| log::error!("auto scan failed: {e}"))
                .is_ok()
            },
            move |succeeded| Message::AutoScanned(succeeded, roms),
        )
    }

    /// The 15-minute look at a URL mod list: the list again (a 304 when
    /// nothing changed), any package it names that isn't here yet, and
    /// the mods catalog rebuilt. Only the mods: ROMs, saves and replays
    /// stay as they are. Skipped while a rescan runs (that fetches the
    /// list itself) and while a game runs.
    pub(super) fn refresh_mod_list(&mut self) -> iced::Task<Message> {
        if self.mod_list_refresh_in_flight || self.is_rescanning() || self.session.is_active() {
            return iced::Task::none();
        }
        self.mod_list_refresh_in_flight = true;
        let config = self.config.clone();
        iced::Task::perform(
            async move {
                let storage = crate::library::storage();
                if let Err(e) = crate::library::mods::fetch_remote(crate::library::http(), storage, &config).await {
                    log::warn!("mod list refresh failed: {e}");
                    return;
                }
                let listing = storage.list(&crate::library::mods::scan_roots(&config)).await;
                let _ = tokio::task::spawn_blocking(move || crate::library::mods::scan(storage, &config, &listing))
                    .await
                    .inspect_err(|e| log::error!("mods scan failed: {e}"));
            },
            |()| Message::ModListRefreshed,
        )
    }

    pub(super) fn finish_auto_scan(&mut self, succeeded: bool, roms: bool) -> iced::Task<Message> {
        self.auto_scan_in_flight = false;
        if !succeeded {
            return iced::Task::none();
        }
        if !self.main_ready() {
            return iced::Task::none();
        }
        // ROMs put back while the main screen waited on them (only the
        // welcome screen looks at the ROMs): it comes back as after a
        // Rescan.
        if roms {
            self.library_scan = LibraryScan::Complete;
            return self.resume_after_setup();
        }
        // The Play tab: a save removed on disk leaves the picker, as a
        // click on the tab does; the open save stays as it is.
        self.refresh_loaded(Reload::IfChanged)
    }

    /// Whether any rescan worker spawned by [`Self::rescan_off_thread`] is
    /// still in flight. Gates the automatic rescan triggers and the
    /// welcome screen's rescan button.
    pub(super) fn is_rescanning(&self) -> bool {
        self.rescans_in_flight > 0
    }

    /// What `loaded` is built from now, used to skip unchanged rebuilds
    /// and to drop a preview built for an earlier pick.
    fn preview_key(&self) -> Option<PreviewKey> {
        let game = self.loadout.game()?;
        let save_path = self.loadout.save()?.to_path_buf();
        // The file of the dump picked for this save (the first that
        // reads when none is).
        let file = self
            .config
            .data_relative_string(&save_path)
            .and_then(|rel| self.config.save_file_per_save.get(&rel).copied())
            .map(usize::from);
        Some(PreviewKey {
            game,
            save_path,
            file,
            mods: self.loadout.mods().to_vec(),
        })
    }

    /// No save open, and no preview of one on its way.
    pub(super) fn drop_loaded(&mut self) {
        self.loaded = None;
        self.preview_loads.cancel();
    }

    /// Whether a picked, dropped, or changed package asks for an editor
    /// reload through its manifest's `[display] reload_editor` setting.
    fn mods_need_editor_reload(&self) -> bool {
        if self.loaded_mods.as_slice() == self.loadout.mods() {
            return false;
        }
        let old: std::collections::HashSet<_> = self.loaded_mods.iter().cloned().collect();
        let new: std::collections::HashSet<_> = self.loadout.mods().iter().cloned().collect();
        old.symmetric_difference(&new).any(|(name, version)| {
            crate::library::mods::find(name, version).is_some_and(|p| p.manifest.reloads_editor())
        })
    }

    /// Recompute `self.loaded` from the loadout's game + save. Cheap when
    /// nothing's changed or the last pick's ROM assets serve this one; a
    /// fresh parse (BPS + asset parsing + icon decode) runs off the window
    /// thread, the task returned brings it back, and the editor on screen
    /// stays until it lands (Ready and the game's start wait for it).
    pub(super) fn refresh_loaded(&mut self, reload: Reload) -> iced::Task<Message> {
        if !self.main_ready() {
            return iced::Task::none();
        }
        // A region or mod can change the ROM data while the same save is
        // open. Rebuild the assets and carry over the live editor session.
        let keep_session = reload == Reload::IfChanged
            && self.loaded.as_ref().is_some_and(|previous| {
                self.loadout.keeps_editor_session(previous.game, &previous.save_path)
                    && (self.loadout.game() != Some(previous.game) || self.mods_need_editor_reload())
            });
        let after = AfterLoad {
            keep_session,
            keep_view: reload == Reload::KeepView,
        };
        let task = self.refresh_loaded_inner(reload, after);
        if self.loaded_mods.as_slice() != self.loadout.mods() {
            self.loaded_mods = self.loadout.mods().to_vec();
        }
        task
    }

    /// Cancel's revert: the loaded save's scanned copy (the file on disk,
    /// its dump picked as [`Self::refresh_loaded_inner`] picks it) put
    /// back in place of the edited one, keeping the ROM's art. False when
    /// there's nothing to put back that way, and the caller rebuilds.
    pub(super) fn revert_loaded_save(&mut self) -> bool {
        let Some(loaded) = self.loaded.as_mut() else {
            return false;
        };
        let mut save = {
            let saves = self.scanners.saves.read();
            match saves
                .get(&loaded.game)
                .and_then(|v| v.iter().find(|s| s.path == loaded.save_path))
            {
                Some(scanned) => scanned.save.clone_box(),
                None => return false,
            }
        };
        let picked = self
            .config
            .data_relative_string(&loaded.save_path)
            .and_then(|rel| self.config.save_file_per_save.get(&rel).copied())
            .map(usize::from);
        if let Some(file) = picked {
            save.select_file(file);
        }
        let wanted = picked.unwrap_or(save.selected_file());
        if !save.files().get(wanted).copied().unwrap_or(false) {
            return false;
        }
        loaded.editor.revert_save(loaded, save)
    }

    fn refresh_loaded_inner(&mut self, reload: Reload, after: AfterLoad) -> iced::Task<Message> {
        let Some(key) = self.preview_key() else {
            self.drop_loaded();
            return iced::Task::none();
        };

        if reload == Reload::IfChanged {
            // A build already on its way for this pick lands as it is:
            // the same save under another Mod keeps the assets it was last
            // rebuilt for, as an open one does, unless the Mod asks for
            // an editor reload (then it's built again for the new stack).
            let reload_mods = self.mods_need_editor_reload();
            if self.preview_loads.pending_key().is_some_and(|pending| {
                *pending == key || (!after.keep_session && !reload_mods && pending.same_save(&key))
            }) {
                return iced::Task::none();
            }
            // Reuse existing if all inputs still match.
            if !after.keep_session
                && self
                    .loaded
                    .as_ref()
                    .is_some_and(|l| l.game == key.game && l.save_path == key.save_path)
            {
                self.preview_loads.cancel();
                return iced::Task::none();
            }
        }

        if !self.scanners.roms.read().contains_key(&key.game) {
            self.drop_loaded();
            return iced::Task::none();
        }
        let mut save = {
            let saves = self.scanners.saves.read();
            match saves.get(&key.game).and_then(|v| v.iter().find(|s| s.path == key.save_path)) {
                Some(scanned) => scanned.save.clone_box(),
                None => {
                    // Save was deleted out from under us (e.g. user deleted
                    // it on disk and a rescan noticed). Drop the stale
                    // selection so the picker stops showing a missing entry.
                    drop(saves);
                    self.drop_loaded();
                    self.loadout.clear_save();
                    return iced::Task::none();
                }
            }
        };

        // An empty DATA file has nothing to show or play: no LoadedSave,
        // and the Play tab says the file is empty.
        if let Some(file) = key.file {
            save.select_file(file);
        }
        let wanted = key.file.unwrap_or(save.selected_file());
        if !save.files().get(wanted).copied().unwrap_or(false) {
            self.drop_loaded();
            return iced::Task::none();
        }
        log::info!(
            "loading selection: {:?} {}",
            key.game.family_and_variant(),
            key.save_path.display(),
        );
        self.build_preview(key, save, after)
    }

    /// Show `save` (the pick `key`'s, its DATA file picked) in a new
    /// editor. A disk load starts with the game's default editor state.
    /// The last pick's assets make it at once; anything else is built
    /// off the window thread, and a build already on its way is dropped.
    fn build_preview(
        &mut self,
        key: PreviewKey,
        save: sango_gamesupport::BoxedSave,
        after: AfterLoad,
    ) -> iced::Task<Message> {
        let resolver = self.scanners.resolver(crate::library::storage());
        let started = std::time::Instant::now();
        let cached = resolver.preview_cached(key.game, key.save_path.clone(), save, &key.mods);
        crate::ui::widgets::switch_trace::note(
            if cached.is_ok() { "preview from the last build's assets" } else { "preview cache miss" },
            started.elapsed(),
        );
        let save = match cached {
            Ok(prepared) => {
                self.preview_loads.cancel();
                self.show_preview(Ok(prepared), after);
                return self.warm_region_counterpart();
            }
            Err(save) => save,
        };
        let token = self.preview_loads.start(key.clone(), after);
        let scanners = self.scanners.clone();
        iced::Task::perform(
            tokio::task::spawn_blocking(move || {
                let started = std::time::Instant::now();
                let built = scanners
                    .resolver(crate::library::storage())
                    .preview(key.game, key.save_path, save, &key.mods)
                    .map_err(|e| e.to_string());
                if sango_ui::widgets::switch_trace_on() {
                    log::info!(
                        "switch trace: the preview build (off the window thread) took {:.1} ms",
                        started.elapsed().as_secs_f64() * 1000.0
                    );
                }
                built
            }),
            move |built| {
                let built = built.unwrap_or_else(|e| Err(format!("the build stopped: {e}")));
                Message::SavePreviewBuilt(token, BuiltPreview::new(built))
            },
        )
    }

    /// Build ahead, off the window thread, what showing the open save in
    /// its other SF3 region takes (that version's assets with the stack
    /// picked for it, and the editor's pictures of them): switching
    /// regions then finds them kept and shows the save as fast as a save
    /// switch, with no build to wait for and no asset or picture load
    /// holding the window. It starts once the save's entrance is over,
    /// so its work on every core doesn't share the CPU with it. Not while
    /// a match or replay runs.
    fn warm_region_counterpart(&mut self) -> iced::Task<Message> {
        /// After the entrance (160 ms) and its last frames.
        const AFTER_ENTRANCE: std::time::Duration = std::time::Duration::from_millis(400);
        if self.session.is_active() || self.region_warm.is_some() || self.loaded.is_none() {
            return iced::Task::none();
        }
        let Some((game, mods)) = self.loadout.region_counterpart(&self.scanners, &self.config) else {
            return iced::Task::none();
        };
        let Some(path) = self.loadout.save().map(std::path::Path::to_path_buf) else {
            return iced::Task::none();
        };
        let save = {
            let saves = self.scanners.saves.read();
            saves
                .get(&game)
                .and_then(|v| v.iter().find(|s| s.path == path))
                .map(|s| s.save.clone_box())
        };
        let Some(save) = save else {
            return iced::Task::none();
        };
        self.region_warm = Some((game, mods.clone()));
        let scanners = self.scanners.clone();
        iced::Task::perform(
            async move {
                tokio::time::sleep(AFTER_ENTRANCE).await;
                tokio::task::spawn_blocking(move || {
                    let started = std::time::Instant::now();
                    match scanners.resolver(crate::library::storage()).preview(game, path, save, &mods) {
                        Ok(prepared) => {
                            selection::editor(game).load_ahead(prepared);
                            log::info!(
                                "save preview: made {:?}'s ahead in {:.0?}",
                                game.family_and_variant(),
                                started.elapsed()
                            );
                        }
                        Err(e) => log::warn!("save preview: making {:?}'s ahead: {e}", game.family_and_variant()),
                    }
                })
                .await
            },
            |_| Message::RegionAssetsWarmed,
        )
    }

    /// Put a built preview on screen in place of the editor there,
    /// carrying over what `after` asks for from it.
    fn show_preview(&mut self, built: Result<sango_gamesupport::PreparedSave, String>, after: AfterLoad) {
        if std::mem::take(&mut self.family_enter_waits_on_preview) {
            self.play.animate_family_switch(iced::time::Instant::now());
        }
        let previous = self.loaded.take();
        let started = std::time::Instant::now();
        self.loaded = built
            .inspect_err(|e| log::warn!("save preview failed: {e}"))
            .ok()
            .map(selection::load);
        crate::ui::widgets::switch_trace::note("editor load", started.elapsed());
        let (Some(previous), Some(loaded)) = (previous, self.loaded.as_mut()) else {
            return;
        };
        if sango_ui::widgets::switch_trace_on() {
            log::info!(
                "save preview shown: {}",
                if after.keep_session { "same save, other version (session kept)" } else { "new editor" }
            );
        }
        if after.keep_session {
            loaded.editor.adopt_session(previous, loaded);
            loaded.editor.restart_view_entrance(loaded.state.as_mut());
        } else if after.keep_view && previous.game == loaded.game && previous.save_path == loaded.save_path {
            loaded
                .editor
                .carry_view_position(previous.state.as_ref(), loaded.state.as_mut());
        }
    }

    /// The editor wrote `sram` to `path`. A build on its way for that
    /// save read the file before the write, so it starts again from
    /// what was written, unless it carries the editor's session (whose
    /// save is the one written).
    pub(super) fn rebuild_preview_after_write(&mut self, path: &std::path::Path, sram: &[u8]) -> iced::Task<Message> {
        let Some((key, after)) = self
            .preview_loads
            .pending()
            .filter(|(key, after)| key.save_path == path && !after.keep_session)
            .map(|(key, after)| (key.clone(), after))
        else {
            return iced::Task::none();
        };
        match key.game.parse_save(sram) {
            Ok(mut save) => {
                if let Some(file) = key.file {
                    save.select_file(file);
                }
                self.build_preview(key, save, after)
            }
            Err(e) => {
                log::warn!("save preview: the written save doesn't read back: {e}");
                iced::Task::none()
            }
        }
    }

    /// A preview built off the window thread landed: shown if it's the
    /// one waited on and its save is still the pick, dropped otherwise.
    pub(super) fn finish_save_preview(&mut self, token: PreviewToken, built: BuiltPreview) -> iced::Task<Message> {
        let current = if self.main_ready() { self.preview_key() } else { None };
        match self.preview_loads.finish(&token, current.as_ref()) {
            Landed::Show(after) => {
                if let Some(built) = built.take() {
                    self.show_preview(built, after);
                }
                self.warm_region_counterpart()
            }
            // The pick changed with no rebuild asked for: the editor on
            // screen isn't left standing in for it.
            Landed::Moved => {
                self.family_enter_waits_on_preview = false;
                log::info!("save preview: dropped, the pick changed while it was built");
                self.refresh_loaded(Reload::IfChanged)
            }
            Landed::Stale => {
                log::debug!("save preview: dropped a build for an earlier pick");
                iced::Task::none()
            }
        }
    }

    pub(super) fn finish_rescan(&mut self, followup: RescanFollowup, succeeded: bool) -> iced::Task<Message> {
        self.rescans_in_flight = self.rescans_in_flight.saturating_sub(1);
        // A package just downloaded has its README now.
        self.patches.refresh_readme();
        match followup {
            RescanFollowup::Boot | RescanFollowup::DataFolder | RescanFollowup::Welcome => {
                self.library_scan = if succeeded { LibraryScan::Complete } else { LibraryScan::Failed };
                if followup == RescanFollowup::Boot && succeeded {
                    log::info!(
                        "initial scan: {} rom(s), {} save game(s), {} package(s)",
                        self.scanners.roms.read().len(),
                        self.scanners.saves.read().values().map(|v| v.len()).sum::<usize>(),
                        crate::library::mods::all().len(),
                    );
                }
            }
            RescanFollowup::BootReplays => self.replays_scanned = true,
            _ => {}
        }
        if !self.main_ready() {
            if !self.sf3_roms_ready() {
                self.stop_pending_rom_activity();
            }
            if followup == RescanFollowup::BootReplays && succeeded {
                self.replay_stats_after_setup = true;
            }
            return iced::Task::none();
        }
        if !succeeded {
            return iced::Task::none();
        }
        let task = match followup {
            RescanFollowup::Boot | RescanFollowup::Welcome | RescanFollowup::DataFolder => self.resume_after_setup(),
            RescanFollowup::BootReplays => {
                log::info!("initial scan: {} replay(s)", self.scanners.replays.read().len());
                self.refresh_replay_stats().map(Message::Replays)
            }
            RescanFollowup::Refresh => self.refresh_loaded(Reload::IfChanged),
            RescanFollowup::RetryPendingWatch => {
                let refresh = self.refresh_loaded(Reload::IfChanged);
                let watch = match self.replay_controller.take_pending() {
                    Some(path) => self.watch_replay(path),
                    None => iced::Task::none(),
                };
                iced::Task::batch([refresh, watch])
            }
            RescanFollowup::RefreshAndReplayStats => {
                let refresh = self.refresh_loaded(Reload::IfChanged);
                iced::Task::batch([refresh, self.refresh_replay_stats().map(Message::Replays)])
            }
            RescanFollowup::RefreshAndPickFirstSave => {
                // Land on the next save of the same version; the
                // version picker keeps its version even with none left.
                self.loadout.pick_first_save(&self.scanners, &self.config);
                self.refresh_loaded(Reload::IfChanged)
            }
            // A reload of the same save keeps the view where it was, so
            // the page doesn't re-lay out a moment after it shows.
            RescanFollowup::ForceRebuildLoaded => self.refresh_loaded(Reload::KeepView),
        };
        task
    }

    pub(super) fn resume_after_setup(&mut self) -> iced::Task<Message> {
        if !self.main_ready() {
            return iced::Task::none();
        }
        if self.loaded.is_none() && !self.preview_loads.is_pending() {
            self.restore_selection();
        }
        let refresh = self.refresh_loaded(Reload::IfChanged);
        let link = self.startup_watch_link.take();
        let watch = link.map_or_else(iced::Task::none, |code| self.start_watch(code, String::new()));
        // The replays' numbers, when their index came in during setup.
        let stats = if std::mem::take(&mut self.replay_stats_after_setup) {
            log::info!("initial scan: {} replay(s)", self.scanners.replays.read().len());
            self.refresh_replay_stats().map(Message::Replays)
        } else {
            iced::Task::none()
        };
        // A play link waits for a save still being built (see
        // `App::update`).
        iced::Task::batch([refresh, watch, stats, self.start_pending_play_link()])
    }

    /// A message the setup gate holds back (see `allowed_in_setup`). A
    /// sango:// link that a second Sango hands over meanwhile (one
    /// clicked while this one starts, or while the first launch screen
    /// is up) is kept, as a link given at launch is, and opened by
    /// [`Self::resume_after_setup`]. The last one clicked wins.
    pub(super) fn hold_for_setup(&mut self, message: Message) -> iced::Task<Message> {
        match message {
            Message::OpenSpectateLink(code) => {
                log::info!("spectate link: kept until the main screen is up");
                self.spectate.open_link(&code);
                self.tab = Tab::Spectate;
                self.startup_watch_link = Some(code);
                self.pending_play_link = false;
            }
            Message::OpenPlayLink(code) => {
                log::info!("play link: kept until the main screen is up");
                self.tab = Tab::Play;
                self.play.adopt_link_code(code);
                self.pending_play_link = true;
                self.startup_watch_link = None;
            }
            _ => {}
        }
        iced::Task::none()
    }

    fn stop_pending_rom_activity(&mut self) {
        if self.pending_watch.take().is_some() {
            self.spectate.watch_failed(crate::i18n::t!(&self.config.language, "welcome-sf3-retail-required"));
        }
        if self.lobby_on_screen() {
            self.netplay.disconnect();
        }
    }
}
