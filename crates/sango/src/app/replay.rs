//! Replay playback, queueing, statistics, and video export.

use super::desktop::{copy_html_to_clipboard, copy_image_to_clipboard, open_path, reveal_path};
use super::{App, Message, RomAction};
use crate::library::{download, replays};
use crate::{session, tabs};

/// What [`App::replay_stats_takeover`] settled for a playback session:
/// whether its prefetcher owes anyone an analysis, what it can be told
/// up front about where the rounds are, and the task wiring its progress
/// back into the replays tab.
struct ReplayStatsDuty {
    job: Option<session::PrefetchStatsFeed>,
    round_boundaries: Vec<u32>,
    task: iced::Task<Message>,
}

impl App {
    /// Start playback of a replay, downloading a Mod or Patch it was
    /// recorded with from the mod list if it isn't here.
    ///
    /// A replay is the most likely reason to need a package you never
    /// had, including a version that was superseded long ago.
    pub(super) fn watch_replay(&mut self, p: std::path::PathBuf) -> iced::Task<Message> {
        self.verify_roms_then(RomAction::WatchReplay(p))
    }

    pub(super) fn open_verified_replay(&mut self, p: std::path::PathBuf) -> iced::Task<Message> {
        if let Some(key) = self.replay_missing_package(&p) {
            log::info!("replay {} needs {} {}, fetching", p.display(), key.0, key.1);
            self.replay_controller.defer(p, key.clone());
            return self.install_package(key);
        }

        let duty = self.replay_stats_takeover(&p);
        match session::build_playback(
            &self.scanners,
            &self.config,
            &self.audio_binder,
            &p,
            duty.job,
            duty.round_boundaries,
        ) {
            Ok(launch) => {
                self.session.install(launch, &self.audio_binder, &self.config);
                // A replay shown as a match plays at a match's pace.
                if let Some(factor) = self.replay_controller.take_speed().filter(|_| self.session.match_look.is_none()) {
                    if let Some(s) = self.session.active() {
                        s.set_speed(factor);
                    }
                }
            }
            // The dropped job closes its stream, whose completion
            // message clears the tab's pending marker — a later
            // focus retries the analysis.
            Err(e) => log::warn!("failed to play replay {}: {e}", p.display()),
        }
        duty.task
    }

    /// The first Mod or Patch a replay needs that isn't here, when the
    /// mod list on the web to download it from. `None` when playback can
    /// go ahead, or when there's nowhere to get it, which fails at
    /// playback as before.
    fn replay_missing_package(&self, path: &std::path::Path) -> Option<download::VersionKey> {
        if crate::library::mods::remotes(&self.config).is_empty() {
            return None;
        }
        // The replay scanner already parsed every metadata header, so
        // this costs a lookup rather than a decode.
        let replays = self.scanners.replays.read();
        let scanned = replays.iter().find(|r| r.path == path)?;
        let missing = [scanned.metadata.side(0), scanned.metadata.side(1)]
            .into_iter()
            .flatten()
            .filter_map(|s| s.game_info.as_ref())
            .flat_map(|info| info.mods.iter())
            .find_map(|m| {
                let version = semver::Version::parse(&m.version).ok()?;
                crate::library::mods::find(&m.name, &version)
                    .is_none()
                    .then(|| (m.name.clone(), version))
            });
        missing
    }

    pub(super) fn update_replays(&mut self, msg: tabs::replays::Message) -> iced::Task<Message> {
        // An analysis that ran to completion on its own — whether from
        // the tab's worker or a playback session's prefetcher — reports
        // in as this message; drop its cancel handles.
        let finished = match &msg {
            tabs::replays::Message::HpStatsLoaded(p, _) => Some(p.clone()),
            _ => None,
        };
        let effect = self.replays.update(msg, &self.config);
        if let Some(p) = finished {
            self.replay_controller.finished(&p);
        }
        // Pure state mutations live in the tab module; only side
        // effects (clipboard, OS open, session host handoff,
        // file dialog, export task spawn) come back here as an
        // Effect for the App to interpret.
        let Some(effect) = effect else {
            return iced::Task::none();
        };
        use tabs::replays::Effect as E;
        match effect {
            E::OpenPath(p) => open_path(p),
            E::PersistExportRendering(r) => {
                self.config.replay_export_rendering = r;
                self.persist_config();
                iced::Task::none()
            }
            E::PersistExportCustomSpeedup(on) => {
                self.config.replay_export_custom_speedup = on;
                self.persist_config();
                iced::Task::none()
            }
            E::PersistExportAll(s) => {
                let c = &mut self.config;
                c.replay_export_rendering = s.rendering;
                c.replay_export_layout = s.layout;
                c.replay_export_scale = s.scale;
                c.replay_export_encoding = s.encoding;
                c.replay_export_inputs = s.input_display;
                c.replay_export_input_players = s.input_players;
                c.replay_export_custom_speedup = s.custom_screen_speedup;
                c.replay_export_no_battle_music = s.no_battle_music;
                c.replay_export_advanced = s.advanced;
                c.replay_export_pov = s.pov;
                c.replay_export_skip_custom = s.skip_custom;
                c.replay_export_pads = s.pads;
                c.replay_export_pov_place = s.pov_place;
                c.replay_export_audio = s.audio;
                self.persist_config();
                iced::Task::none()
            }
            E::PersistExportAdvanced(on) => {
                self.config.replay_export_advanced = on;
                self.persist_config();
                iced::Task::none()
            }
            E::PersistExportNoBattleMusic(on) => {
                self.config.replay_export_no_battle_music = on;
                self.persist_config();
                iced::Task::none()
            }
            E::PersistExportFit(layout, pads, pov) => {
                self.config.replay_export_layout = layout;
                self.config.replay_export_pads = pads;
                self.config.replay_export_pov_place = pov;
                self.persist_config();
                iced::Task::none()
            }
            E::PersistExportSkipCustom(skip) => {
                self.config.replay_export_skip_custom = skip;
                self.persist_config();
                iced::Task::none()
            }
            E::PersistExportOverlay(pads, pov) => {
                self.config.replay_export_pads = pads;
                self.config.replay_export_pov_place = pov;
                self.persist_config();
                iced::Task::none()
            }
            E::PersistExportPov(on) => {
                self.config.replay_export_pov = on;
                self.persist_config();
                iced::Task::none()
            }
            E::PersistExportAudio(audio) => {
                self.config.replay_export_audio = audio;
                self.persist_config();
                iced::Task::none()
            }
            E::PersistExportInputs(on, players) => {
                self.config.replay_export_inputs = on;
                self.config.replay_export_input_players = players;
                self.persist_config();
                iced::Task::none()
            }
            E::PersistExportScale(scale) => {
                self.config.replay_export_scale = scale;
                self.persist_config();
                iced::Task::none()
            }
            E::PersistExportEncoding(encoding) => {
                self.config.replay_export_encoding = encoding;
                self.persist_config();
                iced::Task::none()
            }
            E::PersistExportLayout(l) => {
                self.config.replay_export_layout = l;
                self.persist_config();
                iced::Task::none()
            }
            E::RevealPath(p) => reveal_path(p),
            E::Watch(p) => self.watch_replay(p),
            E::CancelDownload(key) => self.cancel_download(key),
            // The dropped job closes its stream, whose completion
            // message clears the tab's pending marker — a later
            // focus retries the analysis.
            E::CopyText(s) => iced::clipboard::write(s),
            E::CopyHtml { text, html } => {
                copy_html_to_clipboard(text, html);
                iced::Task::none()
            }
            E::CopyImage(img) => {
                copy_image_to_clipboard(img);
                iced::Task::none()
            }
            // The Export page's Render button is already off during netplay; this is
            // for a click that lands as the lobby opens.
            E::OpenExportSaveDialog { .. } if self.export_blocked() => iced::Task::none(),
            E::OpenExportSaveDialog {
                replay: replay_path,
                settings,
            } => {
                let replay_for_msg = replay_path.clone();
                self.export_save_dialog(replay_path, settings.scale == 0, "", move |output| {
                    tabs::replays::Message::Export(tabs::replays::ExportMessage::Start {
                        replay: replay_for_msg.clone(),
                        output,
                        settings,
                    })
                })
            }
            E::StartExport {
                replay,
                output,
                settings,
                rounds,
                round_marks,
                has_setup,
                clip,
                swap_sides,
                canceller,
            } => self
                .spawn_replay_render(
                    replay,
                    output,
                    settings,
                    rounds,
                    round_marks,
                    has_setup,
                    clip,
                    swap_sides,
                    canceller,
                )
                .map(Message::Replays),
            E::LoadPreview { replay, builds } => {
                let scanners = self.scanners.clone();
                let config = self.config.clone();
                let path = replay.clone();
                iced::Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || load_replay_preview(&scanners, &config, &path, builds))
                            .await
                            .ok()
                    },
                    move |preview| {
                        Message::Replays(tabs::replays::Message::PreviewLoaded(
                            replay,
                            std::sync::Arc::new(std::sync::Mutex::new(preview)),
                        ))
                    },
                )
            }
            E::AnalyzeReplay(path) => {
                // Full re-simulation of the replay — seconds of CPU on a
                // blocking worker, with per-tick progress streamed back for
                // the detail pane's bar. The final message clears the tab's
                // pending marker either way; failure (missing ROM/package,
                // undecodable) just means no chart, retried on re-focus.
                // `replay_stats_takeover` can cancel the whole job mid-pass
                // when a playback session's prefetcher takes the work over.
                let scanners = self.scanners.clone();
                let cache_path = self.config.cache_path();
                let replays_path = self.config.replays_path();
                let (progress_tx, progress_rx) =
                    futures::channel::mpsc::unbounded::<sango_match::analysis::MatchStats>();
                let done: std::sync::Arc<std::sync::Mutex<Option<sango_match::analysis::MatchStats>>> =
                    std::sync::Arc::new(std::sync::Mutex::new(None));
                let done_worker = done.clone();
                let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                let cancel_worker = cancel.clone();
                let p = path.clone();
                tokio::task::spawn_blocking(move || {
                    // Live preview cadence: each report clones the folded
                    // rounds and folds the round in progress, and each one
                    // becomes a chart rebuild on the UI thread — so pace it
                    // to the display, not to the simulation. ~30/s keeps
                    // the growth reading as continuous motion (at 100ms
                    // the sim advances a visible chunk between frames).
                    const PREVIEW_EVERY: std::time::Duration = std::time::Duration::from_millis(33);
                    let mut last_preview = std::time::Instant::now();
                    let result = replays::compute_and_cache_match_stats(
                        scanners,
                        cache_path,
                        replays_path,
                        p.clone(),
                        &mut |_d, _t, builder| {
                            let now = std::time::Instant::now();
                            if now.duration_since(last_preview) < PREVIEW_EVERY {
                                return;
                            }
                            last_preview = now;
                            let _ = progress_tx.unbounded_send(builder.snapshot());
                        },
                        &cancel_worker,
                    )
                    .map_err(|e| {
                        if cancel_worker.load(std::sync::atomic::Ordering::Relaxed) {
                            log::debug!("replay analysis cancelled for {}", p.display());
                        } else {
                            log::warn!("replay analysis failed for {}: {e}", p.display());
                        }
                    })
                    .ok();
                    // Park the result before the sender (captured by the
                    // closure above) drops and closes the channel — the
                    // chained completion message below reads it on close.
                    *done_worker.lock().unwrap() = result;
                });
                use futures::StreamExt;
                let progress_path = path.clone();
                let loaded_path = path.clone();
                let stream = progress_rx
                    .map(move |partial| tabs::replays::Message::HpStatsPartial(progress_path.clone(), partial))
                    .chain(futures::stream::once(async move {
                        tabs::replays::Message::HpStatsLoaded(loaded_path, done.lock().unwrap().take())
                    }));
                let (task, handle) = iced::Task::stream(stream).map(Message::Replays).abortable();
                self.replay_controller.track(path, cancel, handle);
                task
            }
            E::SaveEditorTask(t) => t.map(Message::Replays),
        }
    }

    /// Open the native Save-File dialog for a replay's rendered
    /// video and dispatch `make_msg(picked_path)` into the replays-tab
    /// message stream — or NoOp on dismissal, keeping any open form
    /// untouched since no job ever started. `raw_output` selects the
    /// default extension and filter, by asking the exporter which
    /// container that setting writes rather than restating the mapping.
    /// `stem_suffix` is appended to the replay's file stem (the clip
    /// flow names its file apart so it doesn't collide with a
    /// whole-replay export's default).
    fn export_save_dialog(
        &self,
        replay_path: std::path::PathBuf,
        raw_output: bool,
        stem_suffix: &str,
        make_msg: impl Fn(std::path::PathBuf) -> tabs::replays::Message + Send + Sync + 'static,
    ) -> iced::Task<Message> {
        let container = crate::replay_render::container(raw_output);
        let ext = container.extension();
        let filter_name = match container {
            encoder_facade::Container::Mp4 => "MP4",
            encoder_facade::Container::Matroska => "Matroska",
        };
        let stem = replay_path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "replay".to_string());
        let default_name = format!("{stem}{stem_suffix}.{ext}");
        let initial_dir = replay_path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| self.config.replays_path());
        iced::Task::perform(
            async move {
                rfd::AsyncFileDialog::new()
                    .set_directory(&initial_dir)
                    .set_file_name(&default_name)
                    .add_filter(filter_name, &[ext])
                    .save_file()
                    .await
                    .map(|h| h.path().to_path_buf())
            },
            move |maybe_path| match maybe_path {
                Some(output) => make_msg(output),
                None => tabs::replays::Message::NoOp,
            },
        )
        .map(Message::Replays)
    }

    /// Prepare a render of `replay_path` and stream its progress back into
    /// the replays tab. The user-picked output path, form snapshot, and
    /// the job's canceller come from the tab module's `StartExport`
    /// effect; a request that can't start reports as a finished job.
    #[allow(clippy::too_many_arguments)]
    fn spawn_replay_render(
        &mut self,
        replay_path: std::path::PathBuf,
        output_path: std::path::PathBuf,
        user_settings: tabs::replays::ExportSettings,
        rounds_mask: Vec<bool>,
        // Where the whole-replay render cuts its chapters, from this
        // replay's finished telemetry analysis. Empty when there isn't
        // one yet, and the render is a single chapter.
        round_marks: Vec<u32>,
        // The recording opens on a setup section (bn6 random battle),
        // so the first chapter is it — titled as such — and the round
        // numbering starts at the second.
        has_setup: bool,
        clip: Option<crate::replay_render::Clip>,
        // Render the opposite seat's perspective: the viewer's swap
        // toggle when the clip export started, or the Export page's
        // Perspective pick for a whole-replay export.
        swap_sides: bool,
        canceller: crate::replay_render::Canceller,
    ) -> iced::Task<tabs::replays::Message> {
        use tabs::replays::{ExportError, ExportMessage, Message as M};
        let failed = |replay: std::path::PathBuf, error| {
            iced::Task::done(M::Export(ExportMessage::Finished {
                replay,
                result: Err(error),
            }))
        };

        // The file dialog was open while netplay started.
        if self.export_blocked() {
            return failed(replay_path, ExportError::Netplay);
        }

        // Decode just enough of the replay to get both sides' game
        // registrations + raw ROM bytes. Failures show up as a
        // finished job with an error — same as runtime errors.
        // The nicknames come along for the input display's captions.
        let prep = (|| -> anyhow::Result<(session::replay::EngineReplay, [String; 2])> {
            let (replay, resolved) = self.scanners.open_replay(crate::library::storage(), &replay_path)?;
            let nick = |side: Option<&sango_replay::metadata::Side>| side.map(|s| s.nickname.clone()).unwrap_or_default();
            let nicknames = [nick(replay.local_side()), nick(replay.remote_side())];
            Ok((
                session::replay::EngineReplay::new(resolved.games, resolved.roms, &replay)?,
                nicknames,
            ))
        })();
        let (engine, nicknames) = match prep {
            Ok(p) => p,
            Err(e) => return failed(replay_path, ExportError::Prepare(std::sync::Arc::new(e))),
        };

        if clip.is_none() && !rounds_mask.iter().any(|b| *b) {
            return failed(replay_path, ExportError::NoRoundsSelected);
        }

        // Chapter titles for the output container, one per section in
        // mask order — resolved here because the export thread has no
        // access to the locale bundle. A recording that opens on a
        // setup section titles its first chapter as that, and the
        // round numbering starts after it.
        let title_count = clip
            .as_ref()
            .map(|c| c.round_marks.len() + 1)
            .unwrap_or(rounds_mask.len());
        let round_titles: Vec<String> = (0..title_count)
            .map(|i| {
                if has_setup && i == 0 {
                    crate::t!(&self.config.language, "replays-export-setup")
                } else {
                    let number = (i + 1 - has_setup as usize) as i64;
                    crate::t!(&self.config.language, "session-results-round", number = number)
                }
            })
            .collect();

        // The same boot the player uses, through the local seat's own
        // engine door.
        let total_ticks = engine.total_ticks();
        // A whole-replay export is the degenerate clip covering the full
        // stream, cut at the analysis's round marks; the player's clip
        // brings the live session's boundaries and a mask selecting
        // every round — its gate is the span.
        let (clip, rounds_mask) = match clip {
            Some(c) => {
                let all_rounds = vec![true; c.round_marks.len() + 1];
                (c, all_rounds)
            }
            None => (
                crate::replay_render::Clip {
                    start: 0,
                    end: total_ticks,
                    snapshot: None,
                    round_marks,
                },
                rounds_mask,
            ),
        };
        // The export's own screen arrangement, for a two-screen console;
        // anything else keeps the renderer's plain frame.
        let two_screens = {
            let layout = engine.backend.screen_layout(sango_match::SessionMode::PvP {
                match_type: engine.config.match_type,
            });
            layout.screens.len() == 2 && layout.composite_size() == (512, 192)
        };
        // Raw output fitted to the screens keeps them at the internal
        // resolution they were drawn at, as before there was a layout.
        // "Skip Custom Screen": where the Custom Screens stood open, from
        // the replay's match analysis (none without one).
        // Without one the option can't be kept, so the render doesn't
        // start rather than quietly leave them in.
        let cuts = if user_settings.skip_custom.on {
            match replays::load_match_stats(&self.config.cache_path(), &self.config.replays_path(), &replay_path) {
                Some(stats) => {
                    let starts: Vec<u32> = stats.rounds.iter().map(|r| r.start).collect();
                    user_settings
                        .skip_custom
                        .cuts(&stats.custom, &starts)
                        .into_iter()
                        .map(|(open, from, to)| sango_replay_renderer::Cut { open, from, to })
                        .collect()
                }
                None => return failed(replay_path, ExportError::NoAnalysis),
            }
        } else {
            Vec::new()
        };
        let canvas =
            two_screens.then(|| tabs::replays::export_canvas(&user_settings.layout, user_settings.fit_scale()));
        // The input display: the exported players' pads, shown player
        // first, in the bottom-left of their share of the video.
        let overlay: Option<Box<dyn crate::replay_render::Overlay>> =
            match &canvas {
                Some(c) if user_settings.input_display || user_settings.pov => {
                    let local = engine.config.local_player;
                    let first = if swap_sides { 1 - local } else { local };
                    // As big as the player draws them in a window of the
                    // video's height (1080 = 1×), at the UI scale.
                    let scale = (c.height as f32 / 1080.0).max(0.5) * self.config.ui_scale;
                    let chip = crate::replay_inputs::Overlay::chip_size(scale);
                    let spots = tabs::replays::export_input_spots(
                        &user_settings.layout,
                        c.width,
                        c.height,
                        chip,
                        scale,
                        user_settings.pad_places(),
                    );
                    // No pads with the input display off (the POV
                    // indicator alone).
                    let players = user_settings.input_players.map(|p| p && user_settings.input_display);
                    let seats = spots
                        .into_iter()
                        .zip([first, 1 - first])
                        .enumerate()
                        .filter(|(_, (_, seat))| players[*seat])
                        .map(|(slot, ((at, pad_scale), seat))| crate::replay_inputs::Seat {
                            slot,
                            scale: scale * pad_scale,
                            inputs: engine
                                .config
                                .inputs
                                .snapshot()
                                .iter()
                                .map(|row| ((row[seat].keys & sango_session::keys::MASK) as u16, row[seat].touch))
                                .collect(),
                            // The nicknames are local first.
                            nickname: nicknames[if seat == local { 0 } else { 1 }].clone(),
                            at,
                        })
                        .collect();
                    let layout = engine.backend.screen_layout(sango_match::SessionMode::PvP {
                        match_type: engine.config.match_type,
                    });
                    let colors = crate::replay_inputs::Colors::of(&self.theme(self.main_window));
                    // The POV indicator, as the viewer's card names the
                    // players: the shown one's screens are the first.
                    let pov = user_settings.pov.then(|| {
                        let lang = &self.config.language;
                        let name = |seat: usize| {
                            let nickname = &nicknames[if seat == local { 0 } else { 1 }];
                            if nickname.is_empty() {
                                crate::t!(lang, "playback-input-display-player", number = (seat + 1) as i64)
                            } else {
                                nickname.clone()
                            }
                        };
                        let (main, other) = (name(first), name(1 - first));
                        let card = crate::replay_inputs::PovCard::new(lang, user_settings.layout.opponent, &main, &other);
                        let (at, k) = tabs::replays::export_pov_spot(
                            c.width,
                            c.height,
                            card.size(),
                            scale,
                            user_settings.pov_place(),
                        );
                        (at, crate::replay_inputs::rasterize_pov(&card, colors, k))
                    });
                    Some(Box::new(crate::replay_inputs::Overlay {
                        seats,
                        colors,
                        touch_screen: layout.touch,
                        cache: Default::default(),
                        pov,
                    }))
                }
                _ => None,
            };
        // Separate sound tracks are named after the players, by player
        // number; one without a nickname goes by "Player N".
        let seat_names: [String; 2] = {
            let local = engine.config.local_player;
            std::array::from_fn(|seat| {
                let nickname = &nicknames[if seat == local { 0 } else { 1 }];
                if nickname.is_empty() {
                    crate::t!(
                        &self.config.language,
                        "playback-input-display-player",
                        number = (seat + 1) as i64
                    )
                } else {
                    nickname.clone()
                }
            })
        };
        let mut engine = engine;
        // The video's own choice, over the app's "Mute battle music".
        engine.config.battle_music_off = Some(user_settings.no_battle_music);
        let job = crate::replay_render::Job {
            engine,
            rounds_mask,
            round_titles,
            clip,
            // scale == 0 is the slider's raw-output stop (RGB24 + PCM,
            // no upscale); 1..=10 is a lossy render at that
            // nearest-neighbor upscale. The exporter picks the codecs and
            // container to match.
            scale: (user_settings.scale != 0).then_some(user_settings.scale as usize),
            encoding: user_settings.encoding,
            twosided: user_settings.layout.opponent != crate::config::OpponentView::Off,
            audio: user_settings.audio,
            seat_names,
            swap_sides,
            renderer: user_settings.rendering.display_renderer(),
            canvas,
            overlay,
            custom_screen_speedup: user_settings.custom_screen_speedup,
            keep_pitch: self.config.keep_audio_pitch,
            cuts,
            ok_hold: (user_settings.skip_custom.on && user_settings.skip_custom.wait_ok)
                .then_some(crate::config::SkipCustomScreen::OK_SOUND_TICKS),
        };
        iced::Task::stream(crate::replay_render::spawn(job, output_path, canceller)).map(move |event| {
            let replay = replay_path.clone();
            M::Export(match event {
                crate::replay_render::Event::Started { software_fallback, tps } => ExportMessage::Started {
                    replay,
                    software_fallback,
                    tps,
                },
                crate::replay_render::Event::Progress { completed, total } => ExportMessage::Progress {
                    replay,
                    completed,
                    total,
                },
                crate::replay_render::Event::Finalizing => ExportMessage::Finalizing(replay),
                crate::replay_render::Event::Finished(result) => ExportMessage::Finished {
                    replay,
                    result: result.map_err(|e| ExportError::Render(std::sync::Arc::new(e))),
                },
            })
        })
    }

    /// Hand a played-out replay session over to the next queued replay.
    ///
    /// Called on every frame message, so it is mostly a pair of atomic loads.
    /// It fires only on the transition into end-of-stream while playback was
    /// actually running: `replay_was_playing` is what separates "ran out" from
    /// "the user dragged the playhead to the last tick", since scrubbing
    /// pauses before it seeks. With nothing queued, or with autoplay turned
    /// off, the finished replay just stays parked on its final frame.
    pub(super) fn advance_replay_queue(&mut self) -> iced::Task<Message> {
        // A replay shown as a match ends there, as a match does.
        let s = self
            .session
            .active_as::<session::replay::ReplaySession>()
            .filter(|_| self.session.match_look.is_none());
        let Some(s) = s else {
            self.replay_controller.reset_playback();
            return iced::Task::none();
        };
        let ran_out = self.replay_controller.observe(
            !s.is_paused(),
            s.pending_seek_target().is_some(),
            s.current_tick(),
            s.total_ticks(),
        );
        if !ran_out || !self.config.replay_autoplay_queue || self.replays.queue.is_empty() {
            return iced::Task::none();
        }
        self.watch_next_replay()
    }

    /// Manual skip and automatic queue advancement share the same handoff.
    pub(super) fn watch_next_replay(&mut self) -> iced::Task<Message> {
        if self.replays.queue.is_empty() {
            return iced::Task::none();
        }
        let next = self.replays.queue.remove(0);
        let speed = self
            .session
            .active_as::<session::replay::ReplaySession>()
            .map(|s| s.speed());
        self.replay_controller.handoff(speed);
        self.session.close_session();
        self.watch_replay(next)
    }

    /// Stats duty for a playback session about to start on `path`. With
    /// no readable stats sidecar, the session's prefetcher — which runs
    /// the very simulation the analysis needs anyway — takes the
    /// analysis over: any in-flight tab worker for this replay is
    /// cancelled (its simulation stops, its progress stream aborts
    /// mid-air so the tab's pending marker survives the handover), and
    /// the returned job + progress-stream task plug the prefetcher into
    /// the tab's usual `HpStatsPartial`/`HpStatsLoaded` pipeline. With a
    /// sidecar on disk there is nothing to compute — just the round
    /// boundaries out of it, so the scrub bar has its marks from the
    /// first frame rather than waiting out a pass to rediscover them.
    fn replay_stats_takeover(&mut self, path: &std::path::Path) -> ReplayStatsDuty {
        if let Some(stats) = replays::load_match_stats(&self.config.cache_path(), &self.config.replays_path(), path) {
            return ReplayStatsDuty {
                job: None,
                round_boundaries: stats.round_marks(),
                task: iced::Task::none(),
            };
        }
        self.replay_controller.takeover(path);
        // Marked pending so a tab focus during playback doesn't spawn a
        // duplicate worker; the prefetch stream's completion clears it.
        self.replays.hp_pending.insert(path.to_path_buf());

        let (partial_tx, partial_rx) = futures::channel::mpsc::unbounded::<sango_match::analysis::MatchStats>();
        let done: std::sync::Arc<std::sync::Mutex<Option<sango_match::analysis::MatchStats>>> = Default::default();
        let job = session::PrefetchStatsFeed {
            partial_tx,
            done: done.clone(),
        };
        use futures::StreamExt;
        let progress_path = path.to_path_buf();
        let path = path.to_path_buf();
        let stats_file = replays::stats_path(&self.config.cache_path(), &self.config.replays_path(), path.as_path());
        let stream = partial_rx
            .map(move |partial| tabs::replays::Message::HpStatsPartial(progress_path.clone(), partial))
            .chain(futures::stream::once(async move {
                let stats = done.lock().unwrap().take();
                if let Some(stats) = &stats {
                    if let Err(e) = replays::write_match_stats(&stats_file, stats) {
                        log::warn!("stats cache write failed: {e}");
                    }
                }
                tabs::replays::Message::HpStatsLoaded(path, stats)
            }));
        ReplayStatsDuty {
            job: Some(job),
            // Nothing analyzed yet, so nothing to hand the scrub bar;
            // the prefetcher publishes each boundary as it reaches it.
            round_boundaries: vec![],
            task: iced::Task::stream(stream).map(Message::Replays),
        }
    }

    /// Drops cached replay stats for paths that no longer exist in
    /// the latest scan, then kicks the worker for any newly-scanned
    /// paths that don't have stats yet. Returns tab-scoped Task —
    /// caller wraps with `.map(Message::Replays)` if at App level.
    pub(super) fn refresh_replay_stats(&mut self) -> iced::Task<tabs::replays::Message> {
        let live: std::collections::HashSet<std::path::PathBuf> =
            self.scanners.replays.read().iter().map(|r| r.path.clone()).collect();
        self.replays.stats.retain(|p, _| live.contains(p));
        self.replays.hp_charts.retain(|p, _| live.contains(p));
        // An Export page whose replay left the folder closes, so the
        // file coming back later doesn't reopen it unasked.
        if self.replays.export_page.as_ref().is_some_and(|p| !live.contains(p)) {
            self.replays.export_page = None;
        }
        self.kick_replay_stats_loader()
    }

    /// Spawn a streaming task that decodes each not-yet-cached
    /// replay on a blocking worker, one at a time, posting each
    /// result back as a `StatsLoaded` message. Tick counts kept from
    /// an earlier launch are taken instead of decoding (see
    /// [`replays::TickCache`]). Returns Task::none when there's no
    /// work to do.
    fn kick_replay_stats_loader(&self) -> iced::Task<tabs::replays::Message> {
        let todo: Vec<replays::ScannedReplay> = self
            .scanners
            .replays
            .read()
            .iter()
            .filter(|r| !self.replays.stats.contains_key(&r.path))
            .cloned()
            .collect();
        if todo.is_empty() {
            return iced::Task::none();
        }
        use futures::StreamExt;
        // The round count isn't in the recording — only a telemetry
        // analysis knows it — so it comes from this replay's cached one
        // where there is one, and the caption goes without until then.
        let cache_path = self.config.cache_path();
        let replays_path = self.config.replays_path();
        let ticks = self.replays.tick_cache.clone();
        let (finish_ticks, scanner) = (ticks.clone(), self.scanners.replays.clone());
        let stream = futures::stream::iter(todo)
            .then(move |replay| {
                let (cache_path, replays_path, ticks) = (cache_path.clone(), replays_path.clone(), ticks.clone());
                async move {
                    let path = replay.path.clone();
                    let stats = tokio::task::spawn_blocking(move || {
                        let storage = crate::library::storage();
                        let mut stats = ticks.stats(storage, &cache_path, &replays_path, &replay).ok()?;
                        stats.round_count = replays::load_match_stats(&cache_path, &replays_path, &replay.path)
                            .map(|s| s.rounds.len() as u32);
                        Some(stats)
                    })
                    .await
                    .ok()
                    .flatten();
                    stats.map(|s| tabs::replays::Message::StatsLoaded(path, s))
                }
            })
            // Then the counts not yet written out go to disk, less the
            // replays gone from the folder by now.
            .chain(futures::stream::once(async move {
                let _ = tokio::task::spawn_blocking(move || {
                    let live: Vec<std::path::PathBuf> = scanner.read().iter().map(|r| r.path.clone()).collect();
                    let live = live.iter().map(|p| p.as_path());
                    if let Err(e) = finish_ticks.finish(crate::library::storage(), live) {
                        log::warn!("replay tick cache write failed: {e}");
                    }
                })
                .await;
                None
            }))
            .filter_map(|message| async move { message });
        iced::Task::stream(stream)
    }

    /// Netplay holds a new render back: connecting, the lobby, or a
    /// match running (see [`tabs::replays::netplay_blocks_export`]).
    fn export_blocked(&self) -> bool {
        tabs::replays::netplay_blocks_export(
            &self.netplay.phase,
            self.session.active_as::<session::pvp::PvpSession>().is_some(),
        )
    }

    /// Ask where to write a clip the playing session captured, then start
    /// its export. Export jobs are owned by the Replays tab.
    pub(super) fn export_replay_clip(
        &mut self,
        path: std::path::PathBuf,
        clip: crate::replay_render::Clip,
        swap_sides: bool,
    ) -> iced::Task<Message> {
        // Said through the clip strip's failed-job line, which is where
        // the player is looking.
        if self.export_blocked() {
            return iced::Task::done(Message::Replays(tabs::replays::Message::Export(
                tabs::replays::ExportMessage::Finished {
                    replay: path,
                    result: Err(tabs::replays::ExportError::Netplay),
                },
            )));
        }
        // The form as it is now, for both the dialog's file type and the
        // render, so a change made while the dialog is open can't give
        // the file the wrong extension.
        let settings = self.replays.export_settings;
        let replay_for_msg = path.clone();
        // Named by the span it covers, so each clip of a replay suggests
        // a name of its own ("match 1m02-1m40.mp4").
        let span = tabs::replays::clip_span_label(clip.start, clip.end);
        self.export_save_dialog(path, settings.scale == 0, &format!(" {span}"), move |output| {
            tabs::replays::Message::Export(tabs::replays::ExportMessage::StartClip {
                replay: replay_for_msg.clone(),
                output,
                settings,
                clip: clip.clone(),
                swap_sides,
            })
        })
    }
}

/// Read what selecting the replay at `path` needs: its stats sidecar and,
/// when `builds`, each participant's save-view build — the library's
/// best-effort preview of that seat, which renders even when the seat's
/// Mod and Patches can't be applied.
fn load_replay_preview(
    scanners: &crate::library::Catalog,
    config: &crate::config::Config,
    path: &std::path::Path,
    builds: bool,
) -> tabs::replays::ReplayPreview {
    let builds = builds.then(|| {
        let f = std::fs::File::open(path)?;
        let replay = sango_replay::Replay::decode(f)?;
        let resolver = scanners.resolver(crate::library::storage());
        let seat = |player: u8, side: &str| {
            resolver
                .preview_replay_seat(&replay, player)
                .inspect_err(|e| log::warn!("{side} replay build preview failed: {e}"))
                .ok()
                .map(crate::selection::load)
        };
        Ok(tabs::replays::ReplayBuilds {
            local: seat(replay.local_player_index, "local"),
            opponent: seat(1 - replay.local_player_index, "opponent"),
            total_ticks: replay.inputs.len() as u32,
        })
    });
    tabs::replays::ReplayPreview {
        builds,
        stats: replays::load_match_stats(&config.cache_path(), &config.replays_path(), path),
    }
}
