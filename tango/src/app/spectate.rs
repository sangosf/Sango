//! Spectating from the Spectate tab: the public list of matches, and
//! joining one (by the list or a link/code), which ends in the replay
//! player following the match as it is played.

use super::{App, Message};
use crate::{session, tabs};
use std::sync::{Arc, Mutex};

/// How close behind the live edge a new viewer lands, in ticks.
const CATCH_UP_MARGIN: u32 = 60;

/// A watch that has joined (or is joining) but has no session yet: the
/// replay player starts once the start data and the first ticks are in.
pub(super) struct PendingWatch {
    watch: tango_spectate::watch::Watch,
    status: Arc<tango_spectate::watch::WatchStatus>,
    feed: Arc<LiveFeed>,
}

/// What the watch hands on, for the replay player to read.
struct LiveFeed {
    header: Mutex<Option<Vec<u8>>>,
    inputs: Arc<tango_match::ReplayInputs>,
}

struct FeedSink(Arc<LiveFeed>);

impl tango_spectate::watch::WatchSink for FeedSink {
    fn joined(&mut self, joined: &tango_spectate::watch::Joined) {
        *self.0.header.lock().unwrap() = Some(joined.header.clone());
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
}

impl App {
    /// Join the match with this code. The tab says how it goes; the
    /// session opens once the match's start data and first ticks are in
    /// ([`Self::live_tick`]).
    pub(super) fn start_watch(&mut self, code: String, password: String) -> iced::Task<Message> {
        let feed = Arc::new(LiveFeed {
            header: Mutex::new(None),
            inputs: Arc::new(tango_match::ReplayInputs::growing(Vec::new())),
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
        self.pending_watch.is_some() || self.session.live.as_ref().is_some_and(|l| !l.caught_up)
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
                    }
                    Err(e) => {
                        log::warn!("spectate: can't play the match: {e:#}");
                        self.spectate.watch_failed(format!("{e:#}"));
                    }
                }
            }
            return iced::Task::none();
        }
        // A new viewer joins at the start of the match; once the player
        // is up, bring it to just behind the live edge (muted, as a
        // seek is).
        let Some(replay) = self.session.active_as::<tango_session::replay::ReplaySession>() else {
            return iced::Task::none();
        };
        if replay.is_booting() {
            return iced::Task::none();
        }
        let target = replay.total_ticks().saturating_sub(CATCH_UP_MARGIN);
        if target > replay.current_tick() {
            replay.seek_to(target, true);
        }
        if let Some(live) = self.session.live.as_mut() {
            live.caught_up = true;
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
