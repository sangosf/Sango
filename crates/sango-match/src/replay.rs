//! Replaying a recorded match, concretely, over any [`Link`].
//!
//! A recording is the boot configuration plus one continuous run of
//! confirmed `[p0, p1]` input rows. The pair is deterministic, so
//! playback is a linear re-sim: boot, prime, feed the stream — and any
//! recorded tick can be reached by loading the nearest capture at or
//! before it and stepping forward. None of that is engine business:
//! it all runs over the seam's own [`Link`], so an engine contributes
//! exactly one thing — [`ReplayBoot`], booting a primed pair for the
//! recording — and playback, seeking, and the statistics pass come
//! with it, the same way [`Match`](crate::Match) is the one rollback
//! loop over any link and [`Solo`](crate::Solo) the one ride over any
//! console.
//!
//! The host owns the threads (drive loop, prefetcher, seek worker);
//! this module provides the work they do.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::link::Link;
use crate::seek::{SeekChase, SeekController, SeekStep};
use crate::telemetry::TelemetryHandle;

/// Both seats' displays at one captured moment: per-seat RGBA8 frames,
/// empty for a seat that had not drawn yet. What a host is handed when
/// a seek lands or a frame publishes, so it can show pixels without
/// emulating anything.
#[derive(Clone)]
pub struct LiveFrames {
    /// The tick this capture is poised at.
    pub tick: u32,
    /// Per-seat RGBA8 frames; empty for a seat that had not drawn yet.
    pub frames: [Vec<u8>; 2],
}

/// A whole-pair capture poised at a tick: the link's own opaque
/// snapshot plus both seats' rendered frames, so previews and blits
/// never need emulation.
pub struct Capture {
    state: CaptureState,
    /// Both seats' rendered frames at this tick.
    pub frames: LiveFrames,
}

/// A capture's pair state: as the link took it, or packed (the link's
/// own bytes for it, zstd-compressed) to keep a long recording's
/// keyframes in memory at a quarter of the size.
enum CaptureState {
    Live(crate::Snapshot),
    Packed(Vec<u8>),
}

impl Capture {
    pub fn new(snap: crate::Snapshot, frames: LiveFrames) -> Self {
        Capture {
            state: CaptureState::Live(snap),
            frames,
        }
    }

    /// The tick this capture is poised at.
    pub fn tick(&self) -> u32 {
        self.frames.tick
    }

    /// The link snapshot inside, for a harness restoring by hand —
    /// [`Playback::load`] is the normal path. `None` for a packed one.
    pub fn snapshot(&self) -> Option<&crate::Snapshot> {
        match &self.state {
            CaptureState::Live(s) => Some(s),
            CaptureState::Packed(_) => None,
        }
    }

    pub fn is_packed(&self) -> bool {
        matches!(self.state, CaptureState::Packed(_))
    }

    /// The link snapshot inside, for the next capture to write into
    /// ([`Playback::capture_recycled`]). `None` for a packed one.
    pub fn into_snapshot(self) -> Option<crate::Snapshot> {
        match self.state {
            CaptureState::Live(s) => Some(s),
            CaptureState::Packed(_) => None,
        }
    }

    /// This capture packed: `None` when it is packed already or the link
    /// can't encode its snapshots.
    fn pack(&self, link: &dyn Link) -> Option<Capture> {
        let CaptureState::Live(snap) = &self.state else { return None };
        let raw = link.encode_snapshot(snap)?;
        let mut z = zstd::bulk::compress(&raw, KEYFRAME_ZSTD_LEVEL).ok()?;
        // Compressing allocates for the worst case, the whole state's
        // size and more: give back what the packed bytes don't use.
        z.shrink_to_fit();
        Some(Capture {
            state: CaptureState::Packed(z),
            frames: self.frames.clone(),
        })
    }
}

/// zstd level for packed keyframes: fast enough to keep up with a live
/// match's keyframe a second on the pass's thread (tens of ms each).
const KEYFRAME_ZSTD_LEVEL: i32 = 1;
/// Keyframes this close behind the newest one stay unpacked: what a
/// viewer near the live edge (or the end) seeks among most.
const UNPACKED_WINDOW: u32 = 10 * 60;

/// Take a keyframe at most once per this many ticks (two seconds): a
/// seek re-simulates at most this far past its keyframe, traded against
/// one whole-pair capture held per interval for the length of the
/// recording (packed past [`UNPACKED_WINDOW`], ~4 MB each).
pub const KEYFRAME_INTERVAL: u32 = 120;

/// Depth of the [`RewindRing`]'s per-tick window behind the playhead:
/// half a second. Each entry is a whole pair state (~16 MB), so the
/// window is most of what an open replay holds; a step back past it
/// re-simulates from the keyframe before.
pub const REWIND_FRAMES: u32 = 30;

/// Hard cap on rewind-ring entries. The window proper spans
/// `REWIND_FRAMES + 1` ticks behind the anchor; the headroom covers
/// captures left on the far side of it after a seek back, and the cap
/// bounds the ring's memory whatever a chase does.
const REWIND_MAX_ENTRIES: usize = 2 * REWIND_FRAMES as usize + 4;

/// Sparse keyframe store covering the whole replay, shared between the
/// prefetch worker, the drive loop, and the seek chase.
///
/// Generic over what it stores — the seam keeps [`Capture`]s, an
/// engine's probe harness can keep its own richer snapshots — with the
/// tick supplied at insertion.
pub struct SnapshotStore<T = Capture>(Arc<Mutex<BTreeMap<u32, Arc<T>>>>);

impl<T> Default for SnapshotStore<T> {
    fn default() -> Self {
        SnapshotStore(Arc::new(Mutex::new(BTreeMap::new())))
    }
}

impl<T> Clone for SnapshotStore<T> {
    fn clone(&self) -> Self {
        SnapshotStore(self.0.clone())
    }
}

impl<T> SnapshotStore<T> {
    pub fn new() -> Self {
        Self::default()
    }

    /// True if no keyframe exists within [`KEYFRAME_INTERVAL`] at or
    /// before `tick` — capturing here fills a gap.
    pub fn snapshot_needed(&self, tick: u32) -> bool {
        let lo = tick.saturating_sub(KEYFRAME_INTERVAL);
        self.0
            .lock()
            .unwrap()
            .range((std::ops::Bound::Excluded(lo), std::ops::Bound::Included(tick)))
            .next()
            .is_none()
    }

    pub fn push(&self, tick: u32, snap: Arc<T>) {
        self.0.lock().unwrap().insert(tick, snap);
    }

    /// Largest keyframe with `tick <= target`, if any.
    pub fn best_at_or_before(&self, target: u32) -> Option<Arc<T>> {
        self.0
            .lock()
            .unwrap()
            .range(..=target)
            .next_back()
            .map(|(_, s)| s.clone())
    }

    /// Largest keyframe with `lo_exclusive < tick <= hi_inclusive`.
    pub fn best_in_range(&self, lo_exclusive: u32, hi_inclusive: u32) -> Option<Arc<T>> {
        self.0
            .lock()
            .unwrap()
            .range((
                std::ops::Bound::Excluded(lo_exclusive),
                std::ops::Bound::Included(hi_inclusive),
            ))
            .next_back()
            .map(|(_, s)| s.clone())
    }
}

impl SnapshotStore<Capture> {
    /// Keep the keyframes' memory in hand: pack every keyframe more than
    /// [`UNPACKED_WINDOW`] behind the newest one (the link encodes, then
    /// zstd). None is ever dropped, so a seek anywhere re-simulates at
    /// most one keyframe interval. The packing happens outside the
    /// store's lock, one keyframe at a time, so a seek or a preview never
    /// waits long; a replay pass calls this as it lays keyframes.
    pub fn compact(&self, link: &dyn Link) {
        loop {
            let candidate = {
                let map = self.0.lock().unwrap();
                let Some((&newest, _)) = map.last_key_value() else { return };
                map.iter()
                    .find(|(&t, c)| t + UNPACKED_WINDOW < newest && !c.is_packed())
                    .map(|(&t, c)| (t, c.clone()))
            };
            let Some((tick, capture)) = candidate else { break };
            let Some(packed) = capture.pack(link) else { break };
            let mut map = self.0.lock().unwrap();
            // Unless something replaced it meanwhile.
            if map.get(&tick).is_some_and(|c| Arc::ptr_eq(c, &capture)) {
                map.insert(tick, Arc::new(packed));
            }
        }
    }
}

/// Rolling per-tick snapshot window trailing the playhead: every tick the
/// playback pair runs (normal playback and seek chases alike) is
/// captured, so short backward steps land on exact snapshots. Forward
/// playback drags the anchor along and a seek re-anchors it at its
/// target; eviction drops captures that fall behind the window, then
/// whichever end lies farthest from the anchor.
pub struct RewindRing<T = Capture>(Arc<RewindRingInner<T>>);

struct RewindRingInner<T> {
    entries: Mutex<BTreeMap<u32, Arc<T>>>,
    anchor: AtomicU32,
}

impl<T> Default for RewindRing<T> {
    fn default() -> Self {
        RewindRing(Arc::new(RewindRingInner {
            entries: Mutex::new(BTreeMap::new()),
            anchor: AtomicU32::new(0),
        }))
    }
}

impl<T> Clone for RewindRing<T> {
    fn clone(&self) -> Self {
        RewindRing(self.0.clone())
    }
}

impl<T> RewindRing<T> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Re-anchor the window at `tick` (each seek chase's target); normal
    /// playback captures only ever raise it.
    pub fn set_anchor(&self, tick: u32) {
        self.0.anchor.store(tick, Ordering::Release);
    }

    pub fn insert(&self, tick: u32, snap: Arc<T>) {
        // Forward playback drags the anchor along; captures below it
        // (seek catch-up runs) leave it where the chase put it.
        self.0.anchor.fetch_max(tick, Ordering::AcqRel);
        let anchor = self.0.anchor.load(Ordering::Acquire);
        let mut entries = self.0.entries.lock().unwrap();
        entries.insert(tick, snap);
        let keep_from = anchor.saturating_sub(REWIND_FRAMES);
        while let Some((&lo, _)) = entries.first_key_value() {
            if lo < keep_from {
                entries.pop_first();
            } else {
                break;
            }
        }
        while entries.len() > REWIND_MAX_ENTRIES {
            let (&lo, _) = entries.first_key_value().unwrap();
            let (&hi, _) = entries.last_key_value().unwrap();
            if lo.abs_diff(anchor) >= hi.abs_diff(anchor) {
                entries.pop_first();
            } else {
                entries.pop_last();
            }
        }
    }

    /// Take out the entry that an [`insert`](Self::insert) at `tick`
    /// would drop first, if there is one, so the capture for `tick` can
    /// be written into its buffers ([`Capture::into_snapshot`]) instead
    /// of holding one more pair state while it is made: the entry
    /// already at `tick`, else the oldest one behind the window, else
    /// the end the size cap would cut. The insert at `tick` that follows
    /// (under the same hold of the pair, so nothing re-anchors the ring
    /// in between) leaves the ring exactly as it would have been without
    /// this.
    pub fn take_doomed(&self, tick: u32) -> Option<Arc<T>> {
        let anchor = self.0.anchor.load(Ordering::Acquire).max(tick);
        let keep_from = anchor.saturating_sub(REWIND_FRAMES);
        let mut entries = self.0.entries.lock().unwrap();
        if let Some(replaced) = entries.remove(&tick) {
            return Some(replaced);
        }
        let (&lo, _) = entries.first_key_value()?;
        if lo < keep_from {
            return entries.pop_first().map(|(_, s)| s);
        }
        // Nothing falls behind the window, so only the cap can drop one:
        // the far end of the ring with `tick` in it, once full (unless
        // `tick` itself is behind the window, or is that end).
        if tick < keep_from || entries.len() != REWIND_MAX_ENTRIES {
            return None;
        }
        let (&hi, _) = entries.last_key_value().unwrap();
        if lo.min(tick).abs_diff(anchor) >= hi.max(tick).abs_diff(anchor) {
            (lo < tick).then(|| entries.pop_first()).flatten().map(|(_, s)| s)
        } else {
            (hi > tick).then(|| entries.pop_last()).flatten().map(|(_, s)| s)
        }
    }

    pub fn best_at_or_before(&self, target: u32) -> Option<Arc<T>> {
        self.0
            .entries
            .lock()
            .unwrap()
            .range(..=target)
            .next_back()
            .map(|(_, s)| s.clone())
    }

    pub fn best_in_range(&self, lo_exclusive: u32, hi_inclusive: u32) -> Option<Arc<T>> {
        self.0
            .entries
            .lock()
            .unwrap()
            .range((
                std::ops::Bound::Excluded(lo_exclusive),
                std::ops::Bound::Included(hi_inclusive),
            ))
            .next_back()
            .map(|(_, s)| s.clone())
    }
}

/// A recording's input rows, `(p0, p1)` per tick. A finished recording
/// has them all from the start; a live match being spectated grows
/// them as they arrive ([`Self::extend`]) until [`Self::finish`], and
/// whoever plays it waits at the end until then.
pub struct ReplayInputs {
    rows: std::sync::RwLock<Vec<[crate::HostInput; 2]>>,
    complete: AtomicBool,
}

impl ReplayInputs {
    /// A finished recording.
    pub fn complete(rows: Vec<[crate::HostInput; 2]>) -> Self {
        Self {
            rows: std::sync::RwLock::new(rows),
            complete: AtomicBool::new(true),
        }
    }

    /// A recording still arriving, starting with `rows`.
    pub fn growing(rows: Vec<[crate::HostInput; 2]>) -> Self {
        Self {
            rows: std::sync::RwLock::new(rows),
            complete: AtomicBool::new(false),
        }
    }

    pub fn len(&self) -> usize {
        self.rows.read().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, tick: usize) -> Option<[crate::HostInput; 2]> {
        self.rows.read().unwrap().get(tick).copied()
    }

    /// Every row so far, copied.
    pub fn snapshot(&self) -> Vec<[crate::HostInput; 2]> {
        self.rows.read().unwrap().clone()
    }

    /// More rows of a growing recording.
    pub fn extend(&self, rows: impl IntoIterator<Item = [crate::HostInput; 2]>) {
        self.rows.write().unwrap().extend(rows);
    }

    /// No more rows will come.
    pub fn finish(&self) {
        self.complete.store(true, Ordering::Release);
    }

    pub fn is_complete(&self) -> bool {
        self.complete.load(Ordering::Acquire)
    }
}

/// The playback pair: a booted, primed link plus the recorded input
/// stream and a cursor. [`Replay`] wraps it in a mutex — the drive
/// loop, the seek chase, and the audio pull interleave on that lock.
pub struct Playback {
    link: Box<dyn Link>,
    inputs: Arc<ReplayInputs>,
    cursor: u32,
    /// Optional reading end of the link's per-tick observations. Replay
    /// viewers attach it so presentation can react to live game state.
    telemetry: Option<TelemetryHandle>,
    /// Backend tick convention, learned from the first observation. See
    /// [`Self::either_player_in_custom_screen`].
    telemetry_cursor_offset: Option<u32>,
    /// Per seat: the composite native frame size while a display renderer
    /// draws it ([`Self::set_display_renderer`]). Such a seat's own
    /// software picture goes dark, so its native frames are the display
    /// renderer's, shrunk to this size.
    display: [Option<(u32, u32)>; 2],
    /// Where the played seat's sound goes, once a host has asked for
    /// any ([`Replay::play_audio`]). Pumped at the end of every step,
    /// while the pair is still in hand — a seek chase holds this lock
    /// for whole slices at a time, so a sound callback reaching for it
    /// would find it busy exactly when there is the most to play.
    audio: Option<crate::audio::Pump>,
}

/// How far back a paused redraw starts when a display renderer was just
/// set or changed: far enough for frames drawn with it to come out
/// (melonDS holds the last frame until three have been drawn with new
/// settings, and reads each back a frame later).
pub const SETTLE_LEAD: u32 = 6;

/// The same with nothing to settle: a display renderer's picture is read
/// back a frame late.
const REDRAW_LEAD: u32 = 2;

impl Playback {
    /// Take the wheel of a booted pair, poised at tick 0.
    pub fn new(link: Box<dyn Link>, inputs: Arc<ReplayInputs>) -> Self {
        Playback {
            link,
            inputs,
            cursor: 0,
            telemetry: None,
            telemetry_cursor_offset: None,
            display: [None; 2],
            audio: None,
        }
    }

    /// Draw `seat`'s picture with `renderer` from here on, presentation
    /// only ([`Side::set_display_renderer`](crate::Side::set_display_renderer)).
    /// `native` is the seat's composite frame size at native resolution
    /// ([`ScreenLayout::composite_size`](crate::ScreenLayout::composite_size)),
    /// which is what its captures stay at. `false` where the engine can't,
    /// which leaves the seat native.
    pub fn set_display_renderer(&mut self, seat: usize, renderer: crate::DisplayRenderer, native: (u32, u32)) -> bool {
        let ok = self.link.side(seat).set_display_renderer(renderer);
        self.display[seat] = (ok && renderer.kind != crate::DisplayRendererKind::Native).then_some(native);
        ok
    }

    /// `seat`'s [`Side::set_display_share`](crate::Side::set_display_share).
    pub fn set_display_share(&mut self, seat: usize, share: Option<std::sync::Arc<crate::DisplayShare>>) {
        self.link.side(seat).set_display_share(share);
    }

    /// Draw `seat`'s picture or not ([`Side::set_render`](crate::Side::set_render)):
    /// presentation only, the console runs the same either way; a display
    /// renderer is kept, idle, while off.
    pub fn set_seat_render(&mut self, seat: usize, on: bool) {
        self.link.side(seat).set_render(on);
    }

    /// Make `seat`'s sound for the host or not ([`Side::set_host_audio`](crate::Side::set_host_audio)):
    /// off for a seat whose sound nobody will use, which saves its
    /// synthesis. Host-side only, the console runs the same either way.
    pub fn set_seat_host_audio(&mut self, seat: usize, on: bool) {
        self.link.side(seat).set_host_audio(on);
    }

    /// Both consoles' [`Side::set_display_paced`](crate::Side::set_display_paced).
    fn set_paced(&mut self, paced: bool) {
        for seat in 0..2 {
            self.link.side(seat).set_display_paced(paced);
        }
    }

    /// Whether `seat`'s picture is at its renderer's resolution yet: a
    /// display renderer just set draws its first frame a moment later
    /// (compiling its shaders), the native picture meanwhile; one just
    /// changed (another resolution: a swap between the main view and the
    /// opponent's inset) keeps its last frame up until the new settings
    /// have settled, a few ticks on, so its frames are not its own yet.
    pub fn display_ready(&mut self, seat: usize) -> bool {
        self.display[seat].is_none() || self.link.side(seat).has_display_frame()
    }

    /// `seat`'s display at the display renderer's resolution: `(scale,
    /// pixels)`, see [`Side::frame_scaled`](crate::Side::frame_scaled).
    pub fn frame_scaled(&mut self, seat: usize) -> Option<(u32, Vec<u8>)> {
        self.link.side(seat).frame_scaled()
    }

    /// [`frame_scaled`](Self::frame_scaled) into `out`, reusing it.
    pub fn frame_scaled_into(&mut self, seat: usize, out: &mut Vec<u8>) -> Option<u32> {
        self.link.side(seat).frame_scaled_into(out)
    }

    /// See [`Side::frame_scaled_shared`](crate::Side::frame_scaled_shared).
    pub fn frame_scaled_shared(&mut self, seat: usize, spare: &mut Vec<u8>) -> Option<(u32, std::sync::Arc<Vec<u8>>)> {
        self.link.side(seat).frame_scaled_shared(spare)
    }

    /// `seat`'s display at native resolution — the display renderer's
    /// picture shrunk back down while one draws it.
    fn native_frame(&mut self, seat: usize) -> Vec<u8> {
        let mut side = self.link.side(seat);
        let frame = if self.display[seat].is_some() {
            side.frame_native()
        } else {
            side.frame()
        };
        frame.unwrap_or_default()
    }

    fn with_telemetry(mut self, telemetry: Option<TelemetryHandle>) -> Self {
        self.telemetry = telemetry;
        self
    }

    /// The telemetry the pair publishes, when it was booted observed.
    pub fn telemetry(&self) -> Option<&TelemetryHandle> {
        self.telemetry.as_ref()
    }

    /// Play `seat` into `into` from here on — the producing end of a
    /// [`channel`](crate::audio::channel) whose other end the host
    /// plays. `seat` is read every tick, so a viewer swapping
    /// perspective moves the sound without anything downstream being
    /// rebuilt.
    pub fn play_audio(&mut self, seat: Arc<AtomicUsize>, into: crate::AudioIn) {
        let mut pump = crate::audio::Pump::new(into, seat);
        // The boot walked this pair into its battle; that walk's sound
        // is not part of the recording.
        pump.discard(&mut *self.link);
        self.audio = Some(pump);
    }

    /// Input pairs consumed so far = the playhead tick.
    pub fn cursor(&self) -> u32 {
        self.cursor
    }

    pub fn total(&self) -> u32 {
        self.inputs.len() as u32
    }

    pub fn at_end(&self) -> bool {
        self.cursor >= self.total()
    }

    /// At the end of what has arrived of a recording that is still
    /// growing: a live match the viewer has caught up with. More ticks
    /// may come, so this is a wait, not the end.
    pub fn waiting_for_more(&self) -> bool {
        self.at_end() && !self.inputs.is_complete()
    }

    /// Whether either seat's custom screen was open on the current tick.
    ///
    /// GBA observations use the consumed-input count while DS observations
    /// use that count minus one. Learning the offset from the first sample
    /// also lets this reject a stale last sample during result/inter-round
    /// screens, when no current battle observation exists.
    pub fn either_player_in_custom_screen(&mut self) -> bool {
        self.players_in_custom_screen().iter().any(|&open| open)
    }

    /// Whose custom screen (P1, P2) was open on the current tick; see
    /// [`Self::either_player_in_custom_screen`].
    pub fn players_in_custom_screen(&mut self) -> [bool; 2] {
        self.current_obs().map_or([false; 2], |obs| obs.custom)
    }

    /// Who (P1, P2) had pressed OK on their open custom screen on the
    /// current tick.
    pub fn players_done_with_custom_screen(&mut self) -> [bool; 2] {
        self.current_obs().map_or([false; 2], |obs| obs.custom_done)
    }

    /// The Custom Gauge is full on the current tick (see
    /// [`CoreObs::custom_ready`](crate::telemetry::CoreObs::custom_ready)).
    pub fn custom_gauge_full(&mut self) -> bool {
        self.current_obs().is_some_and(|obs| obs.custom_ready)
    }

    /// The battle's reading on the current tick, if there is one; see
    /// [`Self::either_player_in_custom_screen`].
    fn current_obs(&mut self) -> Option<crate::telemetry::BattleObs> {
        let telemetry = self.telemetry.as_ref()?;
        let telemetry = telemetry.lock().unwrap();
        let (sample_tick, obs) = telemetry.samples().last()?;
        let offset = match self.telemetry_cursor_offset {
            Some(offset) => offset,
            None => {
                let offset = self.cursor.saturating_sub(*sample_tick);
                if offset > 1 {
                    return None;
                }
                self.telemetry_cursor_offset = Some(offset);
                offset
            }
        };
        if sample_tick.checked_add(offset) == Some(self.cursor) {
            Some(*obs)
        } else {
            None
        }
    }

    /// Feed the next recorded input pair. Returns false at end-of-stream.
    pub fn step(&mut self) -> bool {
        let Some(row) = self.inputs.get(self.cursor as usize) else {
            return false;
        };
        self.set_paced(true);
        self.link.tick(row);
        if let Some(audio) = self.audio.as_mut() {
            audio.pump(&mut *self.link);
        }
        self.cursor += 1;
        true
    }

    /// [`Self::step`] with the tick's sound thrown away instead of
    /// published — the seek chase's catch-up ticks. A chase runs far off
    /// the recording's own pace, and anything it publishes reaches the
    /// device callback *while the walk is still going* — on a paused
    /// viewer, whose seek is then the only thing producing, that played
    /// out as a burst of fast-forward music. Discarding per tick is what
    /// keeps a seek silent; purging only at the landing catches just
    /// whatever happened to still be queued when it got there.
    pub fn step_muted(&mut self) -> bool {
        // Run as fast as it goes, unwatched: the display renderers' GPU
        // work may queue up (see `Side::set_display_paced`).
        self.step_silent(false)
    }

    /// [`step_muted`](Self::step_muted), the display renderers `paced` or
    /// not.
    fn step_silent(&mut self, paced: bool) -> bool {
        let Some(row) = self.inputs.get(self.cursor as usize) else {
            return false;
        };
        self.set_paced(paced);
        self.link.tick(row);
        self.discard_audio();
        self.cursor += 1;
        true
    }

    /// The pair's whole state at the cursor as bytes, for a viewer on
    /// another machine to [`import_state`](Self::import_state). `None`
    /// where the engine can't encode one.
    pub fn export_state(&mut self) -> Result<Option<Vec<u8>>, crate::Error> {
        let snap = self.link.snapshot(None)?;
        Ok(self.link.encode_snapshot(&snap))
    }

    /// Restore the pair to an [`export_state`](Self::export_state) taken
    /// at playhead `tick`, and move the cursor there. `false` if the
    /// bytes aren't a state this pair can restore.
    pub fn import_state(&mut self, bytes: &[u8], tick: u32) -> Result<bool, crate::Error> {
        let Some(snap) = self.link.decode_snapshot(bytes) else {
            return Ok(false);
        };
        self.link.restore(&snap)?;
        self.cursor = tick;
        self.discard_audio();
        Ok(true)
    }

    /// Capture the pair (with both frames) at the current cursor.
    pub fn capture(&mut self) -> Result<Arc<Capture>, crate::Error> {
        self.capture_recycled(None)
    }

    /// [`capture`](Self::capture) into `recycled`'s allocations (a
    /// retired capture's [`Capture::into_snapshot`]): the same state,
    /// without a fresh whole-pair buffer.
    pub fn capture_recycled(&mut self, recycled: Option<crate::Snapshot>) -> Result<Arc<Capture>, crate::Error> {
        let snap = self.link.snapshot(recycled)?;
        let f0 = self.native_frame(0);
        let f1 = self.native_frame(1);
        Ok(Arc::new(Capture {
            state: CaptureState::Live(snap),
            frames: LiveFrames {
                tick: self.cursor,
                frames: [f0, f1],
            },
        }))
    }

    /// A live capture's pair state as the bytes
    /// [`export_state`](Self::export_state) gives, for a harness checking
    /// captures against each other. `None` for a packed capture or where
    /// the engine can't encode one.
    pub fn encode_capture(&self, capture: &Capture) -> Option<Vec<u8>> {
        self.link.encode_snapshot(capture.snapshot()?)
    }

    /// Restore the pair to `capture` and move the cursor there.
    pub fn load(&mut self, capture: &Capture) -> Result<(), crate::Error> {
        match &capture.state {
            CaptureState::Live(snap) => self.link.restore(snap)?,
            CaptureState::Packed(z) => {
                let raw = zstd::bulk::decompress(z, 64 << 20)
                    .map_err(|e| crate::Error::Backend(Box::new(e)))?;
                let snap = self
                    .link
                    .decode_snapshot(&raw)
                    .ok_or(crate::Error::Unsupported("a packed keyframe this engine can't decode"))?;
                self.link.restore(&snap)?;
            }
        }
        self.cursor = capture.tick();
        Ok(())
    }

    /// Both seats' displays right now, as an owned capture a host can
    /// publish.
    pub fn frames(&mut self) -> LiveFrames {
        let f0 = self.native_frame(0);
        let f1 = self.native_frame(1);
        LiveFrames {
            tick: self.cursor,
            frames: [f0, f1],
        }
    }

    /// One console's per-side surface, for the audio pull.
    pub fn side(&mut self, player: usize) -> Box<dyn crate::Side + '_> {
        self.link.side(player)
    }

    /// Throw away whatever audio the pair has queued — the fast-forward
    /// burst a seek catch-up piles up, which would play as a garbled
    /// blast if it ever reached the device.
    pub fn discard_audio(&mut self) {
        match self.audio.as_mut() {
            Some(audio) => audio.discard(&mut *self.link),
            // Nobody is listening, but the consoles still have to be
            // emptied: their own buffers are small, and what a chase
            // left in one opens the next span as a stale burst.
            None => crate::audio::drop_link_audio(&mut *self.link),
        }
    }
}

/// A recording being played back: the pair a viewer watches, with the
/// seek machinery that serves it — keyframes across the whole
/// recording, a rewind ring around the playhead, and the chase that
/// walks between them.
///
/// Playback is a pair, not a single console: a replay records both
/// seats' inputs and re-simulates the match from them, so both sides
/// are available to show. The host picks which one it presents.
pub struct Replay {
    playback: Arc<Mutex<Playback>>,
    store: SnapshotStore,
    rewind: RewindRing,
    chase: SeekChase,
}

/// A replay's captures (the keyframe store and the rewind ring), read
/// without the pair: what a scrub bar's preview reads while a seek holds
/// the pair for its whole walk.
#[derive(Clone)]
pub struct Captures {
    store: SnapshotStore,
    rewind: RewindRing,
}

impl Captures {
    /// See [`Replay::nearest_capture`].
    pub fn nearest(&self, tick: u32) -> Option<Arc<Capture>> {
        [self.store.best_at_or_before(tick), self.rewind.best_at_or_before(tick)]
            .into_iter()
            .flatten()
            .max_by_key(|s| s.tick())
    }
}

impl Replay {
    fn new(playback: Playback, store: SnapshotStore) -> Self {
        Replay {
            playback: Arc::new(Mutex::new(playback)),
            store,
            rewind: RewindRing::new(),
            chase: SeekChase::default(),
        }
    }

    /// Feed the next recorded input pair, capturing the tick into the
    /// rewind ring (keyframes shared into the store). `false` at end of
    /// recording.
    pub fn step(&mut self) -> bool {
        self.step_timed().0
    }

    /// [`step`](Self::step), also saying how long the emulation and the
    /// capture took — for a viewer's timing log.
    pub fn step_timed(&mut self) -> (bool, [std::time::Duration; 2]) {
        let mut pb = self.playback.lock().unwrap();
        if pb.at_end() {
            return (false, Default::default());
        }
        let started = std::time::Instant::now();
        pb.step();
        let stepped = std::time::Instant::now();
        // The capture this tick pushes out of the rewind ring lends this
        // one its buffers, unless something still holds it (a keyframe
        // in the store, a preview, a seek's landing).
        let recycled = self
            .rewind
            .take_doomed(pb.cursor())
            .and_then(|old| Arc::try_unwrap(old).ok())
            .and_then(Capture::into_snapshot);
        let captured = pb.capture_recycled(recycled);
        let took = [stepped - started, stepped.elapsed()];
        match captured {
            Ok(snap) => {
                if self.store.snapshot_needed(snap.tick()) {
                    self.store.push(snap.tick(), snap.clone());
                }
                self.rewind.insert(snap.tick(), snap);
            }
            Err(e) => log::warn!("replay: frame capture failed: {e:?}"),
        }
        (true, took)
    }

    /// Input pairs consumed so far — the playhead tick.
    pub fn cursor(&self) -> u32 {
        self.playback.lock().unwrap().cursor()
    }

    /// Feed the next input pair without capturing the tick: a follower
    /// that only ever exports states now and then, never seeks back.
    pub fn step_bare(&mut self) -> bool {
        self.playback.lock().unwrap().step()
    }

    /// [`step_bare`](Self::step_bare) with the tick's sound thrown away
    /// (a catch-up no one hears).
    pub fn step_muted(&mut self) -> bool {
        self.playback.lock().unwrap().step_muted()
    }

    /// Whether both consoles draw their pictures. A pair that is only
    /// followed for its state (a spectating follower) runs without, for
    /// a fraction of the cost; the state it reaches is the same.
    pub fn set_render(&mut self, render: bool) {
        let mut pb = self.playback.lock().unwrap();
        for player in 0..2 {
            pb.side(player).set_render(render);
        }
    }

    /// See [`Playback::export_state`].
    pub fn export_state(&mut self) -> Result<Option<Vec<u8>>, crate::Error> {
        self.playback.lock().unwrap().export_state()
    }

    /// Seeks capture only where they land (no keyframes, no rewind
    /// window): for a player that plays forward only, whose seeks are
    /// walks up to a live match's edge.
    pub fn set_light_seeks(&mut self, light: bool) {
        self.chase.light = light;
    }

    /// See [`Playback::import_state`]. Whatever seek was in flight is
    /// moot after a jump like this.
    pub fn import_state(&mut self, bytes: &[u8], tick: u32) -> Result<bool, crate::Error> {
        self.playback.lock().unwrap().import_state(bytes, tick)
    }

    /// How many ticks the recording holds (so far, while a live match
    /// is still arriving).
    pub fn len(&self) -> u32 {
        self.playback.lock().unwrap().total()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn at_end(&self) -> bool {
        self.cursor() >= self.len()
    }

    /// See [`Playback::waiting_for_more`].
    pub fn waiting_for_more(&self) -> bool {
        self.playback.lock().unwrap().waiting_for_more()
    }

    /// Whether either seat's custom screen was open on the current tick.
    ///
    /// A sample must match the playhead after accounting for its backend's
    /// tick convention: outside a battle the telemetry store may still end in
    /// the previous round's last sample, which must not keep a viewer's
    /// custom-screen behavior engaged through the result and inter-round
    /// screens.
    pub fn either_player_in_custom_screen(&mut self) -> bool {
        self.playback.lock().unwrap().either_player_in_custom_screen()
    }

    /// Whose custom screen (P1, P2) was open on the current tick.
    pub fn players_in_custom_screen(&mut self) -> [bool; 2] {
        self.playback.lock().unwrap().players_in_custom_screen()
    }

    /// See [`Playback::players_done_with_custom_screen`].
    pub fn players_done_with_custom_screen(&mut self) -> [bool; 2] {
        self.playback.lock().unwrap().players_done_with_custom_screen()
    }

    /// See [`Playback::custom_gauge_full`].
    pub fn custom_gauge_full(&mut self) -> bool {
        self.playback.lock().unwrap().custom_gauge_full()
    }

    /// Advance a pending seek by at most `budget` ticks, planning one
    /// first if a request is waiting on `ctrl`.
    ///
    /// Seeking is sliced for the host's sake: the app hands it a worker
    /// thread and an unbounded budget, a single-loop host (the probe
    /// examples) calls it a slice at a time.
    /// `on_progress` reports the moving cursor, `publish` shows a
    /// landing capture, and `on_resume` unpauses a host whose seek
    /// asked to resume playback once it lands.
    pub fn seek_step(
        &mut self,
        ctrl: &SeekController,
        budget: u32,
        on_progress: &mut dyn FnMut(u32),
        publish: &mut dyn FnMut(&LiveFrames),
        on_resume: &mut dyn FnMut(),
    ) -> SeekStep {
        self.chase.step(
            ctrl,
            &self.playback,
            &self.store,
            &self.rewind,
            budget,
            on_progress,
            &mut |snap| publish(&snap.frames),
            on_resume,
        )
    }

    /// Both seats' displays right now, as a capture a host can publish.
    pub fn frames(&mut self) -> LiveFrames {
        self.playback.lock().unwrap().frames()
    }

    /// Draw the tick the pair is poised at again: restore a capture a
    /// couple of ticks before it and step back up to it silently. What a
    /// paused viewer needs after changing how the picture is drawn (a
    /// display renderer, which seat it draws), since a capture only holds
    /// the native picture. Two ticks, because a display renderer's
    /// picture is read back a frame late. `false` when there's no capture
    /// to step from.
    ///
    /// Too close to the start to step up to it (a seek to the very
    /// start), the ticks after it are drawn instead and the pair put back:
    /// the picture is then a tick or two on.
    ///
    /// While a seat in `seats` (the ones shown) has a display renderer
    /// that hasn't settled ([`Playback::display_ready`]), it starts at
    /// least [`SETTLE_LEAD`] ticks back instead, from the latest capture
    /// no more than `reach` ticks back: a window's thread keeps that
    /// short, a thread that is only waiting anyway can go as far as the
    /// keyframes are apart ([`KEYFRAME_INTERVAL`] + [`SETTLE_LEAD`]).
    /// `stop` is asked every tick of the walk: `true` gives up (`false`
    /// back), the pair left wherever it got to.
    pub fn redraw(&mut self, reach: u32, seats: [bool; 2], stop: &dyn Fn() -> bool) -> bool {
        let mut pb = self.playback.lock().unwrap();
        let target = pb.cursor();
        let latest = |before: u32| {
            [self.store.best_at_or_before(before), self.rewind.best_at_or_before(before)]
                .into_iter()
                .flatten()
                .max_by_key(|c| c.tick())
                .filter(|c| target - c.tick() <= reach)
        };
        // A renderer just set or changed steps far enough back for frames
        // drawn with it to come out ([`Playback::display_ready`]): from
        // the latest capture that far back, if one is near enough.
        let settling = (0..2).any(|seat| seats[seat] && !pb.display_ready(seat));
        let lead = if settling { SETTLE_LEAD } else { REDRAW_LEAD };
        let (capture, past) = match target.checked_sub(lead) {
            Some(before) => (latest(before).or_else(|| latest(target.checked_sub(REDRAW_LEAD)?)), false),
            None => (latest(0), true),
        };
        let Some(capture) = capture else { return false };
        if pb.load(&capture).is_err() {
            return false;
        }
        if past {
            while pb.cursor() < lead && !pb.at_end() {
                if stop() || !pb.step_silent(true) {
                    return false;
                }
            }
            if pb.load(&capture).is_err() {
                return false;
            }
        }
        while pb.cursor() < target {
            // The last ticks paced: run as fast as they go, the readbacks
            // could still be the ones queued before the load.
            let paced = target - pb.cursor() <= REDRAW_LEAD;
            if stop() || !pb.step_silent(paced) {
                return false;
            }
        }
        true
    }

    /// See [`Playback::set_display_share`].
    pub fn set_display_share(&self, seat: usize, share: Option<std::sync::Arc<crate::DisplayShare>>) {
        self.playback.lock().unwrap().set_display_share(seat, share)
    }

    /// See [`Playback::set_display_renderer`].
    pub fn set_display_renderer(&self, seat: usize, renderer: crate::DisplayRenderer, native: (u32, u32)) -> bool {
        self.playback.lock().unwrap().set_display_renderer(seat, renderer, native)
    }

    /// See [`Playback::frame_scaled`].
    pub fn frame_scaled(&self, seat: usize) -> Option<(u32, Vec<u8>)> {
        self.playback.lock().unwrap().frame_scaled(seat)
    }

    /// See [`Playback::set_seat_render`].
    pub fn set_seat_render(&self, seat: usize, on: bool) {
        self.playback.lock().unwrap().set_seat_render(seat, on);
    }

    /// See [`Playback::display_ready`].
    pub fn display_ready(&self, seat: usize) -> bool {
        self.playback.lock().unwrap().display_ready(seat)
    }

    /// See [`Playback::frame_scaled_into`].
    pub fn frame_scaled_into(&self, seat: usize, out: &mut Vec<u8>) -> Option<u32> {
        self.playback.lock().unwrap().frame_scaled_into(seat, out)
    }

    /// See [`Playback::frame_scaled_shared`].
    pub fn frame_scaled_shared(&self, seat: usize, spare: &mut Vec<u8>) -> Option<(u32, std::sync::Arc<Vec<u8>>)> {
        self.playback.lock().unwrap().frame_scaled_shared(seat, spare)
    }

    /// Play whichever seat `seat` currently names into `into` — the
    /// producing end of a [`channel`](crate::audio::channel) whose other
    /// end the host plays. A viewer can swap perspective mid-playback,
    /// so `seat` is read every tick rather than fixed here.
    pub fn play_audio(&self, seat: Arc<AtomicUsize>, into: crate::AudioIn) {
        self.playback.lock().unwrap().play_audio(seat, into);
    }

    /// The latest capture at or before `tick`, if one was kept — what
    /// backs a scrub bar's hover thumbnail. The ring holds the last
    /// second or so exactly, the keyframes cover the whole recording
    /// sparsely. Emulation-free, so a miss is `None` rather than a
    /// catch-up run.
    pub fn nearest_capture(&self, tick: u32) -> Option<Arc<Capture>> {
        self.captures().nearest(tick)
    }

    /// This replay's captures, to read without holding the pair.
    pub fn captures(&self) -> Captures {
        Captures {
            store: self.store.clone(),
            rewind: self.rewind.clone(),
        }
    }
}

/// The statistics pass: a second pair racing ahead of the viewer
/// through the whole stream, laying a keyframe every
/// [`KEYFRAME_INTERVAL`] into the shared store and — when the pair was
/// booted with telemetry — folding what it observes into
/// [`MatchStats`](crate::analysis::MatchStats), round boundaries
/// included.
///
/// Separate from playback because it is a separate simulation: it runs
/// ahead of what the viewer is watching, on its own pair, so a user
/// scrubbing around does not disturb it and it does not disturb them.
/// Sliced for the same reason a seek is: this is background work
/// competing with playback for a host's time, so how much of it happens
/// at once is the host's call.
pub struct StatsPass {
    playback: Playback,
    /// The confirmed-telemetry store the pair's own link feeds, when
    /// this boot observes one.
    telemetry: Option<TelemetryHandle>,
    builder: Option<crate::analysis::StatsBuilder>,
    local_player: usize,
    store: SnapshotStore,
    cancel: Arc<AtomicBool>,
    /// Where the pass reports the tick it has reached, every tick (see
    /// [`report_progress_into`](Self::report_progress_into)). `None`
    /// for a pass nobody is watching, which is every pass but the one
    /// behind a scrub bar.
    progress: Option<Arc<AtomicU32>>,
}

impl StatsPass {
    /// Run up to `budget` ticks of the pass. `true` while there is more
    /// to do; `false` once the recording is finished or the pass was
    /// cancelled. On a recording that is still growing (a live match)
    /// the pass stops short at the end of what has arrived and says
    /// `true`: see [`waiting_for_more`](Self::waiting_for_more).
    pub fn step(&mut self, budget: u32) -> Result<bool, crate::Error> {
        for _ in 0..budget {
            if self.cancel.load(Ordering::Relaxed) {
                return Ok(false);
            }
            if self.playback.waiting_for_more() {
                return Ok(true);
            }
            if !self.playback.step() {
                return Ok(false);
            }
            let tick = self.playback.cursor();
            if let Some(progress) = &self.progress {
                progress.store(tick, Ordering::Relaxed);
            }

            if let Some(telemetry) = &self.telemetry {
                // Taken whether or not anything is folding it: taking
                // also prunes the store, and a pass that never does so
                // grows one entry per tick for the length
                // of the recording.
                let (samples, events) = telemetry.lock().unwrap().take_through(tick);
                if let Some(builder) = &mut self.builder {
                    // Everything is final on a linear re-sim — fold as
                    // we go.
                    crate::analysis::fold_confirmed(builder, self.local_player, samples, events);
                }
            }

            if self.store.snapshot_needed(tick) {
                self.store.push(tick, self.playback.capture()?);
                // Older keyframes packed as new ones come: unpacked, they
                // hold a pair state (15 MB) per keyframe for as long as
                // the recording lasts.
                self.store.compact(self.playback.link.as_ref());
            }
        }
        Ok(!self.playback.at_end() || self.playback.waiting_for_more())
    }

    /// At the end of what has arrived of a live match, with more to
    /// come: nothing to do until it does.
    pub fn waiting_for_more(&self) -> bool {
        self.playback.waiting_for_more()
    }

    /// Ticks the pass has covered so far, for a host drawing its
    /// progress.
    pub fn progress(&self) -> u32 {
        self.playback.cursor()
    }

    /// Report [`progress`](Self::progress) into `cell` as the pass
    /// covers each tick, rather than leaving a host to read it between
    /// slices.
    ///
    /// A slice is background work sized for how often the *host* wants
    /// control back — hundreds of ticks, which on a DS-class pair is a
    /// visible slab of wall clock — so a bar sampled once per slice
    /// advances in slabs too, and worst exactly when the pass is
    /// slowest: while playback is rendering beside it. One relaxed
    /// store per tick decouples the two, leaving the budget to mean
    /// only what it says.
    pub fn report_progress_into(&mut self, cell: Arc<AtomicU32>) {
        cell.store(self.playback.cursor(), Ordering::Relaxed);
        self.progress = Some(cell);
    }

    /// The fold so far, for a host drawing the chart while the pass is
    /// still running. `None` if this pass collects no statistics.
    pub fn preview(&self) -> Option<crate::analysis::MatchStats> {
        self.builder.as_ref().map(|b| b.snapshot())
    }

    /// The finished analysis, once [`step`](Self::step) has reported the
    /// pass done. A cancelled pass yields nothing.
    pub fn finish(self) -> Option<crate::analysis::MatchStats> {
        self.playback.at_end().then(|| self.builder.map(|b| b.finish()))?
    }
}

/// What an engine's replay boot hands back: the pair, primed and
/// poised at tick 0.
pub struct BootedReplay {
    /// The primed pair, rendering on both sides.
    pub link: Box<dyn Link>,
    /// The store the pair's telemetry feeds, when the boot was asked to
    /// observe and the game has telemetry to wire. The link itself
    /// polls and revokes; this is the reading end.
    pub telemetry: Option<TelemetryHandle>,
}

/// The one thing an engine contributes to replays: booting a primed
/// pair for the recording. Everything above it — playback, seeking,
/// the statistics pass — is [`ReplaySet`]'s, concretely.
pub trait ReplayBoot: Send + Sync {
    /// Boot + prime one pair. Called up to twice — the display pair and
    /// the stats pass each boot on whichever host thread pays for it,
    /// which is what keeps those boots concurrent (unless the stats
    /// pass reuses the display pair's primed state — see
    /// [`Self::boot_unprimed`]). With `observe`, wire the game's
    /// telemetry and hand back its store — the stats pass folds it, while
    /// the viewer's display pair reads the current battle state. Flipping
    /// `cancel` mid-prime fails the boot with
    /// [`Error::Cancelled`](crate::Error::Cancelled) instead of
    /// finishing the walk. Bare linear/export passes do not observe.
    fn boot(&self, observe: bool, cancel: &AtomicBool) -> Result<BootedReplay, crate::Error>;

    /// Boot one pair *without* the priming walk, for a caller about to
    /// restore an already-primed capture into it
    /// ([`ReplaySet::stats_reusing_playback`]). No priming walk and
    /// nothing to cancel — bounded setup at most, so a caller can treat
    /// this as construction.
    ///
    /// The contract an engine signs by implementing this: the pair it
    /// returns, landed on a primed capture, plays on as the pair that
    /// took the capture. That is a claim about everything a restore
    /// *doesn't* carry — no standing traps, no host-side config
    /// flipped mid-walk, and no unserialized state the simulation can
    /// observe. Both engines needed work to be able to say it: melonDS
    /// rebuilds the raster state display capture turns into VRAM, and
    /// its savestates carry the timing state its JIT bakes into
    /// compiled blocks.
    fn boot_unprimed(&self, observe: bool) -> Result<BootedReplay, crate::Error>;
}

/// One recording, ready to simulate: the pair a viewer watches and the
/// statistics pass that runs ahead of it.
///
/// Both are booted on demand rather than up front, because booting one
/// is seconds of priming and a host runs the two on separate threads —
/// asking for them separately is what keeps those boots concurrent.
/// Where the engine allows it, the stats pass skips its walk entirely
/// and lands on the display pair's primed first state instead
/// ([`Self::stats_reusing_playback`]). What the two share is the
/// keyframes they lay down, so the pass racing ahead is also what
/// makes seeking behind the playhead cheap.
pub struct ReplaySet {
    boot: Box<dyn ReplayBoot>,
    inputs: Arc<ReplayInputs>,
    local_player: usize,
    /// Whether the host wants statistics folded. The stats pass boots
    /// observed either way, so this gates only the aggregation — but
    /// round boundaries come out of that same fold, so a host that wants
    /// to know where the rounds are wants this on.
    want_stats: bool,
    /// Shared: the pass racing ahead lays the keyframes a seek behind
    /// the playhead lands on.
    store: SnapshotStore,
    /// The display boot's capture at tick 0, for the stats pass to land
    /// on instead of priming a second pair. Condvar-signalled: the pass
    /// opens on another thread and parks here while the display pair is
    /// still walking its prime.
    first_capture: Mutex<FirstCapture>,
    first_capture_cv: std::sync::Condvar,
    cancel: Arc<AtomicBool>,
}

/// Where the display pair's primed first state stands — see
/// [`ReplaySet::stats_reusing_playback`].
#[derive(Clone)]
enum FirstCapture {
    /// No display boot has landed yet.
    Pending,
    /// The display pair, captured primed and poised at tick 0.
    Available(Arc<Capture>),
    /// The display boot failed (or couldn't capture) — nothing to reuse.
    Unavailable,
}

impl ReplaySet {
    /// The set over an engine's boot.
    pub fn new(config: &ReplayConfig, boot: impl ReplayBoot + 'static) -> Self {
        ReplaySet {
            boot: Box::new(boot),
            inputs: config.inputs.clone(),
            local_player: config.local_player,
            want_stats: config.want_stats,
            store: SnapshotStore::new(),
            first_capture: Mutex::new(FirstCapture::Pending),
            first_capture_cv: std::sync::Condvar::new(),
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Boot the display pair. Blocks for the priming walk.
    pub fn playback(&self) -> Result<Replay, crate::Error> {
        // The display pair is observed too: unlike the stats pass, it does
        // not fold or drain those readings, but replay presentation can react
        // to live state (for example, custom-screen fast-forwarding) without
        // inferring game state from inputs or frames.
        let booted = match self.boot.boot(true, &self.cancel) {
            Ok(booted) => booted,
            Err(e) => {
                // A stats pass parked on this boot reprimes for itself.
                self.publish_first_capture(FirstCapture::Unavailable);
                return Err(e);
            }
        };
        let mut playback = Playback::new(booted.link, self.inputs.clone()).with_telemetry(booted.telemetry);
        // The primed pre-battle state, captured before the first input:
        // the keyframe every backward seek bottoms out on, and the
        // state the stats pass lands its own pair on instead of walking
        // the prime again ([`Self::stats_reusing_playback`]).
        match playback.capture() {
            Ok(capture) => {
                self.store.push(0, capture.clone());
                self.publish_first_capture(FirstCapture::Available(capture));
            }
            Err(e) => {
                log::warn!("replay: primed-state capture failed: {e:?}");
                self.publish_first_capture(FirstCapture::Unavailable);
            }
        }
        Ok(Replay::new(playback, self.store.clone()))
    }

    /// Boot a bare linear pass over the recording: the pair alone, no
    /// seek machinery, no telemetry, and no capture per tick — for a
    /// host re-simulating front to back, which is what a video export
    /// is. Blocks for the priming walk.
    ///
    /// With `land_on`, the pass starts from that capture and skips the
    /// walk entirely ([`ReplayBoot::boot_unprimed`]) — a caller
    /// jump-starting mid-recording never plays the prefix, and a
    /// restore replaces every bit of state the walk would have reached,
    /// so walking first is time spent on state that is about to be
    /// overwritten. An engine that can't land the state reprimes
    /// instead of failing, exactly as [`Self::stats_reusing_playback`]
    /// does.
    pub fn linear(&self, land_on: Option<&Capture>) -> Result<Playback, crate::Error> {
        self.linear_observed(land_on, false)
    }

    /// [`linear`](Self::linear), also observing the games' telemetry when
    /// `observe` (so [`Playback::either_player_in_custom_screen`] can
    /// answer, as it does for the viewer's pair).
    pub fn linear_observed(&self, land_on: Option<&Capture>, observe: bool) -> Result<Playback, crate::Error> {
        if let Some(capture) = land_on {
            match self.boot.boot_unprimed(observe) {
                Ok(bare) => {
                    let mut playback = Playback::new(bare.link, self.inputs.clone()).with_telemetry(bare.telemetry);
                    match playback.load(capture) {
                        Ok(()) => return Ok(playback),
                        Err(e) => log::warn!("linear pass: primed-state landing failed, repriming: {e:?}"),
                    }
                }
                Err(e) => log::warn!("linear pass: unprimed boot failed, repriming: {e:?}"),
            }
        }
        let booted = self.boot.boot(observe, &self.cancel)?;
        Ok(Playback::new(booted.link, self.inputs.clone()).with_telemetry(booted.telemetry))
    }

    /// Re-simulate the whole recording front to back and fold its
    /// telemetry into [`MatchStats`](crate::analysis::MatchStats) — the
    /// batch flavor of [`Self::stats`], for a host computing statistics
    /// with no viewer attached: no keyframes are laid, and both sides
    /// skip rasterization once primed. Blocks for the priming walk and
    /// then the full linear pass — seconds of CPU, so run it on a
    /// worker.
    ///
    /// `on_progress` is called once per simulated tick with
    /// `(done, total)` and the in-flight builder for live partial
    /// previews. Flipping `cancel` (checked mid-prime and per tick)
    /// aborts with [`Error::Cancelled`](crate::Error::Cancelled) and
    /// nothing partial.
    pub fn analyze(
        &self,
        on_progress: &mut dyn FnMut(u32, u32, &crate::analysis::StatsBuilder),
        cancel: &AtomicBool,
    ) -> Result<crate::analysis::MatchStats, crate::Error> {
        let booted = self.boot.boot(true, cancel)?;
        // No telemetry, no analysis: without pollers the fold would
        // produce an empty result that reads as a real (statless)
        // match, so fail out instead and let the caller cache nothing.
        let Some(telemetry) = booted.telemetry else {
            return Err(crate::Error::Unsupported("this game reports no telemetry"));
        };
        let mut playback = Playback::new(booted.link, self.inputs.clone());
        for player in 0..2 {
            playback.side(player).set_render(false);
        }
        let mut builder = crate::analysis::StatsBuilder::new();
        let total = playback.total();
        loop {
            if cancel.load(Ordering::Relaxed) || self.cancel.load(Ordering::Relaxed) {
                return Err(crate::Error::Cancelled);
            }
            if !playback.step() {
                break;
            }
            let tick = playback.cursor();
            // Everything is final on a linear re-sim — fold as we go.
            let (samples, events) = telemetry.lock().unwrap().take_through(tick);
            crate::analysis::fold_confirmed(&mut builder, self.local_player, samples, events);
            on_progress(tick, total, &builder);
        }
        Ok(builder.finish())
    }

    /// Boot the statistics pass. Blocks for the priming walk.
    pub fn stats(&self) -> Result<StatsPass, crate::Error> {
        let booted = self.boot.boot(true, &self.cancel)?;
        let mut playback = Playback::new(booted.link, self.inputs.clone());
        // Keyframe at tick 0: the primed pre-battle state every backward
        // seek bottoms out on.
        self.store.push(0, playback.capture()?);
        Ok(self.assemble_stats(booted.telemetry, playback))
    }

    /// The statistics pass off the display pair's primed first state,
    /// for a host that boots both: park until [`Self::playback`]'s
    /// tick-0 capture lands, then land a bare pair on it
    /// ([`ReplayBoot::boot_unprimed`]) instead of walking the prime a
    /// second time — the walk is seconds of simulation, and both walks
    /// reach identical state by construction. Falls back to
    /// [`Self::stats`]'s own walk when the display boot came up
    /// empty-handed.
    ///
    /// Blocks until the display boot lands one way or the other, so
    /// only a host that is actually booting the display pair should
    /// call this — anyone else wants [`Self::stats`].
    pub fn stats_reusing_playback(&self) -> Result<StatsPass, crate::Error> {
        let bare = self.boot.boot_unprimed(true)?;
        match self.wait_first_capture() {
            FirstCapture::Available(capture) => {
                let mut playback = Playback::new(bare.link, self.inputs.clone());
                match playback.load(&capture) {
                    // The capture is already in the store — the display
                    // boot pushed it — so no tick-0 push here.
                    Ok(()) => return Ok(self.assemble_stats(bare.telemetry, playback)),
                    // The pair is fresh and the state is foreign; an
                    // engine that can't land it reprimes rather than
                    // dying.
                    Err(e) => log::warn!("stats pass: primed-state reuse failed, repriming: {e:?}"),
                }
            }
            // Only cancellation leaves the wait pending (or a host
            // without threads asking before its display boot — it
            // can't park, so it primes).
            FirstCapture::Pending if self.cancel.load(Ordering::Relaxed) => {
                return Err(crate::Error::Cancelled);
            }
            FirstCapture::Pending | FirstCapture::Unavailable => {}
        }
        self.stats()
    }

    /// Everything above the pair: the shared keyframe store and the
    /// fold (when this boot observes and the host asked).
    fn assemble_stats(&self, telemetry: Option<TelemetryHandle>, playback: Playback) -> StatsPass {
        // No telemetry, no fold — a game without pollers still lays
        // keyframes, and the host keeps the rest of the ride.
        let builder = (telemetry.is_some() && self.want_stats).then(crate::analysis::StatsBuilder::new);
        StatsPass {
            playback,
            telemetry,
            builder,
            local_player: self.local_player,
            store: self.store.clone(),
            cancel: self.cancel.clone(),
            // Wired up only by a host that draws the pass; see
            // [`StatsPass::report_progress_into`].
            progress: None,
        }
    }

    /// Park until the display boot has published its first capture (or
    /// its failure), or the set is cancelled.
    fn wait_first_capture(&self) -> FirstCapture {
        let mut state = self.first_capture.lock().unwrap();
        while matches!(&*state, FirstCapture::Pending) && !self.cancel.load(Ordering::Relaxed) {
            // Timeout as a backstop so a notify racing the park can
            // never strand this thread; cancel() also notifies for
            // promptness.
            let (guard, _) = self
                .first_capture_cv
                .wait_timeout(state, std::time::Duration::from_millis(100))
                .unwrap();
            state = guard;
        }
        state.clone()
    }

    fn publish_first_capture(&self, state: FirstCapture) {
        *self.first_capture.lock().unwrap() = state;
        self.first_capture_cv.notify_all();
    }

    /// Abandon both simulations. A pass mid-slice sees this and stops,
    /// a boot mid-prime fails out, and a stats pass parked on the
    /// display boot wakes empty-handed.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.first_capture_cv.notify_all();
    }
}

/// Everything a replay needs to come up: the recording's own header,
/// which is what the app read out of the replay file.
///
/// Owned rather than borrowed, because a [`ReplaySet`] outlives the
/// call that made it — each of its two simulations boots later, on
/// whichever thread the host decided should pay for it.
pub struct ReplayConfig {
    /// Per-seat ROM images, already patched.
    pub roms: [Vec<u8>; 2],
    /// Per-seat save memory as it stood when the match started.
    pub saves: [Vec<u8>; 2],
    /// DS firmware colors from the recording in absolute seat order.
    pub firmware_colors: [Option<u8>; 2],
    /// The recorded input rows, `(p0, p1)` per tick.
    pub inputs: Arc<ReplayInputs>,
    /// The match's negotiated seed and clock, so re-simulation lands
    /// where the original did.
    pub rng_seed: [u8; 16],
    pub rtc: std::time::SystemTime,
    pub match_type: (u8, u8),
    /// Which seat the recording was taken from.
    pub local_player: usize,
    /// The peer's cartridge, for the seat this backend does not own.
    pub peer_rom: crate::PeerRom,
    /// Collect per-round statistics as the pass runs. A host that only
    /// wants to watch leaves this off and the pass just lays keyframes.
    pub want_stats: bool,
    /// A live match's viewer: what it may see of each player's screens.
    /// The display pair's game support hides the rest (display and sound
    /// only). `None` everywhere else: players and replays see it all.
    pub hiding: Option<Arc<crate::spectator::Hiding>>,
    /// Leave the battle music out of the sound (`Some(true)`), keep it
    /// (`Some(false)`), or follow the app's setting (`None`): what a
    /// replay export chooses for itself. Sound only.
    pub battle_music_off: Option<bool>,
    /// The sim version the recording was made at (its local side's), one
    /// the backend [`replays`](crate::Backend::replays_sim_version): the
    /// re-simulation runs the match the way that version did.
    pub sim_version: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A live match's rows grow until it finishes; a finished recording
    /// is complete from the start.
    #[test]
    fn replay_inputs_grow_until_finished() {
        let row = |k: u32| [crate::HostInput { keys: k, touch: None }; 2];
        let live = ReplayInputs::growing(vec![row(1)]);
        assert_eq!((live.len(), live.is_complete()), (1, false));
        assert!(live.get(1).is_none());
        live.extend([row(2), row(3)]);
        assert_eq!(live.len(), 3);
        assert_eq!(live.get(2).unwrap()[0].keys, 3);
        live.finish();
        assert!(live.is_complete());
        assert!(ReplayInputs::complete(vec![row(1)]).is_complete());
    }

    fn cap(tick: u32) -> Arc<Capture> {
        Arc::new(Capture::new(
            Box::new(()),
            LiveFrames {
                tick,
                frames: [vec![], vec![]],
            },
        ))
    }

    /// The store thins captures to one per keyframe interval (the
    /// window's lower bound is exclusive), and lookups walk backwards
    /// from the target.
    #[test]
    fn the_store_keeps_sparse_keyframes() {
        let store: SnapshotStore = SnapshotStore::new();
        assert!(store.snapshot_needed(1));
        store.push(1, cap(1));
        assert!(!store.snapshot_needed(KEYFRAME_INTERVAL));
        assert!(store.snapshot_needed(KEYFRAME_INTERVAL + 2));
        store.push(KEYFRAME_INTERVAL + 2, cap(KEYFRAME_INTERVAL + 2));
        assert_eq!(store.best_at_or_before(KEYFRAME_INTERVAL).map(|s| s.tick()), Some(1));
        assert_eq!(
            store.best_in_range(1, 500).map(|s| s.tick()),
            Some(KEYFRAME_INTERVAL + 2)
        );
        assert_eq!(store.best_in_range(KEYFRAME_INTERVAL + 2, 500).map(|s| s.tick()), None);
    }

    /// The ring keeps a bounded window behind its anchor: entries
    /// falling out the back are evicted as the anchor advances.
    #[test]
    fn the_ring_trails_its_anchor() {
        let ring: RewindRing = RewindRing::new();
        let horizon = REWIND_FRAMES + 1;
        for tick in 0..=horizon * 2 {
            ring.insert(tick, cap(tick));
        }
        assert_eq!(ring.best_at_or_before(horizon * 2).map(|s| s.tick()), Some(horizon * 2));
        // The oldest entries fell out as the anchor (dragged by the
        // inserts) moved past them.
        assert_eq!(ring.best_at_or_before(horizon - 1).map(|s| s.tick()), None);
    }

    /// Taking out what an insert would drop, then inserting, leaves the
    /// ring exactly as the insert alone does, and what is taken is
    /// always something the insert alone dropped: through forward play,
    /// seeks back and forth (re-anchoring, re-capturing ticks already
    /// held), and long walks that fill the cap from the far side.
    #[test]
    fn taking_the_doomed_entry_first_changes_nothing() {
        let plain: RewindRing<u64> = RewindRing::new();
        let early: RewindRing<u64> = RewindRing::new();
        let contents = |ring: &RewindRing<u64>| -> Vec<(u32, u64)> {
            ring.0.entries.lock().unwrap().iter().map(|(&t, v)| (t, **v)).collect()
        };
        let mut id = 0u64;
        let (mut taken, mut capped) = (0, 0);
        let mut insert = |tick: u32| {
            id += 1;
            let before = contents(&early);
            let keep_from = early.0.anchor.load(Ordering::Acquire).max(tick).saturating_sub(REWIND_FRAMES);
            let doomed = early.take_doomed(tick);
            plain.insert(tick, Arc::new(id));
            early.insert(tick, Arc::new(id));
            let now = contents(&plain);
            assert_eq!(contents(&early), now, "after inserting tick {tick}");
            if let Some(doomed) = doomed {
                assert!(now.iter().all(|&(_, v)| v != *doomed), "tick {tick} took a survivor");
                taken += 1;
                // Neither replaced nor behind the window: the cap's cut.
                let (at, _) = before.iter().find(|&&(_, v)| v == *doomed).unwrap();
                if *at != tick && *at >= keep_from {
                    capped += 1;
                }
            }
        };
        // A small deterministic generator (xorshift) picks the moves.
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move |n: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as u32
        };
        let mut cursor = 0u32;
        for _ in 0..4000 {
            match next(10) {
                // A seek: re-anchor, land on a held capture or a
                // keyframe, and walk (capturing) up to the target.
                0 => {
                    let target = (cursor + 200).saturating_sub(next(400));
                    plain.set_anchor(target);
                    early.set_anchor(target);
                    let from = target.saturating_sub(next(150));
                    insert(from);
                    for tick in from + 1..=target {
                        if target - tick <= REWIND_FRAMES || next(3) == 0 {
                            insert(tick);
                        }
                    }
                    cursor = target;
                }
                _ => {
                    cursor += 1;
                    insert(cursor);
                }
            }
        }
        assert!(taken > 1000, "only {taken} entries were taken early");
        assert!(capped > 10, "only {capped} taken entries were the cap's");
    }
}
