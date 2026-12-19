//! Turning a recorded replay back into video: re-simulates it through
//! the seam's replay path ([`sango_match::ReplaySet`]) and feeds the
//! frames and audio to [`encoder_facade`], which muxes the raw
//! streams directly or encodes the shareable ones into a video file.
//!
//! Engine-neutral on purpose: the boot comes from the game's own
//! [`sango_match::Backend`] — the same registration the player watches
//! replays through — and everything read back (RGBA8 frames, interleaved
//! audio, the console's screen layout and frame clock) is the seam's,
//! so a GBA replay and a DS replay render through the same pipeline.
//!
//! Nothing here picks a backend or opens a file. [`encoder_facade`]
//! copies raw media itself, or starts the ffmpeg encoder subprocesses.
//! The host passes in something seekable to write to — a `File` or a
//! `Cursor<Vec<u8>>`.
//!
//! A render is driven, not run: [`Render::pump`] advances a slice of
//! ticks and hands control back. A thread can pump until it's done —
//! that's [`render`], which is what the desktop app calls.
//! [`Progress`] says which phase a render is in and how far along, and
//! the [`Canceller`] stops it wherever it is.

use num_rational::Ratio;
use num_traits::ToPrimitive;
use std::sync::Arc;
use sango_match::screens::Arrangement;

/// The cancel handle and the chapter list both belong to the encoder;
/// hosts reach them through this module.
pub use encoder_facade::{Canceller, Chapter};

/// What can go wrong rendering a replay.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Encoding, muxing, or writing the output. Carries
    /// [`encoder_facade::Error::Cancelled`] too — a killed
    /// [`Canceller`] ends the render as an error, and hosts tell that
    /// apart from a failure by asking the canceller.
    #[error(transparent)]
    Encoder(#[from] encoder_facade::Error),
    /// Booting, priming, or restoring the re-simulation pair.
    #[error(transparent)]
    Engine(#[from] sango_match::Error),
    /// A replay naming a side the two-seat pair doesn't have.
    #[error("bad local player index {0}")]
    BadLocalPlayer(usize),
    /// [`Render::pump`] called after it reported [`Progress::Done`].
    #[error("this render has already finished")]
    AlreadyFinished,
}

pub type Result<T> = std::result::Result<T, Error>;

/// What a render can write its container to: anything seekable, since
/// a finished container has fields that can only be filled in once the
/// stream ends: a `File`, or a `Cursor<Vec<u8>>` for a render kept in
/// memory.
pub trait Writer: std::io::Read + std::io::Write + std::io::Seek {}

impl<W: std::io::Read + std::io::Write + std::io::Seek> Writer for W {}

/// Which container a render lands in, and so which extension a save
/// dialog should offer. Raw output is uncompressed RGB24 with PCM, which
/// goes to Matroska; the shareable export is H.264/AAC in MP4.
pub fn container(raw_output: bool) -> encoder_facade::Container {
    if raw_output {
        encoder_facade::Container::Matroska
    } else {
        encoder_facade::Container::Mp4
    }
}

/// How hard the encoder works on an MP4 render: the quality target. A
/// raw render ignores it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Quality {
    /// Noticeably smaller files, for sharing where size matters.
    Small,
    /// What every render used before there was a choice.
    #[default]
    Standard,
    /// Closer to the emulator's picture, at a larger file.
    High,
    /// The picture exactly, as RGB H.264: very large, and only some
    /// players and editors open it.
    Lossless,
}

impl Quality {
    /// The encoder's target: x264's constant rate factor (lower is
    /// better), or its lossless mode.
    pub fn h264(self) -> encoder_facade::H264Quality {
        use encoder_facade::H264Quality as Q;
        match self {
            Quality::Small => Q::Crf(23),
            Quality::Standard => Q::Crf(18),
            Quality::High => Q::Crf(14),
            Quality::Lossless => Q::Lossless,
        }
    }
}

/// The encoder's speed/size trade for an MP4 render, at the same
/// quality. A raw render ignores it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Speed {
    /// Done sooner, a larger file.
    Faster,
    /// x264's own default, what every render used before there was a
    /// choice.
    #[default]
    Balanced,
    /// Takes longer, a smaller file.
    SmallerFile,
}

impl Speed {
    pub fn preset(self) -> encoder_facade::H264Preset {
        use encoder_facade::H264Preset as P;
        match self {
            Speed::Faster => P::Veryfast,
            Speed::Balanced => P::Medium,
            Speed::SmallerFile => P::Slow,
        }
    }
}

/// How an MP4 render's colour is stored and tagged. A lossless or raw
/// render stays RGB, which needs neither.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ColorMode {
    /// The video range with BT.709 tags, what video sites and phone
    /// players expect: some ignore or drop a full-range tag, and a
    /// full-range file played as the video range comes out with its
    /// darks crushed and its lights clipped.
    #[default]
    ShareSafe,
    /// Every level the emulator drew (full range), tagged as such: for
    /// an editor that reads the tags, before an upload re-encodes it.
    Editing,
}

impl ColorMode {
    pub fn color_info(self) -> encoder_facade::ColorInfo {
        match self {
            ColorMode::ShareSafe => encoder_facade::ColorInfo::BT709_LIMITED,
            ColorMode::Editing => encoder_facade::ColorInfo::SRGB_FULL,
        }
    }
}

/// What a video showing both players' consoles carries for sound. A
/// video of one console always has that console's sound alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ExportAudio {
    /// One track: the console of the player whose side the video is
    /// from. Video sites keep only a file's first track, so one track is
    /// what plays the same everywhere.
    #[default]
    ShownPlayer,
    /// One track: both consoles mixed, each at half its level (-6 dB),
    /// so the sum can't clip.
    BothMixed,
    /// A track per console, named after its player, the shown player's
    /// first and the only one a player picks on its own. For editing;
    /// a video site keeps only the first.
    SeparateTracks,
}

/// An MP4 render's encoder choices, kept by the host as they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Encoding {
    pub quality: Quality,
    pub speed: Speed,
    pub color: ColorMode,
}

/// Translate a render's choices into encoder settings. `width` and
/// `height` are the composed frame's native size; `tps` is the
/// console's exact frame clock
/// ([`sango_match::Backend::tps`]).
fn encoder_settings(
    scale: Option<usize>,
    encoding: Encoding,
    width: u32,
    height: u32,
    tps: Ratio<u32>,
    audio_sample_rate: Ratio<u32>,
    audio_tracks: usize,
) -> encoder_facade::Settings {
    let raw_output = scale.is_none();
    let quality = encoding.quality.h264();
    let lossless = quality == encoder_facade::H264Quality::Lossless;
    encoder_facade::Settings {
        video: encoder_facade::VideoSettings {
            // The archival path copies RGB channels into Matroska
            // without an encoder. The shareable path is CRF-rated,
            // which at this frame size is predictable where a bitrate
            // target would swing with the content.
            codec: if raw_output {
                encoder_facade::VideoCodec::RawRgb24
            } else {
                encoder_facade::VideoCodec::H264 { quality }
            },
            width,
            height,
            scale: scale.unwrap_or(1) as u32,
            keyframe_interval: if raw_output {
                RAW_KEYFRAME_INTERVAL
            } else {
                keyframe_interval(tps)
            },
            timescale: *tps.numer(),
            frame_duration: u64::from(*tps.denom()),
            // Lossless H.264 stays RGB, which carries no colour tags
            // (see the facade's lossless path).
            color: if raw_output {
                Some(encoder_facade::ColorInfo::SRGB_RGB_FULL)
            } else if lossless {
                None
            } else {
                Some(encoding.color.color_info())
            },
            // Sprites and flat colour, not camera footage.
            h264: encoder_facade::H264Tuning {
                preset: Some(encoding.speed.preset()),
                animation: true,
            },
        },
        audio: encoder_facade::AudioSettings {
            codec: if raw_output {
                encoder_facade::AudioCodec::PcmS16Le
            } else {
                encoder_facade::AudioCodec::Aac { bitrate: 384_000 }
            },
            sample_rate: encoder_facade::SampleRate::new(*audio_sample_rate.numer(), *audio_sample_rate.denom()),
            channels: AUDIO_CHANNELS as u8,
        },
        container: container(raw_output),
        audio_tracks,
        // Named by the render when they are a player each.
        audio_track_names: Vec::new(),
        // What the old pipeline's `-movflags +faststart` did: the
        // index goes in front of the media, so a player reading the
        // file in order can start before it has all of it. Matroska
        // ignores it.
        faststart: !raw_output,
    }
}

/// Frames between an MP4's keyframes: two seconds at the console's
/// exact frame clock (120 at the DS's ~59.83 fps). Keyframes are the
/// costliest frames, and half a second apart they spent bits a replay
/// is better off keeping in the picture; two seconds is still fine
/// granularity for scrubbing.
fn keyframe_interval(tps: Ratio<u32>) -> u32 {
    (tps.to_f64().unwrap_or(60.0) * KEYFRAME_SECONDS).round().max(1.0) as u32
}

const KEYFRAME_SECONDS: f64 = 2.0;

/// AAC exports stay at the broadly-supported 48 kHz rate. Raw exports
/// use the rate reported by the emulator instead.
const LOSSY_SAMPLE_RATE: f64 = 48_000.0;

const AUDIO_CHANNELS: usize = 2;

/// Frames between a raw render's keyframes, which are every frame in
/// all but name: the flag only spaces out Matroska's clusters and seek
/// points, half a second apart as always.
const RAW_KEYFRAME_INTERVAL: u32 = 30;

/// How far ahead of its encoders a render may get before a pump slice
/// gives up its turn — half a second of frames. Only bites on a backend
/// that queues instead of blocking; a blocking one never reports a depth
/// at all.
const MAX_ENCODER_QUEUE: u32 = 30;

/// Ticks one [`render`] pump slice runs before reporting progress. Small
/// enough that a progress bar moves several times a second, large enough
/// that the per-slice bookkeeping is noise next to the emulation.
const BLOCKING_SLICE_TICKS: usize = 8;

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

/// One screen's place on a [`Canvas`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Which of the console's screens, as an index into its
    /// [`sango_match::ScreenLayout`].
    pub screen: usize,
    /// From the screen's own native pixels to canvas pixels, as
    /// [`sango_match::screens::draw_affine`] takes it.
    pub transform: [f32; 6],
}

/// A video of a fixed size with the screens placed on it by the host,
/// instead of the default frame that is exactly the screens stacked.
/// What no screen covers stays black.
#[derive(Clone, Debug, PartialEq)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    /// Each exported seat's screens, shown perspective first: one entry,
    /// or two for a two-sided render. Drawn in order.
    pub seats: Vec<SeatPlacement>,
    /// Interpolate where a screen is drawn larger than it is, instead
    /// of repeating pixels.
    pub smooth: bool,
}

/// Where one seat's screens go on a [`Canvas`].
#[derive(Clone, Debug, PartialEq)]
pub enum SeatPlacement {
    Fixed(Vec<Placement>),
    /// melonDS's "Auto" sizing: the placement follows which screen the
    /// console's main (3D) display engine has been drawing on
    /// ([`sango_match::Side::main_engine_upper`]).
    Auto {
        /// The engine alternates between the screens.
        even: Vec<Placement>,
        /// It is on the upper screen.
        upper: Vec<Placement>,
        /// It is on the lower screen.
        lower: Vec<Placement>,
    },
}

impl SeatPlacement {
    /// The most canvas pixels per native pixel any of the seat's screens
    /// is drawn at, either way and in any of Auto's variants: how big
    /// the seat's picture is worth reading back.
    fn largest_scale(&self) -> f32 {
        let all: Vec<&Placement> = match self {
            SeatPlacement::Fixed(p) => p.iter().collect(),
            SeatPlacement::Auto { even, upper, lower } => even.iter().chain(upper).chain(lower).collect(),
        };
        all.iter()
            .map(|p| {
                let m = p.transform;
                m[0].hypot(m[1]).max(m[2].hypot(m[3]))
            })
            .fold(0.0f32, f32::max)
    }

    /// The placement for `history`, the last three frames' main-engine
    /// screen, newest first (`true` = upper).
    fn pick(&self, history: [bool; 3]) -> (u8, &[Placement]) {
        match self {
            SeatPlacement::Fixed(p) => (0, p),
            SeatPlacement::Auto { even, upper, lower } => {
                if history[0] == history[2] && history[0] != history[1] {
                    (0, even)
                } else if history[0] {
                    (1, upper)
                } else {
                    (2, lower)
                }
            }
        }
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

/// What a render knows of one Custom Screen's shown player's OK.
#[derive(Clone, Copy, Debug, Default)]
struct OkSeen {
    /// Seen still choosing: a done seen after it is the OK itself.
    choosing: bool,
    /// The tick of the OK (its sound asked for on it); one before the
    /// render first looked, for a clip that starts after it.
    at: Option<u32>,
}

impl OkSeen {
    /// What is known after a tick on which the shown player is `done`
    /// (or not), keeping `hold` ticks of the OK.
    fn next(self, done: bool, tick: u32, hold: u32) -> Self {
        match (self.at, done) {
            (Some(_), _) => self,
            (None, false) => Self { choosing: true, ..self },
            (None, true) if self.choosing => Self { at: Some(tick), ..self },
            (None, true) => Self {
                at: Some(tick.saturating_sub(hold.saturating_add(1))),
                ..self
            },
        }
    }
}

impl Cut {
    /// Whether `tick` (inside this Custom Screen) is left out, with what
    /// is known of the shown player's OK and the OK's `hold`, if kept.
    fn cuts(self, tick: u32, seen: OkSeen, hold: Option<u32>) -> bool {
        if tick < self.from || tick >= self.to {
            return false;
        }
        match (hold, seen.at) {
            (None, _) => true,
            // Still choosing: cut until the OK.
            (Some(_), None) => true,
            (Some(hold), Some(ok)) => {
                let back = ok.saturating_add(hold);
                tick < ok || (tick >= back && self.to.saturating_sub(back.max(self.from)) >= MIN_TAIL_CUT)
            }
        }
    }
}

/// The shortest cut worth making after a kept OK: a few frames left
/// out jump for nothing (0.25 s).
const MIN_TAIL_CUT: u32 = 15;

/// One Custom Screen's cut: `[from, to)`, the Custom Screen having
/// opened at `open` (from when the shown player's OK counts).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cut {
    pub open: u32,
    pub from: u32,
    pub to: u32,
}

/// A sped-up stretch's state (see [`Request::custom_screen_speedup`]).
struct Fast {
    /// In one now.
    active: bool,
    /// The next tick's frame is skipped.
    skip: bool,
    /// Frames written and audio frames written per track, since the
    /// stretch began: the audio is held to exactly the frames' length.
    frames: u64,
    audio: [u64; 2],
    /// Audio frames per video frame.
    per_frame: f64,
    keep_pitch: bool,
    /// Per track: the stretcher (pitch kept), or the plain buffer whose
    /// frame pairs are averaged (pitch up).
    stretch: [sango_match::stretch::Stretcher; 2],
    plain: [Vec<i16>; 2],
    out: Vec<i16>,
}

impl Fast {
    fn reset(&mut self) {
        self.skip = false;
        self.frames = 0;
        self.audio = [0; 2];
        for s in &mut self.stretch {
            s.reset();
        }
        for p in &mut self.plain {
            p.clear();
        }
    }

    fn push(&mut self, track: usize, samples: &[i16]) {
        if self.keep_pitch {
            self.stretch[track].push(samples);
        } else {
            self.plain[track].extend_from_slice(samples);
        }
    }

    /// The audio for one written frame of `track`: twice the time's worth
    /// played in one frame, padded with silence while the stretcher
    /// fills at a stretch's start.
    fn take(&mut self, track: usize) -> &[i16] {
        let want = ((self.frames + 1) as f64 * self.per_frame).round() as u64;
        let frames = want.saturating_sub(self.audio[track]) as usize;
        self.out.clear();
        if self.keep_pitch {
            let s = &mut self.stretch[track];
            while s.available() < frames && s.hop(2.0) {}
            let got = s.available().min(frames);
            self.out.resize(got * AUDIO_CHANNELS, 0);
            s.read(&mut self.out, got);
        } else {
            let p = &mut self.plain[track];
            let got = (p.len() / (AUDIO_CHANNELS * 2)).min(frames);
            for f in 0..got {
                for c in 0..AUDIO_CHANNELS {
                    let a = p[(f * 2) * AUDIO_CHANNELS + c] as i32;
                    let b = p[(f * 2 + 1) * AUDIO_CHANNELS + c] as i32;
                    self.out.push(((a + b) / 2) as i16);
                }
            }
            p.drain(..got * 2 * AUDIO_CHANNELS);
        }
        self.out.resize(frames * AUDIO_CHANNELS, 0);
        self.audio[track] += frames as u64;
        &self.out
    }
}

/// Where a [`Render::pump`] left the render.

/// Something a host draws over each written frame (an input display).
pub trait Overlay: Send {
    /// Draw over `frame` (RGBA8, `width` × `height`), the frame of
    /// playhead tick `tick` (input pairs consumed, as the player counts).
    /// `screens` is where each exported seat's screens were drawn on
    /// it, shown perspective first — empty without a [`Canvas`].
    fn draw(&mut self, tick: u32, frame: &mut [u8], width: u32, height: u32, screens: &[&[Placement]]);
}

/// Where a [`Render::pump`] left the render.
#[derive(Debug)]
pub enum Progress<T> {
    /// Still re-simulating: `done` of `total` ticks, counted from where
    /// the re-sim actually started (the snapshot tick for a
    /// jump-started clip) so a bar doesn't sit near-done from tick one.
    Rendering { done: usize, total: usize },
    /// Every frame is in and the media backend is finishing. Nothing
    /// left to feed; pump again to let it.
    Flushing,
    /// The container is closed and the writer is handed back.
    Done(T),
}

/// Which half of the render a driver is in.
enum Phase {
    Rendering,
    Flushing,
    Finished,
}

/// One audio track's path from emulator PCM to encoder PCM. Raw output
/// uses [`Passthrough`]; encoded output uses [`Resampler`].
/// The render loop doesn't need to know which one it owns.
trait AudioConverter: Send {
    /// Convert interleaved stereo `samples`, using `out` when conversion
    /// needs storage, and return the PCM to hand to the encoder.
    fn convert<'a>(&mut self, source_rate: f64, samples: &'a [i16], out: &'a mut Vec<i16>) -> &'a [i16];

    /// Forget any conversion state when a new written span begins.
    fn reset(&mut self) {}
}

/// Native-rate PCM handed straight through to the encoder.
struct Passthrough;

impl AudioConverter for Passthrough {
    fn convert<'a>(&mut self, _source_rate: f64, samples: &'a [i16], _out: &'a mut Vec<i16>) -> &'a [i16] {
        samples
    }
}

/// One audio track's offline rate conversion: samples staged at the
/// console's own rate, read out at the output's through the same
/// windowed-sinc kernel the live player resamples with
/// ([`sango_match::resample`]), so a video's highs sound as bright as
/// the match did; the plain lerp this replaced rolled them off. An
/// export isn't paced, so the ratio is fixed and the whole stage
/// converts every take.
#[derive(Default)]
struct Resampler {
    /// Interleaved stereo at the console's rate, from `RADIUS - 1`
    /// frames of history behind the cursor on.
    source: Vec<i16>,
    /// Fractional read position into `source`, in frames.
    cursor: f64,
    kernel: sango_match::resample::Kernel,
}

impl Resampler {
    fn feed(&mut self, samples: &[i16]) {
        self.source.extend_from_slice(samples);
    }

    /// Convert everything staged into `out` at `step` source frames per
    /// output frame, keeping the frames the kernel still reads: the
    /// `RADIUS` ahead of the cursor wait for the next take, the
    /// `RADIUS - 1` behind it stay as history. Returns output frames
    /// written.
    fn take(&mut self, step: f64, out: &mut Vec<i16>) -> usize {
        use sango_match::resample::RADIUS;
        out.clear();
        if !step.is_finite() || step <= 0.0 {
            return 0;
        }
        let available = self.source.len() / AUDIO_CHANNELS;
        let mut written = 0;
        while (self.cursor as usize) + RADIUS < available {
            self.kernel.interpolate(&self.source, AUDIO_CHANNELS, self.cursor, out);
            written += 1;
            self.cursor += step;
        }
        let consumed = (self.cursor as usize).saturating_sub(RADIUS - 1).min(available);
        if consumed > 0 {
            self.source.drain(..consumed * AUDIO_CHANNELS);
            self.cursor -= consumed as f64;
        }
        written
    }
}

impl AudioConverter for Resampler {
    fn convert<'a>(&mut self, source_rate: f64, samples: &'a [i16], out: &'a mut Vec<i16>) -> &'a [i16] {
        self.feed(samples);
        let frames = self.take(source_rate / LOSSY_SAMPLE_RATE, out);
        &out[..frames * AUDIO_CHANNELS]
    }

    fn reset(&mut self) {
        self.source.clear();
        self.cursor = 0.0;
    }
}

fn audio_converter(raw_output: bool) -> Box<dyn AudioConverter> {
    if raw_output {
        Box::new(Passthrough)
    } else {
        Box::new(Resampler::default())
    }
}

/// A running render of a recorded match.
///
/// One linear pair re-sim produces both perspectives at once, so the
/// two-sided layout is a compose of the two seats' frames rather than a
/// second simulation. A tick reaches the encoders when it's inside the
/// clip's span AND its round is selected in [`Request::rounds_mask`] —
/// the same ordering as a render form's round checkboxes, which come
/// from the same file marks. Unwritten spans still simulate; they just
/// aren't written. Each written round becomes a chapter in the output
/// container.
pub struct Render<W: Writer> {
    playback: sango_match::Playback,
    session: encoder_facade::Session,
    /// The container bytes' destination, wrapped in the appender +
    /// fixup applier every render needs from it. Taken at the close,
    /// which consumes it.
    output: Option<encoder_facade::Output<W>>,
    canceller: Canceller,
    phase: Phase,

    /// The seat whose screen and audio lead the output — the
    /// recording's local side, or the other one under
    /// [`Request::swap_sides`].
    first_seat: usize,
    twosided: bool,
    /// The sound the render writes, [`ExportAudio::ShownPlayer`] for a
    /// one-seat render whatever was asked.
    audio: ExportAudio,
    /// Each seat's sound for this tick, by slot (shown seat first),
    /// converted and waiting to be written, mixed or dropped.
    pending: [Vec<i16>; 2],
    /// The mix of [`Self::pending`], for [`ExportAudio::BothMixed`].
    mixed: Vec<i16>,
    /// How far one seat's sound may run ahead of the other's in a mix
    /// before it is mixed with silence instead of waiting, in samples.
    mix_slack: usize,
    clip_start: u32,
    clip_end: u32,
    round_marks: Vec<u32>,
    rounds_mask: Vec<bool>,
    round_titles: Vec<String>,
    /// Last round the mask selects; past it there is nothing left to
    /// write, so the re-sim stops rather than simulating the tail.
    last_selected: Option<usize>,

    /// One seat's canvas — its screens stacked vertically (a single
    /// screen is the one-screen case) — and where each seat's lands in
    /// the output frame. Seats compose side by side.
    side_size: (u32, u32),
    /// The console's screens, for restacking each seat's canonical
    /// (side-by-side) frame into the vertical arrangement above.
    layout: sango_match::ScreenLayout,
    /// The scale the frame is composed at, times native: the display
    /// renderer's internal resolution, or the output resolution when the
    /// encoder's whole-number upscale can't get there from it.
    compose_scale: u32,
    /// Seats a display renderer draws, by seat number.
    display: [bool; 2],
    /// One seat's canvas, for a frame that arrives at a scale other than
    /// `compose_scale` (a display renderer still warming up, one that fell
    /// back to native, or an output size the internal one doesn't divide).
    seat_scratch: Vec<u8>,
    /// The host's canvas, when the frame is one ([`Request::canvas`]).
    canvas: Option<Canvas>,
    /// Per seat: the last three frames' main-engine screen, newest
    /// first, and which of an auto placement's variants is drawn.
    main_engine: [[bool; 3]; 2],
    auto_drawn: [u8; 2],
    /// The composed frame, at `compose_scale` (or the canvas's size).
    frame: Vec<u8>,
    /// The host's overlay, and the frame with it drawn: the composed
    /// frame persists between ticks (a canvas only redraws its screens),
    /// so the overlay goes on a copy.
    overlay: Option<Box<dyn Overlay>>,
    overlaid: Vec<u8>,
    custom_screen_speedup: bool,
    fast: Fast,
    frame_size: (u32, u32),
    /// [`Request::cuts`], sorted, each with what is known of its shown
    /// player's OK (with [`Request::ok_hold`]), and whether the last
    /// tick was in one or faded out into one.
    cuts: Vec<(Cut, OkSeen)>,
    ok_hold: Option<u32>,
    in_cut: bool,
    faded_out: bool,

    scratch: Vec<i16>,
    samples: Vec<i16>,
    audio_converters: [Box<dyn AudioConverter>; 2],
    prev_should_write: bool,

    /// Chapter bookkeeping, in output frames: the open chapter's
    /// (round, first written frame), closed when the written round
    /// changes or a mask gap stops writing.
    frames_written: u64,
    chapters: Vec<Chapter>,
    open_chapter: Option<(usize, u64)>,

    progress_base: usize,
    progress_total: usize,
    /// See [`Self::software_fallback`].
    software_fallback: bool,
    tps: f64,
}

impl<W: Writer> Render<W> {
    /// Boot the re-simulation and open the media backend.
    ///
    /// `open_output` opens the destination. The pair boots first so its
    /// audio rate can configure the raw stream; the output opens
    /// after the backend, so neither kind of failure can truncate a file
    /// it will never fill.
    pub fn new(
        request: Request<'_>,
        open_output: impl FnOnce() -> encoder_facade::Result<W>,
        canceller: &Canceller,
    ) -> Result<Self> {
        let Request {
            backend,
            config,
            rounds_mask,
            round_titles,
            clip,
            scale,
            encoding,
            twosided,
            audio,
            seat_names,
            swap_sides,
            renderer,
            canvas,
            overlay,
            custom_screen_speedup,
            keep_pitch,
            mut cuts,
            ok_hold,
        } = request;
        cuts.sort_unstable();
        let cuts = cuts.into_iter().map(|c| (c, OkSeen::default())).collect();
        canceller.check()?;
        let local_player = config.local_player;
        if local_player >= 2 {
            return Err(Error::BadLocalPlayer(local_player));
        }
        let first_seat = if swap_sides { 1 - local_player } else { local_player };

        // One seat's canvas is its screens stacked vertically — for a
        // single-screen console that's the screen itself — so each side
        // reads as one console; the output frame is one canvas, or the
        // two seats side by side.
        // A recording is a link battle, so the canvas is whatever that
        // mode composes — an export never carries a screen the match
        // itself didn't show.
        let layout = backend.screen_layout(sango_match::SessionMode::PvP {
            match_type: config.match_type,
        });
        let native_side = Arrangement::STACKED.size(&layout);
        let raw_output = scale.is_none();
        let audio = if twosided { audio } else { ExportAudio::ShownPlayer };
        let audio_tracks = audio_track_count(audio);

        // Jump-start a clip from its capture: the pair starts at the
        // capture tick and only the (≤ one keyframe interval) gap to the
        // span start simulates unwritten. A capture at or after the span
        // start is no use — the clip's first frame has to come from a
        // stepped tick.
        let land_on = clip.snapshot.as_deref().filter(|c| c.tick() < clip.start);

        // Boot. Priming is encoder-free but bounded (~a few hundred
        // ticks), and it's the one part of a render that can't be
        // sliced: the pair primes by running until its traps say it's
        // there. A jump-started clip skips the walk outright — the
        // restore replaces everything it would have reached.
        // Observed when the custom screens are sped up: that's what says
        // when one is open.
        let set = backend.open_replay(config)?;
        canceller.check()?;
        // "Wait for "OK" sound" reads each player's OK the same way.
        let booted = boot_cancellable(&set, land_on, custom_screen_speedup || ok_hold.is_some(), canceller);
        // A cancel during the walk fails the boot; say it as a cancel.
        canceller.check()?;
        let mut playback = booted?;
        // Drop the audio the boot piled up (nothing drained during it).
        playback.discard_audio();

        // A console the video doesn't show is still emulated (both
        // consoles run the match), but nothing it draws is ever read:
        // it skips drawing its picture, as a live match's remote seat
        // does. Its sound is made only where the video has it.
        let other = 1 - first_seat;
        if !twosided {
            playback.set_seat_render(other, false);
        }
        if !twosided || audio == ExportAudio::ShownPlayer {
            playback.set_seat_host_audio(other, false);
        }

        // What the frame is composed at, times native, for the internal
        // resolution `internal`: that resolution, letting the encoder's
        // nearest-neighbor upscale reach the output when it divides
        // evenly; otherwise the output resolution itself.
        let compose = |internal: u32| match scale {
            None => (internal, 1),
            Some(n) => {
                let n = n.max(1) as u32;
                if n % internal == 0 {
                    (internal, n / internal)
                } else {
                    (n, 1)
                }
            }
        };

        // The display renderer, on every seat the video shows. A seat
        // the engine can't give it to stays native, and so does the
        // composition if none took it. Each is read back no bigger than
        // the video shows its screens (see `readback_scale`).
        let mut display = [false; 2];
        let mut software_fallback = false;
        if renderer.kind != sango_match::DisplayRendererKind::Native {
            let internal = renderer.scale.clamp(1, 16) as u32;
            for (slot, seat) in [first_seat, other].into_iter().enumerate() {
                if slot == 0 || twosided {
                    let shown = match &canvas {
                        Some(c) => c.seats.get(slot).map_or(0.0, SeatPlacement::largest_scale),
                        None => compose(internal).0 as f32,
                    };
                    let seat_renderer = sango_match::DisplayRenderer {
                        output_scale: readback_scale(internal, shown),
                        ..renderer
                    };
                    display[seat] = playback.set_display_renderer(seat, seat_renderer, layout.composite_size());
                    // OpenGL couldn't start: this seat is drawn by the
                    // console's own (software) renderer instead.
                    software_fallback |= !display[seat];
                    canceller.check()?;
                }
            }
        }
        let internal = if display.iter().any(|&d| d) {
            renderer.scale.clamp(1, 16) as u32
        } else {
            1
        };
        let (compose_scale, encoder_scale) = compose(internal);
        let side_size = (native_side.0 * compose_scale, native_side.1 * compose_scale);
        let (width, height) = if twosided {
            (side_size.0 * 2, side_size.1)
        } else {
            side_size
        };
        // A canvas is the frame, whatever the screens were drawn at.
        let (width, height, encoder_scale) = match &canvas {
            Some(c) => (c.width, c.height, 1),
            None => (width, height, encoder_scale),
        };

        // A raw render copies the emulator's PCM into Matroska and
        // describes its hardware clock exactly. Encoded AAC stays at
        // 48 kHz, with the offline converter below bridging any source
        // rate.
        let audio_sample_rate = if raw_output {
            playback.side(first_seat).audio_sample_rate()
        } else {
            Ratio::from_integer(LOSSY_SAMPLE_RATE as u32)
        };
        let mut settings = encoder_settings(
            scale.map(|_| encoder_scale as usize),
            encoding,
            width,
            height,
            backend.tps(),
            audio_sample_rate,
            audio_tracks,
        );
        if audio == ExportAudio::SeparateTracks {
            settings.audio_track_names = vec![seat_names[first_seat].clone(), seat_names[1 - first_seat].clone()];
        }
        canceller.check()?;
        let session = encoder_facade::Session::new(settings, canceller)?;
        canceller.check()?;
        let output = encoder_facade::Output::new(open_output()?);

        let progress_base = playback.cursor() as usize;
        // The re-sim stops at the last selected section's end (see
        // `render_slice`), so that end is the bar's 100% — an export of
        // only early sections (say, a random-battle recording's setup)
        // would otherwise finish with the bar barely started. The last
        // section has no closing mark; its selection means the re-sim
        // runs the clip out.
        let progress_stop = rounds_mask
            .iter()
            .rposition(|&s| s)
            .and_then(|last| clip.round_marks.get(last))
            .map_or(usize::MAX, |&t| t as usize);
        let progress_total = (clip.end as usize)
            .min(playback.total() as usize)
            .min(progress_stop)
            .saturating_sub(progress_base);
        Ok(Self {
            session,
            output: Some(output),
            canceller: canceller.clone(),
            phase: Phase::Rendering,
            first_seat,
            twosided,
            audio,
            pending: Default::default(),
            mixed: Vec::new(),
            // A quarter second: far more than two consoles running the
            // same frames ever drift apart, far less than anyone notices
            // as an echo if one went quiet.
            mix_slack: (audio_sample_rate.to_f64().unwrap_or(48_000.0) / 4.0) as usize * AUDIO_CHANNELS,
            clip_start: clip.start,
            clip_end: clip.end,
            round_marks: clip.round_marks.clone(),
            rounds_mask: rounds_mask.to_vec(),
            round_titles: round_titles.to_vec(),
            last_selected: rounds_mask.iter().rposition(|&s| s),
            side_size,
            layout,
            compose_scale,
            display,
            seat_scratch: Vec::new(),
            canvas,
            main_engine: [[true; 3]; 2],
            overlay,
            overlaid: Vec::new(),
            custom_screen_speedup,
            cuts,
            ok_hold,
            in_cut: false,
            faded_out: false,
            fast: Fast {
                active: false,
                skip: false,
                frames: 0,
                audio: [0; 2],
                per_frame: audio_sample_rate.to_f64().unwrap_or(48_000.0) / backend.tps().to_f64().unwrap_or(60.0),
                keep_pitch,
                stretch: std::array::from_fn(|_| {
                    sango_match::stretch::Stretcher::new(audio_sample_rate.to_integer().max(1))
                }),
                plain: Default::default(),
                out: Vec::new(),
            },
            frame_size: (width, height),
            auto_drawn: [0; 2],
            // Opaque black: a canvas only ever draws its screens.
            frame: [0, 0, 0, 0xff].repeat((width * height) as usize),
            scratch: vec![0i16; 16384 * AUDIO_CHANNELS],
            samples: Vec::new(),
            audio_converters: std::array::from_fn(|_| audio_converter(raw_output)),
            prev_should_write: false,
            frames_written: 0,
            chapters: vec![],
            open_chapter: None,
            progress_base,
            progress_total,
            software_fallback,
            tps: backend.tps().to_f64().unwrap_or(60.0),
            playback,
        })
    }

    /// An OpenGL renderer was asked for and a console the video shows
    /// couldn't have it, so its picture is the console's own (software)
    /// one: worth telling the person who picked OpenGL.
    pub fn software_fallback(&self) -> bool {
        self.software_fallback
    }

    /// The console's frame clock, ticks per second: what a host turns
    /// [`Progress::Rendering`]'s ticks into real time with.
    pub fn tps(&self) -> f64 {
        self.tps
    }

    /// Advance the render by at most `max_ticks` re-simulated ticks, or
    /// drive one step of the close, and report where that left it.
    ///
    /// A slice also ends early when the encoders are running behind
    /// ([`MAX_ENCODER_QUEUE`]), so a host that can't block still can't
    /// outrun them. Pump again after giving the encoders a turn.
    pub fn pump(&mut self, max_ticks: usize) -> Result<Progress<W>> {
        match self.phase {
            Phase::Rendering => {
                if self.render_slice(max_ticks)? {
                    return Ok(Progress::Rendering {
                        done: (self.playback.cursor() as usize).saturating_sub(self.progress_base),
                        total: self.progress_total,
                    });
                }
                if let Some(open) = self.open_chapter.take() {
                    self.close_chapter(open);
                }
                self.session.begin_finish()?;
                self.phase = Phase::Flushing;
                Ok(Progress::Flushing)
            }
            Phase::Flushing => {
                self.canceller.check()?;
                let Some(fixups) = self.session.poll_finish(&self.chapters)? else {
                    return Ok(Progress::Flushing);
                };
                let mut output = self.output.take().ok_or(Error::AlreadyFinished)?;
                output.append(&self.session.take_output())?;
                let written = output.finish(&fixups)?;
                self.phase = Phase::Finished;
                Ok(Progress::Done(written))
            }
            Phase::Finished => Err(Error::AlreadyFinished),
        }
    }

    /// Re-simulate up to `max_ticks` ticks, writing the ones that
    /// belong to the render. `true` if there are more to come.
    fn render_slice(&mut self, max_ticks: usize) -> Result<bool> {
        for _ in 0..max_ticks {
            if self.session.queue_depth() > MAX_ENCODER_QUEUE {
                return Ok(true);
            }
            self.canceller.check()?;
            if !self.playback.step() {
                return Ok(false);
            }
            let tick = self.playback.cursor();
            let cur_round = self.round_marks.partition_point(|&m| m <= tick);
            if tick > self.clip_end || self.last_selected.is_none_or(|last| cur_round > last) {
                return Ok(false);
            }
            self.write_tick(tick, cur_round)?;
        }
        Ok(true)
    }

    /// One re-simulated tick: gate it, blit and drain what it produced,
    /// and pass the encoders' output on to the sink.
    fn write_tick(&mut self, tick: u32, cur_round: usize) -> Result<()> {
        let should_write = tick >= self.clip_start && self.rounds_mask.get(cur_round).copied().unwrap_or(false);
        if let Some(open) = self.open_chapter {
            if !should_write || open.0 != cur_round {
                self.close_chapter(open);
                self.open_chapter = None;
            }
        }
        if should_write && self.open_chapter.is_none() {
            self.open_chapter = Some((cur_round, self.frames_written));
        }
        // A cut ("Skip Custom Screen"): the round goes on, nothing of it
        // is written.
        if self.ok_hold.is_some() {
            self.note_ok(tick);
        }
        let cut = should_write && self.cut_at(tick);
        // In after a cut, or after a tick faded out for a cut that turned
        // out not to come (the OK seen on the tick it would have begun).
        let fade_in = (std::mem::replace(&mut self.in_cut, cut) || self.faded_out) && !cut;
        let should_write = should_write && !cut;
        if should_write && !self.prev_should_write {
            for converter in &mut self.audio_converters {
                converter.reset();
            }
            for pending in &mut self.pending {
                pending.clear();
            }
        }
        self.prev_should_write = should_write;

        // Drain each seat's tick of audio; raw PCM goes straight
        // through at the emulator's rate, while encoded audio is
        // converted to 48 kHz. Then blit the seat's frame.
        // Track/screen order: shown perspective first. An unwritten
        // tick still drains — the consoles' own rings are small, and
        // sound left there would open the next span as a stale burst —
        // it just goes nowhere.
        // A sped-up stretch (an open custom screen): every other frame,
        // and the sound sped up to match.
        // The tick before a cut ends any sped-up stretch, so its faded
        // sound is written as it is rather than held back in one.
        let fade_out = should_write && self.cut_at(tick.saturating_add(1));
        self.faded_out = fade_out;
        // The kept OK plays at its own speed: sped up, the stretch would
        // squeeze its sound and lose its ends to the stretcher.
        let fast = self.custom_screen_speedup
            && should_write
            && !fade_out
            && !self.in_ok_hold(tick)
            && self.playback.either_player_in_custom_screen();
        if fast != self.fast.active {
            self.fast.reset();
            self.fast.active = fast;
        }
        let write_frame = should_write && !(fast && self.fast.skip);
        if fast {
            self.fast.skip = !self.fast.skip;
        }

        let order: [usize; 2] = [self.first_seat, 1 - self.first_seat];
        // An auto placement follows the console's 3D screen; when one
        // moves, what it drew before has to go.
        if let Some(canvas) = &self.canvas {
            let mut moved = false;
            for (slot, &seat) in order.iter().enumerate() {
                let Some(placement) = canvas.seats.get(slot) else { continue };
                if let Some(upper) = self.playback.side(seat).main_engine_upper() {
                    let h = &mut self.main_engine[seat];
                    *h = [upper, h[0], h[1]];
                }
                let (variant, _) = placement.pick(self.main_engine[seat]);
                moved |= std::mem::replace(&mut self.auto_drawn[slot], variant) != variant;
            }
            if moved {
                for px in self.frame.chunks_exact_mut(4) {
                    px.copy_from_slice(&[0, 0, 0, 0xff]);
                }
            }
        }
        for (slot, &seat) in order.iter().enumerate() {
            if !self.twosided && slot > 0 {
                break;
            }
            let mut side = self.playback.side(seat);
            let rate = side.audio_sample_rate().to_f64().unwrap();
            loop {
                // What landed is whatever fit: a drain fills as far as
                // it goes and reports the console's whole total.
                let written = side
                    .drain_audio(&mut self.scratch)
                    .min(self.scratch.len() / AUDIO_CHANNELS);
                if written == 0 {
                    break;
                }
                if should_write {
                    let drained = &self.scratch[..written * AUDIO_CHANNELS];
                    let samples = self.audio_converters[slot].convert(rate, drained, &mut self.samples);
                    self.pending[slot].extend_from_slice(samples);
                }
            }
            if write_frame {
                let drawn = if self.display[seat] {
                    side.frame_scaled()
                } else {
                    side.frame().map(|f| (1, f))
                };
                if let (Some(canvas), Some((scale, fb))) = (&self.canvas, &drawn) {
                    // The seam's frame is the screens left to right;
                    // each goes where the host's canvas puts it.
                    let s = *scale as usize;
                    let stride = self.layout.composite_size().0 as usize * s;
                    let (cw, ch) = (canvas.width as usize, canvas.height as usize);
                    let placements = canvas
                        .seats
                        .get(slot)
                        .map(|p| p.pick(self.main_engine[seat]).1)
                        .unwrap_or(&[]);
                    for placement in placements {
                        let Some(screen) = self.layout.screens.get(placement.screen) else {
                            continue;
                        };
                        let x0: u32 = self.layout.screens[..placement.screen].iter().map(|s| s.width).sum();
                        let rect = sango_match::screens::SrcRect {
                            stride,
                            x: x0 as usize * s,
                            y: 0,
                            w: screen.width as usize * s,
                            h: screen.height as usize * s,
                        };
                        // The transform is from native pixels.
                        let mut m = placement.transform;
                        for v in &mut m[..4] {
                            *v /= s as f32;
                        }
                        sango_match::screens::draw_affine(fb, rect, &mut self.frame, cw, ch, &m, canvas.smooth);
                    }
                } else if let Some((scale, fb)) = drawn.as_ref().map(|(s, f)| (*s, f)) {
                    let width = if self.twosided {
                        self.side_size.0 as usize * 2
                    } else {
                        self.side_size.0 as usize
                    };
                    let x = slot * self.side_size.0 as usize;
                    if scale == self.compose_scale {
                        blit_seat(&mut self.frame, width, x, &self.layout.scaled(scale), &fb);
                    } else {
                        // Restack at the frame's own scale, then resample
                        // into the seat's column.
                        let (sw, sh, stacked) = Arrangement::STACKED.rearrange(&fb, &self.layout.scaled(scale));
                        let (dw, dh) = (self.side_size.0 as usize, self.side_size.1 as usize);
                        self.seat_scratch.resize(dw * dh * 4, 0);
                        sango_match::screens::resample(
                            &stacked,
                            sw as usize,
                            sh as usize,
                            &mut self.seat_scratch,
                            dw,
                            dh,
                        );
                        for row in 0..dh {
                            let at = (row * width + x) * 4;
                            self.frame[at..at + dw * 4]
                                .copy_from_slice(&self.seat_scratch[row * dw * 4..(row + 1) * dw * 4]);
                        }
                    }
                }
            }
        }
        // The tick's sound, as the render's audio setting has it: faded
        // in after a cut, and out into the next.
        if should_write {
            if fade_in || fade_out {
                for pending in &mut self.pending {
                    fade(pending, fade_in);
                }
            }
            self.write_pending_audio(fast, write_frame)?;
        }
        if fast && write_frame {
            self.fast.frames += 1;
        }
        if write_frame {
            if let Some(overlay) = self.overlay.as_mut() {
                self.overlaid.clear();
                self.overlaid.extend_from_slice(&self.frame);
                let order = [self.first_seat, 1 - self.first_seat];
                let screens: Vec<&[Placement]> = self
                    .canvas
                    .as_ref()
                    .map(|c| {
                        c.seats
                            .iter()
                            .enumerate()
                            .map(|(slot, p)| p.pick(self.main_engine[order[slot]]).1)
                            .collect()
                    })
                    .unwrap_or_default();
                overlay.draw(tick, &mut self.overlaid, self.frame_size.0, self.frame_size.1, &screens);
                self.session.write_video(&self.overlaid)?;
            } else {
                self.session.write_video(&self.frame)?;
            }
            self.frames_written += 1;
        }
        // Whatever the encoders have finished goes to the output as
        // the render runs, so memory stays flat however long the
        // replay is.
        let bytes = self.session.take_output();
        self.output.as_mut().ok_or(Error::AlreadyFinished)?.append(&bytes)?;
        Ok(())
    }

    /// Write the seats' converted sound for this tick to the tracks the
    /// audio setting says: the shown seat's alone (the other's dropped),
    /// a track each, or the two mixed into one. A sped-up stretch takes
    /// it through [`Fast`] like any other track's.
    fn write_pending_audio(&mut self, fast: bool, write_frame: bool) -> Result<()> {
        let mixed = self.audio == ExportAudio::BothMixed;
        match self.audio {
            ExportAudio::ShownPlayer => self.pending[1].clear(),
            ExportAudio::SeparateTracks => {}
            // What one seat has past the other stays pending.
            ExportAudio::BothMixed => mix_pending(&mut self.pending, self.mix_slack, &mut self.mixed),
        }
        for track in 0..audio_track_count(self.audio) {
            let samples: &[i16] = if mixed { &self.mixed } else { &self.pending[track] };
            if fast {
                self.fast.push(track, samples);
            } else if !samples.is_empty() {
                self.session.write_audio(track, samples)?;
            }
            if !mixed {
                self.pending[track].clear();
            }
            if fast && write_frame {
                let samples = self.fast.take(track);
                self.session.write_audio(track, samples)?;
            }
        }
        Ok(())
    }

    /// The Custom Screen `tick` falls in (from its opening to its cut's
    /// end), if any.
    fn cut_of(&self, tick: u32) -> Option<usize> {
        let i = self.cuts.partition_point(|(c, _)| c.to <= tick);
        self.cuts.get(i).is_some_and(|(c, _)| c.open <= tick).then_some(i)
    }

    /// With "Wait for "OK" sound": the tick the shown player presses OK
    /// on the Custom Screen `tick` falls in. Done is a state that lasts
    /// until the screen closes, so only a done after a seen choosing is
    /// the OK; one already done when first looked at (a clip starting
    /// after it) is taken as long past.
    fn note_ok(&mut self, tick: u32) {
        let Some(i) = self.cut_of(tick) else { return };
        if self.cuts[i].1.at.is_some() {
            return;
        }
        let done = self.playback.players_done_with_custom_screen()[self.first_seat];
        self.cuts[i].1 = self.cuts[i].1.next(done, tick, self.ok_hold.unwrap_or(0));
    }

    /// Whether `tick` is in the kept stretch of a shown player's OK.
    fn in_ok_hold(&self, tick: u32) -> bool {
        let (Some(hold), Some(i)) = (self.ok_hold, self.cut_of(tick)) else { return false };
        self.cuts[i].1.at.is_some_and(|ok| ok <= tick && tick < ok.saturating_add(hold))
    }

    /// Whether `tick` is cut: inside a cut, and with "Wait for "OK"
    /// sound" not from the shown player's OK through its sound, nor in
    /// a cut after it too short to be worth one.
    fn cut_at(&self, tick: u32) -> bool {
        let Some(i) = self.cut_of(tick) else { return false };
        let (c, seen) = self.cuts[i];
        c.cuts(tick, seen, self.ok_hold)
    }

    fn close_chapter(&mut self, (round, start): (usize, u64)) {
        if self.frames_written > start {
            let title = self
                .round_titles
                .get(round)
                .cloned()
                .unwrap_or_else(|| format!("Round {}", round + 1));
            self.chapters.push(Chapter {
                title,
                start_frame: start,
                end_frame: self.frames_written,
            });
        }
    }
}

/// Fade a tick's interleaved stereo sound in from silence (`up`) or out
/// to it, along its whole length: a cut's edge without a click.
fn fade(samples: &mut [i16], up: bool) {
    let frames = samples.len() / AUDIO_CHANNELS;
    if frames == 0 {
        return;
    }
    for (i, frame) in samples.chunks_exact_mut(AUDIO_CHANNELS).enumerate() {
        let k = (i as f32 + 0.5) / frames as f32;
        let gain = if up { k } else { 1.0 - k };
        for s in frame {
            *s = (*s as f32 * gain).round() as i16;
        }
    }
}

/// The scale a display renderer drawing at `internal` times native
/// reads its frames back at, for screens the video shows at `shown`
/// times native at most ([`sango_match::DisplayRenderer::output_scale`],
/// `0` for `internal` itself). The GPU halves the picture on the way
/// out (each pixel the average of a 2×2 block, as the render's own
/// shrinking does on the CPU), so only what the video shows crosses to
/// the CPU and gets copied. Halving only, and never below what is shown:
/// a picture shown at or above its internal resolution, or between two
/// halvings, is read back whole or at the halving above it, and the
/// render scales the rest as before.
fn readback_scale(internal: u32, shown: f32) -> u8 {
    let internal = internal.clamp(1, 16);
    if shown <= 0.0 {
        return 0;
    }
    // One pixel past a whole scale is the next one, as the viewer rounds.
    let shown = (shown - 0.001).ceil().max(1.0) as u32;
    let mut out = internal;
    while out % 2 == 0 && out / 2 >= shown {
        out /= 2;
    }
    if out == internal {
        0
    } else {
        out as u8
    }
}

/// Boot `set`'s pair for a render ([`sango_match::ReplaySet::linear_observed`]),
/// stopping the priming walk when `canceller` is killed: the walk is
/// seconds long, and before this a Cancel clicked during it only took
/// once the walk was over. The walk checks the set's own cancel flag,
/// so a watcher passes the canceller's on to it.
fn boot_cancellable(
    set: &sango_match::ReplaySet,
    land_on: Option<&sango_match::Capture>,
    observe: bool,
    canceller: &Canceller,
) -> std::result::Result<sango_match::Playback, sango_match::Error> {
    {
        let booted = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !booted.load(std::sync::atomic::Ordering::Relaxed) {
                    if canceller.is_cancelled() {
                        set.cancel();
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            });
            let result = set.linear_observed(land_on, observe);
            booted.store(true, std::sync::atomic::Ordering::Relaxed);
            result
        })
    }
}

/// How many audio tracks a render with this sound writes.
fn audio_track_count(audio: ExportAudio) -> usize {
    match audio {
        ExportAudio::SeparateTracks => 2,
        ExportAudio::ShownPlayer | ExportAudio::BothMixed => 1,
    }
}

/// Mix the two seats' waiting sound into `out`, each at half its level
/// (-6 dB) so the sum can't clip, as far as both have sound. What one
/// seat has past the other waits for the other's next tick; the consoles
/// run the same frames, so that is a few samples at most. Past `slack`
/// samples ahead (a seat that went quiet), the excess is mixed with
/// silence instead, so the sound never falls behind the picture.
fn mix_pending(pending: &mut [Vec<i16>; 2], slack: usize, out: &mut Vec<i16>) {
    let (a, b) = (pending[0].len(), pending[1].len());
    let both = a.min(b);
    let longest = a.max(b);
    let take = if longest - both > slack { longest - slack } else { both };
    let take = take - take % AUDIO_CHANNELS;
    out.clear();
    out.extend((0..take).map(|i| {
        let x = pending[0].get(i).copied().unwrap_or(0) as i32;
        let y = pending[1].get(i).copied().unwrap_or(0) as i32;
        ((x + y) / 2) as i16
    }));
    for p in pending.iter_mut() {
        p.drain(..take.min(p.len()));
    }
}

/// What [`render`] tells its host as it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Report {
    /// The pair is booted and the encoders are open: the frames start
    /// now. Whether an OpenGL renderer that was asked for couldn't start
    /// ([`Render::software_fallback`]), and the console's frame clock in
    /// ticks per second ([`Render::tps`]).
    Started { software_fallback: bool, tps: f64 },
    /// `done` of `total` ticks re-simulated (see [`Progress::Rendering`]).
    Rendering { done: usize, total: usize },
    /// Every frame is in; the encoders are finishing and the container
    /// is being closed. Said once.
    Finalizing,
}

/// Run a render to completion on the calling thread, reporting how far
/// along it is as it goes — the shape a host with a thread to spare
/// wants; see the module docs.
pub fn render<W: Writer>(
    request: Request<'_>,
    open_output: impl FnOnce() -> encoder_facade::Result<W>,
    canceller: &Canceller,
    mut report: impl FnMut(Report),
) -> Result<W> {
    let mut render = Render::new(request, open_output, canceller)?;
    report(Report::Started {
        software_fallback: render.software_fallback(),
        tps: render.tps(),
    });
    let mut finalizing = false;
    loop {
        match render.pump(BLOCKING_SLICE_TICKS)? {
            Progress::Rendering { done, total } => report(Report::Rendering { done, total }),
            Progress::Flushing => {
                if !std::mem::replace(&mut finalizing, true) {
                    report(Report::Finalizing);
                }
            }
            Progress::Done(done) => return Ok(done),
        }
    }
}

/// Copy one seat's frame onto the output frame in its column at `x`,
/// restacking the screens vertically. The seam's frame buffer is the
/// canonical composition — one row-major RGBA8 bitmap, the console's
/// screens left to right ([`sango_match::Side::frame`]) — and the
/// output lays those same screens top to bottom instead
/// ([`Arrangement::STACKED`]); a single-screen console is the one-screen
/// case of the same walk. A short buffer (a seat that hasn't drawn yet)
/// blits the rows it has and leaves the rest.
fn blit_seat(dst: &mut [u8], dst_width: usize, x: usize, layout: &sango_match::ScreenLayout, src: &[u8]) {
    Arrangement::STACKED.blit(src, layout, dst, dst_width, x);
}

#[cfg(test)]
mod tests {

    /// A cut's edges fade the sound to silence and back, along the
    /// tick, so it doesn't click.
    /// Waiting for the OK: cut to the shown player's OK, keep its sound,
    /// cut again to the lead before the turn; a cut left too short to
    /// be worth one is kept; an OK from before the render looked counts
    /// as long past.
    #[test]
    fn a_cut_waits_for_the_shown_players_ok() {
        let c = Cut { open: 100, from: 160, to: 1000 };
        let hold = Some(48);
        let mut seen = OkSeen::default();
        for t in 100..400 {
            seen = seen.next(t >= 400, t, 48);
        }
        assert!(!c.cuts(150, seen, hold) && c.cuts(160, seen, hold) && c.cuts(399, seen, hold));
        seen = seen.next(true, 400, 48);
        assert_eq!(seen.at, Some(400));
        assert!(!c.cuts(400, seen, hold) && !c.cuts(447, seen, hold));
        assert!(c.cuts(448, seen, hold) && c.cuts(999, seen, hold) && !c.cuts(1000, seen, hold));
        // The other player close behind: the few ticks left are kept.
        let short = Cut { to: 455, ..c };
        assert!(!c.cuts(447, seen, hold) && !short.cuts(450, seen, hold));
        // Already done when first looked at: nothing kept for it.
        let late = OkSeen::default().next(true, 500, 48);
        assert!(c.cuts(500, late, hold) && c.cuts(600, late, hold));
        // Without the wait, the whole span goes.
        assert!(c.cuts(447, seen, None));
    }

    #[test]
    fn a_cut_fades_its_edges() {
        let mut out = vec![1000i16; 8];
        fade(&mut out, false);
        assert_eq!(out, vec![875, 875, 625, 625, 375, 375, 125, 125]);
        let mut up = vec![1000i16; 8];
        fade(&mut up, true);
        assert_eq!(up, vec![125, 125, 375, 375, 625, 625, 875, 875]);
    }

    use super::*;

    /// Every pixel says which seat and row it came from, so a blit that
    /// slipped by a row or a slot still fills the frame but fails the
    /// per-pixel check. Row-major, like the seam's composed frame.
    fn seat_frame(tag: u8, w: usize, h: usize) -> Vec<u8> {
        (0..w * h)
            .flat_map(|i| [tag, (i / w) as u8, (i % w) as u8, 0xff])
            .collect()
    }

    /// A single-screen console's two seats land side by side, row for
    /// row.
    #[test]
    fn single_screen_seats_compose_side_by_side() {
        let (w, h) = (240usize, 160usize);
        let screens = sango_match::ScreenLayout::single(w as u32, h as u32);
        let (left, right) = (seat_frame(1, w, h), seat_frame(2, w, h));
        let mut composed = vec![0u8; w * 2 * h * 4];
        blit_seat(&mut composed, w * 2, 0, &screens, &left);
        blit_seat(&mut composed, w * 2, w, &screens, &right);

        for row in 0..h {
            let line = &composed[row * w * 2 * 4..(row + 1) * w * 2 * 4];
            assert_eq!(&line[..w * 4], &left[row * w * 4..(row + 1) * w * 4], "row {row} left");
            assert_eq!(
                &line[w * 4..],
                &right[row * w * 4..(row + 1) * w * 4],
                "row {row} right"
            );
        }
    }

    /// A multi-screen console's seat restacks its screens vertically:
    /// the seam hands one row-major bitmap with the screens left to
    /// right ([`sango_match::Side::frame`]), and the seat's column in
    /// the output carries screen 0's rows, then screen 1's.
    #[test]
    fn multi_screen_seat_restacks_screens_vertically() {
        // A DS-shaped seat: two 8-wide screens composed into a 16-wide
        // row-major frame by the engine.
        let (sw, sh) = (8usize, 4usize);
        let screen = sango_match::Screen {
            width: sw as u32,
            height: sh as u32,
        };
        let screens = sango_match::ScreenLayout::new([screen, screen]);
        let canonical = seat_frame(1, sw * 2, sh);
        let mut composed = vec![0u8; sw * sh * 2 * 4];
        blit_seat(&mut composed, sw, 0, &screens, &canonical);

        let canonical_line = |y: usize, x: usize| &canonical[(y * sw * 2 + x) * 4..(y * sw * 2 + x + sw) * 4];
        let line = |y: usize| &composed[y * sw * 4..(y + 1) * sw * 4];
        for row in 0..sh {
            assert_eq!(line(row), canonical_line(row, 0), "upper screen row {row}");
            assert_eq!(line(row + sh), canonical_line(row, sw), "lower screen row {row}");
        }
    }

    /// Two multi-screen seats land side by side, each restacked into
    /// its own column.
    #[test]
    fn multi_screen_seats_compose_side_by_side() {
        let (sw, sh) = (8usize, 4usize);
        let screen = sango_match::Screen {
            width: sw as u32,
            height: sh as u32,
        };
        let screens = sango_match::ScreenLayout::new([screen, screen]);
        let (left, right) = (seat_frame(1, sw * 2, sh), seat_frame(2, sw * 2, sh));
        let out_w = sw * 2;
        let mut composed = vec![0u8; out_w * sh * 2 * 4];
        blit_seat(&mut composed, out_w, 0, &screens, &left);
        blit_seat(&mut composed, out_w, sw, &screens, &right);

        for row in 0..sh * 2 {
            let line = &composed[row * out_w * 4..(row + 1) * out_w * 4];
            // Each column is its seat's tag throughout.
            assert!(line[..sw * 4].chunks_exact(4).all(|px| px[0] == 1), "row {row} left");
            assert!(line[sw * 4..].chunks_exact(4).all(|px| px[0] == 2), "row {row} right");
        }
    }

    /// A seat that hasn't drawn yet hands back an empty buffer; the
    /// blit leaves the frame alone rather than panicking or smearing.
    #[test]
    fn an_undrawn_seat_blits_nothing() {
        let mut composed = vec![7u8; 240 * 160 * 4];
        let screens = sango_match::ScreenLayout::single(240, 160);
        blit_seat(&mut composed, 240, 0, &screens, &[]);
        assert!(composed.iter().all(|&b| b == 7));
    }

    /// The offline resampler holds the ratio: 32768 Hz in, 48 kHz out,
    /// and the output length tracks input × ratio with only the
    /// kernel's lookahead (`RADIUS` source frames, about 6 output
    /// frames) withheld.
    #[test]
    fn the_resampler_holds_its_ratio() {
        let mut resampler = Resampler::default();
        let mut out = Vec::new();
        let mut total = 0usize;
        for _ in 0..100 {
            let input = vec![100i16; 548 * 2];
            total += resampler.convert(32_768.0, &input, &mut out).len() / AUDIO_CHANNELS;
        }
        let want = (548.0 * 100.0 * 48000.0 / 32768.0) as usize;
        assert!(total.abs_diff(want) < 8, "{total} output frames for {want} expected");
    }

    /// The DS's sound clock, in Hz.
    const DS_RATE: f64 = 33_513_982.0 / 1_024.0;

    /// A stereo sine at `hz`, `frames` long, sampled at `rate`.
    fn tone(hz: f64, rate: f64, frames: usize, amplitude: f64) -> Vec<i16> {
        (0..frames)
            .flat_map(|f| {
                let v = (amplitude * (2.0 * std::f64::consts::PI * hz * f as f64 / rate).sin()) as i16;
                [v, v]
            })
            .collect()
    }

    /// One channel's RMS level, leaving out both ends' edge effects.
    fn rms(samples: &[i16]) -> f64 {
        let left: Vec<f64> = samples.iter().step_by(AUDIO_CHANNELS).map(|&s| s as f64).collect();
        let middle = &left[left.len() / 10..left.len() * 9 / 10];
        (middle.iter().map(|s| s * s).sum::<f64>() / middle.len() as f64).sqrt()
    }

    /// The linear interpolation exports used before, kept to compare
    /// against.
    fn lerp(source: &[i16], step: f64) -> Vec<i16> {
        let frames = source.len() / AUDIO_CHANNELS;
        let mut out = Vec::new();
        let mut cursor = 0.0f64;
        while (cursor as usize) + 1 < frames {
            let i = cursor as usize;
            let frac = cursor - i as f64;
            for c in 0..AUDIO_CHANNELS {
                let a = source[i * AUDIO_CHANNELS + c] as f64;
                let b = source[(i + 1) * AUDIO_CHANNELS + c] as f64;
                out.push((a + (b - a) * frac) as i16);
            }
            cursor += step;
        }
        out
    }

    /// A high tone keeps its level through the export's resampler,
    /// where the linear interpolation it replaced dulled it: the sinc
    /// kernel's passband is flat far further up.
    #[test]
    fn a_high_tone_keeps_its_level() {
        let amplitude = 10_000.0;
        let full = amplitude / std::f64::consts::SQRT_2;
        // At 6 kHz the lerp loses about a tenth of the level and the
        // kernel next to none; at 10 kHz a quarter against a few percent.
        for (hz, floor) in [(6_000.0, 0.99), (10_000.0, 0.94)] {
            let input = tone(hz, DS_RATE, 8_192, amplitude);
            let mut resampler = Resampler::default();
            let mut out = Vec::new();
            let sinc = rms(resampler.convert(DS_RATE, &input, &mut out)) / full;
            let linear = rms(&lerp(&input, DS_RATE / LOSSY_SAMPLE_RATE)) / full;
            assert!(sinc > floor, "{hz} Hz kept at {sinc:.3} of its level");
            assert!(sinc > linear + 0.08, "{hz} Hz: sinc {sinc:.3}, linear {linear:.3}");
        }
    }

    /// Sound arrives a tick at a time in uneven pieces; the output must
    /// be the same as converting it in one go — no seams, nothing lost
    /// or repeated at the piece boundaries.
    #[test]
    fn piecewise_feeding_matches_one_take() {
        let input = tone(3_000.0, DS_RATE, 6_000, 8_000.0);
        let mut whole = Resampler::default();
        let mut out = Vec::new();
        let expected = whole.convert(DS_RATE, &input, &mut out).to_vec();

        let mut pieces = Resampler::default();
        let mut got = Vec::new();
        let mut at = 0;
        for (n, size) in [1usize, 7, 547, 548, 3, 1_000, 2_000].iter().cycle().enumerate() {
            if at >= input.len() || n > 1_000 {
                break;
            }
            let end = (at + size * AUDIO_CHANNELS).min(input.len());
            got.extend_from_slice(pieces.convert(DS_RATE, &input[at..end], &mut out));
            at = end;
        }
        // Same length; the same samples, give or take the rounding of a
        // cursor that the pieces rebase as they drain.
        assert_eq!(got.len(), expected.len());
        for (i, (a, b)) in got.iter().zip(&expected).enumerate() {
            assert!((a - b).abs() <= 1, "sample {i}: {a} piecewise, {b} in one take");
        }
    }

    /// Two-second keyframes at the console's exact clock; raw keeps its
    /// half-second clusters.
    #[test]
    fn keyframes_are_two_seconds_apart() {
        let ds = Ratio::new(33_513_982, 560_190);
        assert_eq!(keyframe_interval(ds), 120);
        let gba = Ratio::new(16_777_216, 280_896);
        assert_eq!(keyframe_interval(gba), 119);
        let mp4 = encoder_settings(
            Some(4),
            Encoding::default(),
            256,
            384,
            ds,
            Ratio::from_integer(48_000),
            1,
        );
        assert_eq!(mp4.video.keyframe_interval, 120);
        let raw = encoder_settings(None, Encoding::default(), 256, 384, ds, ds, 1);
        assert_eq!(raw.video.keyframe_interval, RAW_KEYFRAME_INTERVAL);
    }

    /// The default encoding is what every render used before there was
    /// a choice — CRF 18 at x264's default preset — tuned for animation
    /// and tagged share-safe; lossless stays RGB with no colour tags.
    #[test]
    fn encoding_choices_reach_the_encoder() {
        let tps = Ratio::new(33_513_982, 560_190);
        let rate = Ratio::from_integer(48_000);
        let settings = |encoding| encoder_settings(Some(4), encoding, 256, 384, tps, rate, 1).video;

        let standard = settings(Encoding::default());
        assert_eq!(
            standard.codec,
            encoder_facade::VideoCodec::H264 {
                quality: encoder_facade::H264Quality::Crf(18)
            }
        );
        assert_eq!(standard.h264.preset, Some(encoder_facade::H264Preset::Medium));
        assert!(standard.h264.animation);
        assert_eq!(standard.color, Some(encoder_facade::ColorInfo::BT709_LIMITED));

        let editing = settings(Encoding {
            quality: Quality::High,
            speed: Speed::SmallerFile,
            color: ColorMode::Editing,
        });
        assert_eq!(
            editing.codec,
            encoder_facade::VideoCodec::H264 {
                quality: encoder_facade::H264Quality::Crf(14)
            }
        );
        assert_eq!(editing.h264.preset, Some(encoder_facade::H264Preset::Slow));
        assert_eq!(editing.color, Some(encoder_facade::ColorInfo::SRGB_FULL));

        let lossless = settings(Encoding {
            quality: Quality::Lossless,
            ..Encoding::default()
        });
        assert_eq!(
            lossless.codec,
            encoder_facade::VideoCodec::H264 {
                quality: encoder_facade::H264Quality::Lossless
            }
        );
        assert_eq!(lossless.color, None);
        assert_eq!(Quality::Small.h264(), encoder_facade::H264Quality::Crf(23));
        assert_eq!(Speed::Faster.preset(), encoder_facade::H264Preset::Veryfast);
    }

    /// A mix is both seats at half level, as far as both have sound;
    /// the rest waits, unless one seat runs past the slack (gone quiet),
    /// when the excess is mixed with silence.
    #[test]
    fn a_mix_halves_both_and_keeps_what_one_has_past_the_other() {
        let mut pending = [vec![100, -100, 32_767, 32_767, 8, 8], vec![300, 100, 32_767, 32_767]];
        let mut out = Vec::new();
        mix_pending(&mut pending, 64, &mut out);
        assert_eq!(out, vec![200, 0, 32_767, 32_767]);
        assert_eq!(pending, [vec![8, 8], vec![]]);
        // The other seat's next tick catches up.
        pending[1].extend_from_slice(&[2, 4]);
        mix_pending(&mut pending, 64, &mut out);
        assert_eq!(out, vec![5, 6]);
        assert_eq!(pending, [vec![], vec![]]);
        // A seat that went quiet: past the slack, mixed with silence.
        pending[0] = vec![10; 12];
        mix_pending(&mut pending, 4, &mut out);
        assert_eq!(out, vec![5; 8]);
        assert_eq!(pending[0].len(), 4);
    }

    /// A picture is read back halved as far as the video still shows it
    /// at or above that size, never smaller than shown, and whole when
    /// it is shown at its internal resolution or bigger.
    #[test]
    fn the_readback_is_halved_down_to_the_size_shown() {
        // Shown at or above the internal resolution: read back whole.
        assert_eq!(readback_scale(4, 4.0), 0);
        assert_eq!(readback_scale(4, 8.0), 0);
        assert_eq!(readback_scale(1, 1.0), 0);
        // Whole halvings.
        assert_eq!(readback_scale(4, 2.0), 2);
        assert_eq!(readback_scale(4, 1.0), 1);
        assert_eq!(readback_scale(8, 2.0), 2);
        assert_eq!(readback_scale(6, 3.0), 3);
        // Between two halvings: the one above it, the CPU does the rest.
        assert_eq!(readback_scale(4, 3.0), 0);
        assert_eq!(readback_scale(8, 2.5), 4);
        assert_eq!(readback_scale(6, 2.0), 3);
        // An odd resolution can't be halved.
        assert_eq!(readback_scale(5, 1.0), 0);
        // A hair over a whole size is that size, as the viewer rounds.
        assert_eq!(readback_scale(4, 2.0004), 2);
        assert_eq!(readback_scale(4, 0.5), 1);
        // A seat with nothing on the canvas keeps the default.
        assert_eq!(readback_scale(4, 0.0), 0);
    }

    /// A seat's size is its biggest screen either way (an aspect can
    /// stretch one axis), over every Auto variant.
    #[test]
    fn a_seats_largest_scale_covers_every_screen_and_variant() {
        let at = |sx: f32, sy: f32| Placement {
            screen: 0,
            transform: [sx, 0.0, 0.0, sy, 0.0, 0.0],
        };
        assert_eq!(
            SeatPlacement::Fixed(vec![at(2.0, 2.0), at(1.0, 1.0)]).largest_scale(),
            2.0
        );
        assert_eq!(SeatPlacement::Fixed(vec![at(3.0, 2.0)]).largest_scale(), 3.0);
        // A quarter turn swaps the axes into the other entries.
        let turned = Placement {
            screen: 1,
            transform: [0.0, 2.5, -2.5, 0.0, 0.0, 0.0],
        };
        assert_eq!(SeatPlacement::Fixed(vec![turned]).largest_scale(), 2.5);
        let auto = SeatPlacement::Auto {
            even: vec![at(1.0, 1.0)],
            upper: vec![at(3.0, 3.0)],
            lower: vec![at(2.0, 2.0)],
        };
        assert_eq!(auto.largest_scale(), 3.0);
        assert_eq!(SeatPlacement::Fixed(vec![]).largest_scale(), 0.0);
    }

    /// Separate tracks are the only two-track sound; a mix is one.
    #[test]
    fn only_separate_tracks_write_two() {
        assert_eq!(audio_track_count(ExportAudio::ShownPlayer), 1);
        assert_eq!(audio_track_count(ExportAudio::BothMixed), 1);
        assert_eq!(audio_track_count(ExportAudio::SeparateTracks), 2);
        assert_eq!(ExportAudio::default(), ExportAudio::ShownPlayer);
    }

    #[test]
    fn passthrough_returns_native_pcm_directly() {
        let input = vec![-32_768, 32_767, -123, 456];
        let mut out = vec![7; input.len()];
        let samples = Passthrough.convert(32_768.0, &input, &mut out);
        assert_eq!(samples, input);
        assert_eq!(samples.as_ptr(), input.as_ptr());
    }

    #[test]
    fn rational_tick_rates_preserve_exact_video_timestamps() {
        for (clock, ticks_per_frame) in [(16_777_216, 280_896), (16_756_991, 280_095)] {
            // Both the hardware timebase and its reduced form must describe
            // the same frame duration without rounding through a float.
            for tps in [
                Ratio::new_raw(clock, ticks_per_frame),
                Ratio::new(clock, ticks_per_frame),
            ] {
                let settings = encoder_settings(
                    Some(1),
                    Encoding::default(),
                    240,
                    160,
                    tps,
                    Ratio::from_integer(48_000),
                    1,
                );
                assert_eq!(
                    u64::from(settings.video.timescale) * u64::from(ticks_per_frame),
                    u64::from(clock) * settings.video.frame_duration
                );
                assert_eq!(settings.audio.sample_rate, encoder_facade::SampleRate::integer(48_000));
            }
        }
    }

    #[test]
    fn native_sample_rates_preserve_the_hardware_clocks() {
        let gba = Ratio::from_integer(32_768);
        assert_eq!(gba.to_f64().unwrap(), 32_768.0);
        let ds = Ratio::new(33_513_982, 1_024);
        assert_eq!(ds.to_f64().unwrap(), 33_513_982.0 / 1_024.0);

        let settings = encoder_settings(
            None,
            Encoding::default(),
            240,
            160,
            Ratio::new(16_777_216, 280_896),
            ds,
            1,
        );
        assert_eq!(settings.video.codec, encoder_facade::VideoCodec::RawRgb24);
        assert_eq!(settings.audio.codec, encoder_facade::AudioCodec::PcmS16Le);
        assert_eq!(
            Ratio::new(
                settings.audio.sample_rate.numerator,
                settings.audio.sample_rate.denominator
            ),
            ds
        );
        assert_eq!(settings.audio.sample_rate.as_f64(), 33_513_982.0 / 1_024.0);
        assert_eq!(settings.container, encoder_facade::Container::Matroska);
    }
}
