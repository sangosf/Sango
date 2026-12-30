//! Spectating from the Spectate tab: the public list of matches, and
//! joining one (by the list or a link/code), which ends in the replay
//! player following the match as it is played.

use super::{App, Message, RomAction, Tab};
use crate::{session, tabs};
use std::sync::{Arc, Mutex};

/// How far behind the live edge playback holds itself, in ticks (0.4 s):
/// what absorbs moves arriving ten times a second and the network's
/// jitter, so playback never stops and starts.
const LIVE_BUFFER: u32 = 24;
/// Further behind than this (5 s), playback asks for a snapshot of now
/// (or takes a newer one another viewer got) instead of catching up a
/// few percent at a time.
const FAR_BEHIND: u32 = 300;
/// A snapshot is jumped to only when it puts playback at least this much
/// (2 s) further on.
const BEHIND_LIMIT: u32 = 120;
/// How long a snapshot of now asked of a player's Sango may take to
/// arrive (made, uploaded, downloaded: 3.7 MB each way) before playback
/// walks up to the live edge instead.
const FRESH_WAIT: std::time::Duration = std::time::Duration::from_secs(8);
/// A snapshot of now is asked for at most this often (the relay asks a
/// player's Sango at most once per 10 s a match anyway).
const FRESH_EVERY: std::time::Duration = std::time::Duration::from_secs(10);

/// A watch that has joined (or is joining) but has no session yet: the
/// replay player starts once the start data and the first ticks are in.
pub(super) struct PendingWatch {
    watch: sango_spectate::watch::Watch,
    /// The match's code.
    code: String,
    status: Arc<sango_spectate::watch::WatchStatus>,
    feed: Arc<LiveFeed>,
    /// The packages downloaded for it, each once.
    fetched: std::collections::HashSet<sango_library::mods::ModKey>,
}

/// What the watch hands on, for the replay player to read.
pub(super) struct LiveFeed {
    header: Mutex<Option<Vec<u8>>>,
    inputs: Arc<sango_match::ReplayInputs>,
    /// The newest snapshot received and not yet acted on, unpacked.
    snapshot: Mutex<Option<(u32, Arc<Vec<u8>>)>>,
    /// The newest snapshot the sending side has announced.
    available: std::sync::atomic::AtomicU32,
    /// Where the watched match is saved as a replay when it ends, and
    /// the players' names for its file name (from the join).
    replays_dir: std::path::PathBuf,
    names: Mutex<[String; 2]>,
    /// The match's statistics from the player who ended it, and which
    /// player that is, for the results screen.
    results: Mutex<Option<(Vec<u8>, u32)>>,
    /// The match ended by a disconnect: 1 P1 left, 2 P2 left, 3 someone
    /// did (0: not a disconnect).
    disconnected: std::sync::atomic::AtomicU32,
    /// Set once the match ended and its replay was saved (or couldn't
    /// be): where.
    saved: Mutex<Option<Option<std::path::PathBuf>>>,
}

impl LiveFeed {
    /// Save the watched match as an ordinary replay: the start data and
    /// every tick, which make the players' own recording byte for byte
    /// (the watch receives the match from its first tick), plus the
    /// end-of-stream mark when it completed. What rewatching a live
    /// match is for, since watching it live plays forward only.
    fn save_replay(&self, completed: bool) {
        let saved = self.write_replay(completed);
        *self.saved.lock().unwrap() = Some(saved);
    }

    fn write_replay(&self, completed: bool) -> Option<std::path::PathBuf> {
        let header = self.header.lock().unwrap().clone()?;
        let rows = self.inputs.snapshot();
        if rows.is_empty() {
            return None;
        }
        let [p1, p2] = self.names.lock().unwrap().clone();
        let ts = chrono::Local::now().format("%Y%m%d%H%M%S");
        let name: String = format!("{ts}-watched-{p1}-vs-{p2}")
            .chars()
            .filter(|c| !"/\\?%*:|\"<>. ".contains(*c))
            .collect();
        let path = self.replays_dir.join(format!("{name}.{}", sango_replay::EXTENSION));
        let result = (|| -> std::io::Result<()> {
            std::fs::create_dir_all(&self.replays_dir)?;
            let file = std::io::BufWriter::new(std::fs::File::create(&path)?);
            let mut writer = sango_replay::Writer::with_header(file, &header)?;
            for row in &rows {
                writer.write_input(row.map(|i| sango_replay::stream::Input {
                    keys: i.keys as u16,
                    touch: i.touch.map(|(x, y)| (x as u8, y as u8)),
                }))?;
            }
            // Only a completed match gets the end mark, as the players'.
            if completed {
                writer.finish()?;
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                log::info!("spectate: saved the watched match as {} ({} ticks)", path.display(), rows.len());
                Some(path)
            }
            Err(e) => {
                log::warn!("spectate: couldn't save the watched match as {}: {e}", path.display());
                None
            }
        }
    }
}

/// A live session's follow-up: its feed, and where its snapshots stand.
pub(super) struct LiveFollow {
    feed: Arc<LiveFeed>,
    /// The snapshot frame last asked for, so each is asked for once.
    requested: u32,
    /// When playback last sought up to the edge from far behind.
    far_seek_at: Option<std::time::Instant>,
    /// Where the playhead was when it last moved, and when: playback
    /// that stands still while it should be playing is logged.
    moved: (u32, std::time::Instant),
    /// Whether the current standstill was logged already.
    stall_logged: bool,
    /// When a snapshot of now was last asked for, and whether it is
    /// still awaited.
    fresh_asked_at: Option<std::time::Instant>,
    fresh_waiting: bool,
    /// What the viewer is shown, to change the viewer's own choices on
    /// it while watching.
    pub(super) hiding: std::sync::Arc<sango_match::spectator::Hiding>,
}

struct FeedSink(Arc<LiveFeed>);

impl sango_spectate::watch::WatchSink for FeedSink {
    fn joined(&mut self, joined: &sango_spectate::watch::Joined) {
        *self.0.header.lock().unwrap() = Some(joined.header.clone());
        let name = |i: usize| joined.info.players.get(i).map(|p| p.name.clone()).unwrap_or_default();
        *self.0.names.lock().unwrap() = [name(0), name(1)];
    }

    fn ticks(&mut self, ticks: Vec<[sango_replay::stream::Input; 2]>) {
        self.0.inputs.extend(ticks.into_iter().map(|row| {
            row.map(|i| sango_match::HostInput {
                keys: i.keys as u32,
                touch: i.touch.map(|(x, y)| (x as u16, y as u16)),
            })
        }));
    }

    fn ended(&mut self, completed: bool) {
        self.0.inputs.finish();
        self.0.save_replay(completed);
    }

    fn results(&mut self, stats: Vec<u8>, player: u32) {
        *self.0.results.lock().unwrap() = Some((stats, player));
    }

    fn disconnected(&mut self, who: u32) {
        self.0.disconnected.store(who, std::sync::atomic::Ordering::Relaxed);
    }

    fn snapshot_available(&mut self, frame: u32) {
        self.0.available.fetch_max(frame, std::sync::atomic::Ordering::Relaxed);
    }

    fn snapshot(&mut self, frame: u32, bytes: Vec<u8>) {
        // Unpacking (15 MB out of 3.7) is tens of milliseconds: not the
        // watch's to spend, nor the window's.
        let feed = self.0.clone();
        let spawned = std::thread::Builder::new().name("sango-spectate-unpack".into()).spawn(move || {
            match sango_session::pvp::snapshots::decompress(&bytes) {
                Ok(raw) => *feed.snapshot.lock().unwrap() = Some((frame, Arc::new(raw))),
                Err(e) => log::warn!("spectate: the snapshot at {frame} didn't unpack: {e}"),
            }
        });
        if let Err(e) = spawned {
            log::warn!("spectate: can't unpack the snapshot at {frame}: {e}");
        }
    }
}

/// What this viewer is shown of each player's screens (P1, P2):
/// everything with that player's password, else what the player chose
/// (item by item, or their preset's from an older Sango).
fn shown_of(joined: Option<&sango_spectate::watch::Joined>) -> [u32; 2] {
    use sango_spectate::proto;
    let Some(joined) = joined else { return [0, 0] };
    std::array::from_fn(|i| {
        let player = joined.info.players.get(i);
        let public = match player.and_then(|p| p.shown) {
            Some(shown) => shown,
            None => {
                use sango_net_protocol::control::SpectatorPreset as P;
                let preset = match player.map(|p| p.public_preset()) {
                    Some(proto::Preset::ShowEverything) => P::ShowEverything,
                    Some(proto::Preset::ShowHand) => P::ShowHand,
                    _ => P::ShowNothing,
                };
                crate::config::preset_shown(preset)
            }
        };
        if joined.access.get(i).is_some_and(|a| a.with_password) {
            // An older Sango's player: everything with the password.
            return public | player.and_then(|p| p.password_shown).unwrap_or(sango_match::spectator::EVERYTHING);
        }
        public
    })
}

impl App {
    /// Join the match with this code. The tab says how it goes; the
    /// session opens once the match's start data and first ticks are in
    /// ([`Self::live_tick`]).
    pub(super) fn start_watch(&mut self, code: String, password: String) -> iced::Task<Message> {
        self.verify_roms_then(RomAction::JoinSpectate { code, password })
    }

    pub(super) fn join_verified_watch(&mut self, code: String, password: String) -> iced::Task<Message> {
        if self.session.is_active() || self.pending_watch.is_some() {
            return iced::Task::none();
        }
        let feed = Arc::new(LiveFeed {
            header: Mutex::new(None),
            inputs: Arc::new(sango_match::ReplayInputs::growing(Vec::new())),
            snapshot: Mutex::new(None),
            available: std::sync::atomic::AtomicU32::new(0),
            replays_dir: self.config.replays_path(),
            names: Mutex::new(Default::default()),
            results: Mutex::new(None),
            disconnected: std::sync::atomic::AtomicU32::new(0),
            saved: Mutex::new(None),
        });
        let (watch, status) = sango_spectate::watch::Watch::start(
            &tokio::runtime::Handle::current(),
            sango_spectate::watch::WatchConfig {
                endpoint: self.config.spectate_endpoint.trim().to_string(),
                match_id: code.clone(),
                password,
                // Shown to the players and in the list as who watches.
                name: self.config.nickname.clone().unwrap_or_default(),
            },
            Box::new(FeedSink(feed.clone())),
        );
        self.spectate.watch_started();
        self.pending_watch = Some(PendingWatch {
            watch,
            code,
            status,
            feed,
            fetched: Default::default(),
        });
        iced::Task::none()
    }

    /// A Mod or Patch the match was started with that isn't here is
    /// downloaded before the match opens; its moves keep coming in
    /// meanwhile. `None` when nothing (more) is to be waited for: what
    /// can't be downloaded is said when the match fails to open.
    fn fetch_for_watch(&mut self, header: &[u8]) -> Option<iced::Task<Message>> {
        use crate::library::download::Download;
        let replay = sango_replay::Replay::decode(header).ok()?;
        let key = [replay.metadata.side(0), replay.metadata.side(1)]
            .into_iter()
            .flatten()
            .filter_map(|s| s.game_info.as_ref())
            .flat_map(|info| info.mods.iter())
            .filter_map(|m| Some((m.name.clone(), semver::Version::parse(&m.version).ok()?)))
            .find(|(name, version)| {
                sango_library::mods::find(name, version).is_none() && sango_library::mods::can_download(name, version)
            })?;
        let asked = self.pending_watch.as_ref()?.fetched.contains(&key);
        match self.downloads.entries().get(&key) {
            Some(d) if d.is_running() => return Some(iced::Task::none()),
            Some(Download::Failed) if asked => {
                self.spectate.watch_failed(crate::i18n::t!(&self.config.language, "lobby-compat-patch-failed"));
                self.pending_watch = None;
                return Some(iced::Task::none());
            }
            _ => {}
        }
        // Downloaded, and being read in.
        if self.is_rescanning() {
            return Some(iced::Task::none());
        }
        if asked {
            return None;
        }
        log::info!("spectate: the match needs {} {}, fetching", key.0, key.1);
        self.pending_watch.as_mut()?.fetched.insert(key.clone());
        Some(self.install_package(key))
    }

    /// Whether [`Message::LiveTick`] needs to run: a watch waiting for
    /// its session, or a live session not yet caught up.
    pub(super) fn live_tick_wanted(&self) -> bool {
        self.pending_watch.is_some() || self.session.live.is_some()
    }

    pub(super) fn live_tick(&mut self, verified: bool) -> iced::Task<Message> {
        if let Some(pending) = self.pending_watch.as_ref() {
            use sango_spectate::watch::WatchState;
            if pending.status.state() == WatchState::Failed {
                let why = pending.status.error().unwrap_or_default();
                self.spectate.watch_failed(why);
                self.pending_watch = None;
                return iced::Task::none();
            }
            let header = pending.feed.header.lock().unwrap().clone();
            if let Some(header) = header.filter(|_| !pending.feed.inputs.is_empty()) {
                if let Some(task) = self.fetch_for_watch(&header) {
                    return task;
                }
                if !verified {
                    if self.rom_actions.iter().any(|action| matches!(action, RomAction::OpenLivePlayback)) {
                        return iced::Task::none();
                    }
                    return self.verify_roms_then(RomAction::OpenLivePlayback);
                }
                let PendingWatch { watch, code, status, feed, .. } = self.pending_watch.take().unwrap();
                let hiding = std::sync::Arc::new(sango_match::spectator::Hiding::new(shown_of(status.joined().as_ref())));
                hiding.set_hidden_noise(self.config.spectate_hidden_noise());
                let live = session::LiveWatch::new(watch, status, code);
                match session::build_live_playback(
                    &self.scanners,
                    &self.config,
                    &self.audio_binder,
                    &header,
                    feed.inputs.clone(),
                    live,
                    hiding.clone(),
                ) {
                    Ok(launch) => {
                        self.session.install(launch, &self.audio_binder, &self.config);
                        self.spectate.watch_opened();
                        self.live_follow = Some(LiveFollow {
                            feed,
                            requested: 0,
                            far_seek_at: None,
                            fresh_asked_at: None,
                            fresh_waiting: false,
                            moved: (0, std::time::Instant::now()),
                            stall_logged: false,
                            hiding,
                        });
                    }
                    Err(e) => {
                        log::warn!("spectate: can't play the match: {e:#}");
                        self.spectate.watch_failed(format!("{e:#}"));
                    }
                }
            }
            return iced::Task::none();
        }
        let Some(caught_up) = self.session.live.as_ref().map(|l| l.caught_up) else {
            self.live_follow = None;
            return iced::Task::none();
        };
        let Some(follow) = self.live_follow.as_mut() else {
            return iced::Task::none();
        };
        // A password given while watching shows its player's screens.
        if let Some(live) = self.session.live.as_ref() {
            let shown = shown_of(live.status.joined().as_ref());
            for (player, shown) in shown.into_iter().enumerate() {
                let shown = sango_match::spectator::normalize(shown);
                if follow.hiding.shown(player) != shown {
                    follow.hiding.set(player, shown);
                }
            }
        }
        let Some(replay) = self.session.active_as::<sango_session::replay::ReplaySession>() else {
            return iced::Task::none();
        };
        if replay.is_booting() {
            return iced::Task::none();
        }
        let edge = replay.total_ticks();
        let cur = replay.current_tick();
        // The match is over and watched to its end: the results screen
        // the players get, from the statistics the ending player's Sango
        // sent (and the saved replay for its Watch button).
        if !replay.is_live() && cur >= edge {
            let saved = follow.feed.saved.lock().unwrap().clone();
            let results = follow.feed.results.lock().unwrap().clone();
            if let (Some(saved), Some((bytes, player))) = (saved, results) {
                match sango_match::analysis::MatchStats::read(&bytes[..]) {
                    Ok(stats) => {
                        let names = follow.feed.names.lock().unwrap().clone();
                        // Who disconnected, by name, when the relay knows.
                        let left = match follow.feed.disconnected.load(std::sync::atomic::Ordering::Relaxed) {
                            who @ (1 | 2) => Some(names[who as usize - 1].clone()),
                            _ => None,
                        };
                        let p = (player as usize).min(1);
                        let names = [names[p].clone(), names[1 - p].clone()];
                        let completed = self
                            .session
                            .live
                            .as_ref()
                            .and_then(|l| l.status.completed())
                            .unwrap_or(false);
                        let card = session::MatchResults::spectated(&stats, names, left, completed, edge, saved);
                        self.live_follow = None;
                        self.session.close_session();
                        self.session.results = Some(card);
                        return iced::Task::none();
                    }
                    Err(e) => {
                        log::warn!("spectate: the match's statistics didn't read: {e}");
                        *follow.feed.results.lock().unwrap() = None;
                    }
                }
            }
        }
        let behind = edge.saturating_sub(cur);
        // A snapshot can come before the ticks leading up to it (they are
        // sent ten times a second); it stays until they are in, since
        // the relay sends each one only once.
        let snapshot = {
            let mut slot = follow.feed.snapshot.lock().unwrap();
            if slot.as_ref().is_some_and(|(frame, _)| *frame <= edge) {
                slot.take()
            } else {
                None
            }
        };
        let available = follow.feed.available.load(std::sync::atomic::Ordering::Relaxed);
        let mut now_caught_up = caught_up;
        let mut request = false;
        let mut request_fresh = false;
        // Booted: now a snapshot of now to start from (asked at the
        // join, it would be as old as the boot took, ~3 s).
        if follow.fresh_asked_at.is_none() {
            log::info!("spectate: booted at {cur} of {edge}; asking for a snapshot of now");
            request_fresh = true;
            follow.fresh_waiting = true;
        }
        let asked_at = *follow.fresh_asked_at.get_or_insert_with(std::time::Instant::now);
        let fresh_due = follow.fresh_waiting && asked_at.elapsed() < FRESH_WAIT;
        if !caught_up {
            // A new viewer: start from the snapshot the join asked for;
            // with none to be had in time, walk up from the start.
            if let Some((frame, bytes)) = snapshot {
                if edge - frame > FAR_BEHIND && fresh_due {
                    // An older one the relay had (it asks a player for
                    // one at most every 10 s): joining there would walk
                    // up to now, playback standing still for seconds.
                    // Wait for the one of now, keeping this in case it
                    // doesn't come.
                    let mut slot = follow.feed.snapshot.lock().unwrap();
                    if slot.is_none() {
                        *slot = Some((frame, bytes));
                    }
                } else if replay.jump_to_raw_state(bytes, frame) {
                    log::info!("spectate: joined at frame {frame} ({} behind, {:.1?} after asking)", edge - frame, asked_at.elapsed());
                    now_caught_up = true;
                    follow.fresh_waiting = false;
                }
            } else if !fresh_due && follow.feed.snapshot.lock().unwrap().is_none() {
                log::info!("spectate: no snapshot came; walking up to the live edge");
                replay.release_live_hold();
                replay.seek_to(edge.saturating_sub(LIVE_BUFFER), true);
                now_caught_up = true;
                follow.fresh_waiting = false;
            }
        } else {
            // Following: playback holds itself just behind the edge; far
            // behind (a stall, a slow PC), it jumps to a snapshot.
            let mut jumped = false;
            if let Some((frame, bytes)) = snapshot {
                if frame > cur && frame - cur >= BEHIND_LIMIT && replay.jump_to_raw_state(bytes, frame) {
                    log::info!("spectate: caught up to the snapshot at frame {frame} ({} behind)", edge - frame);
                    jumped = true;
                    follow.fresh_waiting = false;
                }
            }
            if !jumped && behind > FAR_BEHIND && !fresh_due && replay.pending_seek_target().is_none() {
                if available > cur + BEHIND_LIMIT && available > follow.requested {
                    // One another viewer got: no new one needed.
                    follow.requested = available;
                    request = true;
                } else if asked_at.elapsed() >= FRESH_EVERY {
                    log::info!("spectate: {behind} ticks behind; asking for a snapshot of now");
                    request_fresh = true;
                    follow.fresh_asked_at = Some(std::time::Instant::now());
                    follow.fresh_waiting = true;
                } else if follow.far_seek_at.is_none_or(|at| at.elapsed() > std::time::Duration::from_secs(5)) {
                    log::info!("spectate: {behind} ticks behind, walking up to the live edge");
                    replay.seek_to(edge - LIVE_BUFFER, true);
                    follow.far_seek_at = Some(std::time::Instant::now());
                }
            }
        }
        // Playback that should be moving and hasn't for a second: say
        // what it is doing, for the log (once per standstill).
        if cur != follow.moved.0 {
            if follow.stall_logged {
                log::info!("spectate: playback moving again at {cur} after {:.1?}", follow.moved.1.elapsed());
            }
            follow.moved = (cur, std::time::Instant::now());
            follow.stall_logged = false;
        } else if !follow.stall_logged && edge > cur + LIVE_BUFFER && follow.moved.1.elapsed() > std::time::Duration::from_secs(1) {
            follow.stall_logged = true;
            log::warn!(
                "spectate: playback has stood at {cur} for {:.1?} with {} ticks to play (walking to {:?})",
                follow.moved.1.elapsed(),
                edge - cur,
                replay.pending_seek_target()
            );
        }
        // Hold playback just behind the edge.
        replay.set_live_target(now_caught_up.then_some(LIVE_BUFFER));
        // Not LIVE while behind the target: catching up during Custom
        // Screens, or waiting for the next one to.
        let catching_up = replay.live_behind();
        if let Some(live) = self.session.live.as_mut() {
            live.caught_up = now_caught_up;
            use crate::session::update::replay::{LIVE_LEAVE, LIVE_SLACK};
            live.at_live = now_caught_up && !catching_up && behind <= if live.at_live { LIVE_LEAVE } else { LIVE_SLACK };
            if request {
                live.request_snapshot();
            }
            if request_fresh {
                live.request_fresh_snapshot();
            }
        }
        iced::Task::none()
    }

    /// On the Spectate tab, every match being played is seen: its dot
    /// goes down until another one starts.
    pub(super) fn mark_live_matches_seen(&mut self) {
        if self.tab == Tab::Spectate {
            self.live_matches_seen.extend(self.live_match_ids.iter().cloned());
        }
    }

    /// The Spectate tab's dot, the Play tab's lobby one: a match being
    /// played that wasn't there when the tab was last shown (all of them
    /// at start).
    pub(super) fn spectate_badge(&self) -> bool {
        self.tab != Tab::Spectate && self.live_match_ids.iter().any(|id| !self.live_matches_seen.contains(id))
    }

    /// Fetch the public list of matches.
    pub(super) fn refresh_live_list(&mut self) -> iced::Task<Message> {
        let endpoint = self.config.spectate_endpoint.trim().to_string();
        iced::Task::perform(
            async move { sango_spectate::live_list(&endpoint).await },
            Message::SpectateList,
        )
    }

    /// The list arrived: what each match would need that this library
    /// lacks, so the tab can grey out the ones that can't be watched.
    pub(super) fn take_live_list(
        &mut self,
        result: Result<Vec<sango_spectate::proto::LiveMatch>, String>,
    ) -> iced::Task<Message> {
        let lang = self.config.language.clone();
        let roms_folder = self.config.roms_path().display().to_string();
        if let Ok(matches) = &result {
            self.live_match_ids =
                matches.iter().filter(|m| m.ended_at_ms == 0).map(|m| m.match_id.clone()).collect();
            // Seen ones kept while listed (an ended one stays a while).
            self.live_matches_seen.retain(|id| matches.iter().any(|m| &m.match_id == id));
            self.mark_live_matches_seen();
        }
        let result = result.map(|matches| {
            matches
                .into_iter()
                .map(|m| {
                    let info = m.info.clone().unwrap_or_default();
                    let sides = side_infos(&info);
                    let missing = self
                        .scanners
                        .watch_missing([&sides[0], &sides[1]])
                        .into_iter()
                        // Joining downloads it.
                        .filter(|w| match w {
                            sango_library::catalog::WatchMissing::Mod { name, version } => !semver::Version::parse(version)
                                .is_ok_and(|v| sango_library::mods::can_download(name, &v)),
                            _ => true,
                        })
                        .map(|w| missing_text(&lang, &roms_folder, w))
                        .collect();
                    tabs::spectate::ListEntry { m, missing }
                })
                .collect()
        });
        self.spectate.set_list(result);
        // The boxes' Noise portraits and HP / Noise art, from any SF3
        // cart here, once.
        // Not before the library scan is done: the carts aren't all known.
        if self.spectate.has_portraits() || self.spectate_portraits_loading || !self.main_ready() {
            return iced::Task::none();
        }
        let rom = self
            .scanners
            .roms
            .read()
            .iter()
            .find(|(game, _)| matches!(game.family.id, "sf3" | "rnr3"))
            .map(|(_, rom)| rom.clone());
        let Some(rom) = rom else { return iced::Task::none() };
        self.spectate_portraits_loading = true;
        iced::Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    (
                        sango_library::game::spectate_noise_portraits(&rom),
                        sango_library::game::SpectateHud::from_rom(&rom).map(std::sync::Arc::new),
                    )
                })
                .await
                .unwrap_or((None, None))
            },
            |(portraits, hud)| Message::SpectatePortraits(portraits, hud),
        )
    }
}

/// The two sides' game info as a recording would carry them, from the
/// match info the list has: each player's game, and the Mod and Patches
/// both play with.
fn side_infos(info: &sango_spectate::proto::MatchInfo) -> [sango_replay::metadata::GameInfo; 2] {
    use sango_spectate::proto::mod_entry::Kind;
    let mods: Vec<sango_replay::metadata::game_info::Patch> = info
        .mods
        .iter()
        // Sango packages, Mods and Patches (the legacy patch is each
        // player's own, below).
        .filter(|m| m.kind == Kind::Mod as i32 || m.kind == Kind::SangoPatch as i32)
        .map(|m| sango_replay::metadata::game_info::Patch {
            name: m.name.clone(),
            version: m.version.clone(),
        })
        .collect();
    let side = |i: usize| {
        let p = info.players.get(i).cloned().unwrap_or_default();
        sango_replay::metadata::GameInfo {
            rom_family: p.game,
            rom_variant: p.variant,
            sim_version: p.sim_version,
            mods: mods.clone(),
            patch: (!p.patch_name.is_empty()).then(|| sango_replay::metadata::game_info::Patch {
                name: p.patch_name,
                version: p.patch_version,
            }),
        }
    };
    [side(0), side(1)]
}

fn missing_text(
    lang: &unic_langid::LanguageIdentifier,
    roms_folder: &str,
    w: sango_library::catalog::WatchMissing,
) -> String {
    use crate::i18n::t;
    use sango_library::catalog::WatchMissing as W;
    match w {
        W::Game { family, variant } => t!(lang, "spectate-missing-game", game = format!("{family} {variant}")),
        W::SimVersion { family } => t!(lang, "spectate-missing-sim", game = family),
        W::Rom { game } => t!(lang, "spectate-missing-rom", game = sango_library::game::display_name(lang, game)),
        W::RegionPair { game } => t!(
            lang,
            "spectate-missing-pair",
            game = sango_library::game::display_name(lang, game),
            folder = roms_folder
        ),
        W::Patch { name, version } | W::Mod { name, version } => {
            t!(lang, "spectate-missing-mod", name = name, version = version)
        }
    }
}
