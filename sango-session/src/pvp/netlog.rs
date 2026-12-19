//! The netplay log: what the network and the simulation did during a
//! match, one line a second, plus a line for every slow tick. Always on
//! when the host names a directory ([`crate::diag::set_netplay_log_dir`]),
//! so a player can send it in after a match that felt wrong.
//!
//! One file per match, `netplay_<local date time>_p<player>.log`, plain
//! text: `#` lines say what the match was and what each column means,
//! `S` lines are one-second summaries, `SLOW` lines are single ticks
//! that took longer than a frame, and `E` lines are events (the
//! connection path changing, a stall, the end). Only the newest
//! [`KEEP_FILES`] logs are kept.

use std::io::Write as _;
use std::time::Instant;

/// Logs kept in the directory; older ones are deleted as a new one opens.
const KEEP_FILES: usize = 40;

/// A tick slower than this gets a line of its own (one 60 Hz frame).
const SLOW_TICK_US: u64 = 16_700;

/// What a match is, for the log's first lines.
pub(super) struct Header {
    pub(super) local_player: usize,
    pub(super) games: [String; 2],
    pub(super) frame_delay: u32,
    pub(super) match_type: (u8, u8),
}

/// An E line's words for the display renderer (it draws the shown
/// frames), logged whenever the match applies one.
pub(super) fn display_renderer_event(r: sango_match::DisplayRenderer) -> String {
    format!(
        "display renderer {:?} at {}x (output {}x, hires coordinates {}, better polygons {})",
        r.kind,
        r.scale,
        if r.output_scale == 0 { r.scale } else { r.output_scale },
        r.hires_coordinates,
        r.better_polygons
    )
}

/// One tick, as the drive loop saw it.
pub(super) struct Tick {
    pub(super) tick: u32,
    /// When the tick started and the time spent in `advance`, and in the
    /// whole tick through handing the frame over, µs.
    pub(super) start: Instant,
    pub(super) advance_us: u64,
    pub(super) total_us: u64,
    /// Remote inputs ingested this tick.
    pub(super) received: u32,
    /// Local inputs not yet matched by a remote one (how far the remote
    /// input trails), after this tick.
    pub(super) queue_len: u32,
    pub(super) skew: i32,
    pub(super) depth: u32,
    pub(super) local_keys: u32,
    pub(super) frame_delay: u32,
    pub(super) fps_target: f32,
    pub(super) work: sango_match::Work,
    /// Remote inputs whose keys differed from the one before, this tick.
    pub(super) remote_changes: u32,
    /// The clock sync after this tick: tick phase and true round trip, µs,
    /// and the pacer's period factor.
    pub(super) phase_us: Option<f32>,
    pub(super) rtt_true_us: Option<f32>,
    pub(super) period_scale: f64,
    /// The deepest guess the drive loop allowed this tick, and the peer's
    /// normal arrival it came from (the median lead on arrival ticks), while
    /// known.
    pub(super) guess_cap: u32,
    pub(super) arrival_lead: Option<f32>,
}

#[derive(Default)]
struct Window {
    ticks: u32,
    advance_sum: u64,
    advance_max: u64,
    total_sum: u64,
    total_max: u64,
    slow: u32,
    gap_max: u64,
    rollbacks: u32,
    depth_sum: u32,
    depth_max: u32,
    received: u32,
    received_max: u32,
    starved: u32,
    arrival_gap_max: u64,
    queue_min: u32,
    queue_max: u32,
    queue_sum: u64,
    skew_min: i32,
    skew_max: i32,
    local_changes: u32,
    remote_changes: u32,
    stalled: u32,
    paused: u32,
    work: sango_match::Work,
    ping_min: Option<u32>,
    ping_max: u32,
}

pub(super) struct NetLog {
    out: std::io::BufWriter<std::fs::File>,
    opened: Instant,
    window_start: Instant,
    window: Window,
    last_start: Option<Instant>,
    last_arrival: Option<Instant>,
    last_local_keys: u32,
    redos_at_start: u64,
    redos_seen: u64,
    path: Option<(String, String)>,
}

fn add_work(into: &mut sango_match::Work, w: &sango_match::Work) {
    into.steps += w.steps;
    into.step_us += w.step_us;
    into.step_max_us = into.step_max_us.max(w.step_max_us);
    into.saves += w.saves;
    into.save_us += w.save_us;
    into.save_max_us = into.save_max_us.max(w.save_max_us);
    into.loads += w.loads;
    into.load_us += w.load_us;
    into.load_max_us = into.load_max_us.max(w.load_max_us);
    into.drawn_steps += w.drawn_steps;
    into.drawn_step_us += w.drawn_step_us;
    into.prep_steps += w.prep_steps;
    into.prep_step_us += w.prep_step_us;
    into.drawn_core_us += w.drawn_core_us;
    into.drawn_present_us += w.drawn_present_us;
    into.drawn_gpu_wait_us += w.drawn_gpu_wait_us;
}

fn ms(us: u64) -> f64 {
    us as f64 / 1000.0
}

/// Delete all but the newest `keep - 1` netplay logs, making room for one.
fn prune(dir: &std::path::Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut logs: Vec<_> = entries
        .filter_map(|e| e.ok())
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.starts_with("netplay_") && name.ends_with(".log")
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    logs.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in logs.into_iter().skip(keep.saturating_sub(1)) {
        let _ = std::fs::remove_file(path);
    }
}

impl NetLog {
    pub(super) fn open(header: &Header) -> Option<NetLog> {
        let (dir, app_version) = crate::diag::netplay_log_dir()?;
        if let Err(e) = std::fs::create_dir_all(dir) {
            log::warn!("netplay log: can't make {}: {e}", dir.display());
            return None;
        }
        prune(dir, KEEP_FILES);
        let now = chrono::Local::now();
        let path = dir.join(format!(
            "netplay_{}_p{}.log",
            now.format("%Y-%m-%d_%H-%M-%S"),
            header.local_player + 1
        ));
        let file = match std::fs::File::create(&path) {
            Ok(f) => f,
            Err(e) => {
                log::warn!("netplay log: can't create {}: {e}", path.display());
                return None;
            }
        };
        log::info!("netplay log: {}", path.display());
        let mut out = std::io::BufWriter::new(file);
        let redos = sango_match::diag::SNAPSHOT_REDOS.load(std::sync::atomic::Ordering::Relaxed);
        let _ = writeln!(out, "# Sango netplay log, version {app_version}");
        let _ = writeln!(out, "# started {}", now.format("%Y-%m-%d %H:%M:%S %:z"));
        let _ = writeln!(
            out,
            "# you are P{}; P1 {}; P2 {}; match type {:?}; frame delay {} at start",
            header.local_player + 1,
            header.games[0],
            header.games[1],
            header.match_type,
            header.frame_delay
        );
        let _ = writeln!(out, "# os {} {}, {} cpus", std::env::consts::OS, std::env::consts::ARCH, std::thread::available_parallelism().map_or(0, |n| n.get()));
        let _ = writeln!(out, "# machine {}", crate::diag::netplay_machine());
        let _ = writeln!(
            out,
            "# S columns: S secs ticks tick_avg_ms tick_max_ms advance_avg_ms advance_max_ms slow_ticks tick_gap_max_ms \
             ping_ms ping_min_ms ping_max_ms ping_median_ms rollbacks depth_avg depth_max \
             remote_received remote_max_per_tick ticks_without_remote remote_gap_max_ms \
             lead_min lead_avg lead_max skew_min skew_max local_changes remote_changes \
             steps step_avg_ms step_max_ms saves save_avg_ms save_max_ms loads load_max_ms \
             snapshot_redos stalled_ticks paused_ticks frame_delay fps_target              drawn_steps drawn_step_avg_ms rerun_step_avg_ms load_avg_ms \
             phase_ms rtt_true_ms period_trim_ppm prep_steps prep_step_avg_ms guess_cap arrival_lead              drawn_core_ms drawn_present_ms drawn_gpu_wait_ms"
        );
        let _ = writeln!(
            out,
            "# ping columns: the clock sync's round trip of single input seqs (no tick wait on either side),              the NTP one before it has them; logs without the phase_ms column hold the ack round trip"
        );
        let _ = writeln!(
            out,
            "# SLOW columns: SLOW secs tick total_ms advance_ms depth steps step_ms saves save_ms loads load_ms received lead skew snapshot_redos"
        );
        let _ = writeln!(
            out,
            "# stalled_ticks: ticks the match held at the guess-ahead cap: the peer's inputs more than {} ticks later than their normal arrival (or 10 ticks while the peer is alive but not ticking), or the peer over 3 ticks behind in wall time; guess_cap: the deepest guess then allowed past the peer's last input ({}..={}, the frame delay taken off), arrival_lead: the normal arrival it came from, the mean of both sides' leads in ticks (nan while learning); E lines say holds of 200 ms or more (and which rule held), and a desync check that failed",
            super::LATE_HOLD_TICKS,
            super::GUESS_AHEAD_CAP,
            super::GUESS_AHEAD_CEILING
        );
        let _ = writeln!(
            out,
            "# in-match datagrams: each sent twice, the copy half a tick later; protocol {:#x}",
            sango_net_protocol::PROTOCOL_VERSION
        );
        let _ = out.flush();
        let opened = Instant::now();
        Some(NetLog {
            out,
            opened,
            window_start: opened,
            window: Window {
                queue_min: u32::MAX,
                skew_min: i32::MAX,
                skew_max: i32::MIN,
                ..Window::default()
            },
            last_start: None,
            last_arrival: None,
            last_local_keys: 0,
            redos_at_start: redos,
            redos_seen: redos,
            path: None,
        })
    }

    fn secs(&self) -> f64 {
        self.opened.elapsed().as_secs_f64()
    }

    /// An event line.
    pub(super) fn event(&mut self, what: &str) {
        let secs = self.secs();
        let _ = writeln!(self.out, "E {secs:.3} {what}");
    }

    /// The drive loop held without advancing: the peer is too far behind.
    pub(super) fn stalled(&mut self) {
        self.window.stalled += 1;
    }

    /// The drive loop held while the link reconnects.
    pub(super) fn paused(&mut self) {
        self.window.paused += 1;
    }

    /// A tick advanced. `link` gives the ping and the path once a second.
    pub(super) fn tick(&mut self, t: Tick, link: &sango_net::link::Link) {
        let w = &mut self.window;
        w.ticks += 1;
        w.advance_sum += t.advance_us;
        w.advance_max = w.advance_max.max(t.advance_us);
        w.total_sum += t.total_us;
        w.total_max = w.total_max.max(t.total_us);
        if let Some(last) = self.last_start {
            w.gap_max = w.gap_max.max(t.start.duration_since(last).as_micros() as u64);
        }
        self.last_start = Some(t.start);
        if t.depth > 0 {
            w.rollbacks += 1;
            w.depth_sum += t.depth;
            w.depth_max = w.depth_max.max(t.depth);
        }
        w.received += t.received;
        w.received_max = w.received_max.max(t.received);
        if t.received == 0 {
            w.starved += 1;
        } else {
            if let Some(last) = self.last_arrival {
                w.arrival_gap_max = w.arrival_gap_max.max(t.start.duration_since(last).as_micros() as u64);
            }
            self.last_arrival = Some(t.start);
        }
        w.queue_min = w.queue_min.min(t.queue_len);
        w.queue_max = w.queue_max.max(t.queue_len);
        w.queue_sum += t.queue_len as u64;
        w.skew_min = w.skew_min.min(t.skew);
        w.skew_max = w.skew_max.max(t.skew);
        if t.local_keys != self.last_local_keys {
            w.local_changes += 1;
            self.last_local_keys = t.local_keys;
        }
        w.remote_changes += t.remote_changes;
        add_work(&mut w.work, &t.work);
        if let Some(ping) = link.latency_raw() {
            let ping = ping.as_millis() as u32;
            if ping > 0 {
                w.ping_min = Some(w.ping_min.map_or(ping, |m| m.min(ping)));
                w.ping_max = w.ping_max.max(ping);
            }
        }

        let redos = sango_match::diag::SNAPSHOT_REDOS.load(std::sync::atomic::Ordering::Relaxed);
        if t.total_us > SLOW_TICK_US {
            w.slow += 1;
            let secs = self.opened.elapsed().as_secs_f64();
            let _ = writeln!(
                self.out,
                "SLOW {secs:.3} {} {:.2} {:.2} {} {} {:.2} {} {:.2} {} {:.2} {} {} {} {}",
                t.tick,
                ms(t.total_us),
                ms(t.advance_us),
                t.depth,
                t.work.steps,
                ms(t.work.step_us),
                t.work.saves,
                ms(t.work.save_us),
                t.work.loads,
                ms(t.work.load_us),
                t.received,
                t.queue_len,
                t.skew,
                redos - self.redos_seen,
            );
        }
        self.redos_seen = redos;

        if self.window_start.elapsed().as_secs_f64() >= 1.0 {
            self.flush_window(link, &t, redos);
        }
    }

    fn flush_window(&mut self, link: &sango_net::link::Link, t: &Tick, redos: u64) {
        let path = link.path_kinds();
        if path != self.path {
            let what = match &path {
                Some((l, r)) => format!("path local {l} remote {r}{}", if l == "relay" || r == "relay" { " (TURN relay)" } else { "" }),
                None => "path unknown".to_string(),
            };
            self.event(&what);
            self.path = path;
        }
        let secs = self.secs();
        let w = std::mem::replace(
            &mut self.window,
            Window {
                queue_min: u32::MAX,
                skew_min: i32::MAX,
                skew_max: i32::MIN,
                ..Window::default()
            },
        );
        self.window_start = Instant::now();
        let n = w.ticks.max(1) as u64;
        let ping = link.latency_raw().map_or(0, |d| d.as_millis());
        let median = link.latency().map_or(0, |d| d.as_millis());
        let avg = |sum: u64, count: u32| if count == 0 { 0.0 } else { ms(sum) / count as f64 };
        let line = [
            format!("S {secs:.3}"),
            w.ticks.to_string(),
            format!("{:.2}", ms(w.total_sum) / n as f64),
            format!("{:.2}", ms(w.total_max)),
            format!("{:.2}", ms(w.advance_sum) / n as f64),
            format!("{:.2}", ms(w.advance_max)),
            w.slow.to_string(),
            format!("{:.2}", ms(w.gap_max)),
            ping.to_string(),
            w.ping_min.unwrap_or(0).to_string(),
            w.ping_max.to_string(),
            median.to_string(),
            w.rollbacks.to_string(),
            format!("{:.2}", if w.rollbacks == 0 { 0.0 } else { w.depth_sum as f64 / w.rollbacks as f64 }),
            w.depth_max.to_string(),
            w.received.to_string(),
            w.received_max.to_string(),
            w.starved.to_string(),
            format!("{:.2}", ms(w.arrival_gap_max)),
            (if w.queue_min == u32::MAX { 0 } else { w.queue_min }).to_string(),
            format!("{:.2}", w.queue_sum as f64 / n as f64),
            w.queue_max.to_string(),
            (if w.skew_min == i32::MAX { 0 } else { w.skew_min }).to_string(),
            (if w.skew_max == i32::MIN { 0 } else { w.skew_max }).to_string(),
            w.local_changes.to_string(),
            w.remote_changes.to_string(),
            w.work.steps.to_string(),
            format!("{:.2}", avg(w.work.step_us, w.work.steps)),
            format!("{:.2}", ms(w.work.step_max_us)),
            w.work.saves.to_string(),
            format!("{:.2}", avg(w.work.save_us, w.work.saves)),
            format!("{:.2}", ms(w.work.save_max_us)),
            w.work.loads.to_string(),
            format!("{:.2}", ms(w.work.load_max_us)),
            (redos - self.redos_at_start).to_string(),
            w.stalled.to_string(),
            w.paused.to_string(),
            t.frame_delay.to_string(),
            format!("{:.2}", t.fps_target),
            w.work.drawn_steps.to_string(),
            format!("{:.2}", avg(w.work.drawn_step_us, w.work.drawn_steps)),
            format!("{:.2}", avg(w.work.step_us - w.work.drawn_step_us, w.work.steps - w.work.drawn_steps)),
            format!("{:.2}", avg(w.work.load_us, w.work.loads)),
            // The clock sync at the window's last tick: negative trim
            // ticks faster. `nan` while unknown, so every column parses
            // as a number.
            t.phase_us.map_or("nan".to_string(), |p| format!("{:.3}", p / 1000.0)),
            t.rtt_true_us.map_or("nan".to_string(), |r| format!("{:.2}", r / 1000.0)),
            format!("{:.0}", (t.period_scale - 1.0) * 1e6),
            // Of the drawn steps: a rollback's render prep (the re-run of
            // the tick before the presented one).
            w.work.prep_steps.to_string(),
            format!("{:.2}", avg(w.work.prep_step_us, w.work.prep_steps)),
            // The guess-ahead rule at the window's last tick.
            t.guess_cap.to_string(),
            t.arrival_lead.map_or("nan".to_string(), |l| format!("{l:.1}")),
            // A drawn step's time by part (both consoles): in the
            // emulator core (emulation, 2D drawing, handing the 3D to
            // the GPU), presenting after it, and of presenting, waiting
            // for the GPU to finish.
            format!("{:.2}", avg(w.work.drawn_core_us, w.work.drawn_steps)),
            format!("{:.2}", avg(w.work.drawn_present_us, w.work.drawn_steps)),
            format!("{:.2}", avg(w.work.drawn_gpu_wait_us, w.work.drawn_steps)),
        ]
        .join(" ");
        let _ = writeln!(self.out, "{line}");
        self.redos_at_start = redos;
        let _ = self.out.flush();
    }

    /// The match is over.
    pub(super) fn finish(&mut self, how: &str) {
        self.event(how);
        let _ = self.out.flush();
    }
}
