//! Play tab actions and selection persistence.

use super::desktop::{copy_html_to_clipboard, copy_image_to_clipboard, open_path, reveal_path};
use super::{App, Message, RescanFollowup, RomAction};
use crate::library::save;
use crate::tabs::play::loadout_strip;
use crate::{netplay, session, tabs};

impl App {
    /// A clicked `sango://play/<link code>` link fills in the Play tab and
    /// searches immediately. During a match, a watch, or an active search,
    /// it only fills in the code.
    pub(super) fn open_play_link(&mut self, code: String) -> iced::Task<Message> {
        self.tab = super::Tab::Play;
        self.play.adopt_link_code(code);
        let searching = !matches!(self.netplay.phase, netplay::Phase::Idle | netplay::Phase::Failed { .. });
        if self.session.is_active() || self.pending_watch.is_some() || searching {
            log::info!("play link: filled in only (a match, watch or search is going)");
            return iced::Task::none();
        }
        self.pending_play_link = true;
        self.start_pending_play_link()
    }

    /// Search with a play link's code (already in the Play tab's field)
    /// once the library is scanned, if Search could be pressed: nothing
    /// keeps the save from a match.
    /// Otherwise it stays filled in for the user.
    pub(super) fn start_pending_play_link(&mut self) -> iced::Task<Message> {
        if !self.pending_play_link || !self.main_ready() {
            // Until the library is in again, the link waits for that.
            self.play_link_waits_on_preview = false;
            return iced::Task::none();
        }
        // A save still being built is searched with once it's in.
        self.play_link_waits_on_preview = self.preview_loads.is_pending();
        if self.play_link_waits_on_preview {
            return iced::Task::none();
        }
        self.pending_play_link = false;
        let lang = self.config.language.clone();
        let blocking = self.loaded.as_ref().map(|l| l.editor.blocking_errors(&lang, l)).unwrap_or_default();
        if !blocking.is_empty() {
            log::info!("play link: filled in only (the save can't play)");
            return iced::Task::none();
        }
        log::info!("play link: searching");
        self.verify_roms_then(RomAction::Dispatch(Box::new(Message::Play(tabs::play::Message::SearchPressed))))
    }

    /// Apply a loadout-strip message to the shared
    /// App-level selection and run the selection-change
    /// follow-ups. The caller batches a lobby settings-resend after
    /// this, so a mid-lobby save or Mod and Patches switch reaches the peer.
    /// Build the picked Mod and Patches' card pictures for the save rows
    /// when they aren't built for the stack picked (a new pick, rescan
    /// or package change), off the UI thread; the rows show the clean
    /// cart's meanwhile, and [`Message::SavePicturesBuilt`] draws them.
    /// One build per stack at a time ([`App::save_pictures_building`]).
    pub(super) fn sync_save_pictures(&mut self) -> iced::Task<Message> {
        use crate::library::rom;
        let game = self.loadout.game();
        let mods = self.loadout.mods();
        let Some(game) = game.filter(|_| rom::save_picker_source(&self.scanners.roms, game, mods).is_none()) else {
            return iced::Task::none();
        };
        if self.save_pictures_building.as_ref().is_some_and(|(g, m)| *g == game && m == mods) {
            return iced::Task::none();
        }
        // The editor's preview being built for this stack brings the
        // pictures with it: they're made from its assets once it lands.
        if self
            .preview_loads
            .pending_key()
            .is_some_and(|key| key.game == game && key.mods == mods)
        {
            return iced::Task::none();
        }
        self.save_pictures_building = Some((game, mods.to_vec()));
        let roms = self.scanners.roms.clone();
        let mods = mods.to_vec();
        iced::Task::perform(
            tokio::task::spawn_blocking({
                let mods = mods.clone();
                move || rom::build_save_picker_cards(&roms, game, &mods)
            }),
            move |built| Message::SavePicturesBuilt { game, mods: mods.clone(), finished: built.is_ok() },
        )
    }

    /// A save-row picture build ended: its claim is let go. One that
    /// didn't finish (it panicked) keeps the clean cart's pictures for
    /// its stack, so it isn't started again on the next message.
    pub(super) fn save_pictures_built(
        &mut self,
        game: crate::library::rom::GameRef,
        mods: Vec<crate::library::mods::ModKey>,
        finished: bool,
    ) -> iced::Task<Message> {
        if !finished {
            log::warn!("save row pictures: the build stopped; showing the clean cart's");
            crate::library::rom::skip_save_picker_cards(&self.scanners.roms, game, &mods);
        }
        if self.save_pictures_building.as_ref().is_some_and(|(g, m)| *g == game && *m == mods) {
            self.save_pictures_building = None;
        }
        iced::Task::none()
    }

    pub(super) fn update_loadout(&mut self, msg: loadout_strip::Message) -> iced::Task<Message> {
        // A new Mods & Patches stack is taken only if it builds: clashes
        // and a missing source ROM are found by building it. The build
        // runs off the window thread (it takes over 100 ms for a big
        // patch, and the window froze meanwhile), unless this stack
        // already passed for these ROMs and packages.
        if let loadout_strip::Message::ModsChanged(stack) | loadout_strip::Message::SangoPatchPicked(stack) = &msg {
            let Some(game) = self.loadout.game() else {
                return iced::Task::none();
            };
            let stack = crate::library::mods::normalize(stack.clone());
            // A newer pick drops the answer of a check still running.
            self.stack_check_seq = self.stack_check_seq.wrapping_add(1);
            if !crate::library::mods::checked(&self.scanners.roms, game, &stack) {
                if let Some(e) = crate::library::mods::problem(game, &stack) {
                    log::info!("refused Mods & Patches {stack:?}: {e}");
                    self.play.set_mods_error(Some(e));
                    return iced::Task::none();
                }
                // The same packages in another order (a row dragged on the
                // Patches screen) are taken at once, so the row doesn't
                // snap back while the build runs, and undone if it fails.
                let reorder = {
                    let (mut next, mut now) = (stack.clone(), self.loadout.mods().to_vec());
                    next.sort();
                    now.sort();
                    next == now
                };
                let revert = reorder.then(|| self.loadout.mods().to_vec());
                let seq = self.stack_check_seq;
                let roms = self.scanners.roms.clone();
                let pick = Box::new(msg.clone());
                let check = iced::Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || crate::library::mods::check(&roms, game, &stack))
                            .await
                            .ok()
                    },
                    move |result| Message::StackChecked {
                        seq,
                        game,
                        pick: pick.clone(),
                        revert: revert.clone(),
                        result: std::sync::Arc::new(std::sync::Mutex::new(result)),
                    },
                );
                if !reorder {
                    return check;
                }
                self.play.set_mods_error(None);
                return iced::Task::batch([self.take_loadout(msg), check]);
            }
        }
        // Any other pick moves on from a refused one.
        self.play.set_mods_error(None);
        self.take_loadout(msg)
    }

    /// A Mods & Patches pick's build check came back (see
    /// [`Self::update_loadout`]): the pick is taken, or refused with why.
    /// Dropped when a newer pick came since, or the game changed.
    pub(super) fn finish_stack_check(
        &mut self,
        seq: u64,
        game: crate::library::rom::GameRef,
        pick: loadout_strip::Message,
        revert: Option<Vec<crate::library::mods::ModKey>>,
        result: Option<Result<(), crate::library::mods::Error>>,
    ) -> iced::Task<Message> {
        if seq != self.stack_check_seq || self.loadout.game() != Some(game) {
            return iced::Task::none();
        }
        let Some(result) = result else {
            log::warn!("the Mods & Patches check stopped");
            return iced::Task::none();
        };
        match (result, revert) {
            // The reorder was taken (and loaded) at once.
            (Ok(()), Some(_)) => {
                crate::library::mods::forget_checked_cart();
                iced::Task::none()
            }
            (Ok(()), None) => {
                self.play.set_mods_error(None);
                self.take_loadout(pick)
            }
            (Err(e), revert) => {
                let stack = match &pick {
                    loadout_strip::Message::ModsChanged(s) | loadout_strip::Message::SangoPatchPicked(s) => {
                        crate::library::mods::normalize(s.clone())
                    }
                    _ => Vec::new(),
                };
                log::info!("refused Mods & Patches {stack:?}: {e}");
                self.play.set_mods_error(Some(e));
                // A reorder taken at once goes back, if it's still the one.
                match revert {
                    Some(before) if self.loadout.mods() == stack.as_slice() => {
                        self.take_loadout(loadout_strip::Message::SangoPatchPicked(before))
                    }
                    _ => iced::Task::none(),
                }
            }
        }
    }

    /// [`Self::update_loadout`] once a Mods & Patches pick is known to
    /// build.
    fn take_loadout(&mut self, msg: loadout_strip::Message) -> iced::Task<Message> {
        // Download controls act on the fetch, not the selection, so they
        // carry their own key and skip the selection-changed follow-ups.
        let download_key = match &msg {
            loadout_strip::Message::RetryDownload(key) => Some(key.clone()),
            _ => None,
        };
        let picked_mods = matches!(
            msg,
            loadout_strip::Message::ModsChanged(_) | loadout_strip::Message::SangoPatchPicked(_)
        );
        let before = self.loadout.mods().to_vec();
        let Some(effect) = loadout_strip::update(&mut self.loadout, msg, &self.scanners, &self.config) else {
            return iced::Task::none();
        };
        if picked_mods {
            self.offer_package_notes(&before);
        }
        match effect {
            loadout_strip::Effect::RetryDownload => {
                let Some(key) = download_key else {
                    return iced::Task::none();
                };
                return self.install_package(key);
            }
            loadout_strip::Effect::TogglePatchesScreen => {
                self.play.toggle_patches_screen();
                return iced::Task::none();
            }
            loadout_strip::Effect::DataFileSelected(file) => {
                let Some(rel) = self.loadout.save().and_then(|p| self.config.data_relative_string(p)) else {
                    return iced::Task::none();
                };
                self.config.save_file_per_save.insert(rel, file);
                self.persist_config();
                // Same game and save, so the open one would be kept.
                self.refresh_loaded(super::library::Reload::Fresh)
            }
            loadout_strip::Effect::SelectionChanged => {
                let refresh = self.refresh_loaded(super::library::Reload::IfChanged);
                self.persist_selection();
                // Game might have just changed — if so, the lobby
                // picker should show this game's default match
                // type (Triple where supported) instead of the
                // last game's pick.
                self.apply_default_match_type();
                refresh
            }
        }
    }

    pub(super) fn update_play(&mut self, msg: tabs::play::Message) -> iced::Task<Message> {
        let Some(effect) = self
            .play
            .update(msg, &self.scanners, &self.config, self.loaded.as_mut(), &self.loadout)
        else {
            return iced::Task::none();
        };
        use tabs::play::Effect as E;
        match effect {
            E::SetFrameDelay(d) => {
                // Lobby slider. Persisted to config; it's this side's local
                // frame delay (snapshotted into the match at start, not
                // negotiated with the peer), so there's no live match to push it
                // to here.
                self.config.frame_delay = d;
                self.persist_config();
                iced::Task::none()
            }
            E::Connect(ident) => {
                // Search is greyed out without both versions of the
                // selected game's region; nothing else may start one.
                if self.loadout.game().is_some_and(|game| self.scanners.region_partner_missing(game).is_some()) {
                    return iced::Task::none();
                }
                let task = match ident {
                    netplay::LinkIdent::Matchmaking(link_code) => netplay::connect(
                        &mut self.netplay,
                        netplay::MatchmakingParams {
                            link_code,
                            endpoint: self.config.matchmaking_endpoint.clone(),
                            use_relay: self.config.relay_mode.use_relay(),
                        },
                    ),
                    netplay::LinkIdent::Direct(role) => netplay::connect_direct(&mut self.netplay, role),
                };
                // Connect wipes lobby state — re-apply the
                // default-MT policy now so the picker shows the
                // right value from the moment the waiting screen
                // appears, instead of flickering to Triple later
                // when the first Lobby-phase resend runs.
                self.apply_default_match_type();
                // Seed the blind-setup checkbox from the user's last
                // choice (cancel_and_renew reset it to false). Only
                // here, not in the per-resend default pass, so a
                // mid-lobby toggle still sticks.
                self.netplay.lobby.blind_setup = self.config.last_blind_setup;
                self.netplay.lobby.spectators = self.spectators_from_config();
                task
            }
            E::Disconnect => {
                self.netplay.disconnect();
                iced::Task::none()
            }
            E::SetMatchType(mt) => {
                // Stamping the family keeps the default policy from
                // clobbering a pick made before it ever ran (see
                // `netplay::State::pick_match_type`).
                let family = self.loadout.game().map(|g| g.family_and_variant().0);
                self.netplay.pick_match_type(family, mt);
                if let Some(family) = family {
                    // And remember it for the next time this family
                    // comes up, here or in a future launch.
                    self.config.last_match_type_per_family.insert(family.to_string(), mt);
                    self.persist_config();
                }
                self.resend_settings_if_lobby()
            }
            E::SetBlindSetup(v) => {
                self.netplay.set_blind_setup(v);
                // Remember the choice so the next lobby (this session or
                // a future launch) defaults to it.
                self.config.last_blind_setup = v;
                self.persist_config();
                self.resend_settings_if_lobby()
            }
            E::SetDontAllowSpectators(v) => {
                self.config.spectate_dont_allow = v;
                self.persist_config();
                self.netplay.lobby.spectators = self.spectators_from_config();
                self.resend_settings_if_lobby()
            }
            E::Unready => {
                self.netplay.uncommit();
                iced::Task::none()
            }
            E::ReadyWithSave => {
                // The editor's copy, so a staged edit is what gets
                // committed rather than the file it was staged against.
                // View-time gating disables Ready with no save selected
                // or the pick's still being built, so these arms are
                // defense in depth: the editor on screen is then an
                // earlier pick's.
                let Some(loaded) = self.loaded.as_ref().filter(|_| !self.preview_loads.is_pending()) else {
                    return iced::Task::none();
                };
                let save_sram = loaded.snapshot_sram();
                match self.netplay.commit(save_sram) {
                    Some(netplay::Event::MatchReady) => self.start_pvp_handoff(),
                    None => iced::Task::none(),
                }
            }
            E::OpenPath(p) => open_path(p),
            E::RevealPath(p) => reveal_path(p),
            E::CopyText(s) => iced::clipboard::write(s),
            E::ToggleDebugTab => {
                self.config.show_debug_tab = !self.config.show_debug_tab;
                sango_ui::widgets::set_debug_mode(self.config.show_debug_tab);
                self.persist_config();
                if !self.config.show_debug_tab && self.tab == super::Tab::Debug {
                    self.tab = super::Tab::Play;
                }
                iced::Task::none()
            }
            E::CopyHtml { text, html } => {
                copy_html_to_clipboard(text, html);
                iced::Task::none()
            }
            E::CopyImage(img) => {
                copy_image_to_clipboard(img);
                iced::Task::none()
            }
            E::StartSinglePlayer => self.verify_roms_then(RomAction::SinglePlayer),
            E::StartTraining => self.verify_roms_then(RomAction::Training),
            E::SaveDuplicate { new_stem } => {
                if let Some(src) = self.loadout.save().map(std::path::Path::to_path_buf) {
                    match save::duplicate(crate::library::storage(), &src, &new_stem) {
                        Ok(dst) => {
                            log::info!("duplicated save: {} → {}", src.display(), dst.display());
                            self.loadout.follow_save_file(dst);
                            self.persist_selection();
                            return self.rescan_off_thread(RescanFollowup::Refresh);
                        }
                        Err(e) => log::error!("duplicate save: {e}"),
                    }
                }
                iced::Task::none()
            }
            E::SaveRename { new_stem } => {
                if let Some(src) = self.loadout.save().map(std::path::Path::to_path_buf) {
                    match save::rename(crate::library::storage(), &src, &new_stem) {
                        Ok(dst) => {
                            log::info!("renamed save: {} → {}", src.display(), dst.display());
                            self.loadout.follow_save_file(dst);
                            self.persist_selection();
                            return self.rescan_off_thread(RescanFollowup::Refresh);
                        }
                        Err(e) => log::error!("rename save: {e}"),
                    }
                }
                iced::Task::none()
            }
            E::SaveDelete => {
                if let Some(src) = self.loadout.save().map(std::path::Path::to_path_buf) {
                    if let Err(e) = save::delete(crate::library::storage(), &src) {
                        log::error!("delete save: {e}");
                    } else {
                        log::info!("deleted save: {}", src.display());
                    }
                    // Clear the selection now so the picker shows
                    // "no save" while the rescan is in flight;
                    // PickFirstSave restores the first remaining
                    // entry once the scan finishes.
                    self.loadout.clear_save();
                    self.persist_selection();
                    return self.rescan_off_thread(RescanFollowup::RefreshAndPickFirstSave);
                }
                iced::Task::none()
            }
            E::SaveDeleteFile(file) => {
                let Some(src) = self.loadout.save().map(std::path::Path::to_path_buf) else {
                    return iced::Task::none();
                };
                if let Err(e) = self.erase_save_file(&src, file as usize) {
                    log::error!("erase file {file} of {}: {e}", src.display());
                    return iced::Task::none();
                }
                // The erased file stays picked, so the Play tab shows it
                // empty rather than jumping to the other one.
                if let Some(rel) = self.config.data_relative_string(&src) {
                    self.config.save_file_per_save.insert(rel, file);
                    self.persist_config();
                }
                self.drop_loaded();
                self.rescan_off_thread(RescanFollowup::Refresh)
            }
            E::SaveCopyFile { file, dst, dst_file } => {
                let Some(src) = self.loadout.save().map(std::path::Path::to_path_buf) else {
                    return iced::Task::none();
                };
                if let Err(e) = self.copy_save_file(&src, file as usize, &dst, dst_file as usize) {
                    log::error!("copy file {file} of {} to file {dst_file} of {}: {e}", src.display(), dst.display());
                    return iced::Task::none();
                }
                if dst == src {
                    self.drop_loaded();
                }
                self.rescan_off_thread(RescanFollowup::Refresh)
            }
            E::SaveConvert => {
                match self.convert_save() {
                    Ok((game, dst)) => {
                        log::info!("converted save to {:?}: {}", game.family_and_variant(), dst.display());
                        self.loadout.adopt_created_save(game, dst);
                        self.persist_selection();
                        return self.rescan_off_thread(RescanFollowup::Refresh);
                    }
                    Err(e) => log::error!("convert save: {e}"),
                }
                iced::Task::none()
            }
            E::SaveNew { name, template, game } => {
                // The new save is created for `game` (the variant the
                // user picked), which may differ from the currently
                // selected one — so adopt it as the loadout's game too,
                // keeping game/save consistent for `refresh_loaded`.
                let template = save::template(game, &template);
                if let Some(template) = template {
                    match save::create(
                        crate::library::storage(),
                        &self.config.saves_path(),
                        &name,
                        template.as_ref(),
                    ) {
                        Ok(dst) => {
                            log::info!(
                                "created new save for {:?}: {}",
                                game.family_and_variant(),
                                dst.display()
                            );
                            self.loadout.adopt_created_save(game, dst);
                            self.persist_selection();
                            return self.rescan_off_thread(RescanFollowup::Refresh);
                        }
                        Err(e) => log::error!("create save: {e}"),
                    }
                }
                iced::Task::none()
            }
            E::SaveEditCommit { sram } => {
                // The edit session already staged everything into the
                // in-memory save, recomputed the checksum, and serialized
                // it — all that's left app-side is the disk write.
                // `Some(sram)` once written; the SRAM is reused below to
                // refresh a live netplay commitment.
                // What the file held, to log what the write changed: an
                // edit that never reaches the bytes shows as "no change".
                let before = self
                    .loaded
                    .as_ref()
                    .and_then(|l| crate::library::storage().read(&l.save_path).ok());
                let mut rebuild = iced::Task::none();
                let saved_sram = match self.loaded.as_ref().map(|l| l.save_path.to_path_buf()) {
                    Some(path) if !path.as_os_str().is_empty() => match crate::library::storage().write(&path, &sram) {
                        Ok(()) => {
                            log_save_write(&path, before.as_deref(), &sram);
                            rebuild = self.rebuild_preview_after_write(&path, &sram);
                            Some(sram)
                        }
                        Err(e) => {
                            log::error!("save edited save: {e}");
                            None
                        }
                    },
                    _ => None,
                };
                let Some(sram) = saved_sram else {
                    return iced::Task::none();
                };
                // If we're in a lobby and already committed (Ready), the saved
                // edits changed the save our commitment was made over — re-commit
                // so the opponent gets the new commitment (and chunks) instead of
                // a hash of our pre-edit save.
                let recommit =
                    if matches!(self.netplay.phase, netplay::Phase::Lobby { .. }) && self.netplay.local_ready() {
                        match self.netplay.commit(sram) {
                            Some(netplay::Event::MatchReady) => self.start_pvp_handoff(),
                            None => iced::Task::none(),
                        }
                    } else {
                        iced::Task::none()
                    };
                // Reconcile the scanner cache with the new on-disk bytes (the
                // in-memory loaded is already current, so refresh_loaded will
                // early-return and keep it).
                let rescan = self.rescan_off_thread(RescanFollowup::Refresh);
                iced::Task::batch([rescan, recommit, rebuild])
            }
            E::SaveEditCancel => {
                // Staged edits live only in the in-memory loaded save;
                // the on-disk file and the scanner cache still hold the
                // original. Put the scanned copy back in place: the ROM's
                // art stays, so Cancel answers as fast as Save.
                if self.revert_loaded_save() {
                    return iced::Task::none();
                }
                // Otherwise rebuild loaded to revert every tab — then put
                // the view back where it was, since a commit leaves it
                // there and a cancel should read the same.
                self.refresh_loaded(super::library::Reload::KeepView)
            }
            E::SaveEditorTask(t) => t.map(Message::Play),
        }
    }

    /// Resolve the saved selection against the scanners, now that the
    /// startup scan has filled them. Only the family half is restorable
    /// without a scan (see [`App::new`]); the game, its save and that
    /// save's patch overlay each have to still exist to come back.
    pub(super) fn launch_verified_solo(&mut self, training: bool) -> iced::Task<Message> {
        // Not with an earlier pick's save while the pick's is built.
        let Some(loaded) = self
            .loaded
            .as_ref()
            .filter(|_| !self.session.is_active() && !self.preview_loads.is_pending())
        else {
            return iced::Task::none();
        };
        let launcher = if training {
            session::spawn_training(
                &self.scanners,
                &self.config,
                &self.audio_binder,
                &self.loadout,
                &loaded.snapshot_sram(),
            )
        } else {
            session::spawn_singleplayer(&self.scanners, &self.config, &self.audio_binder, &self.loadout)
        };
        match launcher {
            Ok(launch) => self.session.install(launch, &self.audio_binder, &self.config),
            Err(e) => log::error!("solo session start failed: {e:#}"),
        }
        iced::Task::none()
    }

    /// Setup ended with no saves at all: put the owner's sample build in
    /// the saves folder and pick it (owner, 2026-12-31), Red Joker's
    /// Virgo Panel Format Bushido, or the clean save of a version without
    /// it. Never over an existing file, and only when setup ends, so a
    /// save deleted later isn't made again. `true` when one was made.
    pub(super) fn make_first_save(&mut self) -> bool {
        if self.scanners.saves.read().values().any(|v| !v.is_empty()) {
            return false;
        }
        self.restore_selection();
        let Some(game) = self.loadout.game() else {
            return false;
        };
        let templates = save::templates(game);
        let (name, template) = match templates.iter().find(|(n, _)| n == FIRST_SAVE_TEMPLATE) {
            Some((name, template)) => (name.clone(), template),
            None => match templates.iter().find(|(n, _)| n.is_empty()).or(templates.first()) {
                Some((raw, template)) => {
                    let lang = &self.config.language;
                    let label = save::template_label(lang, game.family_and_variant().0, raw);
                    (save::suggest_name(&crate::library::game::display_name(lang, game), label.as_deref()), template)
                }
                None => return false,
            },
        };
        let storage = crate::library::storage();
        let dir = self.config.saves_path();
        let name = save::free_name(storage, &dir, &name);
        match save::create(storage, &dir, &name, template.as_ref()) {
            Ok(dst) => {
                log::info!("first save for {:?}: {}", game.family_and_variant(), dst.display());
                self.loadout.adopt_created_save(game, dst);
                self.persist_selection();
                true
            }
            Err(e) => {
                log::error!("first save: {e}");
                false
            }
        }
    }

    pub(super) fn restore_selection(&mut self) {
        self.loadout.restore(&self.config, &self.scanners);
        self.loadout
            .pick_default_family(&self.config.language, &self.scanners, &self.config);
    }

    /// Record the current selection back to config; called after any
    /// selection change so the next launch restores it.
    /// Erase one file of the save at `src` (DATA01 / DATA02), backing
    /// the save up first: the bytes come off disk, not the editor, so
    /// unsaved edits play no part.
    fn erase_save_file(&self, src: &std::path::Path, file: usize) -> anyhow::Result<()> {
        let storage = crate::library::storage();
        let game = self.loadout.game().ok_or_else(|| anyhow::anyhow!("no game"))?;
        let bytes = storage.read(src)?;
        let erased = game
            .parse_save(&bytes)?
            .erase_file(file)
            .ok_or_else(|| anyhow::anyhow!("file {file} can't be erased"))?;
        let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S").to_string();
        let backup = save::backup(storage, &self.config.save_backups_path(), src, &stamp)?;
        log::info!("backed up {} to {}", src.display(), backup.display());
        storage.write(src, &erased)?;
        log::info!("erased file {file} of {}", src.display());
        Ok(())
    }

    /// Copy file `file` of the save at `src` over file `dst_file` of the
    /// save at `dst`, backing `dst` up first. Both come off disk.
    fn copy_save_file(
        &self,
        src: &std::path::Path,
        file: usize,
        dst: &std::path::Path,
        dst_file: usize,
    ) -> anyhow::Result<()> {
        let storage = crate::library::storage();
        let game = self.loadout.game().ok_or_else(|| anyhow::anyhow!("no game"))?;
        let dst_game = self
            .scanners
            .saves
            .read()
            .iter()
            .find(|(_, v)| v.iter().any(|s| s.path == dst))
            .map(|(g, _)| *g)
            .ok_or_else(|| anyhow::anyhow!("{} is not a known save", dst.display()))?;
        let from = game.parse_save(&storage.read(src)?)?;
        let into = dst_game.parse_save(&storage.read(dst)?)?;
        let copied = from
            .copy_file_into(file, into.as_ref(), dst_file)
            .ok_or_else(|| anyhow::anyhow!("file {file} can't be copied there"))?;
        let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S").to_string();
        let backup = save::backup(storage, &self.config.save_backups_path(), dst, &stamp)?;
        log::info!("backed up {} to {}", dst.display(), backup.display());
        storage.write(dst, &copied)?;
        log::info!("copied file {file} of {} to file {dst_file} of {}", src.display(), dst.display());
        Ok(())
    }

    /// Make the selected save the family's other variant's, in place:
    /// the save off disk (not the editor's copy), backed up first. The
    /// save's new game and its path.
    fn convert_save(&self) -> anyhow::Result<(crate::library::rom::GameRef, std::path::PathBuf)> {
        let storage = crate::library::storage();
        let src = self.loadout.save().ok_or_else(|| anyhow::anyhow!("no save"))?;
        let game = self.loadout.game().ok_or_else(|| anyhow::anyhow!("no game"))?;
        let target = crate::library::game::other_variant(game).ok_or_else(|| anyhow::anyhow!("no other variant"))?;
        // A Mod or Patches that let either version's Gigas be used keep
        // the save's own.
        let keep_gigas = crate::library::mods::display(self.loadout.mods()).any_version_cards;
        let converted = game
            .parse_save(&storage.read(src)?)?
            .converted(keep_gigas)
            .ok_or_else(|| anyhow::anyhow!("this save can't be converted"))?;
        target.parse_save(&converted)?;
        let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S").to_string();
        let backup = save::backup(storage, &self.config.save_backups_path(), src, &stamp)?;
        log::info!("backed up {} to {}", src.display(), backup.display());
        storage.write(src, &converted)?;
        Ok((target, src.to_path_buf()))
    }

    pub(super) fn persist_selection(&mut self) {
        self.loadout.persist(&mut self.config);
        self.persist_config();
    }
}

/// Log a save-editor write and what it changed on disk: the byte count
/// and the first changed range, or a warning when the bytes are the
/// file's own (the edits never reached them).
fn log_save_write(path: &std::path::Path, before: Option<&[u8]>, after: &[u8]) {
    let Some(before) = before else {
        log::info!("saved edited save: {} ({} bytes, no earlier file read)", path.display(), after.len());
        return;
    };
    let changed: Vec<usize> = (0..before.len().max(after.len()))
        .filter(|&i| before.get(i) != after.get(i))
        .collect();
    match (changed.first(), changed.last()) {
        (Some(first), Some(last)) => log::info!(
            "saved edited save: {} ({} bytes changed, 0x{first:x}-0x{last:x})",
            path.display(),
            changed.len()
        ),
        _ => log::warn!(
            "saved edited save: {}: no bytes changed, the file is as it was",
            path.display()
        ),
    }
}

/// The sample build a first setup with no saves starts on.
pub(super) const FIRST_SAVE_TEMPLATE: &str = "Virgo Panel Format Bushido [f-00.xyz]";
