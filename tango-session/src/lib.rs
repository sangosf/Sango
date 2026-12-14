//! Emulator-session machinery, UI-toolkit-agnostic: the session kinds
//! (single-player, live PvP, replay playback), the loops that pace
//! them, and the shared audio stream. Optional live netplay uses
//! the separate `tango-net` transport crate. The host owns everything presentational — views, input
//! mapping, per-session UI state — and drives a session through
//! [`Session`] plus each kind's concrete surface.
//!
//! **Sessions are driven, not self-running.** Each kind exposes a
//! driver whose `tick` advances exactly one emulated frame, and a host
//! decides what turns the crank: on a desktop, a thread per session
//! looping it against the host's own pacer; in a browser, `requestAnimationFrame`
//! and the audio sink's queue reports pumping it from the event loop,
//! where there are no threads to spawn. Nothing below the driver knows
//! which one it is.
//!
//! These drivers compile for native and wasm32. Hosts own persistence
//! through recording and statistics sinks. Disable the default `netplay`
//! feature to use single-player, training, and replays without transport
//! dependencies. Direct UDP transport in `tango-net` remains native-only.

// In a browser the things these `Arc`s hold — the core, the transport —
// are genuinely not `Send`, because the browser's own handles aren't.
// The alternative is cfg-splitting `Arc`/`Rc` through every shared type
// for no gain: wasm is single-threaded, so the atomics cost nothing real.
#![cfg_attr(target_arch = "wasm32", allow(clippy::arc_with_non_send_sync))]

// The session kinds. Each hands a host a [`Drive`] and publishes what
// the host shows; nothing here spawns or sleeps.
/// Live netplay, on the transport below.
///
/// Builds for wasm32: the transport rides a facade that is the
/// browser's own WebRTC, signaling is the browser's own WebSocket, and
/// the waiting goes through [`tango_platform`] rather than a tokio runtime a
/// browser host doesn't have. A browser has played a real match over
/// it; the reconnect path is the one part still unexercised there.
#[cfg(feature = "netplay")]
pub mod pvp;
/// Watching a recorded match.
pub mod replay;
/// One machine, no netplay: the game as a single player rides it.
pub mod singleplayer;
/// A real link battle fought locally against a dummy on the other seat.
pub mod training;

// What they're built out of.
pub mod audio;
mod local;
/// Completion sink for host-owned statistics persistence.
pub mod stats;

/// The joypad bit vocabulary [`Session::set_input`] speaks —
/// re-exported so hosts get the bit names without their own emulator
/// dependency. Engine-neutral: the GBA layout, which the DS extends
/// with X and Y, so one set of names covers both consoles.
pub use tango_match::keys;

/// The input word itself — the joypad bits plus the stylus only a
/// touch-screen console reads — re-exported for the same reason as
/// [`keys`].
pub use tango_match::HostInput;

/// Why a session failed to construct or boot, any kind. One enum for
/// all session kinds: storage, engine boot, replay validation, and transport
/// setup. Hosts choose how to present the failure.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Storage I/O, including creation of a replay recording.
    #[error(transparent)]
    Io(#[from] std::io::Error),

    /// Whatever the engine running a match reported, engine-neutral.
    #[error(transparent)]
    Match(#[from] tango_match::Error),

    /// The netplay handoff's transport bundle failed to assemble.
    #[error(transparent)]
    #[cfg(feature = "netplay")]
    LinkBringUp(#[from] tango_net::link::BringUpError),
    /// A recording the engine can't be configured from.
    #[error(transparent)]
    Replay(#[from] replay::ConfigError),
    /// A side's negotiated settings arrived without game info.
    #[error("{side} settings missing game info")]
    MissingGameInfo { side: &'static str },
}

/// Latency diagnostics' shared clock and the moments only the host side
/// sees: when the local keys last changed, when the host last read a
/// frame (and which), and when it last drew one (and which). Atomic
/// stores on those paths; the PvP driver's timing log (off unless asked
/// for) is the only reader.
pub mod diag {
    use std::sync::atomic::{AtomicU64, Ordering};

    pub(crate) static INPUT_CHANGED_US: AtomicU64 = AtomicU64::new(0);
    pub(crate) static FRAME_READ_US: AtomicU64 = AtomicU64::new(0);
    /// Frames written by the session, the count when the host last read
    /// one, and when the host last drew a new one and its count.
    pub(crate) static FRAME_WRITTEN: AtomicU64 = AtomicU64::new(0);
    pub(crate) static FRAME_READ: AtomicU64 = AtomicU64::new(0);
    pub(crate) static FRAME_DRAWN_US: AtomicU64 = AtomicU64::new(0);
    pub(crate) static FRAME_DRAWN: AtomicU64 = AtomicU64::new(0);
    /// The first window present that carried a newly drawn frame: when
    /// its surface texture was acquired, its commands submitted and its
    /// present returned, and that frame's count ([`FRAME_DRAWN`]).
    pub(crate) static PRESENT_ACQUIRED_US: AtomicU64 = AtomicU64::new(0);
    pub(crate) static PRESENT_SUBMITTED_US: AtomicU64 = AtomicU64::new(0);
    pub(crate) static PRESENT_DONE_US: AtomicU64 = AtomicU64::new(0);
    pub(crate) static PRESENT_FRAME: AtomicU64 = AtomicU64::new(0);
    static PRESENT_CURRENT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

    /// Host-side work for the replay viewer's timing log, per kind: 0 =
    /// reading the session's frames (the UI thread's frame message), 1 =
    /// preparing the main picture on the GPU, 2 = the opponent's. Summed
    /// µs, count and max, reset by each line of the log.
    pub static HOST_WORK: [[AtomicU64; 3]; 3] = [const { [const { AtomicU64::new(0) }; 3] }; 3];

    /// Window presents, per part: 0 = waiting for the surface texture,
    /// 1 = drawing and submitting, 2 = `present`. Summed µs, count and
    /// max, reset by each line of a timing log.
    pub static PRESENT_WORK: [[AtomicU64; 3]; 3] = [const { [const { AtomicU64::new(0) }; 3] }; 3];
    static PRESENT_STAGE_US: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

    /// Host side: note `us` of work of `kind` (see [`HOST_WORK`]).
    pub fn note_host(kind: usize, us: u64) {
        let Some(w) = HOST_WORK.get(kind) else { return };
        w[0].fetch_add(us, Ordering::Relaxed);
        w[1].fetch_add(1, Ordering::Relaxed);
        w[2].fetch_max(us, Ordering::Relaxed);
    }

    static NETPLAY_LOG: std::sync::OnceLock<(std::path::PathBuf, String)> = std::sync::OnceLock::new();

    /// Where the netplay log ([`crate::pvp`]) goes, and the app version
    /// its first line names. Once, at startup; without it no netplay log
    /// is written.
    pub fn set_netplay_log_dir(dir: std::path::PathBuf, app_version: String) {
        let _ = NETPLAY_LOG.set((dir, app_version));
    }

    static NETPLAY_MACHINE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

    /// The CPU and GPU names the netplay log's header gives. Once, at
    /// startup.
    pub fn set_netplay_machine(machine: String) {
        let _ = NETPLAY_MACHINE.set(machine);
    }

    #[allow(dead_code)]
    pub(crate) fn netplay_machine() -> &'static str {
        NETPLAY_MACHINE.get().map_or("?", |m| m.as_str())
    }

    #[allow(dead_code)]
    pub(crate) fn netplay_log_dir() -> Option<(&'static std::path::Path, &'static str)> {
        NETPLAY_LOG.get().map(|(dir, version)| (dir.as_path(), version.as_str()))
    }

    /// Whether the diagnostics logs are on: `SANGO_DIAG_DIR` set, or a
    /// `sango-log.on` file beside the executable. Where they go.
    pub fn log_dir() -> Option<std::path::PathBuf> {
        match std::env::var_os("SANGO_DIAG_DIR") {
            Some(dir) => Some(dir.into()),
            None => {
                let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
                exe_dir.join("sango-log.on").exists().then(|| exe_dir.join("logs"))
            }
        }
    }

    /// Host side: a newly read frame is being drawn now.
    pub fn note_drawn() {
        FRAME_DRAWN_US.store(now_us(), Ordering::Relaxed);
        FRAME_DRAWN.store(FRAME_READ.load(Ordering::Relaxed), Ordering::Relaxed);
    }

    /// Host side: a window present reached `stage` (0 texture acquired, 1
    /// commands submitted, 2 present returned; iced_wgpu's
    /// `present_hook`). The times of the first present after a new frame
    /// was drawn are kept for the timing log.
    pub fn note_present(stage: u8) {
        let now = now_us();
        // Each part's time, for the timing logs: begin -> acquired ->
        // submitted -> presented.
        let part = |i: usize, since: u64| {
            let w = &PRESENT_WORK[i];
            let us = now.saturating_sub(since);
            w[0].fetch_add(us, Ordering::Relaxed);
            w[1].fetch_add(1, Ordering::Relaxed);
            w[2].fetch_max(us, Ordering::Relaxed);
        };
        match stage {
            3 => PRESENT_STAGE_US[0].store(now, Ordering::Relaxed),
            0 => {
                part(0, PRESENT_STAGE_US[0].load(Ordering::Relaxed));
                PRESENT_STAGE_US[1].store(now, Ordering::Relaxed);
            }
            1 => {
                part(1, PRESENT_STAGE_US[1].load(Ordering::Relaxed));
                PRESENT_STAGE_US[2].store(now, Ordering::Relaxed);
            }
            _ => part(2, PRESENT_STAGE_US[2].load(Ordering::Relaxed)),
        }
        match stage {
            3 => {}
            0 | 1 => PRESENT_CURRENT[stage as usize].store(now, Ordering::Relaxed),
            _ => {
                let frame = FRAME_DRAWN.load(Ordering::Relaxed);
                if frame != PRESENT_FRAME.load(Ordering::Relaxed) {
                    PRESENT_ACQUIRED_US.store(PRESENT_CURRENT[0].load(Ordering::Relaxed), Ordering::Relaxed);
                    PRESENT_SUBMITTED_US.store(PRESENT_CURRENT[1].load(Ordering::Relaxed), Ordering::Relaxed);
                    PRESENT_DONE_US.store(now, Ordering::Relaxed);
                    PRESENT_FRAME.store(frame, Ordering::Release);
                }
            }
        }
    }

    /// Wall-clock µs since the Unix epoch, so these times line up with
    /// an outside measurement's (on Windows the system clock is the
    /// precise one, `GetSystemTimePreciseAsFileTime`).
    pub(crate) fn now_us() -> u64 {
        web_time::SystemTime::now()
            .duration_since(web_time::UNIX_EPOCH)
            .map_or(0, |d| d.as_micros() as u64)
    }
}

/// The local player's latest input, shared between a host's event
/// handlers (which overwrite it) and a session's drive loop (which
/// samples it once per tick). A mutex rather than an atomic because a
/// [`HostInput`] no longer fits one word once the stylus is in it, and
/// both sides only ever hold it for a copy.
pub(crate) struct InputCell(std::sync::Mutex<HostInput>);

impl InputCell {
    pub(crate) fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self(std::sync::Mutex::new(HostInput::default())))
    }

    pub(crate) fn store(&self, input: HostInput) {
        let old = std::mem::replace(&mut *self.0.lock().unwrap(), input);
        if old.keys != input.keys {
            diag::INPUT_CHANGED_US.store(diag::now_us(), std::sync::atomic::Ordering::Relaxed);
        }
    }

    pub(crate) fn load(&self) -> HostInput {
        *self.0.lock().unwrap()
    }
}

/// A pause flag a drive thread can block on — flag + condvar instead of
/// a poll-sleep, so a parked loop costs zero wakeups. A pumped host
/// reads the flag and simply doesn't tick; only [`PauseGate::wait`]
/// parks a thread, which is why it's the one native-only part.
///
/// `wait` carries a defensive timeout so a cancellation signalled
/// without a `set(false)` (or a lost notify) degrades to a slow
/// re-check instead of a wedge; cancel paths should still release the
/// gate for a prompt exit.
pub struct PauseGate {
    paused: std::sync::Mutex<bool>,
    unpaused: std::sync::Condvar,
    /// The flag again, read without the lock: the audio thread asks
    /// every fill ([`crate::audio::Stream::held_by`]).
    now: std::sync::atomic::AtomicBool,
}

impl PauseGate {
    /// Upper bound on one `wait` — how long a parked loop can take to
    /// notice out-of-band state (cancellation) nobody notified for.
    #[cfg(not(target_arch = "wasm32"))]
    const DEFENSIVE_TICK: std::time::Duration = std::time::Duration::from_millis(250);

    pub fn new(paused: bool) -> Self {
        Self {
            paused: std::sync::Mutex::new(paused),
            unpaused: std::sync::Condvar::new(),
            now: std::sync::atomic::AtomicBool::new(paused),
        }
    }

    pub fn paused(&self) -> bool {
        self.now.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn set(&self, paused: bool) {
        let mut g = self.paused.lock().unwrap();
        *g = paused;
        self.now.store(paused, std::sync::atomic::Ordering::Relaxed);
        drop(g);
        if !paused {
            self.unpaused.notify_all();
        }
    }

    /// Park until unpaused or the defensive tick elapses (returns
    /// immediately if not paused). Callers loop around this, re-checking
    /// their cancellation flag between waits. A host without threads
    /// polls [`PauseGate::paused`] instead.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn wait(&self) {
        let g = self.paused.lock().unwrap();
        let _ = self
            .unpaused
            .wait_timeout_while(g, Self::DEFENSIVE_TICK, |paused| *paused)
            .unwrap();
    }
}

/// One shared console screen, RGBA8 — a session's emu side writing it
/// and the session reading it back out for the host.
///
/// Sized from the console's own [`ScreenLayout`](tango_match::ScreenLayout)
/// rather than assumed, because a DS shows two screens where a GBA
/// shows one, and the engine is the only thing that knows which. Nothing
/// here converts anything: engines hand the seam RGBA8, so a surface is
/// a buffer and a read is a copy.
///
/// A session builds one per screen it shows: its main display, plus the
/// replay PiP's opponent view. Each starts zeroed, so a fresh session
/// never flashes the previous one's last frame.
///
/// Waking the host is deliberately not part of this: a session can
/// write several screens for one tick (the replay PiP), and it has
/// state worth a repaint that isn't a frame at all, so the wake is the
/// session's ([`Session::wake`]) rather than the surface's.
pub struct Framebuffer(
    std::sync::Mutex<Surface>,
    std::sync::atomic::AtomicU8,
    /// The frame's size at native resolution.
    usize,
    /// Images the host's window made for the console to draw its frames
    /// into on the GPU ([`tango_match::DisplayShare`]), while it offers
    /// some.
    std::sync::Mutex<Option<std::sync::Arc<tango_match::DisplayShare>>>,
);

impl std::fmt::Debug for Framebuffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Framebuffer").field("native_len", &self.2).finish_non_exhaustive()
    }
}

/// What a [`Framebuffer`] holds: the frame up, shared with the host by
/// reference (a display renderer's frame is megabytes), and the frames
/// it put up before, for the emu side to draw into again once the host
/// has let go of them.
struct Surface {
    scale: u32,
    pixels: std::sync::Arc<Vec<u8>>,
    retired: Vec<std::sync::Arc<Vec<u8>>>,
}

/// Frames kept for reuse: the host holds the one on screen and the one
/// before it for a moment; past that a buffer is just dropped.
const RETIRED_KEPT: usize = 2;

impl Framebuffer {
    /// A surface for `layout`'s screens, black until the first frame.
    pub fn new(layout: &tango_match::ScreenLayout) -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self(
            std::sync::Mutex::new(Surface {
                scale: 1,
                pixels: std::sync::Arc::new(vec![0u8; layout.buffer_len()]),
                retired: Vec::new(),
            }),
            std::sync::atomic::AtomicU8::new(0),
            layout.buffer_len(),
            std::sync::Mutex::new(None),
        ))
    }

    /// Emu side: put this frame up. A wrong-sized `pixels` is ignored
    /// — the last good frame stays up rather than tearing the surface.
    pub fn write(&self, pixels: &[u8]) {
        self.write_scaled(1, pixels);
    }

    /// Emu side: put up a frame `scale` times the native size each way
    /// (a display renderer's). Wrong-sized frames are ignored as above.
    pub fn write_scaled(&self, scale: u32, pixels: &[u8]) {
        if scale == 0 || pixels.len() != self.2 * (scale * scale) as usize {
            return;
        }
        let mut vbuf = self.0.lock().unwrap();
        let same = vbuf.scale == scale;
        match std::sync::Arc::get_mut(&mut vbuf.pixels) {
            // Nobody else holds it: overwrite in place.
            Some(px) if same => px.copy_from_slice(pixels),
            _ => vbuf.pixels = std::sync::Arc::new(pixels.to_vec()),
        }
        vbuf.scale = scale;
        diag::FRAME_WRITTEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// Emu side: put `pixels` up by moving its buffer into the surface,
    /// handing back in `pixels` an earlier frame's buffer the host no
    /// longer holds (or an empty one): no copy, and once the buffers go
    /// round, no allocation. A wrong-sized frame is dropped (and left in
    /// `pixels`) as in [`write_scaled`](Self::write_scaled).
    pub fn swap_scaled(&self, scale: u32, pixels: &mut Vec<u8>) {
        if scale == 0 || pixels.len() != self.2 * (scale * scale) as usize {
            return;
        }
        let mut vbuf = self.0.lock().unwrap();
        vbuf.scale = scale;
        let old = std::mem::replace(&mut vbuf.pixels, std::sync::Arc::new(std::mem::take(pixels)));
        vbuf.retired.push(old);
        if let Some(i) = vbuf.retired.iter().position(|b| std::sync::Arc::strong_count(b) == 1) {
            *pixels = std::sync::Arc::try_unwrap(vbuf.retired.swap_remove(i)).unwrap_or_default();
        }
        while vbuf.retired.len() > RETIRED_KEPT {
            vbuf.retired.remove(0);
        }
        diag::FRAME_WRITTEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// Emu side: put up a shared frame (a display renderer's, as the
    /// console holds it). The same frame again changes nothing. `spare`,
    /// when empty, gets back an earlier frame's buffer nobody holds any
    /// more, for a frame the caller has to make itself.
    pub fn put_shared(&self, scale: u32, pixels: std::sync::Arc<Vec<u8>>, spare: &mut Vec<u8>) {
        if scale == 0 || pixels.len() != self.2 * (scale * scale) as usize {
            return;
        }
        let mut vbuf = self.0.lock().unwrap();
        if std::sync::Arc::ptr_eq(&vbuf.pixels, &pixels) {
            return;
        }
        vbuf.scale = scale;
        let old = std::mem::replace(&mut vbuf.pixels, pixels);
        vbuf.retired.push(old);
        if spare.capacity() == 0 {
            if let Some(i) = vbuf.retired.iter().position(|b| std::sync::Arc::strong_count(b) == 1) {
                *spare = std::sync::Arc::try_unwrap(vbuf.retired.swap_remove(i)).unwrap_or_default();
            }
        }
        while vbuf.retired.len() > RETIRED_KEPT {
            vbuf.retired.remove(0);
        }
        diag::FRAME_WRITTEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// Host side: offer images for the console to draw its frames into
    /// on the GPU, or stop (`None`). The console takes them up at its
    /// next frame; until a frame lands in one, frames come as before.
    pub fn set_share(&self, share: Option<std::sync::Arc<tango_match::DisplayShare>>) {
        *self.3.lock().unwrap() = share;
    }

    /// The images on offer (see [`set_share`](Self::set_share)).
    pub fn share(&self) -> Option<std::sync::Arc<tango_match::DisplayShare>> {
        self.3.lock().unwrap().clone()
    }

    /// Host side: a copy of the frame currently up — what
    /// [`Session::frame`] hands out — at native size only.
    pub fn read(&self) -> Vec<u8> {
        let vbuf = self.0.lock().unwrap();
        if vbuf.scale == 1 {
            vbuf.pixels.as_ref().clone()
        } else {
            vec![0; self.2]
        }
    }

    /// Host side: the frame currently up, with its scale. Shared, not
    /// copied: the emu side never writes a buffer the host still holds.
    pub fn read_scaled(&self) -> (u32, std::sync::Arc<Vec<u8>>) {
        use std::sync::atomic::Ordering;
        diag::FRAME_READ_US.store(diag::now_us(), Ordering::Relaxed);
        diag::FRAME_READ.store(diag::FRAME_WRITTEN.load(Ordering::Relaxed), Ordering::Relaxed);
        let vbuf = self.0.lock().unwrap();
        (vbuf.scale, vbuf.pixels.clone())
    }

    /// Emu side: the frame just written's
    /// [`main_engine_upper`](tango_match::Side::main_engine_upper),
    /// kept for the last three frames.
    pub fn push_main_engine(&self, upper: Option<bool>) {
        use std::sync::atomic::Ordering;
        let Some(upper) = upper else { return };
        let old = self.1.load(Ordering::Relaxed);
        self.1
            .store(0x80 | ((old << 1) & 0b110) | upper as u8, Ordering::Relaxed);
    }

    /// Host side: the last three frames' main-engine screens, newest
    /// first, once any was reported.
    pub fn main_engine_history(&self) -> Option<[bool; 3]> {
        let h = self.1.load(std::sync::atomic::Ordering::Relaxed);
        (h & 0x80 != 0).then(|| [h & 1 != 0, h & 2 != 0, h & 4 != 0])
    }
}

/// One emulated frame at a time, for whoever is turning the crank.
///
/// Each session kind that a host drives exposes one of these. The
/// desktop runs it on a thread that sleeps to [`Drive::fps_target`]
/// between ticks; a browser calls `tick` from its event loop, paced by
/// how much audio its sink is short of. The session itself neither
/// spawns nor sleeps — that is the whole point of the split.
///
/// Not `Send`: a browser's driver is full of `Rc`s and never leaves its
/// thread. A host that wants to move one onto a thread asks for `Send`
/// where it spawns.
pub trait Drive {
    /// Advance one emulated frame, publishing whatever it produced.
    /// `false` once the session is over (dropped, ended, or failed) and
    /// there is nothing left to drive.
    fn tick(&mut self) -> bool;

    /// The rate this session wants to run at, in frames per second —
    /// realtime, or faster while the user holds fast-forward. A host
    /// paces to it, and the session's audio stream stretches to match.
    fn fps_target(&self) -> f32;

    /// Replace the local player's input just before the next
    /// [`tick`](Self::tick) samples it, for a host that reads its
    /// controllers on the drive thread so a press is caught as close to
    /// the frame that uses it as it can be. A driver with no local
    /// player ignores it.
    fn set_input(&mut self, _input: HostInput) {}

    /// Pacing beyond the fps target, for a host that sleeps between
    /// ticks: an absolute start for the first tick and a period trim.
    /// Never fed to the audio stream (its pitch follows
    /// [`fps_target`](Self::fps_target) alone).
    fn pace(&self) -> Pace {
        Pace::default()
    }

    /// The deadline the host's pacer set for the coming
    /// [`tick`](Self::tick), told just before it. A driver that doesn't
    /// care ignores it.
    fn set_tick_deadline(&mut self, _at: web_time::Instant) {}

    /// Wind the session down once [`tick`](Self::tick) has reported it
    /// over. A host that drives a session to its end must call this
    /// instead of just dropping it — a PvP match's replay is only
    /// finalized here, and a dropped driver leaves the recording
    /// truncated no matter how cleanly the match ended.
    fn finish(self)
    where
        Self: Sized,
    {
    }
}

/// What [`Drive::pace`] asks of a host's pacer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    /// Sleep to exactly this instant before the first tick it is given
    /// for, instead of to the next slot. A new value restarts the cadence
    /// from it.
    pub start_at: Option<web_time::Instant>,
    /// Factor on the `1 / fps` period (below 1 ticks sooner).
    pub period_scale: f64,
}

impl Pace {
    /// Largest period factor either way a pacer accepts.
    pub const MAX_SCALE_DEVIATION: f64 = 0.01;

    /// The period to the next deadline at `fps`, trimmed. A non-positive
    /// `fps` degrades to 60, a non-finite scale to 1, and the scale is
    /// clamped to [`MAX_SCALE_DEVIATION`](Self::MAX_SCALE_DEVIATION).
    pub fn period(&self, fps: f32) -> std::time::Duration {
        let fps = if fps > 0.0 { fps as f64 } else { 60.0 };
        let scale = if self.period_scale.is_finite() {
            self.period_scale
                .clamp(1.0 - Self::MAX_SCALE_DEVIATION, 1.0 + Self::MAX_SCALE_DEVIATION)
        } else {
            1.0
        };
        std::time::Duration::from_secs_f64(scale / fps)
    }
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            start_at: None,
            period_scale: 1.0,
        }
    }
}

/// A running emulator session — replay playback, single-player, or
/// live PvP. At most one is active at a time (the host holds it as a
/// boxed trait object). The trait is the shared surface the host's
/// tick loop drives without caring which kind is running; kind-specific
/// surface (the replay transport, the PvP telemetry + panels) reaches
/// its concrete session through
/// [`downcast_ref`](dyn Session::downcast_ref) — the `Any`
/// supertrait is what makes that possible.
pub trait Session: std::any::Any {
    /// Local-perspective Game registration for this session. Used by
    /// the host to pull per-game chrome (background image, logo) into
    /// the emulator pane.
    fn local_game(&self) -> &'static tango_gamesupport::Game;

    /// The pixel dimensions of [`frame`](Self::frame)'s buffer — the
    /// console's screens laid out
    /// ([`composite_size`](tango_match::ScreenLayout::composite_size)), so
    /// a host sizes its texture from the session instead of assuming a
    /// shape.
    fn frame_size(&self) -> (u32, u32) {
        self.screen_layout().composite_size()
    }

    /// The screens this session's console presents, which is what
    /// [`frame_size`](Self::frame_size) is a summary of. Required
    /// rather than defaulted to a GBA shape: the frames themselves
    /// come from the engine, so a session reporting a shape its
    /// engine doesn't produce renders every row misaligned.
    fn screen_layout(&self) -> tango_match::ScreenLayout;

    /// Present only these of [`screen_layout`](Self::screen_layout)'s
    /// screens, as a bitmask over its order.
    ///
    /// A host that shows one screen of a two-screen console - the DS
    /// arrangement settings' primary-only - is composing the other for
    /// nobody, and on the DS that is a whole 2D engine. Live, so changing
    /// the setting mid-session takes effect on the next tick, and it
    /// changes nothing about the session but which pixels get drawn.
    ///
    /// The default does nothing, for a session whose engine composes one
    /// screen anyway.
    fn set_displayed_screens(&self, screens: u8) {
        let _ = screens;
    }

    /// This session's current display frame, as RGBA8 (4 bytes per
    /// pixel) — the host uploads it to a GPU texture every repaint, so
    /// it hands back a copy rather than the live surface the emu
    /// thread is writing.
    fn frame(&self) -> Vec<u8>;

    /// The last three frames' main-engine screens, newest first (see
    /// [`Framebuffer::main_engine_history`]): what a host's "auto" DS
    /// screen sizing follows. `None` for a session that doesn't report it.
    fn main_engine_history(&self) -> Option<[bool; 3]> {
        None
    }

    /// [`frame`](Self::frame) at the display renderer's resolution, with
    /// its scale (`1` at native).
    fn frame_scaled(&self) -> (u32, std::sync::Arc<Vec<u8>>) {
        (1, std::sync::Arc::new(self.frame()))
    }

    /// The main screen's surface, where the session's console can take
    /// shared images ([`Framebuffer::set_share`]) to draw its frames
    /// into on the GPU. `None` where frames only come the usual way.
    fn shareable_screen(&self) -> Option<std::sync::Arc<Framebuffer>> {
        None
    }

    /// Draw the presented console with this display renderer: the host's
    /// setting, presentation only, handed over every repaint (cheap; a
    /// session applies changes only). The default does nothing.
    fn set_display_renderer(&self, renderer: tango_match::DisplayRenderer) {
        let _ = renderer;
    }

    /// The display renderer for the other console's picture-in-picture,
    /// sized to the inset as the main one is to the main screens: handed
    /// over just before [`set_display_renderer`](Self::set_display_renderer),
    /// which applies both. The default does nothing.
    fn set_pip_display_renderer(&self, renderer: tango_match::DisplayRenderer) {
        let _ = renderer;
    }

    /// [`pip_frame`](Self::pip_frame) at a display renderer's
    /// resolution: `(scale, pixels)`.
    fn pip_frame_scaled(&self) -> Option<(u32, std::sync::Arc<Vec<u8>>)> {
        self.pip_frame().map(|f| (1, std::sync::Arc::new(f)))
    }

    /// Signalled whenever the host should take another look: a new
    /// frame landed, or state it re-checks on the same beat moved
    /// (`is_ended` after a peer-end packet, a link drop, a reconnect's
    /// give-up bar). The host parks one repaint stream on it, so a
    /// session that has stopped producing frames can still drive its
    /// own teardown. Coalescing — a slow host sees one wake per park,
    /// not a queue — and a wake fired before it parks isn't lost (the
    /// permit is stored). Handed out owned, so that stream can outlive
    /// its borrow of the session.
    fn wake(&self) -> std::sync::Arc<tokio::sync::Notify>;

    /// The other-perspective frame behind the picture-in-picture
    /// inset — `None` except on a replay session with the PiP toggle
    /// on and a frame captured since it was flipped on. Polled per
    /// frame by the host alongside the main [`frame`](Self::frame).
    fn pip_frame(&self) -> Option<Vec<u8>> {
        None
    }

    /// Overwrite the local player's whole input — the joyflag bitmap
    /// (bits from [`keys`]) the configurable input mapping resolved
    /// from every held binding, plus the stylus for a console with a
    /// touch screen. Pushed here on every input event; the session
    /// holds the latest until the next one. Sessions that can only
    /// forward joyflags (netplay's wire speaks nothing else) take the
    /// pad half and drop the stylus. Default no-op: replay playback
    /// feeds recorded input instead.
    fn set_input(&self, _input: HostInput) {}

    /// Drive the session at `factor` × realtime (fast-forward /
    /// slow-mo). Default no-op: PvP runs at its engine's native rate
    /// so both sides stay in sync — no speed control.
    fn set_speed(&self, _factor: f32) {}

    /// Pre-drop teardown. Default no-op — only PvP has any: it cancels
    /// its token so the receive loop announces the quit to the peer
    /// instead of leaving them hanging on a reconnect window. Replay
    /// and single-player sessions cancel their drivers when dropped; the
    /// host joins any threads it started.
    fn request_close(&self) {}

    /// True once the session has ended on its own — currently used
    /// by PvP so a peer-disconnect / comm error tears the session
    /// view down automatically instead of leaving the user staring
    /// at a frozen frame.
    fn is_ended(&self) -> bool {
        false
    }
}

impl dyn Session {
    /// Whether the running session is the concrete kind `T`.
    pub fn is<T: Session>(&self) -> bool {
        (self as &dyn std::any::Any).is::<T>()
    }

    /// The running session as its concrete kind, for kind-specific
    /// surface the shared trait deliberately doesn't carry (the replay
    /// transport, the PvP telemetry).
    pub fn downcast_ref<T: Session>(&self) -> Option<&T> {
        (self as &dyn std::any::Any).downcast_ref()
    }

    /// Mutable twin of [`downcast_ref`](Self::downcast_ref).
    pub fn downcast_mut<T: Session>(&mut self) -> Option<&mut T> {
        (self as &mut dyn std::any::Any).downcast_mut()
    }

    /// Where the session stands on its priming walk, or `None` once it
    /// is simply running (or is a kind that never walks). A failure
    /// comes first, since it outranks the wait it ended.
    pub fn priming(&self) -> Option<Priming> {
        #[cfg(feature = "netplay")]
        if let Some(pvp) = self.downcast_ref::<pvp::PvpSession>() {
            if let Some(error) = pvp.prime_error() {
                return Some(Priming::Failed(error));
            }
            if pvp.is_booting() {
                return Some(Priming::Match);
            }
            return pvp.waiting_for_peer().then_some(Priming::Peer);
        }
        let replay = self.downcast_ref::<replay::ReplaySession>()?;
        if let Some(error) = replay.prime_error() {
            return Some(Priming::Failed(error));
        }
        if replay.is_booting() {
            return Some(Priming::Playback);
        }
        replay.live_joining()
    }
}

/// Where a session is in its priming walk — the seconds of emulation
/// that get a game from power-on to its link battle. Both kinds that
/// walk come up before it runs and show nothing at all while it does,
/// which on a DS-class game is long enough to read as a hang, so hosts
/// draw a notice from this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Priming {
    /// A match's own pair is being booted and primed
    /// (`PvpSession::is_booting`).
    Match,
    /// Ours is primed and the drive loop is idling at the ready gate
    /// for the peer's to get there (`PvpSession::waiting_for_peer`).
    Peer,
    /// A replay's pair is being booted and primed
    /// ([`replay::ReplaySession::is_booting`]).
    Playback,
    /// A live match's viewer, booted, waiting for the snapshot of the
    /// battle to start from.
    LiveLoading,
    /// That viewer, the snapshot loaded, running the moves since it up to
    /// just behind the live edge, unseen and unheard; `since`: when it
    /// began.
    LiveCatchingUp { since: web_time::Instant },
    /// The walk failed, carrying the engine's own reason. Terminal: the
    /// session stays up with nothing to run until the user leaves it.
    Failed(String),
}

impl Priming {
    /// Whether this is a wait that is still going somewhere — which is
    /// also what decides whether a host keeps redrawing for it. A
    /// failure is over; it just hasn't been read yet.
    pub fn in_progress(&self) -> bool {
        !matches!(self, Priming::Failed(_))
    }
}

#[cfg(test)]
mod pace_tests {
    use super::Pace;
    use std::time::Duration;

    #[test]
    fn period_follows_fps_and_scale() {
        let pace = Pace::default();
        assert_eq!(pace.period(50.0), Duration::from_millis(20));
        let faster = Pace {
            period_scale: 0.9975,
            ..Pace::default()
        };
        assert_eq!(faster.period(50.0), Duration::from_secs_f64(0.9975 / 50.0));
    }

    #[test]
    fn period_scale_is_clamped() {
        let wild = Pace {
            period_scale: 2.0,
            ..Pace::default()
        };
        assert_eq!(wild.period(100.0), Duration::from_secs_f64(1.01 / 100.0));
        let nan = Pace {
            period_scale: f64::NAN,
            ..Pace::default()
        };
        assert_eq!(nan.period(100.0), Duration::from_millis(10));
        assert_eq!(Pace::default().period(0.0), Duration::from_secs_f64(1.0 / 60.0));
    }
}
