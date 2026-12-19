//! Live spectating, the watching side: joins a match on the relay with
//! its code, and hands its start data and its inputs, tick by tick, to
//! whoever plays it (the replay player, reading a recording that keeps
//! growing). A dropped connection rejoins and carries on from the last
//! tick it has.

use crate::proto;
use futures::{SinkExt, StreamExt};
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use sango_replay::stream::Input;
use tokio_tungstenite::tungstenite::Message as WsMessage;

/// What the watch is doing, for the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum WatchState {
    /// Joining the match.
    Connecting = 0,
    /// Following the match.
    Watching = 1,
    /// The player who sends the match lost their connection; the relay
    /// waits for them to come back.
    HostReconnecting = 2,
    /// This viewer's own connection dropped; rejoining.
    Reconnecting = 3,
    /// The match is over.
    Ended = 4,
    /// The watch stopped: no such match, a wrong password, or no
    /// connection.
    Failed = 5,
}

/// What a join told the viewer about the match.
#[derive(Clone, Debug)]
pub struct Joined {
    pub info: proto::MatchInfo,
    /// The recording's header: start data for the replay player.
    pub header: Vec<u8>,
    /// What this viewer may see of each player's screens (P1, P2).
    pub access: Vec<proto::Access>,
    pub listed: bool,
    pub started_at_ms: u64,
    /// The match has a snapshot to start from.
    pub has_snapshot: bool,
}

/// The watch's state, shared with the UI.
#[derive(Default)]
pub struct WatchStatus {
    state: AtomicU8,
    frames: AtomicU32,
    joined: Mutex<Option<Joined>>,
    error: Mutex<Option<String>>,
    completed: Mutex<Option<bool>>,
    unlock: Mutex<[UnlockState; 2]>,
    /// Per player: a password that unlocked them is known, so they lock
    /// and unlock again without it being typed.
    known: Mutex<[bool; 2]>,
    /// How many are watching (this viewer too) and who (nicknames,
    /// anonymous ones left out), as the relay last said; `None` until it
    /// says (an older relay never does).
    viewers: Mutex<Option<(u32, Vec<String>)>>,
    /// This viewer's nickname as the relay lists it (empty: anonymous).
    own_name: String,
}

/// A player's password given while watching ([`Watch::unlock`]), as it
/// stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UnlockState {
    #[default]
    Idle,
    /// Sent; the relay hasn't answered.
    Waiting,
    /// It matched: what that player keeps from spectators shows.
    Unlocked,
    /// It didn't match that player's.
    Wrong,
    /// Too soon after the last (or too many): not checked.
    TooSoon,
}

impl WatchStatus {
    pub fn state(&self) -> WatchState {
        match self.state.load(Ordering::Relaxed) {
            0 => WatchState::Connecting,
            1 => WatchState::Watching,
            2 => WatchState::HostReconnecting,
            3 => WatchState::Reconnecting,
            4 => WatchState::Ended,
            _ => WatchState::Failed,
        }
    }

    /// Ticks received so far.
    pub fn frames(&self) -> u32 {
        self.frames.load(Ordering::Relaxed)
    }

    pub fn joined(&self) -> Option<Joined> {
        self.joined.lock().unwrap().clone()
    }

    /// Firmware palette indices in match order (P1, P2).
    pub fn firmware_colors(&self) -> [Option<u8>; 2] {
        let joined = self.joined.lock().unwrap();
        std::array::from_fn(|seat| {
            let index = joined.as_ref()?.info.players.get(seat)?.firmware_color?;
            (index < 16).then_some(index as u8)
        })
    }

    pub fn error(&self) -> Option<String> {
        self.error.lock().unwrap().clone()
    }

    /// Each player's (P1, P2) last password given while watching, as it
    /// stands.
    pub fn unlock(&self) -> [UnlockState; 2] {
        *self.unlock.lock().unwrap()
    }

    /// Whether `player`'s password is known (they were unlocked once).
    pub fn known(&self, player: usize) -> bool {
        self.known.lock().unwrap()[player.min(1)]
    }

    /// Forget how the last passwords went (the UI shows it no more).
    pub fn clear_unlock(&self) {
        for s in self.unlock.lock().unwrap().iter_mut() {
            if *s != UnlockState::Waiting {
                *s = UnlockState::Idle;
            }
        }
    }

    /// How many are watching, this viewer too, and who (nicknames;
    /// anonymous ones left out). `None` until the relay says.
    pub fn viewers(&self) -> Option<(u32, Vec<String>)> {
        self.viewers.lock().unwrap().clone()
    }

    /// This viewer's nickname as it shows in [`viewers`](Self::viewers)'
    /// names (the relay's cleanup: no control characters, trimmed, at
    /// most 32 characters); empty: anonymous.
    pub fn own_name(&self) -> &str {
        &self.own_name
    }

    /// Once ended: whether the match ran to its end.
    pub fn completed(&self) -> Option<bool> {
        *self.completed.lock().unwrap()
    }

    fn set(&self, s: WatchState) {
        self.state.store(s as u8, Ordering::Relaxed);
    }

    fn fail(&self, why: impl Into<String>) {
        let why = why.into();
        log::warn!("spectate: watch stopped: {why}");
        *self.error.lock().unwrap() = Some(why);
        self.set(WatchState::Failed);
    }
}

/// Where a watched match goes. Called from the watch's own task.
pub trait WatchSink: Send {
    /// The match's start data, once, before any ticks.
    fn joined(&mut self, joined: &Joined);
    /// More ticks, in order, never repeated.
    fn ticks(&mut self, ticks: Vec<[Input; 2]>);
    /// No more ticks will come.
    fn ended(&mut self, completed: bool);
    /// The match's statistics from the sender that ended it (Sango's own
    /// format) and which player that is, before [`ended`](Self::ended).
    fn results(&mut self, _stats: Vec<u8>, _player: u32) {}
    /// The match ended by a disconnect, as the relay keeps it: 1 P1 left,
    /// 2 P2 left, 3 someone did; before [`ended`](Self::ended).
    fn disconnected(&mut self, _who: u32) {}
    /// The sending side finished a turn-start snapshot at `frame`; ask
    /// for it with [`Watch::request_snapshot`] to jump there.
    fn snapshot_available(&mut self, _frame: u32) {}
    /// A snapshot this watch asked for (it asks for the latest one by
    /// itself when it joins): the state at the start of input `frame`,
    /// compressed. Every tick before it has been handed on already.
    fn snapshot(&mut self, _frame: u32, _bytes: Vec<u8>) {}
}

pub struct WatchConfig {
    /// The relay's address, e.g. `wss://spectate.f-00.xyz`.
    pub endpoint: String,
    /// The match code.
    pub match_id: String,
    /// A player's spectator password, or empty.
    pub password: String,
    /// This viewer's nickname, shown to the players and in the list as
    /// who is watching; empty: anonymous.
    pub name: String,
}

/// A running watch. Dropping it stops the watch.
pub struct Watch {
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    test_drop: Arc<tokio::sync::Notify>,
    request: Arc<tokio::sync::Notify>,
    fresh: Arc<tokio::sync::Notify>,
    unlock: tokio::sync::mpsc::UnboundedSender<UnlockCommand>,
}

/// What the viewer asks of its passwords.
enum UnlockCommand {
    /// Players' passwords (P1, P2; empty: none) to give the relay.
    Unlock([String; 2]),
    /// Hide what a player keeps from spectators again (here only; the
    /// password is kept for [`UnlockCommand::Reveal`]).
    Lock(usize),
    /// Show it again, with the password already known.
    Reveal(usize),
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

impl Watch {
    pub fn start(
        runtime: &tokio::runtime::Handle,
        config: WatchConfig,
        sink: Box<dyn WatchSink>,
    ) -> (Self, Arc<WatchStatus>) {
        let own_name: String = config.name.chars().filter(|c| !c.is_control()).collect::<String>();
        let own_name = own_name.trim().chars().take(32).collect();
        let status = Arc::new(WatchStatus {
            own_name,
            ..Default::default()
        });
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let test_drop = Arc::new(tokio::sync::Notify::new());
        let request = Arc::new(tokio::sync::Notify::new());
        let fresh = Arc::new(tokio::sync::Notify::new());
        let (unlock, unlocks) = tokio::sync::mpsc::unbounded_channel();
        let task_status = status.clone();
        let task_drop = test_drop.clone();
        let task_request = request.clone();
        let task_fresh = fresh.clone();
        runtime.spawn(async move {
            tokio::select! {
                _ = run(config, sink, task_status, task_drop, task_request, task_fresh, unlocks) => {}
                _ = stopped => {}
            }
        });
        (
            Self {
                stop: Some(stop),
                test_drop,
                request,
                fresh,
                unlock,
            },
            status,
        )
    }

    /// Players' passwords (P1, P2; empty: none), given while watching:
    /// what each keeps from spectators shows ([`WatchStatus::joined`]'s
    /// access changes), kept over a rejoin. [`WatchStatus::unlock`] says
    /// how it went.
    pub fn unlock(&self, passwords: [String; 2]) {
        let _ = self.unlock.send(UnlockCommand::Unlock(passwords));
    }

    /// Hide what `player` keeps from spectators again (their password is
    /// kept: [`Self::reveal`] shows it again).
    pub fn lock(&self, player: usize) {
        let _ = self.unlock.send(UnlockCommand::Lock(player.min(1)));
    }

    /// Show again what a player locked with [`Self::lock`] keeps.
    pub fn reveal(&self, player: usize) {
        let _ = self.unlock.send(UnlockCommand::Reveal(player.min(1)));
    }

    /// Ask for a snapshot near the live edge (Go live): the latest one if
    /// it is, else the relay asks a player's Sango for one of now, which
    /// comes to [`WatchSink::snapshot`] when it is made (a second or so).
    pub fn request_fresh_snapshot(&self) {
        self.fresh.notify_one();
    }

    /// Ask for the latest turn-start snapshot (it comes to
    /// [`WatchSink::snapshot`]).
    pub fn request_snapshot(&self) {
        self.request.notify_one();
    }

    /// Tests: drop this viewer's connection as a network failure would.
    pub fn drop_connection_for_test(&self) {
        self.test_drop.notify_one();
    }
}

type Socket = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);
const PING_INTERVAL: std::time::Duration = std::time::Duration::from_secs(10);
/// Nothing from the relay for this long: the connection is gone.
const SILENCE_LIMIT: std::time::Duration = std::time::Duration::from_secs(25);
/// How long a dropped viewer keeps trying to rejoin.
const REJOIN_WINDOW: std::time::Duration = std::time::Duration::from_secs(60);

fn encode(which: proto::to_server::Which) -> WsMessage {
    use prost::Message as _;
    WsMessage::Binary(proto::ToServer { which: Some(which) }.encode_to_vec())
}

fn decode(msg: &WsMessage) -> Option<proto::from_server::Which> {
    use prost::Message as _;
    match msg {
        WsMessage::Binary(b) => proto::FromServer::decode(&b[..]).ok()?.which,
        _ => None,
    }
}

/// How one connection's watch ended.
enum Outcome {
    /// Ended or refused: nothing more to do.
    Done,
    /// The connection went: rejoin.
    Lost(String),
}

async fn run(
    config: Config,
    mut sink: Box<dyn WatchSink>,
    status: Arc<WatchStatus>,
    test_drop: Arc<tokio::sync::Notify>,
    request: Arc<tokio::sync::Notify>,
    fresh: Arc<tokio::sync::Notify>,
    mut unlocks: tokio::sync::mpsc::UnboundedReceiver<UnlockCommand>,
) {
    status.set(WatchState::Connecting);
    // Passwords given while watching that unlocked their player (P1, P2),
    // given again on a rejoin unless that player is locked here.
    let mut kept: [String; 2] = Default::default();
    let mut locked = [false; 2];
    // Ticks handed on so far; a rejoin replays the match from its start
    // and skips these.
    let mut have: u32 = 0;
    let mut joined_once = false;
    let mut lost_at: Option<tokio::time::Instant> = None;
    let mut wait = std::time::Duration::from_millis(500);
    loop {
        let give: [String; 2] = std::array::from_fn(|i| if locked[i] { String::new() } else { kept[i].clone() });
        let outcome = match connect(&config, &give).await {
            Ok(ws) => {
                lost_at = None;
                wait = std::time::Duration::from_millis(500);
                let watch = Notices { test_drop: &test_drop, request: &request, fresh: &fresh };
                session(ws, &mut *sink, &status, &mut have, &mut joined_once, watch, &mut unlocks, &mut kept, &mut locked).await
            }
            Err(e) => Outcome::Lost(e),
        };
        match outcome {
            Outcome::Done => return,
            Outcome::Lost(why) => {
                if !joined_once {
                    // Never got in: say so rather than retrying blind.
                    return status.fail(why);
                }
                let since = *lost_at.get_or_insert_with(tokio::time::Instant::now);
                if since.elapsed() > REJOIN_WINDOW {
                    return status.fail(format!("lost the connection ({why})"));
                }
                log::info!("spectate: watch connection lost ({why}); rejoining");
                status.set(WatchState::Reconnecting);
                tokio::time::sleep(wait).await;
                wait = (wait * 2).min(std::time::Duration::from_secs(4));
            }
        }
    }
}

type Config = WatchConfig;

/// What the UI asks of a watch's connection.
struct Notices<'a> {
    test_drop: &'a tokio::sync::Notify,
    request: &'a tokio::sync::Notify,
    fresh: &'a tokio::sync::Notify,
}

/// Join with the password given at the start, then give again those
/// given while watching that unlocked their player.
async fn connect(config: &Config, kept: &[String; 2]) -> Result<Socket, String> {
    let url = format!("{}/spectate/watch", config.endpoint.trim_end_matches('/'));
    let (mut ws, _) = tokio::time::timeout(CONNECT_TIMEOUT, tokio_tungstenite::connect_async(url))
        .await
        .map_err(|_| "timed out connecting".to_string())?
        .map_err(|e| format!("connect: {e}"))?;
    ws.send(encode(proto::to_server::Which::Join(proto::to_server::Join {
        password: config.password.clone(),
        // No snapshots yet: every tick from the start.
        from_start: true,
        match_id: config.match_id.clone(),
        name: config.name.clone(),
    })))
    .await
    .map_err(|e| format!("send: {e}"))?;
    if kept.iter().any(|p| !p.is_empty()) {
        ws.send(encode(proto::to_server::Which::Unlock(proto::to_server::Unlock {
            password: String::new(),
            passwords: kept.to_vec(),
        })))
        .await
        .map_err(|e| format!("send: {e}"))?;
    }
    Ok(ws)
}

#[allow(clippy::too_many_arguments)]
async fn session(
    mut ws: Socket,
    sink: &mut dyn WatchSink,
    status: &WatchStatus,
    have: &mut u32,
    joined_once: &mut bool,
    notices: Notices<'_>,
    unlocks: &mut tokio::sync::mpsc::UnboundedReceiver<UnlockCommand>,
    kept: &mut [String; 2],
    locked: &mut [bool; 2],
) -> Outcome {
    let Notices { test_drop, request, fresh } = notices;
    // The passwords sent and not yet answered.
    let mut unlocking: Option<[String; 2]> = None;
    use proto::from_server::Which;
    // A fresh join sends the match from its first tick: decode it all
    // again, hand on only what is new.
    let mut decoder = sango_replay::stream::Decoder::default();
    let mut seen: u32 = 0;
    // A snapshot being received: (frame, total size, bytes so far).
    let mut piece: Option<(u32, u32, Vec<u8>)> = None;
    let mut tick = tokio::time::interval(PING_INTERVAL);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last_heard = tokio::time::Instant::now();
    loop {
        tokio::select! {
            msg = ws.next() => {
                let msg = match msg {
                    Some(Ok(m)) => m,
                    Some(Err(e)) => return Outcome::Lost(format!("{e}")),
                    None => return Outcome::Lost("closed".into()),
                };
                last_heard = tokio::time::Instant::now();
                match decode(&msg) {
                    Some(Which::Joined(j)) => {
                        let joined = Joined {
                            info: j.info.unwrap_or_default(),
                            header: j.header,
                            access: j.access,
                            listed: j.listed,
                            started_at_ms: j.started_at_ms,
                            has_snapshot: j.has_snapshot,
                        };
                        let rejoined = *joined_once;
                        if !*joined_once {
                            sink.joined(&joined);
                            *joined_once = true;
                        }
                        *status.joined.lock().unwrap() = Some(joined);
                        status.set(WatchState::Watching);
                        // Back after a lost connection: a snapshot of now
                        // to go on from (players' Sangos make one when
                        // asked; the relay hands a recent one at once). A
                        // first join asks once its player has booted
                        // ([`Watch::request_fresh_snapshot`]), or the
                        // snapshot would be as old as the boot is long.
                        if rejoined {
                            if let Err(e) = ws
                                .send(encode(proto::to_server::Which::RequestSnapshot(proto::to_server::RequestSnapshot { fresh: true })))
                                .await
                            {
                                return Outcome::Lost(format!("send: {e}"));
                            }
                        }
                    }
                    Some(Which::Unlocked(u)) => {
                        // Only the players asked about: one locked again
                        // here stays locked.
                        let asked: [bool; 2] = match unlocking.as_ref() {
                            Some(given) => std::array::from_fn(|i| !given[i].is_empty()),
                            // A rejoin's: the kept passwords' players
                            // not locked here.
                            None => std::array::from_fn(|i| !kept[i].is_empty() && !locked[i]),
                        };
                        if let Some(joined) = status.joined.lock().unwrap().as_mut() {
                            for i in (0..2).filter(|&i| asked[i]) {
                                if let (Some(to), Some(from)) = (joined.access.get_mut(i), u.access.get(i)) {
                                    *to = from.clone();
                                }
                            }
                        }
                        if let Some(given) = unlocking.take() {
                            let mut state = status.unlock.lock().unwrap();
                            for (i, password) in given.into_iter().enumerate().filter(|(_, p)| !p.is_empty()) {
                                let unlocked = u.access.get(i).is_some_and(|a| a.with_password);
                                state[i] = if u.too_soon {
                                    UnlockState::TooSoon
                                } else if u.wrong_for.get(i).copied().unwrap_or(false) || !unlocked {
                                    UnlockState::Wrong
                                } else {
                                    kept[i] = password;
                                    locked[i] = false;
                                    status.known.lock().unwrap()[i] = true;
                                    UnlockState::Unlocked
                                };
                            }
                        }
                    }
                    Some(Which::Settings(s)) => {
                        // A player changed what viewers see, mid-match.
                        if let Some(joined) = status.joined.lock().unwrap().as_mut() {
                            if let Some(p) = joined.info.players.get_mut(s.player as usize) {
                                p.shown = Some(s.shown);
                                p.password_shown = Some(s.password_shown);
                            }
                            joined.listed = s.listed;
                        }
                    }
                    Some(Which::Viewers(v)) => *status.viewers.lock().unwrap() = Some((v.count, v.names)),
                    Some(Which::SnapshotAvailable(a)) => sink.snapshot_available(a.frame),
                    Some(Which::CatchUp(c)) => piece = Some((c.frame, c.total_size, Vec::with_capacity(c.total_size as usize))),
                    Some(Which::Snapshot(s)) => {
                        if let Some((frame, total, bytes)) = piece.as_mut() {
                            if s.frame == *frame && s.total_size == *total && s.offset as usize == bytes.len() {
                                bytes.extend_from_slice(&s.data);
                                if bytes.len() as u32 == *total {
                                    let (frame, _, bytes) = piece.take().unwrap();
                                    sink.snapshot(frame, bytes);
                                }
                            } else {
                                piece = None;
                            }
                        }
                    }
                    Some(Which::Inputs(i)) => {
                        // Ticks sent again after a snapshot (a catch-up)
                        // are ones this watch has had live.
                        if i.first_frame < seen {
                            continue;
                        }
                        if i.first_frame > seen {
                            return Outcome::Lost(format!("ticks from {} after {seen}", i.first_frame));
                        }
                        let mut rows = Vec::with_capacity(i.frame_count as usize);
                        if let Err(e) = decoder.read_into(&i.data[..], &mut rows) {
                            return Outcome::Lost(format!("bad inputs: {e}"));
                        }
                        let first = seen;
                        seen += rows.len() as u32;
                        if seen > *have {
                            let skip = (*have - first.min(*have)) as usize;
                            let fresh: Vec<_> = rows.into_iter().skip(skip).collect();
                            *have += fresh.len() as u32;
                            status.frames.store(*have, Ordering::Relaxed);
                            sink.ticks(fresh);
                        }
                    }
                    Some(Which::HostReconnecting(_)) => status.set(WatchState::HostReconnecting),
                    Some(Which::HostBack(_)) => status.set(WatchState::Watching),
                    Some(Which::Ended(e)) => {
                        if !e.stats.is_empty() {
                            sink.results(e.stats.clone(), e.stats_player);
                        }
                        if e.disconnected > 0 {
                            sink.disconnected(e.disconnected);
                        }
                        *status.completed.lock().unwrap() = Some(e.completed);
                        status.set(WatchState::Ended);
                        sink.ended(e.completed);
                        let _ = ws.close(None).await;
                        return Outcome::Done;
                    }
                    // Back after a lost connection and the relay hasn't the
                    // match: it restarted, and the players' Sangos are
                    // bringing it back. Keep trying (inside the rejoin
                    // window).
                    Some(Which::Refused(r))
                        if *joined_once && r.reason == proto::from_server::refused::Reason::NotFound as i32 =>
                    {
                        return Outcome::Lost("the relay doesn't have the match right now".into());
                    }
                    Some(Which::Refused(r)) => {
                        let reason = proto::from_server::refused::Reason::try_from(r.reason)
                            .map(|r| r.as_str_name().to_string())
                            .unwrap_or_else(|_| r.reason.to_string());
                        status.fail(reason);
                        sink.ended(false);
                        return Outcome::Done;
                    }
                    _ => {}
                }
            }
            Some(command) = unlocks.recv() => {
                let passwords = match command {
                    UnlockCommand::Lock(player) => {
                        locked[player] = true;
                        if let Some(a) = status.joined.lock().unwrap().as_mut().and_then(|j| j.access.get_mut(player)) {
                            a.with_password = false;
                        }
                        status.unlock.lock().unwrap()[player] = UnlockState::Idle;
                        continue;
                    }
                    // The relay granted it already (this connection or,
                    // after a rejoin, give the kept password again).
                    UnlockCommand::Reveal(player) if !kept[player].is_empty() => {
                        locked[player] = false;
                        let mut given: [String; 2] = Default::default();
                        given[player] = kept[player].clone();
                        given
                    }
                    UnlockCommand::Reveal(_) => continue,
                    UnlockCommand::Unlock(passwords) => passwords,
                };
                {
                    let mut state = status.unlock.lock().unwrap();
                    for (i, p) in passwords.iter().enumerate() {
                        if !p.is_empty() {
                            state[i] = UnlockState::Waiting;
                        }
                    }
                }
                if let Err(e) = ws
                    .send(encode(proto::to_server::Which::Unlock(proto::to_server::Unlock {
                        password: String::new(),
                        passwords: passwords.to_vec(),
                    })))
                    .await
                {
                    return Outcome::Lost(format!("send: {e}"));
                }
                unlocking = Some(passwords);
            }
            _ = request.notified() => {
                if let Err(e) = ws
                    .send(encode(proto::to_server::Which::RequestSnapshot(proto::to_server::RequestSnapshot { fresh: false })))
                    .await
                {
                    return Outcome::Lost(format!("send: {e}"));
                }
            }
            _ = fresh.notified() => {
                if let Err(e) = ws
                    .send(encode(proto::to_server::Which::RequestSnapshot(proto::to_server::RequestSnapshot { fresh: true })))
                    .await
                {
                    return Outcome::Lost(format!("send: {e}"));
                }
            }
            _ = test_drop.notified() => {
                // Dropping the socket closes it without a word.
                return Outcome::Lost("dropped for a test".into());
            }
            _ = tick.tick() => {
                if last_heard.elapsed() > SILENCE_LIMIT {
                    return Outcome::Lost("no answer from the relay".into());
                }
                if let Err(e) = ws.send(encode(proto::to_server::Which::Ping(proto::to_server::Ping {}))).await {
                    return Outcome::Lost(format!("send: {e}"));
                }
            }
        }
    }
}
