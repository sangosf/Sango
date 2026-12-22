//! Prepare sessions from the desktop library and start their workers.

use super::runtime::{run_prefetch_pass, Pacer, PrefetchStatsFeed, RunningSession};
use super::update::pvp::PvpPanes;
use super::{pvp, replay, singleplayer, training};
use crate::library::Catalog;
use crate::platform::audio;
use crate::{config, selection};

/// A fully owned session waiting to be installed. Dropping an unused launch
/// shuts down its workers; audio is connected only by `State::install`.
pub struct Launch {
    pub(super) runtime: RunningSession,
    pub(super) pvp_panes: Option<PvpPanes>,
    pub(super) replay_path: Option<std::path::PathBuf>,
    pub(super) live: Option<super::LiveWatch>,
    /// A replay shown as the match its player played (Debug tab): its
    /// netgraph's made-up network, and the frame delay its match had.
    pub(super) match_look: Option<(super::made_up_net::MadeUpNet, Option<u32>)>,
}

impl Launch {
    fn new(runtime: RunningSession) -> Self {
        Self {
            runtime,
            pvp_panes: None,
            replay_path: None,
            live: None,
            match_look: None,
        }
    }
}

impl std::fmt::Debug for Launch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Launch")
            .field("replay_path", &self.replay_path)
            .finish_non_exhaustive()
    }
}

/// Decode a replay, resolve its exact ROMs and Mod and Patches, and start a
/// playback runtime ready for [`super::State::install`].
pub fn build_playback(
    scanners: &Catalog,
    config: &config::Config,
    audio_binder: &audio::LateBinder,
    path: &std::path::Path,
    // Have the prefetch pass double as the match-stats analysis — see
    // [`PrefetchStatsFeed`] and `App::replay_stats_takeover`.
    stats: Option<PrefetchStatsFeed>,
    // The recording's round boundaries when its analysis is already
    // cached, so the scrub bar draws them from the first frame.
    round_boundaries: Vec<u32>,
) -> anyhow::Result<Launch> {
    let (replay, resolved) = scanners.open_replay(crate::library::storage(), path)?;
    let replay = std::sync::Arc::new(replay);
    // Shown as the match its player played (Debug tab): their console
    // alone, as a match shows it.
    let match_look = config.replay_as_match;
    let recording = replay.clone();
    let (session, workers, audio) = replay::ReplaySession::new(
        resolved.games,
        resolved.roms,
        replay,
        audio_binder.sample_rate(),
        !match_look && config.opponent_view != config::OpponentView::Off,
        stats.is_some(),
        round_boundaries,
    )?;
    session.set_custom_screen_speedup(config.replay_custom_screen_speedup && !match_look);
    let local_player = session.local_player();
    // Three loops, three threads — ours to spawn, and ours to pace: the
    // playhead runs at the transport's speed, while the seek chase and
    // the prefetch pass run flat out.
    let (drive, seek, prefetch) = workers.split();
    let mut runtime = RunningSession::new(session, audio);
    runtime.add_thread(
        std::thread::Builder::new()
            .name("sango-sio-replay-drive".to_owned())
            .spawn(move || {
                let mut pacer = Pacer::new();
                let mut drive = drive;
                loop {
                    if drive.paused() {
                        // Park on the gate rather than spinning through
                        // ticks that do nothing; the cadence restarts on
                        // the wake so paused time accrues no debt.
                        drive.wait_while_paused();
                        pacer.resync();
                        continue;
                    }
                    use sango_session::Drive as _;
                    if !drive.tick() {
                        break;
                    }
                    pacer.wait(drive.fps_target());
                }
                use sango_session::Drive as _;
                drive.finish();
            })?,
    );
    runtime.add_thread(
        std::thread::Builder::new()
            .name("sango-sio-replay-seek".to_owned())
            .spawn(move || {
                // Park until the transport asks for a seek, then walk the
                // whole chase in one go — a thread has nothing better to
                // do, and the pair is better held once than per tick.
                while seek.wait_for_request() {
                    while seek.step(u32::MAX) {}
                }
            })?,
    );
    runtime.add_thread(
        std::thread::Builder::new()
            .name("sango-sio-replay-prefetch".to_owned())
            .spawn(move || run_prefetch_pass(prefetch, stats))?,
    );
    // The match's setup drawers: this side's, then the other's.
    let pvp_panes = match_look.then(|| {
        let resolver = scanners.resolver(crate::library::storage());
        let seat = |player: u8| {
            resolver
                .preview_replay_seat(&recording, player)
                .inspect_err(|e| log::warn!("replay as a match: P{}'s setup didn't load: {e}", player + 1))
                .ok()
                .map(crate::selection::load)
        };
        let name = |player: u8| recording.metadata.side(player).map(|s| s.nickname.clone()).unwrap_or_default();
        let local = local_player as u8;
        let mut panes = PvpPanes::for_viewer(
            seat(local),
            seat(1 - local),
            config.pvp_setup_pane_widths,
            [name(local), name(1 - local)],
        );
        // A match's own drawers, not a viewer's.
        panes.viewer_names = None;
        // And its spectators, as a match no one watches has them: the
        // spectators chip, the corner's spectating buttons.
        panes.spectate = Some(super::update::pvp::SpectateInfo {
            code: sango_net_protocol::derive::spectate_code(&recording.rng_seed),
            password: sango_net_protocol::control::new_spectator_password(&mut rand::thread_rng()).0,
            listed: true,
            status: Some(std::sync::Arc::new(sango_spectate::Status::unwatched())),
            settings: None,
            blind_setup: false,
            remote_hidden: false,
        });
        panes
    });
    // Its netgraph: the other side's real inputs decide the rollbacks,
    // and the match's own netplay log, if it is still here, the rest.
    let match_look = match_look.then(|| {
        let remote = 1 - local_player.min(1);
        let inputs = recording.inputs.iter().map(|row| row[remote]).collect();
        // Where this run writes them (set at startup), and the local time
        // the recording's name starts with.
        let dir = sango_session::diag::netplay_log_dir()
            .map(|(dir, _)| dir.to_owned())
            .unwrap_or_else(|| config.logs_path().join("netplay"));
        let named = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.get(..14))
            .and_then(|n| chrono::NaiveDateTime::parse_from_str(n, "%Y%m%d%H%M%S").ok());
        let log = super::made_up_net::MatchLog::find(
            &dir,
            named,
            recording.metadata.ts,
            local_player as u8,
            recording.inputs.len(),
        );
        match &log {
            Some((path, _)) => log::info!("replay as a match: netgraph from {}", path.display()),
            None => log::info!("replay as a match: no netplay log of this match, a LAN's netgraph"),
        }
        let net = super::made_up_net::MadeUpNet::new(inputs, log.map(|(_, log)| log));
        let frame_delay = net.log_frame_delay(0);
        (net, frame_delay)
    });
    Ok(Launch {
        replay_path: Some(path.to_owned()),
        pvp_panes,
        match_look,
        ..Launch::new(runtime)
    })
}

/// Spectate a live match: the replay player over a recording that keeps
/// growing. `header` is the match's start data (the recording's
/// header), `inputs` its ticks so far, which the watch keeps extending;
/// the watch itself rides along with the session and ends with it.
pub fn build_live_playback(
    scanners: &Catalog,
    config: &config::Config,
    audio_binder: &audio::LateBinder,
    header: &[u8],
    inputs: std::sync::Arc<sango_match::ReplayInputs>,
    live: super::LiveWatch,
    hiding: std::sync::Arc<sango_match::spectator::Hiding>,
) -> anyhow::Result<Launch> {
    let replay = sango_replay::Replay::decode(header)?;
    let resolved = scanners.resolve_replay(&replay.metadata)?;
    // Spectating needs both versions of the match's region, as searching
    // for a match does (the list greys such matches out; a code skips it).
    if let Some(other) = resolved.games.iter().find_map(|&game| scanners.region_partner_missing(game)) {
        let lang = &config.language;
        anyhow::bail!(crate::i18n::t!(
            lang,
            "spectate-watch-pair-missing",
            game = sango_library::game::display_name(lang, other),
            folder = config.roms_path().display().to_string()
        ));
    }
    // Each player's setup, from the save the match runs (the recording
    // carries both), for the drawers; shown as each player allows.
    let resolver = scanners.resolver(crate::library::storage());
    let seat = |player: u8| {
        resolver
            .preview_replay_seat(&replay, player)
            .inspect_err(|e| log::warn!("spectate: P{}'s setup didn't load: {e}", player + 1))
            .ok()
            .map(crate::selection::load)
    };
    let name = |player: u8| replay.metadata.side(player).map(|s| s.nickname.clone()).unwrap_or_default();
    let panes = PvpPanes::for_viewer(seat(0), seat(1), config.pvp_setup_pane_widths, [name(0), name(1)]);
    // What stands where each player's hidden card name would: their
    // packages' pick, else their version's.
    for (player, game) in resolved.games.iter().enumerate() {
        let mods: Vec<sango_library::mods::ModKey> = replay
            .metadata
            .side(player as u8)
            .and_then(|s| s.game_info.as_ref())
            .map(|gi| gi.mods.iter().filter_map(|m| Some((m.name.clone(), m.version.parse().ok()?))).collect())
            .unwrap_or_default();
        hiding.set_label(player, sango_library::mods::hidden_label(*game, &mods).text());
    }
    let (session, workers, audio) = replay::ReplaySession::new_live(
        resolved.games,
        resolved.roms,
        std::sync::Arc::new(replay),
        inputs,
        audio_binder.sample_rate(),
        config.live_opponent_view != config::OpponentView::Off,
        hiding,
    )?;
    session.set_custom_screen_speedup(false);
    // The playhead, and the seek chase (only a viewer with no snapshot
    // to start from uses it, to come up to the live edge). No keyframe
    // pass: a live match plays forward only.
    let (drive, seek, _prefetch) = workers.split();
    let mut runtime = RunningSession::new(session, audio);
    runtime.add_thread(
        std::thread::Builder::new()
            .name("sango-spectate-drive".to_owned())
            .spawn(move || {
                let mut pacer = Pacer::new();
                let mut drive = drive;
                loop {
                    if drive.paused() {
                        drive.wait_while_paused();
                        pacer.resync();
                        continue;
                    }
                    use sango_session::Drive as _;
                    if !drive.tick() {
                        break;
                    }
                    // After a jump or the unseen catch-up (long ticks):
                    // on from now, not back to back to make the time up.
                    if drive.take_resync() {
                        pacer.resync();
                    }
                    pacer.wait(drive.fps_target());
                }
                use sango_session::Drive as _;
                drive.finish();
            })?,
    );
    runtime.add_thread(
        std::thread::Builder::new()
            .name("sango-spectate-seek".to_owned())
            .spawn(move || {
                while seek.wait_for_request() {
                    // A seek holds the pair while it walks, so playback
                    // stands still meanwhile: a long one is logged.
                    let (from, to, t) = (seek.cursor(), seek.pending_target(), std::time::Instant::now());
                    while seek.step(u32::MAX) {}
                    if t.elapsed() > std::time::Duration::from_millis(300) {
                        log::warn!(
                            "spectate: a seek from {from} to {to:?} took {:.1?} (playback stands still while it walks)",
                            t.elapsed()
                        );
                    }
                }
            })?,
    );

    Ok(Launch {
        live: Some(live),
        pvp_panes: Some(panes),
        ..Launch::new(runtime)
    })
}

/// Build the live PvP session from the netplay handoff data
/// plus the local selection + scanners, along with the [`PvpPanes`]
/// presentation state (both sides' Loadeds + save-view panels) the
/// App installs beside it. Async because PvpSession::new awaits the
/// lobby loop's receiver handoff.
pub async fn spawn_pvp(
    scanners: Catalog,
    config: config::Config,
    audio_binder: audio::LateBinder,
    pre_match: crate::netplay::PreMatchData,
    // This side's spectator password for the match (the lobby's; only its
    // hash went to the peer).
    spectator_password: String,
) -> anyhow::Result<Launch> {
    let prepared = scanners.resolver(crate::library::storage()).prepare_match(
        &pre_match.terms.local_settings,
        &pre_match.terms.remote_settings,
        [&pre_match.terms.local_save_data, &pre_match.terms.remote_save_data],
    )?;
    let local_game = prepared.local.prepared.game;
    let remote_game = prepared.remote.prepared.game;
    let local = pvp::Seat {
        game: local_game,
        rom: prepared.local.rom.clone(),
        sram: prepared.local.match_sram(),
    };
    let remote = pvp::Seat {
        game: remote_game,
        rom: prepared.remote.rom.clone(),
        sram: prepared.remote.match_sram(),
    };
    let opponent_build_warnings =
        selection::editor(remote_game).build_warnings(&prepared.remote.prepared, prepared.remote.validation.as_ref());
    let opponent_loaded = (!pre_match.terms.remote_settings.blind_setup)
        .then(|| selection::editor(remote_game).load(prepared.remote.prepared));
    let local_loaded = selection::editor(local_game).load(prepared.local.prepared);
    // Both sides show the match's spectate code, their own password and
    // the spectator count (both upload the match).
    let mut spectate_info = super::update::pvp::SpectateInfo {
        code: sango_net_protocol::derive::spectate_code(&pre_match.terms.rng_seed),
        password: spectator_password,
        listed: !pre_match.terms.local_settings.spectators.hidden && !pre_match.terms.remote_settings.spectators.hidden,
        status: None,
        settings: None,
        blind_setup: pre_match.terms.local_settings.blind_setup,
        remote_hidden: pre_match.terms.remote_settings.spectators.hidden,
    };
    let spectate = match spectate_config(&config, &pre_match, local_game, [&prepared.local.rom, &prepared.remote.rom]) {
        Some(sc) => {
            let (streamer, status) = sango_spectate::Streamer::new(&tokio::runtime::Handle::current(), sc);
            spectate_info.status = Some(status);
            spectate_info.settings = Some(streamer.settings_sender());
            Some(Box::new(SpectateFeed { streamer, local_player_index: 0 }) as Box<dyn pvp::SpectateSink>)
        }
        None => None,
    };
    let (session, boot, audio) = pvp::PvpSession::new(pvp::PvpSessionArgs {
        local,
        remote,
        pre_match,
        // Presentation delay is purely local — read straight from config
        // (which clamps it on load), not negotiated with the peer.
        frame_delay: config.frame_delay,
        replays: Some(&super::recording::DirReplayStore(config.replays_path())),
        stats_sink: Some(std::sync::Arc::new(super::recording::StatsCache {
            cache_path: config.cache_path(),
            replays_path: config.replays_path(),
        })),
        sample_rate: audio_binder.sample_rate(),
        spectate,
    })
    .await?;
    // The drive thread boots the pair on its first tick — priming is
    // seconds of emulation on a DS-class game, and the session is
    // installed and on screen (saying so) for all of it, rather than
    // the user waiting it out on the lobby.
    let mut runtime = RunningSession::new(session, audio);
    runtime.spawn_driver("sango-sio-drive", boot)?;
    Ok(Launch {
        pvp_panes: Some(PvpPanes::new(
            local_loaded,
            opponent_loaded,
            opponent_build_warnings,
            config.pvp_setup_pane_widths,
            spectate_info,
        )),
        ..Launch::new(runtime)
    })
}

/// What this side sends the spectating server: both players' Sangos
/// upload every match (the server keeps one copy, and either keeps it
/// going for viewers when the other drops). Listed unless either player
/// said "don't allow spectators"; each player's presets and password hash
/// come from their own Settings. `roms` are the ones the match runs
/// (local, remote), each with that player's Mod and Patches.
fn spectate_config(
    config: &config::Config,
    pre_match: &crate::netplay::PreMatchData,
    local_game: &'static sango_gamesupport::Game,
    roms: [&[u8]; 2],
) -> Option<sango_spectate::Config> {
    use sango_net_protocol::control::{PasswordHash, Settings, SpectatorPreset, DS_FIRMWARE_COLOR_COUNT};
    use sango_spectate::proto;
    let terms = &pre_match.terms;
    if config.spectate_endpoint.trim().is_empty() {
        return None;
    }
    let game_info = terms.local_settings.game_info.as_ref()?;
    let preset = |p: SpectatorPreset| match p {
        SpectatorPreset::ShowNothing => proto::Preset::ShowNothing,
        SpectatorPreset::ShowHand => proto::Preset::ShowHand,
        SpectatorPreset::ShowEverything => proto::Preset::ShowEverything,
    } as i32;
    // Local first; the streamer seats players and passwords by the
    // player index the session hands it with the header.
    let player = |s: &Settings, save: &[u8], rom: &[u8]| {
        let own_mods = s.game_info.as_ref().map(mod_entries).unwrap_or_default();
        let gi = s.game_info.as_ref();
        let game = gi.and_then(|gi| sango_library::game::find_by_family_and_variant(&gi.family_and_variant.0, gi.family_and_variant.1));
        proto::Player {
            name: s.nickname.clone(),
            public_preset: preset(s.spectators.public_preset),
            password_preset: preset(s.spectators.password_preset),
            // Revealing their setup to their opponent shows it to
            // spectators too, whatever their own settings (which stay as
            // they are).
            shown: Some(
                s.spectators.public_shown
                    | if s.blind_setup { 0 } else { sango_match::spectator::SETUP },
            ),
            password_shown: Some(
                (s.spectators.password_shown | s.spectators.public_shown)
                    | if s.blind_setup { 0 } else { sango_match::spectator::SETUP },
            ),
            game: gi.map(|gi| gi.family_and_variant.0.clone()).unwrap_or_default(),
            variant: gi.map(|gi| gi.family_and_variant.1 as u32).unwrap_or_default(),
            sim_version: gi.map(|gi| gi.sim_version).or(game.map(|g| g.pvp.sim_version())).unwrap_or_default(),
            patch_name: gi.and_then(|gi| gi.patch.as_ref()).map(|p| p.name.clone()).unwrap_or_default(),
            patch_version: gi
                .and_then(|gi| gi.patch.as_ref())
                .map(|p| p.version.to_string())
                .unwrap_or_default(),
            // The save's own, never the battle's: a Noise Change would
            // tell more than the list should.
            noise_form: gi.and_then(|gi| sango_library::game::spectate_noise_form(&gi.family_and_variant.0, save, rom)),
            mods: own_mods,
            firmware_color: s.firmware_color.filter(|&index| index < DS_FIRMWARE_COLOR_COUNT).map(u32::from),
        }
    };
    let password = |h: &PasswordHash| {
        if h.is_set() {
            proto::PasswordHash {
                salt: h.salt.to_vec(),
                hash: h.hash.to_vec(),
            }
        } else {
            proto::PasswordHash::default()
        }
    };
    let (local, remote) = (&terms.local_settings, &terms.remote_settings);
    // A legacy patch, then the shared Sango Mod and Patches, so a viewer
    // can see what it would need.
    let mods = mod_entries(game_info);
    Some(sango_spectate::Config {
        endpoint: config.spectate_endpoint.trim().to_string(),
        match_id: sango_net_protocol::derive::spectate_code(&terms.rng_seed),
        listed: !local.spectators.hidden && !remote.spectators.hidden,
        info: proto::MatchInfo {
            game: game_info.family_and_variant.0.clone(),
            // The variant number, as the replay metadata records it.
            version: game_info.family_and_variant.1.to_string(),
            players: vec![
                player(local, &terms.local_save_data, roms[0]),
                player(remote, &terms.remote_save_data, roms[1]),
            ],
            mods,
            sim_version: local_game.pvp.sim_version(),
            // Star Force's match types: the second of each kind is the
            // 3-round one.
            rounds: if local.match_type.1 == 1 { 3 } else { 1 },
        },
        passwords: [password(&local.spectators.password), password(&remote.spectators.password)],
        hidden: [local.spectators.hidden, remote.spectators.hidden],
        sender_proof: sango_net_protocol::derive::spectate_sender_proof(&terms.rng_seed).to_vec(),
    })
}

/// A player's legacy patch, then their Sango Mod and Patches, as the
/// spectating relay lists them.
fn mod_entries(game_info: &sango_net_protocol::control::GameInfo) -> Vec<sango_spectate::proto::ModEntry> {
    use sango_spectate::proto;
    let mut mods: Vec<proto::ModEntry> = game_info
        .patch
        .iter()
        .map(|p| proto::ModEntry {
            kind: proto::mod_entry::Kind::Patch as i32,
            name: p.name.clone(),
            version: p.version.to_string(),
            title: String::new(),
        })
        .collect();
    mods.extend(game_info.mods.iter().map(|p| {
        let package = sango_library::mods::find(&p.name, &p.version);
        proto::ModEntry {
            // A Sango package is a Mod or a Patch by its manifest.
            kind: if package.as_ref().is_some_and(|pkg| pkg.manifest.kind == sango_library::mods::Kind::Patch) {
                proto::mod_entry::Kind::SangoPatch as i32
            } else {
                proto::mod_entry::Kind::Mod as i32
            },
            name: p.name.clone(),
            version: p.version.to_string(),
            // Its title, for the relay's pages and other Sangos' lists.
            title: package.map(|pkg| pkg.manifest.title.clone()).unwrap_or_default(),
        }
    }));
    mods
}

/// The session's [`pvp::SpectateSink`]: the streamer, which only queues.
/// Snapshots are made only when the server asks (a viewer joins, or has
/// fallen far behind), from the session's settled state; this side
/// compresses them on a thread of its own and sends them.
struct SpectateFeed {
    streamer: sango_spectate::Streamer,
    local_player_index: u8,
}

impl pvp::SpectateSink for SpectateFeed {
    fn start(&mut self, header: Vec<u8>, local_player_index: u8) {
        self.local_player_index = local_player_index;
        self.streamer.start(header, local_player_index);
    }

    fn push(&mut self, inputs: [sango_replay::stream::Input; 2]) {
        self.streamer.push(inputs);
    }

    fn disconnected(&mut self, disconnect: pvp::MatchDisconnect) {
        use pvp::MatchDisconnect;
        use sango_spectate::proto::DisconnectReason;

        let opponent = Some(1 - self.local_player_index.min(1) as u32);
        let (player, reason) = match disconnect {
            MatchDisconnect::RemoteUnknown => (opponent, DisconnectReason::Unspecified),
            MatchDisconnect::RemoteTimeout => (opponent, DisconnectReason::Timeout),
            MatchDisconnect::RemoteQuit => (opponent, DisconnectReason::Quit),
            MatchDisconnect::LocalQuit => (None, DisconnectReason::Quit),
        };
        self.streamer.disconnected(player, reason);
    }

    fn finish(&mut self, completed: bool, stats: &sango_match::analysis::MatchStats) {
        let mut bytes = Vec::new();
        match stats.write(&mut bytes) {
            Ok(()) => self.streamer.finish_with_stats(completed, bytes),
            Err(e) => {
                log::warn!("spectate: the match's statistics didn't encode: {e}");
                self.streamer.finish(completed);
            }
        }
    }

    fn snapshot_wanted(&self) -> Option<std::sync::Arc<std::sync::atomic::AtomicBool>> {
        Some(self.streamer.snapshot_wanted())
    }

    fn score(&mut self, rounds_won: [u32; 2]) {
        self.streamer.score(rounds_won);
    }

    fn live(&mut self, units: &[sango_match::telemetry::UnitObs; 2], gauge: [Option<u16>; 2], custom: [bool; 2], turn: u8) {
        let players = (0..2)
            .map(|player| {
                let noise = gauge[player].unwrap_or(0) as u32;
                sango_spectate::proto::PlayerLive {
                    hp: units[player].hp as u32,
                    // The relay drops a number its player hides (their
                    // settings can change mid-match): only its colour.
                    noise: gauge[player].is_some().then_some(noise),
                    noise_band: match noise {
                        0..500 => 0,
                        500..2000 => 1,
                        _ => 2,
                    },
                    max_hp: units[player].max_hp as u32,
                    hp_bug: units[player].hp_bug as u32,
                    hp_bug_counter: units[player].hp_bug_counter as u32,
                    custom_screen: custom[player],
                }
            })
            .collect();
        self.streamer.live(players, turn as u32);
    }

    fn snapshot(&mut self, frame: u32, raw: pvp::snapshots::SnapshotBytes) {
        let sender = self.streamer.snapshot_sender();
        let spawned = std::thread::Builder::new()
            .name("sango-spectate-pack".into())
            .spawn(move || {
                let t = std::time::Instant::now();
                match pvp::snapshots::compress(&raw) {
                    Ok(z) => {
                        log::info!(
                            "spectate: snapshot of frame {frame} packed to {:.2} MB in {:.1?}",
                            z.len() as f64 / 1e6,
                            t.elapsed()
                        );
                        sender.send(frame, z);
                    }
                    Err(e) => log::warn!("spectate: the snapshot of frame {frame} didn't pack: {e}"),
                }
            });
        if let Err(e) = spawned {
            log::warn!("spectate: no thread to pack the snapshot of frame {frame}: {e}");
        }
    }
}

/// Boot an exact selection from its saved file, independently of editor state.
pub fn spawn_singleplayer(
    scanners: &Catalog,
    config: &config::Config,
    audio_binder: &audio::LateBinder,
    selection: &sango_library::loadout::Selection,
) -> anyhow::Result<Launch> {
    let resolved = scanners
        .resolver(crate::library::storage())
        .resolve(selection, None)?;
    let game = resolved.prepared.game;
    let save = resolved.sram;
    // Star Force 3's same-step input (battle pad and touch screen),
    // single player only: netplay, training and replays boot the ROM as
    // resolved.
    let rom = if config.sf3_solo_input {
        std::sync::Arc::new(sango_library::mods::solo_input(game, (*resolved.rom).clone()))
    } else {
        resolved.rom
    };
    let (session, driver, audio) = singleplayer::SinglePlayerSession::new(
        game,
        rom,
        Some(save.clone()),
        // Leave the cart clock on the real one, as it has always been.
        None,
        config.firmware_color,
        audio_binder.sample_rate(),
    )?;
    let mut runtime = RunningSession::new(session, audio);
    runtime.spawn_driver("singleplayer", driver)?;
    runtime.save_to(resolved.prepared.save_path, save);
    Ok(Launch::new(runtime))
}

/// Boot the supplied selection in training mode — a local link battle
/// (both cores run this selection) against a do-nothing dummy. The caller supplies a checksum-correct
/// snapshot, which may include staged edits. Training never writes it back.
pub fn spawn_training(
    scanners: &Catalog,
    config: &config::Config,
    audio_binder: &audio::LateBinder,
    selection: &sango_library::loadout::Selection,
    snapshot: &[u8],
) -> anyhow::Result<Launch> {
    let resolved = scanners
        .resolver(crate::library::storage())
        .resolve(selection, Some(snapshot))?;
    let game = resolved.prepared.game;
    let save = resolved.sram;
    let (session, driver, audio) = training::TrainingSession::new(
        game,
        resolved.rom,
        save,
        std::time::SystemTime::now(),
        rand::random(),
        config.firmware_color,
        audio_binder.sample_rate(),
    )?;
    session.set_opponent_visible(config.opponent_view != config::OpponentView::Off);
    let mut runtime = RunningSession::new(session, audio);
    runtime.spawn_driver("training", driver)?;
    Ok(Launch::new(runtime))
}
