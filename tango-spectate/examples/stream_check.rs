//! End-to-end check of the streaming side against a running relay:
//! streams a recorded match through the real [`tango_spectate::Streamer`]
//! the way a live match feeds it (header, then one tick at a time from
//! another thread at match pace, then the end), watches it with two
//! viewers (one from the start, one joining halfway), rebuilds what each
//! received into a recording and checks it equals the replay file byte
//! for byte. Also times `push`, the only call the netplay tick makes.
//!
//!   stream_check <relay ws url> <replay>... [--speed N] [--drop-at F]
//!
//! `--speed` plays the ticks N times faster than 60 per second (default
//! 4); `--drop-at F` drops the relay connection after tick F, as a
//! network failure would (the stream must resume and still match).

use futures::{SinkExt, StreamExt};
use prost::Message as _;
use tango_spectate::proto;
use tokio_tungstenite::tungstenite::Message as WsMessage;

struct Args {
    relay: String,
    replays: Vec<std::path::PathBuf>,
    speed: f64,
    drop_at: Option<u32>,
    /// Upload from both players' sides, as Sango does.
    two: bool,
}

fn args() -> Args {
    let mut it = std::env::args().skip(1);
    let relay = it.next().expect("usage: stream_check <relay ws url> <replay>... [--speed N] [--drop-at F]");
    let mut out = Args {
        relay,
        replays: Vec::new(),
        speed: 4.0,
        drop_at: None,
        two: false,
    };
    while let Some(a) = it.next() {
        match a.as_str() {
            "--speed" => out.speed = it.next().unwrap().parse().unwrap(),
            "--drop-at" => out.drop_at = Some(it.next().unwrap().parse().unwrap()),
            "--two" => out.two = true,
            _ => out.replays.push(a.into()),
        }
    }
    out
}

/// What one viewer received, rebuilt.
#[derive(Default)]
struct Received {
    header: Vec<u8>,
    data: Vec<u8>,
    frames: u32,
    contiguous: bool,
    completed: Option<bool>,
    reconnecting_seen: bool,
    back_seen: bool,
    listed: Option<bool>,
    ended_reason: i32,
}

impl Received {
    fn recording(&self) -> Vec<u8> {
        let mut out = self.header.clone();
        out.extend_from_slice(&self.data);
        if self.completed == Some(true) {
            out.push(tango_replay::stream::END_OF_STREAM);
        }
        out
    }
}

async fn watch(relay: &str, match_id: &str) -> Received {
    let url = format!("{}/spectate/watch", relay.trim_end_matches('/'));
    let (mut ws, _) = tokio_tungstenite::connect_async(url).await.expect("viewer connect");
    let join = proto::ToServer {
        which: Some(proto::to_server::Which::Join(proto::to_server::Join {
            password: String::new(),
            from_start: true,
            match_id: match_id.to_string(),
            name: String::new(),
        })),
    };
    ws.send(WsMessage::Binary(join.encode_to_vec())).await.unwrap();
    let mut got = Received {
        contiguous: true,
        ..Default::default()
    };
    while let Some(msg) = ws.next().await {
        let Ok(WsMessage::Binary(b)) = msg else { continue };
        let Some(which) = proto::FromServer::decode(&b[..]).unwrap().which else {
            continue;
        };
        use proto::from_server::Which;
        match which {
            Which::Joined(j) => {
                got.header = j.header;
                got.listed = Some(j.listed);
            }
            Which::Inputs(i) => {
                if i.first_frame != got.frames {
                    got.contiguous = false;
                }
                got.frames = i.first_frame + i.frame_count;
                got.data.extend_from_slice(&i.data);
            }
            Which::HostReconnecting(_) => got.reconnecting_seen = true,
            Which::HostBack(_) => got.back_seen = true,
            Which::Ended(e) => {
                got.completed = Some(e.completed);
                got.ended_reason = e.reason;
                break;
            }
            Which::Refused(r) => panic!("viewer refused: {r:?}"),
            _ => {}
        }
    }
    got
}

/// What Sango's own viewer ([`tango_spectate::watch::Watch`]) handed on.
#[derive(Default)]
struct Watched {
    header: Option<Vec<u8>>,
    ticks: Vec<[tango_replay::stream::Input; 2]>,
    completed: Option<bool>,
    joins: u32,
}

struct Collect(std::sync::Arc<std::sync::Mutex<Watched>>);

impl tango_spectate::watch::WatchSink for Collect {
    fn joined(&mut self, joined: &tango_spectate::watch::Joined) {
        let mut w = self.0.lock().unwrap();
        w.header = Some(joined.header.clone());
        w.joins += 1;
    }
    fn ticks(&mut self, ticks: Vec<[tango_replay::stream::Input; 2]>) {
        self.0.lock().unwrap().ticks.extend(ticks);
    }
    fn ended(&mut self, completed: bool) {
        self.0.lock().unwrap().completed = Some(completed);
    }
}

fn main() {
    let args = args();
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    let mut failures = 0;
    let mut check = |ok: bool, what: String| {
        println!("{} {what}", if ok { "ok  " } else { "FAIL" });
        if !ok {
            failures += 1;
        }
    };

    for path in &args.replays {
        println!("\n-- {}", path.display());
        let file = std::fs::read(path).unwrap();
        let replay = match tango_replay::Replay::decode(&file[..]) {
            Ok(r) => r,
            Err(e) => {
                println!("skip (can't decode: {e})");
                continue;
            }
        };
        let header = tango_replay::encode_header(
            tango_replay::VERSION,
            replay.local_player_index,
            &replay.metadata,
            replay.rng_seed,
            [&replay.srams[0], &replay.srams[1]],
        )
        .unwrap();
        check(
            file.starts_with(&header),
            format!(
                "the header encodes to the file's first {} bytes ({} ticks, completed: {})",
                header.len(),
                replay.inputs.len(),
                replay.is_complete
            ),
        );

        let info = proto::MatchInfo {
            game: "stream_check".into(),
            players: vec![
                proto::Player {
                    name: "local".into(),
                    ..Default::default()
                },
                proto::Player {
                    name: "remote".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let config = || tango_spectate::Config {
            endpoint: args.relay.clone(),
            // The code as both players' Sangos make it, from the
            // recording's own seed. Unlisted, so it stays out of the
            // public list.
            match_id: tango_net_protocol::derive::spectate_code(&replay.rng_seed),
            listed: false,
            info: info.clone(),
            passwords: Default::default(),
            hidden: [true; 2],
            sender_proof: tango_net_protocol::derive::spectate_sender_proof(&replay.rng_seed).to_vec(),
        };
        let (mut streamer, status) = tango_spectate::Streamer::new(rt.handle(), config());
        // With --two, the other player's Sango uploads the same match.
        let other = args.two.then(|| {
            let other_header = tango_replay::encode_header(
                tango_replay::VERSION,
                1 - replay.local_player_index,
                &replay.metadata,
                replay.rng_seed,
                [&replay.srams[0], &replay.srams[1]],
            )
            .unwrap();
            let (s, st) = tango_spectate::Streamer::new(rt.handle(), config());
            (s, st, other_header)
        });
        let other_status = other.as_ref().map(|(_, st, _)| st.clone());
        let p1_header = other
            .as_ref()
            .and_then(|(_, _, h)| (replay.local_player_index == 1).then(|| h.clone()));
        // Viewers see the match from P1's side: with both uploading, the
        // relay keeps P1's header, the file's with P1 as the local player.
        let file = match &p1_header {
            Some(h) => [h.as_slice(), &file[h.len()..]].concat(),
            None => file,
        };

        // The drive thread's side: header, then ticks at match pace.
        let inputs = replay.inputs.clone();
        let completed = replay.is_complete;
        let tick = std::time::Duration::from_secs_f64(1.0 / (60.0 * args.speed));
        let drop_at = args.drop_at;
        let local_index = replay.local_player_index;
        let mut other = other;
        let feeder = std::thread::spawn(move || {
            streamer.start(header, local_index);
            if let Some((s, _, h)) = other.as_mut() {
                s.start(std::mem::take(h), 1 - local_index);
            }
            let mut push_ns: Vec<u128> = Vec::with_capacity(inputs.len());
            let started = std::time::Instant::now();
            for (n, &i) in inputs.iter().enumerate() {
                let due = started + tick * n as u32;
                if let Some(wait) = due.checked_duration_since(std::time::Instant::now()) {
                    std::thread::sleep(wait);
                }
                let t = std::time::Instant::now();
                streamer.push(i);
                push_ns.push(t.elapsed().as_nanos());
                if let Some((s, _, _)) = other.as_mut() {
                    s.push(i);
                }
                if drop_at == Some(n as u32) {
                    streamer.drop_connection_for_test();
                }
            }
            streamer.finish(completed);
            if let Some((s, _, _)) = other.as_mut() {
                s.finish(completed);
            }
            // Kept until their uploads are done.
            (push_ns, streamer, other)
        });

        // Viewers: one from the start, one halfway.
        let match_id = rt.block_on(async {
            for _ in 0..200 {
                if let Some(id) = status.match_id() {
                    return id;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            panic!("the stream never started: {:?} {:?}", status.state(), status.error());
        });
        let early = rt.spawn({
            let (relay, id) = (args.relay.clone(), match_id.clone());
            async move { watch(&relay, &id).await }
        });
        let half = tick * (replay.inputs.len() as u32 / 2);
        let late = rt.spawn({
            let (relay, id) = (args.relay.clone(), match_id.clone());
            async move {
                tokio::time::sleep(half).await;
                watch(&relay, &id).await
            }
        });
        // Whether the stream was seen reconnecting.
        let watcher = {
            let status = status.clone();
            std::thread::spawn(move || {
                let mut seen = false;
                while status.state() != tango_spectate::State::Ended && status.state() != tango_spectate::State::Stopped {
                    seen |= status.state() == tango_spectate::State::Reconnecting;
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                seen
            })
        };
        // Sango's own viewer, dropped a third of the way in: it must
        // rejoin and still hand on every tick exactly once.
        let watched = std::sync::Arc::new(std::sync::Mutex::new(Watched::default()));
        let (sango_viewer, viewer_status) = tango_spectate::watch::Watch::start(
            rt.handle(),
            tango_spectate::watch::WatchConfig {
                endpoint: args.relay.clone(),
                match_id: match_id.clone(),
                password: String::new(),
                name: String::new(),
            },
            Box::new(Collect(watched.clone())),
        );
        let third = tick * (replay.inputs.len() as u32 / 3);
        std::thread::sleep(third);
        sango_viewer.drop_connection_for_test();
        let mut viewer_reconnected = false;

        let (push_ns, _streamer, _other) = feeder.join().unwrap();
        let (early, late) = rt.block_on(async { (early.await.unwrap(), late.await.unwrap()) });
        for _ in 0..200 {
            viewer_reconnected |= viewer_status.frames() > 0 && watched.lock().unwrap().ticks.len() > 0;
            if watched.lock().unwrap().completed.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        {
            let w = watched.lock().unwrap();
            let mut rebuilt = w.header.clone().unwrap_or_default();
            let mut codec = tango_replay::stream::Writer::new(Vec::new());
            for &t in &w.ticks {
                codec.push(t).unwrap();
            }
            rebuilt.extend_from_slice(codec.get_mut());
            if w.completed == Some(true) {
                rebuilt.push(tango_replay::stream::END_OF_STREAM);
            }
            check(
                w.joins == 1 && w.ticks == replay.inputs,
                format!(
                    "Sango's viewer (dropped and rejoined): {} ticks, each once, equal to the replay's (state {:?})",
                    w.ticks.len(),
                    viewer_status.state()
                ),
            );
            check(w.completed == Some(completed), format!("Sango's viewer: told completed = {completed}"));
            check(rebuilt == file, "Sango's viewer: start data + ticks re-encode to the replay file byte for byte".into());
            check(viewer_reconnected, "Sango's viewer received ticks".into());
        }
        drop(sango_viewer);

        for (who, got) in [("early viewer", &early), ("halfway viewer", &late)] {
            check(
                got.contiguous && got.frames as usize == replay.inputs.len(),
                format!("{who}: {} frames, contiguous (ended: {:?})", got.frames, proto::from_server::ended::Reason::try_from(got.ended_reason)),
            );
            check(got.completed == Some(completed), format!("{who}: told completed = {completed}"));
            check(got.listed == Some(false), format!("{who}: joined an unlisted match with its code"));
            check(
                got.recording() == file,
                format!("{who}: rebuilt recording equals the replay file byte for byte ({} bytes)", file.len()),
            );
        }
        let reconnected = watcher.join().unwrap();
        if args.drop_at.is_some() {
            check(reconnected, "the stream went Reconnecting after the drop".into());
            if args.two {
                check(
                    !early.reconnecting_seen,
                    "early viewer saw no break: the other player's upload carried the match".into(),
                );
            } else {
                check(early.reconnecting_seen && early.back_seen, "early viewer saw the host reconnect and come back".into());
            }
        }
        check(
            status.state() == tango_spectate::State::Ended,
            format!("stream state at the end: {:?} {:?}", status.state(), status.error()),
        );
        if let Some(other) = &other_status {
            check(
                other.state() == tango_spectate::State::Ended && other.match_id().as_deref() == status.match_id().as_deref(),
                format!("the other player's upload joined the same match and ended: {:?} {:?}", other.state(), other.error()),
            );
        }
        let mut sorted = push_ns.clone();
        sorted.sort_unstable();
        let mean = push_ns.iter().sum::<u128>() as f64 / push_ns.len().max(1) as f64;
        let p99 = sorted.get(sorted.len() * 99 / 100).copied().unwrap_or(0);
        let max = sorted.last().copied().unwrap_or(0);
        check(
            p99 < 100_000,
            format!("push() cost: mean {mean:.0} ns, p99 {p99} ns, max {max} ns (one tick is 16.7 ms)"),
        );
    }
    println!("\n{}", if failures == 0 { "all passed".to_string() } else { format!("{failures} failed") });
    std::process::exit(if failures == 0 { 0 } else { 1 });
}
