//! What a host asks a render for: the replay, the clip of it, and how
//! it should look and sound.

use std::sync::Arc;

use crate::{Canvas, Cut, Encoding, ExportAudio, Placement};

/// The tick window a render writes, plus everything positional that
/// goes with it. A whole-replay render is just the degenerate clip
/// `0..=total` with no snapshot.
#[derive(Clone)]
pub struct Clip {
    /// First / last playhead tick whose frames are written, inclusive
    /// (the same coordinates as the player's readout).
    pub start: u32,
    pub end: u32,
    /// A whole-pair capture at a tick strictly before `start` (from
    /// the player's keyframe store) to jump-start the re-sim at
    /// instead of simulating from boot: the pair boots unprimed and
    /// lands here, so a render carrying one pays for neither the
    /// priming walk nor the prefix. Without one the pair primes and
    /// the prefix simulates unwritten, same as a deselected round.
    ///
    /// A capture restore replaces the priming-time pokes, so callers
    /// wanting BGM muted must pass `None` and eat the full re-sim.
    pub snapshot: Option<Arc<sango_match::Capture>>,
    /// Inter-round transition ticks, as the recording's telemetry
    /// analysis found them (a recording holds no round marks of its
    /// own). The round ordinal at any tick — for `rounds_mask` indexing
    /// and chapter titles — is the count of marks at or before it; a
    /// jump-started pair couldn't answer that from live telemetry, so no
    /// render runs any. Empty is a legitimate answer, and means one
    /// chapter covering the clip: a caller with no analysis to hand
    /// renders the whole thing rather than guessing where to cut.
    pub round_marks: Vec<u32>,
}

impl std::fmt::Debug for Clip {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Clip")
            .field("start", &self.start)
            .field("end", &self.end)
            .field("snapshot_tick", &self.snapshot.as_ref().map(|s| s.tick()))
            .field("round_marks", &self.round_marks)
            .finish()
    }
}

/// One replay render: which replay, which of it, and how it should
/// look. Everything a render needs that isn't an encoder, an output, or
/// a way to report back.
pub struct Request<'a> {
    /// The game's engine door — the recording's local seat, the same
    /// registration the player watches it through. The boot, the
    /// screen layout, and the frame clock all come from here, which is
    /// what keeps this crate ignorant of emulators.
    pub backend: &'a dyn sango_match::Backend,
    /// The recording's own header — the same boot the player uses, so
    /// the re-sim reproduces the recorded match. Its `local_player`
    /// names the side whose screen and audio track come first (the
    /// other one under [`Self::swap_sides`]).
    pub config: sango_match::ReplayConfig,
    /// Which rounds to write, indexed by [`Clip::round_marks`]
    /// interval. Unselected rounds still simulate; they just aren't
    /// written.
    pub rounds_mask: &'a [bool],
    /// Chapter title per round, indexed like `rounds_mask` (falls back
    /// to "Round N" past the end). Resolved by the host, which owns
    /// the locale.
    pub round_titles: &'a [String],
    /// The tick window to write.
    pub clip: &'a Clip,
    /// Render both seats — shown perspective first — instead of the
    /// shown screen alone, with the sound [`Self::audio`] picks. A
    /// single-screen console's seats sit side by side; a multi-screen
    /// console (the DS) already fills its row with its own screens, so
    /// its seats stack vertically.
    pub twosided: bool,
    /// A two-seat render's sound: the shown seat's, both mixed, or a
    /// track each. A one-seat render ignores it and has the shown
    /// seat's.
    pub audio: ExportAudio,
    /// The players' names by seat (player number), for naming the
    /// tracks of [`ExportAudio::SeparateTracks`]. Empty leaves a track
    /// unnamed.
    pub seat_names: [String; 2],
    /// Show the opposite seat's perspective: the recording's remote
    /// side supplies the leading screen and audio track, the way the
    /// player presents the match while its swap toggle is on.
    /// Presentation only — the re-sim still boots from `config` as
    /// recorded.
    pub swap_sides: bool,
    /// The scale doubles as the format choice, which is how the form
    /// presents it: one slider whose leftmost stop is raw output.
    /// `None` renders raw media at native size; `Some(n)` renders an
    /// `n`-times upscale of the native frame: the video's output
    /// resolution, whatever the display renderer drew at.
    pub scale: Option<usize>,
    /// The encoder's quality, speed and colour choices for an MP4
    /// render; a raw one ignores them.
    pub encoding: Encoding,
    /// The 3D renderer the exported picture is drawn with, presentation
    /// only (see [`sango_match::Side::set_display_renderer`]): the re-sim
    /// is the same either way. A renderer drawing at an internal
    /// resolution other than the output's is resampled to it; raw output
    /// keeps the internal resolution as drawn.
    pub renderer: sango_match::DisplayRenderer,
    /// Lay the screens out on a canvas of the host's instead of stacking
    /// them. The canvas is the video's size as it is, so `scale` then
    /// only says raw or not.
    pub canvas: Option<Canvas>,
    /// Drawn over every written frame, after the screens: the host's
    /// [`Overlay`].
    pub overlay: Option<Box<dyn Overlay>>,
    /// Play the stretches where either player's custom screen is open at
    /// twice the speed, as the viewer's "2x during either custom screen"
    /// does: every other frame is written, and the sound is sped up to
    /// match (see `keep_pitch`).
    pub custom_screen_speedup: bool,
    /// Speed that sound up keeping its pitch (time stretched) instead of
    /// an octave higher.
    pub keep_pitch: bool,
    /// Stretches left out of the video and its sound ("Skip Custom
    /// Screen"): the round goes on through them (one chapter), nothing
    /// of them is written, and the sound fades out into each and back in
    /// after it so the cut doesn't click.
    pub cuts: Vec<Cut>,
    /// "Wait for "OK" sound": a cut stops when the shown player presses
    /// OK, this many ticks are kept (the sound), and it goes on after
    /// them.
    pub ok_hold: Option<u32>,
}

/// Where a [`Render::pump`](crate::Render::pump) left the render.

/// Something a host draws over each written frame (an input display).
pub trait Overlay: Send {
    /// Draw over `frame` (RGBA8, `width` × `height`), the frame of
    /// playhead tick `tick` (input pairs consumed, as the player counts).
    /// `screens` is where each exported seat's screens were drawn on
    /// it, shown perspective first — empty without a [`Canvas`].
    fn draw(&mut self, tick: u32, frame: &mut [u8], width: u32, height: u32, screens: &[&[Placement]]);
}
