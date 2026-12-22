//! A render's state, and booting the re-simulation and opening the
//! encoders it starts from.

use num_rational::Ratio;
use num_traits::ToPrimitive;
use sango_match::screens::Arrangement;

use crate::audio::{audio_converter, audio_track_count, AudioConverter};
use crate::compose::readback_scale;
use crate::cut::OkSeen;
use crate::encoder::{encoder_settings, sharp_scale, AUDIO_CHANNELS, LOSSY_SAMPLE_RATE};
use crate::pump::Phase;
use crate::speedup::Fast;
use crate::{Canceller, Canvas, Chapter, Clip, Cut, Error, ExportAudio, Overlay, Request, Result, SeatPlacement};

/// What a render can write its container to: anything seekable, since
/// a finished container has fields that can only be filled in once the
/// stream ends: a `File`, or a `Cursor<Vec<u8>>` for a render kept in
/// memory.
pub trait Writer: std::io::Read + std::io::Write + std::io::Seek {}

impl<W: std::io::Read + std::io::Write + std::io::Seek> Writer for W {}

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
    pub(super) playback: sango_match::Playback,
    pub(super) session: encoder_facade::Session,
    /// The container bytes' destination, wrapped in the appender +
    /// fixup applier every render needs from it. Taken at the close,
    /// which consumes it.
    pub(super) output: Option<encoder_facade::Output<W>>,
    pub(super) canceller: Canceller,
    pub(super) phase: Phase,

    /// The seat whose screen and audio lead the output — the
    /// recording's local side, or the other one under
    /// [`Request::swap_sides`].
    pub(super) first_seat: usize,
    pub(super) twosided: bool,
    /// The sound the render writes, [`ExportAudio::ShownPlayer`] for a
    /// one-seat render whatever was asked.
    pub(super) audio: ExportAudio,
    /// Each seat's sound for this tick, by slot (shown seat first),
    /// converted and waiting to be written, mixed or dropped.
    pub(super) pending: [Vec<i16>; 2],
    /// The mix of [`Self::pending`], for [`ExportAudio::BothMixed`].
    pub(super) mixed: Vec<i16>,
    /// How far one seat's sound may run ahead of the other's in a mix
    /// before it is mixed with silence instead of waiting, in samples.
    pub(super) mix_slack: usize,
    pub(super) clip_start: u32,
    pub(super) clip_end: u32,
    pub(super) round_marks: Vec<u32>,
    pub(super) rounds_mask: Vec<bool>,
    pub(super) round_titles: Vec<String>,
    /// Last round the mask selects; past it there is nothing left to
    /// write, so the re-sim stops rather than simulating the tail.
    pub(super) last_selected: Option<usize>,

    /// One seat's canvas — its screens stacked vertically (a single
    /// screen is the one-screen case) — and where each seat's lands in
    /// the output frame. Seats compose side by side.
    pub(super) side_size: (u32, u32),
    /// The console's screens, for restacking each seat's canonical
    /// (side-by-side) frame into the vertical arrangement above.
    pub(super) layout: sango_match::ScreenLayout,
    /// The scale the frame is composed at, times native: the display
    /// renderer's internal resolution, or the output resolution when the
    /// encoder's whole-number upscale can't get there from it.
    pub(super) compose_scale: u32,
    /// Seats a display renderer draws, by seat number.
    pub(super) display: [bool; 2],
    /// One seat's canvas, for a frame that arrives at a scale other than
    /// `compose_scale` (a display renderer still warming up, one that fell
    /// back to native, or an output size the internal one doesn't divide).
    pub(super) seat_scratch: Vec<u8>,
    /// The host's canvas, when the frame is one ([`Request::canvas`]).
    pub(super) canvas: Option<Canvas>,
    /// Per seat: the last three frames' main-engine screen, newest
    /// first, and which of an auto placement's variants is drawn.
    pub(super) main_engine: [[bool; 3]; 2],
    pub(super) auto_drawn: [u8; 2],
    /// The composed frame, at `compose_scale` (or the canvas's size).
    pub(super) frame: Vec<u8>,
    /// The host's overlay, and the frame with it drawn: the composed
    /// frame persists between ticks (a canvas only redraws its screens),
    /// so the overlay goes on a copy.
    pub(super) overlay: Option<Box<dyn Overlay>>,
    pub(super) overlaid: Vec<u8>,
    pub(super) custom_screen_speedup: bool,
    pub(super) fast: Fast,
    pub(super) frame_size: (u32, u32),
    /// [`Request::cuts`], sorted, each with what is known of its shown
    /// player's OK (with [`Request::ok_hold`]), and whether the last
    /// tick was in one or faded out into one.
    pub(super) cuts: Vec<(Cut, OkSeen)>,
    pub(super) ok_hold: Option<u32>,
    pub(super) in_cut: bool,
    pub(super) faded_out: bool,

    pub(super) scratch: Vec<i16>,
    pub(super) samples: Vec<i16>,
    pub(super) audio_converters: [Box<dyn AudioConverter>; 2],
    pub(super) prev_should_write: bool,
    /// The tick from which a span opened on a round's start has its
    /// sound (see [`OLD_ROUND_SOUND`](crate::audio::OLD_ROUND_SOUND)).
    pub(super) muted_until: u32,

    /// Chapter bookkeeping, in output frames: the open chapter's
    /// (round, first written frame), closed when the written round
    /// changes or a mask gap stops writing.
    pub(super) frames_written: u64,
    pub(super) chapters: Vec<Chapter>,
    pub(super) open_chapter: Option<(usize, u64)>,

    pub(super) progress_base: usize,
    pub(super) progress_total: usize,
    /// See [`Self::software_fallback`].
    pub(super) software_fallback: bool,
    pub(super) tps: f64,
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
        let first_seat = first_seat(config.local_player, swap_sides)?;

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
        // "Wait for "OK" sound" reads each player's OK the same way.
        let mut playback = boot_playback(&set, land_on, custom_screen_speedup || ok_hold.is_some(), canceller)?;

        let other = 1 - first_seat;
        silence_unshown_seat(&mut playback, other, twosided, audio);

        let (display, software_fallback) = start_display_renderers(
            &mut playback,
            renderer,
            [first_seat, other],
            twosided,
            canvas.as_ref(),
            &layout,
            scale,
            canceller,
        )?;
        let internal = if display.iter().any(|&d| d) {
            renderer.scale.clamp(1, 16) as u32
        } else {
            1
        };
        let (compose_scale, encoder_scale) = compose_scale(scale, internal);
        let side_size = (native_side.0 * compose_scale, native_side.1 * compose_scale);
        let (width, height, encoder_scale) = frame_size(side_size, twosided, canvas.as_ref(), encoder_scale);
        let encoder_scale = sharp_scale(encoder_scale, encoding, width, height);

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
        let (session, output) = open_encoder(settings, open_output, canceller)?;

        let progress_base = playback.cursor() as usize;
        let progress_total = progress_total(rounds_mask, clip, &playback, progress_base);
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
            fast: Fast::new(audio_sample_rate, backend.tps(), keep_pitch),
            frame_size: (width, height),
            auto_drawn: [0; 2],
            // Opaque black: a canvas only ever draws its screens.
            frame: [0, 0, 0, 0xff].repeat((width * height) as usize),
            scratch: vec![0i16; 16384 * AUDIO_CHANNELS],
            samples: Vec::new(),
            audio_converters: std::array::from_fn(|_| audio_converter(raw_output)),
            prev_should_write: false,
            muted_until: 0,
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
    /// [`Progress::Rendering`](crate::Progress::Rendering)'s ticks into real time with.
    pub fn tps(&self) -> f64 {
        self.tps
    }
}

/// The seat whose screen and audio lead the output: the recording's
/// local side, or the other one under [`Request::swap_sides`].
fn first_seat(local_player: usize, swap_sides: bool) -> Result<usize> {
    if local_player >= 2 {
        return Err(Error::BadLocalPlayer(local_player));
    }
    Ok(if swap_sides { 1 - local_player } else { local_player })
}

/// The seats, shown perspective first: the order of the video's
/// screens and sound tracks.
pub(super) fn seat_order(first_seat: usize) -> [usize; 2] {
    [first_seat, 1 - first_seat]
}

/// Boot `set`'s pair ([`boot_cancellable`]) and drop the audio the boot
/// piled up.
fn boot_playback(
    set: &sango_match::ReplaySet,
    land_on: Option<&sango_match::Capture>,
    observe: bool,
    canceller: &Canceller,
) -> Result<sango_match::Playback> {
    canceller.check()?;
    let booted = boot_cancellable(set, land_on, observe, canceller);
    // A cancel during the walk fails the boot; say it as a cancel.
    canceller.check()?;
    let mut playback = booted?;
    // Drop the audio the boot piled up (nothing drained during it).
    playback.discard_audio();
    Ok(playback)
}

/// A console the video doesn't show is still emulated (both consoles
/// run the match), but nothing it draws is ever read: it skips drawing
/// its picture, as a live match's remote seat does. Its sound is made
/// only where the video has it.
fn silence_unshown_seat(playback: &mut sango_match::Playback, other: usize, twosided: bool, audio: ExportAudio) {
    if !twosided {
        playback.set_seat_render(other, false);
    }
    if !twosided || audio == ExportAudio::ShownPlayer {
        playback.set_seat_host_audio(other, false);
    }
}

/// What the frame is composed at, times native, for the internal
/// resolution `internal`: that resolution, letting the encoder's
/// nearest-neighbor upscale reach the output when it divides evenly;
/// otherwise the output resolution itself. With the encoder's upscale
/// from it.
fn compose_scale(scale: Option<usize>, internal: u32) -> (u32, u32) {
    match scale {
        None => (internal, 1),
        Some(n) => {
            let n = n.max(1) as u32;
            if n % internal == 0 {
                (internal, n / internal)
            } else {
                (n, 1)
            }
        }
    }
}

/// The display renderer, on every seat the video shows, `seats` shown
/// perspective first. A seat the engine can't give it to stays native,
/// and so does the composition if none took it. Each is read back no
/// bigger than the video shows its screens (see `readback_scale`).
/// Which seats took it, by seat number, and whether one couldn't.
fn start_display_renderers(
    playback: &mut sango_match::Playback,
    renderer: sango_match::DisplayRenderer,
    seats: [usize; 2],
    twosided: bool,
    canvas: Option<&Canvas>,
    layout: &sango_match::ScreenLayout,
    scale: Option<usize>,
    canceller: &Canceller,
) -> Result<([bool; 2], bool)> {
    let mut display = [false; 2];
    let mut software_fallback = false;
    if renderer.kind != sango_match::DisplayRendererKind::Native {
        let internal = renderer.scale.clamp(1, 16) as u32;
        for (slot, seat) in seats.into_iter().enumerate() {
            if slot == 0 || twosided {
                let shown = match canvas {
                    Some(c) => c.seats.get(slot).map_or(0.0, SeatPlacement::largest_scale),
                    None => compose_scale(scale, internal).0 as f32,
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
    Ok((display, software_fallback))
}

/// The video's size and the encoder's upscale: one seat's canvas, or
/// the two side by side.
fn frame_size(side_size: (u32, u32), twosided: bool, canvas: Option<&Canvas>, encoder_scale: u32) -> (u32, u32, u32) {
    let (width, height) = if twosided {
        (side_size.0 * 2, side_size.1)
    } else {
        side_size
    };
    // A canvas is the frame, whatever the screens were drawn at.
    match canvas {
        Some(c) => (c.width, c.height, 1),
        None => (width, height, encoder_scale),
    }
}

/// Start the encoders, then open the destination: after the backend, so
/// neither kind of failure can truncate a file it will never fill.
fn open_encoder<W: Writer>(
    settings: encoder_facade::Settings,
    open_output: impl FnOnce() -> encoder_facade::Result<W>,
    canceller: &Canceller,
) -> Result<(encoder_facade::Session, encoder_facade::Output<W>)> {
    canceller.check()?;
    let session = encoder_facade::Session::new(settings, canceller)?;
    canceller.check()?;
    let output = encoder_facade::Output::new(open_output()?);
    Ok((session, output))
}

/// The progress bar's 100%, in ticks from `base`. The re-sim stops at
/// the last selected section's end (see `render_slice`), so that end is
/// the bar's 100% — an export of only early sections (say, a
/// random-battle recording's setup) would otherwise finish with the bar
/// barely started. The last section has no closing mark; its selection
/// means the re-sim runs the clip out.
fn progress_total(rounds_mask: &[bool], clip: &Clip, playback: &sango_match::Playback, base: usize) -> usize {
    let progress_stop = rounds_mask
        .iter()
        .rposition(|&s| s)
        .and_then(|last| clip.round_marks.get(last))
        .map_or(usize::MAX, |&t| t as usize);
    (clip.end as usize)
        .min(playback.total() as usize)
        .min(progress_stop)
        .saturating_sub(base)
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
