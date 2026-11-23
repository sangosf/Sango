//! Spectating from the Spectate tab: the public list of matches, and
//! joining one (by the list or a link/code), which ends in the replay
//! player following the match as it is played.

use super::{App, Message};
use crate::{session, tabs};
use std::sync::{Arc, Mutex};

/// How far behind the live edge playback holds itself while following,
/// in ticks (0.4 s): what absorbs moves arriving ten times a second
/// and the network's jitter, so playback never stops and starts.
const LIVE_BUFFER: u32 = 24;
/// Further behind than this (5 s) while following, with no newer turn
/// start to jump to, playback seeks up to the buffer instead of
/// catching up a few percent at a time.
const FAR_BEHIND: u32 = 300;
/// A viewer further behind the live edge than this (2 s) jumps to a
/// newer turn-start snapshot when one comes.
const BEHIND_LIMIT: u32 = 120;
/// How long a snapshot of now asked of a player's Sango may take to
/// arrive (made, uploaded, downloaded: 3.7 MB each way) before playback
/// seeks up instead.
const FRESH_WAIT: std::time::Duration = std::time::Duration::from_secs(8);
/// A snapshot of now is asked for at most this often (the relay asks a
/// player's Sango at most once per 10 s a match anyway).
const FRESH_EVERY: std::time::Duration = std::time::Duration::from_secs(10);
/// How far behind the keyframe pass may be for Go live to seek rather
/// than ask for a snapshot of now: a seek walks from the pass's newest
/// keyframe at about twice match pace.
const PASS_NEAR: u32 = 180;
/// How long a new viewer waits for the match's latest snapshot before
/// it plays from the start instead.
const SNAPSHOT_WAIT: std::time::Duration = std::time::Duration::from_millis(2500);

/// A watch that has joined (or is joining) but has no session yet: the
/// replay player starts once the start data and the first ticks are in.
pub(super) struct PendingWatch {
    watch: tango_spectate::watch::Watch,
    status: Arc<tango_spectate::watch::WatchStatus>,
    feed: Arc<LiveFeed>,
}

/// What the watch hands on, for the replay player to read.
pub(super) struct LiveFeed {
    header: Mutex<Option<Vec<u8>>>,
    inputs: Arc<tango_match::ReplayInputs>,
    /// The newest snapshot received and not yet acted on, unpacked.
    snapshot: Mutex<Option<(u32, Arc<Vec<u8>>)>>,
    /// The newest snapshot the sending side has announced.
    available: std::sync::atomic::AtomicU32,
    /// Whether the match had a snapshot to start from when this viewer
    /// joined (`None` until it has).
    had_snapshot: Mutex<Option<bool>>,
}

/// A live session's follow-up: its feed, and where its snapshots stand.
pub(super) struct LiveFollow {
    feed: Arc<LiveFeed>,
    /// When the player came up, for the wait on a first snapshot.
    booted_at: Option<std::time::Instant>,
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
}

struct FeedSink(Arc<LiveFeed>);

impl tango_spectate::watch::WatchSink for FeedSink {
    fn joined(&mut self, joined: &tango_spectate::watch::Joined) {
        *self.0.header.lock().unwrap() = Some(joined.header.clone());
        *self.0.had_snapshot.lock().unwrap() = Some(joined.has_snapshot);
    }

    fn ticks(&mut self, ticks: Vec<[tango_replay::stream::Input; 2]>) {
        self.0.inputs.extend(ticks.into_iter().map(|row| {
            row.map(|i| tango_match::HostInput {
                keys: i.keys as u32,
                touch: i.touch.map(|(x, y)| (x as u16, y as u16)),
            })
        }));
    }

    fn ended(&mut self, _completed: bool) {
        self.0.inputs.finish();
    }

    fn snapshot_available(&mut self, frame: u32) {
        self.0.available.fetch_max(frame, std::sync::atomic::Ordering::Relaxed);
    }

    fn snapshot(&mut self, frame: u32, bytes: Vec<u8>) {
        // Unpacking (15 MB out of 3.7) is tens of milliseconds: not the
        // watch's to spend, nor the window's.
        let feed = self.0.clone();
        let spawned = std::thread::Builder::new().name("sango-spectate-unpack".into()).spawn(move || {
            match tango_session::pvp::snapshots::decompress(&bytes) {
                Ok(raw) => *feed.snapshot.lock().unwrap() = Some((frame, Arc::new(raw))),
                Err(e) => log::warn!("spectate: the snapshot at {frame} didn't unpack: {e}"),
            }
        });
        if let Err(e) = spawned {
            log::warn!("spectate: can't unpack the snapshot at {frame}: {e}");
        }
    }
}

impl App {
    /// Join the match with this code. The tab says how it goes; the
    /// session opens once the match's start data and first ticks are in
    /// ([`Self::live_tick`]).
    pub(super) fn start_watch(&mut self, code: String, password: String) -> iced::Task<Message> {
        let feed = Arc::new(LiveFeed {
            header: Mutex::new(None),
            inputs: Arc::new(tango_match::ReplayInputs::growing(Vec::new())),
            snapshot: Mutex::new(None),
            available: std::sync::atomic::AtomicU32::new(0),
            had_snapshot: Mutex::new(None),
        });
        let (watch, status) = tango_spectate::watch::Watch::start(
            &tokio::runtime::Handle::current(),
            tango_spectate::watch::WatchConfig {
                endpoint: self.config.spectate_endpoint.trim().to_string(),
                match_id: code,
                password,
            },
            Box::new(FeedSink(feed.clone())),
        );
        self.spectate.watch_started();
        self.pending_watch = Some(PendingWatch { watch, status, feed });
        iced::Task::none()
    }

    /// Whether [`Message::LiveTick`] needs to run: a watch waiting for
    /// its session, or a live session not yet caught up.
    pub(super) fn live_tick_wanted(&self) -> bool {
        self.pending_watch.is_some() || self.session.live.is_some()
    }

    pub(super) fn live_tick(&mut self) -> iced::Task<Message> {
        if let Some(pending) = self.pending_watch.as_ref() {
            use tango_spectate::watch::WatchState;
            if pending.status.state() == WatchState::Failed {
                let why = pending.status.error().unwrap_or_default();
                self.spectate.watch_failed(why);
                self.pending_watch = None;
                return iced::Task::none();
            }
            let header = pending.feed.header.lock().unwrap().clone();
            if let Some(header) = header.filter(|_| !pending.feed.inputs.is_empty()) {
                let PendingWatch { watch, status, feed } = self.pending_watch.take().unwrap();
                let live = session::LiveWatch::new(watch, status);
                match session::build_live_playback(
                    &self.scanners,
                    &self.config,
                    &self.audio_binder,
                    &header,
                    feed.inputs.clone(),
                    live,
                ) {
                    Ok(launch) => {
                        self.session.install(launch, &self.audio_binder, &self.config);
                        self.spectate.watch_opened();
                        self.live_follow = Some(LiveFollow {
                            feed,
                            booted_at: None,
                            requested: 0,
                            far_seek_at: None,
                            fresh_asked_at: None,
                            fresh_waiting: false,
                            moved: (0, std::time::Instant::now()),
                            stall_logged: false,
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
        let Some((caught_up, following, go_live)) = self.session.live.as_ref().map(|l| (l.caught_up, l.following, l.go_live)) else {
            self.live_follow = None;
            return iced::Task::none();
        };
        let Some(follow) = self.live_follow.as_mut() else {
            return iced::Task::none();
        };
        let Some(replay) = self.session.active_as::<tango_session::replay::ReplaySession>() else {
            return iced::Task::none();
        };
        if replay.is_booting() {
            return iced::Task::none();
        }
        let booted_at = *follow.booted_at.get_or_insert_with(std::time::Instant::now);
        let edge = replay.total_ticks();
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
        let mut now_caught_up = caught_up;
        let mut request = false;
        let mut request_fresh = false;
        let available = follow.feed.available.load(std::sync::atomic::Ordering::Relaxed);
        // A snapshot of now asked for and not yet come (nor overdue).
        let fresh_due = follow.fresh_waiting && follow.fresh_asked_at.is_some_and(|at| at.elapsed() < FRESH_WAIT);
        let may_ask_fresh = follow.fresh_asked_at.is_none_or(|at| at.elapsed() >= FRESH_EVERY);
        if !caught_up {
            // A new viewer: start from the latest turn start and watch
            // that turn at normal speed. With no turn start yet (the
            // first turn), ask for a snapshot of now; with none to be
            // had, play from the start, brought up to just behind live.
            if let Some((frame, bytes)) = snapshot {
                if frame <= edge && replay.jump_to_raw_state(bytes, frame) {
                    log::info!("spectate: joined at the snapshot at frame {frame} ({} behind)", edge - frame);
                    now_caught_up = true;
                    follow.requested = frame;
                }
            } else if *follow.feed.had_snapshot.lock().unwrap() == Some(false) && follow.fresh_asked_at.is_none() {
                log::info!("spectate: no turn start yet; asking for a snapshot of now");
                request_fresh = true;
                follow.fresh_asked_at = Some(std::time::Instant::now());
                follow.fresh_waiting = true;
            } else if booted_at.elapsed() >= SNAPSHOT_WAIT && !fresh_due && follow.feed.snapshot.lock().unwrap().is_none() {
                let target = edge.saturating_sub(LIVE_BUFFER);
                if target > replay.current_tick() {
                    replay.seek_to(target, true);
                }
                now_caught_up = true;
            }
        } else if following {
            // Following: when a newer turn start is announced and this
            // viewer is more than 2 s behind, ask for it and jump there,
            // which skips the Custom Screen wait.
            let behind = edge.saturating_sub(replay.current_tick());
            if go_live {
                // Go live: a seek when the keyframe pass is near the edge
                // (it lands on its newest keyframe), else a snapshot of
                // now from a player's Sango.
                let at = replay.pending_seek_target().unwrap_or_else(|| replay.current_tick());
                if edge.saturating_sub(at) <= crate::session::update::replay::LIVE_SLACK {
                } else if edge.saturating_sub(replay.prefetch_progress()) <= PASS_NEAR || !may_ask_fresh {
                    log::info!("spectate: going live by seeking ({} behind)", edge - at);
                    replay.seek_to(edge - LIVE_BUFFER, true);
                } else {
                    log::info!("spectate: going live: asking for a snapshot of now ({} behind)", edge - at);
                    request_fresh = true;
                    follow.fresh_asked_at = Some(std::time::Instant::now());
                    follow.fresh_waiting = true;
                }
            }
            if available > follow.requested && available > replay.current_tick() && behind > BEHIND_LIMIT {
                follow.requested = available;
                request = true;
            }
            let mut jumped = false;
            if let Some((frame, bytes)) = snapshot {
                if frame > replay.current_tick() && frame <= edge && behind > BEHIND_LIMIT && replay.jump_to_raw_state(bytes, frame) {
                    log::info!("spectate: skipped ahead to the snapshot at frame {frame} ({} behind)", edge - frame);
                    jumped = true;
                    follow.fresh_waiting = false;
                }
            }
            let newer_turn = available > replay.current_tick() || follow.feed.snapshot.lock().unwrap().is_some();
            if !jumped
                && !newer_turn
                && !fresh_due
                && !request_fresh
                && behind > FAR_BEHIND
                && replay.pending_seek_target().is_none()
            {
                // Far behind with no newer turn start: a snapshot of now,
                // or (asked lately and not come) a seek up.
                if may_ask_fresh {
                    log::info!("spectate: {behind} ticks behind; asking for a snapshot of now");
                    request_fresh = true;
                    follow.fresh_asked_at = Some(std::time::Instant::now());
                    follow.fresh_waiting = true;
                } else if follow.far_seek_at.is_none_or(|at| at.elapsed() > std::time::Duration::from_secs(5)) {
                    log::info!("spectate: {behind} ticks behind, seeking up to the live edge");
                    replay.seek_to(edge - LIVE_BUFFER, true);
                    follow.far_seek_at = Some(std::time::Instant::now());
                }
            }
        }
        // Playback that should be moving and hasn't for a second: say
        // what it is doing, for the log (once per standstill).
        let cur = replay.current_tick();
        if cur != follow.moved.0 {
            if follow.stall_logged {
                log::info!("spectate: playback moving again at {cur} after {:.1?}", follow.moved.1.elapsed());
            }
            follow.moved = (cur, std::time::Instant::now());
            follow.stall_logged = false;
        } else if !follow.stall_logged
            && edge > cur + LIVE_BUFFER
            && !replay.is_paused()
            && follow.moved.1.elapsed() > std::time::Duration::from_secs(1)
        {
            follow.stall_logged = true;
            log::warn!(
                "spectate: playback has stood at {cur} for {:.1?} with {} ticks to play (seeking to {:?}, keyframe pass at {}, following {following})",
                follow.moved.1.elapsed(),
                edge - cur,
                replay.pending_seek_target(),
                replay.prefetch_progress()
            );
        }
        // Hold playback just behind the edge while following.
        replay.set_live_target((following && now_caught_up).then_some(LIVE_BUFFER));
        if let Some(live) = self.session.live.as_mut() {
            live.caught_up = now_caught_up;
            if following {
                live.go_live = false;
            }
            if request {
                live.request_snapshot();
            }
            if request_fresh {
                live.request_fresh_snapshot();
            }
        }
        iced::Task::none()
    }

    /// Fetch the public list of matches.
    pub(super) fn refresh_live_list(&mut self) -> iced::Task<Message> {
        let endpoint = self.config.spectate_endpoint.trim().to_string();
        iced::Task::perform(
            async move { tango_spectate::live_list(&endpoint).await },
            Message::SpectateList,
        )
    }

    /// The list arrived: what each match would need that this library
    /// lacks, so the tab can grey out the ones that can't be watched.
    pub(super) fn take_live_list(&mut self, result: Result<Vec<tango_spectate::proto::LiveMatch>, String>) {
        let lang = self.config.language.clone();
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
                        .map(|w| missing_text(&lang, w))
                        .collect();
                    tabs::spectate::ListEntry { m, missing }
                })
                .collect()
        });
        self.spectate.set_list(result);
    }
}

/// The two sides' game info as a recording would carry them, from the
/// match info the list has: each player's game, and the Mod and Patches
/// both play with.
fn side_infos(info: &tango_spectate::proto::MatchInfo) -> [tango_replay::metadata::GameInfo; 2] {
    use tango_spectate::proto::mod_entry::Kind;
    let mods: Vec<tango_replay::metadata::game_info::Patch> = info
        .mods
        .iter()
        .filter(|m| m.kind == Kind::Mod as i32)
        .map(|m| tango_replay::metadata::game_info::Patch {
            name: m.name.clone(),
            version: m.version.clone(),
        })
        .collect();
    let side = |i: usize| {
        let p = info.players.get(i).cloned().unwrap_or_default();
        tango_replay::metadata::GameInfo {
            rom_family: p.game,
            rom_variant: p.variant,
            sim_version: p.sim_version,
            mods: mods.clone(),
            patch: (!p.patch_name.is_empty()).then(|| tango_replay::metadata::game_info::Patch {
                name: p.patch_name,
                version: p.patch_version,
            }),
        }
    };
    [side(0), side(1)]
}

fn missing_text(lang: &unic_langid::LanguageIdentifier, w: tango_library::catalog::WatchMissing) -> String {
    use crate::i18n::t;
    use tango_library::catalog::WatchMissing as W;
    match w {
        W::Game { family, variant } => t!(lang, "spectate-missing-game", game = format!("{family} {variant}")),
        W::SimVersion { family } => t!(lang, "spectate-missing-sim", game = family),
        W::Rom { game } => t!(lang, "spectate-missing-rom", game = tango_library::game::display_name(lang, game)),
        W::Patch { name, version } | W::Mod { name, version } => {
            t!(lang, "spectate-missing-mod", name = name, version = version)
        }
    }
}
