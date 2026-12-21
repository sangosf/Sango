//! Live spectating, the streaming side: sends a match to Sango's
//! spectating relay (`sango-spectate-server`, protocol in its
//! `proto/spectate.proto`) as it is played.
//!
//! The match's host side makes a [`Streamer`], hands it the recording's
//! header once ([`Streamer::start`]), then every confirmed tick
//! ([`Streamer::push`]), then the end ([`Streamer::finish`]). All three
//! only queue: the networking runs on its own task, so nothing here can
//! slow or stall the netplay tick, and a failure only stops the stream.
//! A dropped connection comes back with the relay's resume token, inside
//! its grace period, and resends from the frame the relay asks for. When
//! the relay has lost the match (a restart, a crash), the stream brings
//! it back with the same token (`Start.restore_token`), every
//! [`RESTORE_EVERY`] until the relay answers, and sends it all again
//! from the first input.
//!
//! The ticks are encoded with the replay's own stream codec into the
//! same bytes the replay writer writes, and batched ten times a second,
//! so a viewer's copy (start data, then the inputs, then the sentinel
//! when the match completed) is the replay file byte for byte.

use futures::{SinkExt, StreamExt};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use sango_replay::stream::Input;
use tokio_tungstenite::tungstenite::Message as WsMessage;

/// Watching a match: joining it on the relay and following it.
pub mod watch;

/// The relay's protocol (`proto/spectate.proto`).
pub mod proto {
    include!(concat!(env!("OUT_DIR"), "/sango.spectate.rs"));
}

/// The relay's public list of matches (`GET /live`): listed matches
/// only, oldest first. `endpoint` is the relay's websocket address
/// (`wss://...`); the list is at the same host over HTTP(S).
pub async fn live_list(endpoint: &str) -> Result<Vec<proto::LiveMatch>, String> {
    use prost::Message as _;
    let base = endpoint.trim().trim_end_matches('/');
    let base = if let Some(rest) = base.strip_prefix("wss://") {
        format!("https://{rest}")
    } else if let Some(rest) = base.strip_prefix("ws://") {
        format!("http://{rest}")
    } else {
        base.to_string()
    };
    let resp = reqwest::Client::new()
        .get(format!("{base}/live"))
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("the server answered {}", resp.status()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    let list = proto::LiveList::decode(&bytes[..]).map_err(|e| e.to_string())?;
    Ok(list.matches)
}

/// How often queued inputs go out: ten times a second, so a viewer is
/// never more than a tenth of a second short of what has been played
/// (each message is a few bytes; the relay is the project's own).
pub const BATCH_INTERVAL: std::time::Duration = std::time::Duration::from_millis(100);
/// Largest input message, well under the relay's message limit.
const MAX_BATCH_BYTES: usize = 256 * 1024;
/// How long the first connection may take before the stream gives up.
const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

/// What the stream is doing, for the host's UI.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Opening the connection and starting the match on the relay.
    #[default]
    Connecting,
    /// Live: inputs are going out.
    Streaming,
    /// The connection dropped; coming back with the resume token.
    Reconnecting,
    /// The match is over and the relay was told.
    Ended,
    /// The stream stopped early (no connection, refused, or lost).
    Stopped,
}

/// The stream's state and audience, shared with the UI.
#[derive(Default)]
pub struct Status {
    state: tokio::sync::watch::Sender<State>,
    viewers: AtomicU32,
    /// Who the viewers are (their nicknames; anonymous ones left out).
    viewer_names: Mutex<Vec<String>>,
    /// The relay's id for the match, once it started.
    match_id: Mutex<Option<String>>,
    /// Why it stopped, when it did.
    error: Mutex<Option<String>>,
    /// See [`Streamer::snapshot_wanted`].
    wanted: Arc<std::sync::atomic::AtomicBool>,
}

impl Status {
    /// Live with nobody watching, and nothing sent: what a match's bar
    /// shows of a match no one watches (a replay shown as a match).
    pub fn unwatched() -> Self {
        let status = Self::default();
        status.set(State::Streaming);
        status
    }

    pub fn state(&self) -> State {
        *self.state.borrow()
    }

    /// Wait for the upload to report its end or stop trying.
    pub async fn wait_finished(&self) {
        let _ = self.state.subscribe().wait_for(|state| matches!(state, State::Ended | State::Stopped)).await;
    }

    pub fn viewers(&self) -> u32 {
        self.viewers.load(Ordering::Relaxed)
    }

    /// Who is watching (nicknames; anonymous viewers left out).
    pub fn viewer_names(&self) -> Vec<String> {
        self.viewer_names.lock().unwrap().clone()
    }

    pub fn match_id(&self) -> Option<String> {
        self.match_id.lock().unwrap().clone()
    }

    pub fn error(&self) -> Option<String> {
        self.error.lock().unwrap().clone()
    }

    fn set(&self, state: State) {
        self.state.send_replace(state);
    }

    fn stop(&self, why: impl Into<String>) {
        let why = why.into();
        log::warn!("spectate: stream stopped: {why}");
        *self.error.lock().unwrap() = Some(why);
        self.set(State::Stopped);
    }
}

/// Where and what to stream.
pub struct Config {
    /// The relay's address, e.g. `wss://spectate.f-00.xyz`.
    pub endpoint: String,
    /// The match code (`sango_net_protocol::derive::spectate_code`),
    /// which the relay knows the match by.
    pub match_id: String,
    /// In the relay's public list (neither player said "don't allow").
    pub listed: bool,
    /// Shown in the live list and to every viewer. `players` is local
    /// first, then remote; [`Streamer::start`] seats them as P1 and P2.
    pub info: proto::MatchInfo,
    /// Each player's spectator password hash, local first, seated with
    /// `players`.
    pub passwords: [proto::PasswordHash; 2],
    /// Each player's "don't allow spectators", local first.
    pub hidden: [bool; 2],
    /// What lets the other player's Sango upload the match too
    /// (`sango_net_protocol::derive::spectate_sender_proof`); empty when
    /// this side uploads alone.
    pub sender_proof: Vec<u8>,
}

enum Command {
    Header {
        header: Vec<u8>,
        local_player_index: u8,
    },
    Inputs([Input; 2]),
    /// A turn-start snapshot: the state at the start of input `frame`,
    /// compressed.
    Snapshot { frame: u32, bytes: Arc<Vec<u8>> },
    Finish { completed: bool },
    /// The match's statistics, for viewers' results screen.
    Stats(Vec<u8>),
    /// Rounds each player (P1, P2) has won, after a round ends.
    Score([u32; 2]),
    /// Each player's (P1, P2) HP and Noise now.
    Live(Vec<proto::PlayerLive>, u32),
    Disconnected(Option<u32>, proto::DisconnectReason),
    /// The local player's spectator settings, changed mid-match.
    Settings(proto::to_server::Settings),
    /// Tests: drop the connection as if the network had.
    DropConnection,
}

/// Hands turn-start snapshots to a [`Streamer`] from another thread.
#[derive(Clone)]
pub struct SnapshotSender(tokio::sync::mpsc::UnboundedSender<Command>);

impl SnapshotSender {
    /// The state at the start of input `frame`, compressed. A newer one
    /// replaces one still being sent.
    pub fn send(&self, frame: u32, bytes: Vec<u8>) {
        let _ = self.0.send(Command::Snapshot {
            frame,
            bytes: Arc::new(bytes),
        });
    }
}

/// Hands the local player's spectator settings to a [`Streamer`] when
/// they change during the match (from the UI).
#[derive(Clone)]
pub struct SettingsSender(tokio::sync::mpsc::UnboundedSender<Command>);

impl SettingsSender {
    /// What everyone and viewers with the password see of the local
    /// player's screens (`sango_match::spectator` bits), and "don't allow
    /// spectators".
    pub fn send(&self, shown: u32, password_shown: u32, hidden: bool) {
        let _ = self.0.send(Command::Settings(proto::to_server::Settings {
            shown,
            password_shown,
            hidden,
        }));
    }
}

/// One match's stream. See the crate docs.
pub struct Streamer {
    tx: tokio::sync::mpsc::UnboundedSender<Command>,
    finished: bool,
    wanted: Arc<std::sync::atomic::AtomicBool>,
}

impl Streamer {
    /// Start streaming a match on `runtime`. Returns the streamer the
    /// match feeds and the status the UI reads.
    pub fn new(runtime: &tokio::runtime::Handle, config: Config) -> (Self, Arc<Status>) {
        let status = Arc::new(Status::default());
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let wanted = status.wanted.clone();
        runtime.spawn(run(config, rx, status.clone()));
        (
            Self {
                tx,
                finished: false,
                wanted,
            },
            status,
        )
    }

    /// Raised when the relay asks for a snapshot of now (a viewer
    /// pressed Go live); whoever makes snapshots takes one and lowers it.
    pub fn snapshot_wanted(&self) -> Arc<std::sync::atomic::AtomicBool> {
        self.wanted.clone()
    }

    /// The recording's header (`sango_replay::encode_header`), once,
    /// before any input, and which player the local side is (P1 = 0).
    pub fn start(&mut self, header: Vec<u8>, local_player_index: u8) {
        let _ = self.tx.send(Command::Header {
            header,
            local_player_index,
        });
    }

    /// One confirmed tick, in absolute player order.
    pub fn push(&mut self, inputs: [Input; 2]) {
        let _ = self.tx.send(Command::Inputs(inputs));
    }

    /// A round ended: the rounds each player (P1, P2) has won, for the
    /// public list.
    pub fn score(&mut self, rounds_won: [u32; 2]) {
        let _ = self.tx.send(Command::Score(rounds_won));
    }

    /// Each player's (P1, P2) HP and Noise now, and the battle's turn,
    /// for the public list (about once a second; a hidden Noise number
    /// without `noise`).
    pub fn live(&mut self, players: Vec<proto::PlayerLive>, turn: u32) {
        let _ = self.tx.send(Command::Live(players, turn));
    }

    /// The match is over, with its statistics (Sango's own format, from
    /// this side) for viewers' results screen.
    pub fn finish_with_stats(&mut self, completed: bool, stats: Vec<u8>) {
        if !self.finished {
            let _ = self.tx.send(Command::Stats(stats));
        }
        self.finish(completed);
    }

    /// Before finishing: the other player disconnected (0 P1, 1 P2), or
    /// this player quit (`None`).
    pub fn disconnected(&mut self, player: Option<u32>, reason: proto::DisconnectReason) {
        if !self.finished {
            let _ = self.tx.send(Command::Disconnected(player, reason));
        }
    }

    /// The match is over; `completed` as the replay's policy (only a
    /// completed match gets the end-of-stream sentinel).
    pub fn finish(&mut self, completed: bool) {
        if !self.finished {
            self.finished = true;
            let _ = self.tx.send(Command::Finish { completed });
        }
    }

    /// Where turn-start snapshots go.
    pub fn snapshot_sender(&self) -> SnapshotSender {
        SnapshotSender(self.tx.clone())
    }

    /// Where the local player's changed spectator settings go.
    pub fn settings_sender(&self) -> SettingsSender {
        SettingsSender(self.tx.clone())
    }

    /// Tests: drop the relay connection as a network failure would.
    pub fn drop_connection_for_test(&self) {
        let _ = self.tx.send(Command::DropConnection);
    }
}

impl Drop for Streamer {
    /// A match torn down without [`finish`](Self::finish) still ends
    /// its stream, rather than leaving viewers to the relay's timeouts.
    fn drop(&mut self) {
        self.finish(false);
    }
}

/// Every tick encoded so far, as the replay writer would write it.
struct Encoded {
    codec: sango_replay::stream::Writer<Vec<u8>>,
    bytes: Vec<u8>,
    /// Where each frame's record starts in `bytes`.
    starts: Vec<u32>,
    /// The latest turn-start snapshot, and how much of it the relay has.
    snapshot: Option<(u32, Arc<Vec<u8>>)>,
    snapshot_sent: usize,
    /// The match's statistics, sent with the End.
    stats: Vec<u8>,
    /// The latest score, and the one the relay has.
    score: Option<[u32; 2]>,
    score_sent: Option<[u32; 2]>,
    /// The latest HP and Noise, and whether the relay has it.
    live: Option<(Vec<proto::PlayerLive>, u32)>,
    disconnect: (Option<u32>, proto::DisconnectReason),
    live_sent: bool,
    /// The local player's latest changed spectator settings, and
    /// whether the relay has them.
    settings: Option<proto::to_server::Settings>,
    settings_sent: bool,
}

impl Encoded {
    fn set_live(&mut self, live: (Vec<proto::PlayerLive>, u32)) {
        if self.live.as_ref() != Some(&live) {
            self.live = Some(live);
            self.live_sent = false;
        }
    }

    fn set_settings(&mut self, settings: proto::to_server::Settings) {
        self.settings = Some(settings);
        self.settings_sent = false;
    }

    fn new() -> Self {
        Self {
            codec: sango_replay::stream::Writer::new(Vec::new()),
            bytes: Vec::new(),
            starts: Vec::new(),
            snapshot: None,
            snapshot_sent: 0,
            stats: Vec::new(),
            score: None,
            score_sent: None,
            live: None,
            live_sent: false,
            disconnect: (None, proto::DisconnectReason::Unspecified),
            settings: None,
            settings_sent: false,
        }
    }

    fn take_snapshot(&mut self, frame: u32, bytes: Arc<Vec<u8>>) {
        self.snapshot = Some((frame, bytes));
        self.snapshot_sent = 0;
    }

    /// The next piece of the snapshot to send, if any is left.
    fn next_snapshot_piece(&self) -> Option<proto::SnapshotChunk> {
        let (frame, bytes) = self.snapshot.as_ref()?;
        if self.snapshot_sent >= bytes.len() {
            return None;
        }
        let end = (self.snapshot_sent + SNAPSHOT_PIECE).min(bytes.len());
        Some(proto::SnapshotChunk {
            frame: *frame,
            total_size: bytes.len() as u32,
            offset: self.snapshot_sent as u32,
            data: bytes[self.snapshot_sent..end].to_vec(),
        })
    }

    fn push(&mut self, inputs: [Input; 2]) {
        // Writing to a Vec can't fail.
        let _ = self.codec.push(inputs);
        self.starts.push(self.bytes.len() as u32);
        self.bytes.append(self.codec.get_mut());
    }

    fn frames(&self) -> u32 {
        self.starts.len() as u32
    }

    /// Input messages for frames `from..`, each at most
    /// [`MAX_BATCH_BYTES`] (a frame is never split).
    fn batches_from(&self, from: u32) -> Vec<proto::Inputs> {
        let mut out = Vec::new();
        let mut first = from;
        while first < self.frames() {
            let start = self.starts[first as usize] as usize;
            let mut last = first + 1;
            while last < self.frames() && self.starts[last as usize] as usize - start < MAX_BATCH_BYTES {
                last += 1;
            }
            let end = self
                .starts
                .get(last as usize)
                .map(|&s| s as usize)
                .unwrap_or(self.bytes.len());
            out.push(proto::Inputs {
                first_frame: first,
                frame_count: last - first,
                data: self.bytes[start..end].to_vec(),
                byte_offset: start as u64,
            });
            first = last;
        }
        out
    }
}

type Socket = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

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

fn host_url(endpoint: &str) -> String {
    format!("{}/spectate/host", endpoint.trim_end_matches('/'))
}

/// A started (or restored) match on a new connection.
struct Opened {
    ws: Socket,
    match_id: String,
    token: String,
    /// When the match started on the relay (ms since the epoch; 0 from an
    /// older relay).
    started_at_ms: u64,
    /// A restore that found the match still there resumed it: send from
    /// this frame.
    resumed_at: Option<u32>,
}

/// Why starting failed.
enum OpenError {
    /// The network, most likely: worth another try.
    Retry(String),
    /// The relay said no.
    Refused(String),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::Retry(why) | OpenError::Refused(why) => f.write_str(why),
        }
    }
}

/// Connect and start the match; with `restore` (the resume token and
/// the start time from the first `Started`), bring back a match the
/// relay lost.
async fn open(config: &Config, header: &[u8], sender: u32, restore: Option<(&str, u64)>) -> Result<Opened, OpenError> {
    let (mut ws, _) = tokio_tungstenite::connect_async(host_url(&config.endpoint))
        .await
        .map_err(|e| OpenError::Retry(format!("connect: {e}")))?;
    ws.send(encode(proto::to_server::Which::Start(proto::to_server::Start {
        info: Some(config.info.clone()),
        header: header.to_vec(),
        match_id: config.match_id.clone(),
        listed: config.listed,
        passwords: config.passwords.to_vec(),
        hidden: config.hidden.to_vec(),
        sender,
        sender_proof: config.sender_proof.clone(),
        restore_token: restore.map(|(token, _)| token.to_string()).unwrap_or_default(),
        started_at_ms: restore.map_or(0, |(_, at)| at),
    })))
    .await
    .map_err(|e| OpenError::Retry(format!("send start: {e}")))?;
    while let Some(msg) = ws.next().await {
        let msg = msg.map_err(|e| OpenError::Retry(format!("start: {e}")))?;
        match decode(&msg) {
            Some(proto::from_server::Which::Started(s)) => {
                return Ok(Opened {
                    ws,
                    match_id: s.match_id,
                    token: s.resume_token,
                    started_at_ms: s.started_at_ms,
                    resumed_at: None,
                })
            }
            Some(proto::from_server::Which::Resumed(r)) => {
                let (token, started_at_ms) = restore.unwrap_or_default();
                return Ok(Opened {
                    ws,
                    match_id: config.match_id.clone(),
                    token: token.to_string(),
                    started_at_ms,
                    resumed_at: Some(if r.has_inputs { r.next_frame } else { 0 }),
                });
            }
            Some(proto::from_server::Which::Refused(r)) => {
                return Err(OpenError::Refused(format!(
                    "refused: {:?}",
                    proto::from_server::refused::Reason::try_from(r.reason)
                )))
            }
            _ => {}
        }
    }
    Err(OpenError::Retry("closed before the match started".into()))
}

async fn run(mut config: Config, mut rx: tokio::sync::mpsc::UnboundedReceiver<Command>, status: Arc<Status>) {
    status.set(State::Connecting);
    let mut encoded = Encoded::new();
    let mut finish: Option<bool> = None;

    // The header comes first; anything queued behind it waits in `rx`.
    let (header, sender) = loop {
        match rx.recv().await {
            Some(Command::Header {
                header,
                local_player_index,
            }) => {
                if local_player_index == 1 {
                    config.info.players.reverse();
                    config.passwords.reverse();
                    config.hidden.reverse();
                }
                break (header, local_player_index as u32);
            }
            Some(Command::Inputs(i)) => encoded.push(i),
            Some(Command::DropConnection) => {}
            Some(Command::Snapshot { frame, bytes }) => encoded.take_snapshot(frame, bytes),
            Some(Command::Stats(s)) => encoded.stats = s,
            Some(Command::Score(s)) => encoded.score = Some(s),
            Some(Command::Live(l, turn)) => encoded.set_live((l, turn)),
            Some(Command::Disconnected(player, reason)) => encoded.disconnect = (player, reason),
            Some(Command::Settings(s)) => encoded.set_settings(s),
            Some(Command::Finish { .. }) | None => {
                status.stop("the match ended before it started");
                return;
            }
        }
    };

    let opened = tokio::time::timeout(CONNECT_TIMEOUT, open(&config, &header, sender, None)).await;
    let Opened {
        ws,
        match_id,
        token,
        started_at_ms,
        ..
    } = match opened {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => return status.stop(e.to_string()),
        Err(_) => return status.stop("timed out connecting"),
    };
    // A relay that sends no start time: now is close enough.
    let started_at_ms = if started_at_ms > 0 {
        started_at_ms
    } else {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64)
    };
    log::info!("spectate: streaming as match {match_id}");
    *status.match_id.lock().unwrap() = Some(match_id.clone());
    status.set(State::Streaming);

    // Frames the relay has; after a resume, what it says it has.
    let mut sent: u32 = 0;
    let mut ws = Some(ws);
    loop {
        let Some(socket) = ws.as_mut() else { return };
        let outcome = session(socket, &mut rx, &mut encoded, &mut sent, &mut finish, &status).await;
        let outcome = match outcome {
            Outcome::TestDrop => {
                // The connection really goes (dropping the socket closes
                // it without a word, as a dead network would), and stays
                // gone a moment, so the relay sees the host leave.
                drop(ws.take());
                status.set(State::Reconnecting);
                tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                Outcome::Lost("dropped for a test".into())
            }
            other => other,
        };
        match outcome {
            Outcome::Done => {
                status.set(State::Ended);
                log::info!("spectate: match streamed, {} frames", encoded.frames());
                return;
            }
            Outcome::Fatal(why) => return status.stop(why),
            Outcome::TestDrop => unreachable!(),
            Outcome::Lost(why) => {
                // The old connection goes before a new one opens.
                drop(ws.take());
                log::info!("spectate: connection lost ({why}); resuming");
                status.set(State::Reconnecting);
                let back = match reconnect(&config, &match_id, &token, &mut rx, &mut encoded, &mut finish).await {
                    Ok(v) => Ok(v),
                    // The relay lost the match (restarted, or down past
                    // the resume window): bring it back.
                    Err(Gone::Missing(why)) => {
                        log::info!("spectate: the relay lost the match ({why}); bringing it back");
                        let restore = Restore {
                            header: &header,
                            sender,
                            token: &token,
                            started_at_ms,
                        };
                        restore_match(&config, restore, &mut rx, &mut encoded, &mut finish).await
                    }
                    Err(Gone::Fatal(why)) => Err(why),
                };
                match back {
                    Ok((socket, next_frame)) => {
                        ws = Some(socket);
                        sent = next_frame;
                        // The relay dropped a snapshot it hadn't all of.
                        encoded.snapshot_sent = 0;
                        // A new connection: the score again.
                        encoded.score_sent = None;
                        encoded.live_sent = false;
                        encoded.settings_sent = false;
                        status.set(State::Streaming);
                        log::info!("spectate: resumed at frame {next_frame}");
                    }
                    Err(why) => return status.stop(why),
                }
            }
        }
    }
}

/// How a connection's run ended.
enum Outcome {
    /// The match is over and the relay was told.
    Done,
    /// The connection went; the stream can resume.
    Lost(String),
    /// The relay refused or ended the stream; no point resuming.
    Fatal(String),
    /// [`Streamer::drop_connection_for_test`].
    TestDrop,
}

/// A ping goes out this often, so a dead connection is noticed even
/// when nothing else comes back from the relay.
const PING_INTERVAL: std::time::Duration = std::time::Duration::from_secs(10);
/// Nothing from the relay for this long: the connection is gone.
const SILENCE_LIMIT: std::time::Duration = std::time::Duration::from_secs(25);

/// Take one queued command while no connection is up (between a drop and
/// the resume): ticks are encoded so the queue doesn't just grow.
fn take(cmd: Option<Command>, encoded: &mut Encoded, finish: &mut Option<bool>) {
    match cmd {
        Some(Command::Inputs(i)) => encoded.push(i),
        Some(Command::Snapshot { frame, bytes }) => encoded.take_snapshot(frame, bytes),
        Some(Command::Finish { completed }) => *finish = Some(completed),
        Some(Command::Stats(s)) => encoded.stats = s,
        Some(Command::Score(s)) => encoded.score = Some(s),
        Some(Command::Live(l, turn)) => encoded.set_live((l, turn)),
        Some(Command::Disconnected(player, reason)) => encoded.disconnect = (player, reason),
        Some(Command::Settings(s)) => encoded.set_settings(s),
        None => *finish = Some(false),
        Some(Command::Header { .. }) | Some(Command::DropConnection) => {}
    }
}

/// Stream over one connection until the match ends or the connection
/// does.
async fn session(
    ws: &mut Socket,
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<Command>,
    encoded: &mut Encoded,
    sent: &mut u32,
    finish: &mut Option<bool>,
    status: &Status,
) -> Outcome {
    use proto::from_server::Which;
    let mut tick = tokio::time::interval(BATCH_INTERVAL);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last_heard = tokio::time::Instant::now();
    let mut last_ping = tokio::time::Instant::now();
    loop {
        let mut due = false;
        tokio::select! {
            cmd = rx.recv(), if finish.is_none() => match cmd {
                Some(Command::DropConnection) => {
                    // As a network failure would: no End, just gone.
                    return Outcome::TestDrop;
                }
                other => take(other, encoded, finish),
            },
            _ = tick.tick() => due = true,
            msg = ws.next() => match msg {
                Some(Ok(msg)) => {
                    last_heard = tokio::time::Instant::now();
                    match decode(&msg) {
                        Some(Which::Viewers(v)) => {
                            status.viewers.store(v.count, Ordering::Relaxed);
                            *status.viewer_names.lock().unwrap() = v.names;
                        }
                        Some(Which::SnapshotWanted(_)) => {
                            log::info!("spectate: the relay wants a snapshot of now");
                            status.wanted.store(true, Ordering::Relaxed);
                        }
                        Some(Which::Ended(e)) => {
                            let reason = proto::from_server::ended::Reason::try_from(e.reason);
                            // The other player's Sango ended it (it got to
                            // the end first): this upload is done too.
                            if reason == Ok(proto::from_server::ended::Reason::HostEnded) {
                                return Outcome::Done;
                            }
                            return Outcome::Fatal(format!("the relay ended the match: {reason:?}"));
                        }
                        Some(Which::Refused(r)) => {
                            let reason = proto::from_server::refused::Reason::try_from(r.reason);
                            return Outcome::Fatal(format!("refused: {reason:?}"));
                        }
                        _ => {}
                    }
                }
                Some(Err(e)) => return Outcome::Lost(format!("{e}")),
                None => return Outcome::Lost("closed".into()),
            },
        }
        if due {
            let now = tokio::time::Instant::now();
            if now - last_heard > SILENCE_LIMIT {
                return Outcome::Lost("no answer from the relay".into());
            }
            if now - last_ping >= PING_INTERVAL {
                last_ping = now;
                if let Err(e) = ws.send(encode(proto::to_server::Which::Ping(proto::to_server::Ping {}))).await {
                    return Outcome::Lost(format!("send: {e}"));
                }
            }
        }
        // Batches go out on the tick, and at once when the match ends.
        if (due || finish.is_some()) && *sent < encoded.frames() {
            for batch in encoded.batches_from(*sent) {
                let frames = batch.frame_count;
                if let Err(e) = ws.send(encode(proto::to_server::Which::Inputs(batch))).await {
                    return Outcome::Lost(format!("send: {e}"));
                }
                *sent += frames;
            }
        }
        // The score, when it changed.
        if encoded.score.is_some() && encoded.score != encoded.score_sent {
            let rounds_won = encoded.score.unwrap().to_vec();
            if let Err(e) = ws.send(encode(proto::to_server::Which::Score(proto::to_server::Score { rounds_won }))).await {
                return Outcome::Lost(format!("send: {e}"));
            }
            encoded.score_sent = encoded.score;
        }
        // HP and Noise, when new.
        if !encoded.live_sent {
            if let Some((players, turn)) = encoded.live.clone() {
                if let Err(e) = ws.send(encode(proto::to_server::Which::Live(proto::to_server::Live { players, turn }))).await {
                    return Outcome::Lost(format!("send: {e}"));
                }
            }
            encoded.live_sent = true;
        }
        // The local player's spectator settings, when changed.
        if !encoded.settings_sent {
            if let Some(settings) = encoded.settings.clone() {
                if let Err(e) = ws.send(encode(proto::to_server::Which::Settings(settings))).await {
                    return Outcome::Lost(format!("send: {e}"));
                }
            }
            encoded.settings_sent = true;
        }
        // A snapshot goes out a piece per pass, between the inputs, so
        // a few megabytes never hold up a second of ticks.
        if finish.is_none() {
            if let Some(piece) = encoded.next_snapshot_piece() {
                let len = piece.data.len();
                if let Err(e) = ws.send(encode(proto::to_server::Which::Snapshot(piece))).await {
                    return Outcome::Lost(format!("send: {e}"));
                }
                encoded.snapshot_sent += len;
            }
        }
        if let Some(completed) = *finish {
            if let Err(e) = ws
                .send(encode(proto::to_server::Which::End(proto::to_server::End {
                    completed,
                    stats: encoded.stats.clone(),
                    disconnected: encoded.disconnect.0.map_or(0, |player| player + 1),
                    disconnect_reason: encoded.disconnect.1 as i32,
                })))
                .await
            {
                return Outcome::Lost(format!("send: {e}"));
            }
            // Done only once the relay says the match ended: a connection
            // that goes at this point may have taken the last inputs and
            // the End with it, and resuming resends whatever the relay
            // lacks, then the End again.
            let confirmed = tokio::time::timeout(END_CONFIRM_TIMEOUT, async {
                while let Some(msg) = ws.next().await {
                    match msg {
                        Ok(msg) => {
                            if let Some(Which::Ended(_)) = decode(&msg) {
                                return true;
                            }
                        }
                        Err(_) => return false,
                    }
                }
                false
            })
            .await;
            return match confirmed {
                Ok(true) => {
                    let _ = ws.close(None).await;
                    Outcome::Done
                }
                Ok(false) => Outcome::Lost("closed before the relay confirmed the end".into()),
                Err(_) => Outcome::Lost("the relay didn't confirm the end".into()),
            };
        }
    }
}

/// Snapshot pieces, well under the relay's message limit.
const SNAPSHOT_PIECE: usize = 512 * 1024;

/// How long to wait for the relay to confirm the match's end.
const END_CONFIRM_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// How long the stream keeps trying to resume, inside the relay's 30 s
/// grace period for a host.
const RESUME_WINDOW: std::time::Duration = std::time::Duration::from_secs(25);

/// Why the match couldn't be resumed.
enum Gone {
    /// The relay doesn't have it (any more), or didn't answer in time:
    /// bring it back ([`restore_match`]).
    Missing(String),
    /// The relay refused otherwise.
    Fatal(String),
}

/// Come back to the match with the resume token, retrying until
/// [`RESUME_WINDOW`] runs out. The match goes on meanwhile: its ticks
/// keep queueing in `rx` and are taken in here. Hands back the new
/// socket and the frame to resend from.
async fn reconnect(
    config: &Config,
    match_id: &str,
    token: &str,
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<Command>,
    encoded: &mut Encoded,
    finish: &mut Option<bool>,
) -> Result<(Socket, u32), Gone> {
    let deadline = tokio::time::Instant::now() + RESUME_WINDOW;
    let timed_out = || Gone::Missing("could not reconnect in time".into());
    let mut wait = std::time::Duration::from_millis(500);
    loop {
        let attempt = resume(config, match_id, token);
        tokio::pin!(attempt);
        let result = loop {
            tokio::select! {
                r = &mut attempt => break r,
                cmd = rx.recv(), if finish.is_none() => take(cmd, encoded, finish),
                _ = tokio::time::sleep_until(deadline) => return Err(timed_out()),
            }
        };
        match result {
            Ok(v) => return Ok(v),
            Err(Resume::NotFound) => return Err(Gone::Missing("the relay doesn't have it".into())),
            Err(Resume::Fatal(why)) => return Err(Gone::Fatal(why)),
            Err(Resume::Retry(why)) => log::info!("spectate: resume attempt failed ({why}); retrying"),
        }
        let pause = tokio::time::sleep(wait);
        tokio::pin!(pause);
        loop {
            tokio::select! {
                _ = &mut pause => break,
                cmd = rx.recv(), if finish.is_none() => take(cmd, encoded, finish),
                _ = tokio::time::sleep_until(deadline) => return Err(timed_out()),
            }
        }
        wait = (wait * 2).min(std::time::Duration::from_secs(4));
    }
}

/// How often a match the relay lost is offered again, until it answers.
pub const RESTORE_EVERY: std::time::Duration = std::time::Duration::from_secs(10);
/// How long after the match ended the stream still tries to bring it
/// back (so viewers and the list get how it ended).
const RESTORE_AFTER_END: std::time::Duration = std::time::Duration::from_secs(60);

/// What bringing a match back needs from its first start.
struct Restore<'a> {
    header: &'a [u8],
    sender: u32,
    token: &'a str,
    started_at_ms: u64,
}

/// Bring back a match the relay lost: start it again under its code with
/// the resume token and its first start time, now and then every
/// [`RESTORE_EVERY`], while the match goes on (its ticks are taken in
/// here) and until [`RESTORE_AFTER_END`] after it ended. Hands back the
/// new socket and the frame to send from: 0 (the relay has nothing), or
/// where the relay's copy ends if it still had the match.
async fn restore_match(
    config: &Config,
    restore: Restore<'_>,
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<Command>,
    encoded: &mut Encoded,
    finish: &mut Option<bool>,
) -> Result<(Socket, u32), String> {
    let mut ended_at: Option<tokio::time::Instant> = None;
    loop {
        if finish.is_some() {
            let at = *ended_at.get_or_insert_with(tokio::time::Instant::now);
            if at.elapsed() > RESTORE_AFTER_END {
                return Err("the relay lost the match and didn't come back before it ended".into());
            }
        }
        let attempt = tokio::time::timeout(
            CONNECT_TIMEOUT,
            open(config, restore.header, restore.sender, Some((restore.token, restore.started_at_ms))),
        );
        tokio::pin!(attempt);
        let result = loop {
            tokio::select! {
                r = &mut attempt => break r,
                cmd = rx.recv(), if finish.is_none() => take(cmd, encoded, finish),
            }
        };
        match result {
            Ok(Ok(opened)) => {
                log::info!("spectate: match brought back");
                return Ok((opened.ws, opened.resumed_at.unwrap_or(0)));
            }
            Ok(Err(OpenError::Refused(why))) => return Err(format!("could not bring the match back: {why}")),
            Ok(Err(OpenError::Retry(why))) => log::info!("spectate: bringing the match back failed ({why}); trying again"),
            Err(_) => log::info!("spectate: bringing the match back timed out; trying again"),
        }
        let pause = tokio::time::sleep(RESTORE_EVERY);
        tokio::pin!(pause);
        loop {
            tokio::select! {
                _ = &mut pause => break,
                cmd = rx.recv(), if finish.is_none() => take(cmd, encoded, finish),
            }
        }
    }
}

enum Resume {
    /// Worth another try (the network, most likely).
    Retry(String),
    /// The relay doesn't have the match.
    NotFound,
    /// The relay said no (the token is wrong).
    Fatal(String),
}

async fn resume(config: &Config, match_id: &str, token: &str) -> Result<(Socket, u32), Resume> {
    use proto::from_server::Which;
    let (mut ws, _) = tokio::time::timeout(CONNECT_TIMEOUT, tokio_tungstenite::connect_async(host_url(&config.endpoint)))
        .await
        .map_err(|_| Resume::Retry("timed out".into()))?
        .map_err(|e| Resume::Retry(format!("connect: {e}")))?;
    ws.send(encode(proto::to_server::Which::Resume(proto::to_server::Resume {
        resume_token: token.to_string(),
        match_id: match_id.to_string(),
    })))
    .await
    .map_err(|e| Resume::Retry(format!("send: {e}")))?;
    while let Some(msg) = ws.next().await {
        let msg = msg.map_err(|e| Resume::Retry(format!("{e}")))?;
        match decode(&msg) {
            Some(Which::Resumed(r)) => return Ok((ws, if r.has_inputs { r.next_frame } else { 0 })),
            Some(Which::Refused(r)) => {
                let reason = proto::from_server::refused::Reason::try_from(r.reason);
                if reason == Ok(proto::from_server::refused::Reason::NotFound) {
                    return Err(Resume::NotFound);
                }
                return Err(Resume::Fatal(format!("resume refused: {reason:?}")));
            }
            _ => {}
        }
    }
    Err(Resume::Retry("closed before resuming".into()))
}
