//! Standalone (no-netplay) emulator session: one machine on a link
//! with nobody on the other end. Boots a ROM with the user-selected
//! save and accepts joyflag input from the host's tick loop. The video
//! frame plumbing mirrors the other sessions — the driver publishes the
//! console's frame into the session's own
//! [`Framebuffer`](crate::Framebuffer).
//!
//! The console comes from the game's own registration
//! ([`start_solo`](sango_match::Backend::start_solo)), so this
//! session never learns which emulator is underneath and a game whose
//! engine offers no single-player ride simply says so.
//!
//! The console runs wherever the host drives it from. [`Driver::tick`]
//! is one emulated frame,
//! and the host decides what turns it: a desktop runs it on a thread of
//! its own, paced to [`Driver::fps_target`]; a browser calls it from the
//! event loop. Neither the thread nor the pacing lives here. Audio
//! follows as a
//! pure consumer through the shared
//! [`Stream`](crate::audio::Stream) rate control, so a
//! stalled or torn-down audio device costs sound, never the session.
//!
//! No priming happens: this is a vanilla ride for one player, where
//! netplay's traps would have nothing to prime towards.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::local::Pacing;
use crate::InputCell;

pub struct SinglePlayerSession {
    game: &'static sango_gamesupport::Game,
    /// The seam's solo ride, clone-shared with whatever drives it (the
    /// session reads the save off its own handle).
    console: sango_match::Solo,
    layout: sango_match::ScreenLayout,
    input: Arc<InputCell>,
    pacing: Pacing,
    stop: Arc<AtomicBool>,
    screen: Arc<crate::Framebuffer>,
    wake: Arc<tokio::sync::Notify>,
    /// The display renderer last handed to the console (packed).
    display_applied: std::sync::Mutex<Option<u32>>,
}

impl SinglePlayerSession {
    /// Boot the session. Also returns the driver the host will tick and
    /// the session's audio stream — its samples resampled to
    /// `sample_rate` — for the host to route to its output; dropping the
    /// stream just costs sound (pacing doesn't depend on the audio
    /// device at all).
    ///
    /// `save` is the cartridge's savedata image, or `None` for a cart
    /// that starts blank; the game's writes land in memory and the host
    /// persists them from [`export_save`](Self::export_save). `rtc`
    /// pins the cart clock — `None` leaves it on the real one, which is
    /// what a desktop wants and what a browser (where there is no such
    /// clock to read) must fill in.
    pub fn new(
        game: &'static sango_gamesupport::Game,
        rom: Arc<Vec<u8>>,
        save: Option<Vec<u8>>,
        rtc: Option<std::time::SystemTime>,
        firmware_color: Option<u8>,
        sample_rate: u32,
    ) -> Result<(Self, Driver, crate::audio::Stream), crate::Error> {
        // The console pushes into the ring on its way out of every
        // tick; the stream plays the other end without ever reaching
        // for the console.
        let (audio_in, audio_out) = crate::audio::ring();
        let console = game.pvp.start_solo(sango_match::SoloConfig {
            rom: rom.as_ref(),
            save: save.as_deref(),
            firmware_color,
            rtc,
            audio: Some(audio_in),
        })?;

        let layout = game.pvp.screen_layout(sango_match::SessionMode::Solo);
        let input = InputCell::new();
        let pacing = Pacing::new(game);
        let stop = Arc::new(AtomicBool::new(false));
        let screen = crate::Framebuffer::new(&layout);
        let wake = Arc::new(tokio::sync::Notify::new());

        let audio = pacing.audio_stream(audio_out, sample_rate).low_latency();
        let driver = Driver {
            console: console.clone(),
            input: input.clone(),
            pacing: pacing.clone(),
            stop: stop.clone(),
            screen: screen.clone(),
            wake: wake.clone(),
            spare: Default::default(),
            timing: std::sync::Mutex::new(SoloTiming::open()),
            audio_log: Default::default(),
        };

        Ok((
            Self {
                game,
                console,
                layout,
                input,
                pacing,
                stop,
                screen,
                wake,
                display_applied: std::sync::Mutex::new(None),
            },
            driver,
            audio,
        ))
    }

    /// The cartridge's savedata as it stands right now, or `None` for a
    /// game that has never written any. The host owns persisting it —
    /// nothing here writes files — so a desktop host should also take a
    /// copy periodically rather than only at teardown.
    pub fn export_save(&self) -> Option<Vec<u8>> {
        self.console.export_save()
    }
}

/// What a single-player session's savedata write-back should put in its
/// file next. Nothing here touches storage: the host schedules the
/// checks, writes the bytes [`next_write`](Self::next_write) returns,
/// and reports a successful write back with
/// [`mark_written`](Self::mark_written).
///
/// A write is refused unless the cart's image parses as a save for its
/// game. Before the cartridge has written its SRAM even once,
/// [`SinglePlayerSession::export_save`] hands back the image as it
/// powers on — 32KB of `0xff` — and persisting that would overwrite a
/// real save with a blank one just for booting a game and backing out
/// before the title screen.
pub struct SaveWriteback {
    /// The file as it was when the session booted. A cart's live
    /// savedata can be shorter than its file — BN1's SRAM is 32K inside
    /// a 64K `.sav` — so the tail is preserved rather than truncated
    /// away.
    original: Vec<u8>,
    /// The file's contents as last written, so an unchanged save costs
    /// nothing.
    written: Vec<u8>,
}

impl SaveWriteback {
    /// `initial` is the save file's contents as the session booted it.
    pub fn new(initial: Vec<u8>) -> Self {
        Self {
            written: initial.clone(),
            original: initial,
        }
    }

    /// The file contents to write for the cart's `image`, or `None` when
    /// there is nothing to write: no image, one that isn't a save for
    /// `game` yet, or one that changes nothing since the last write.
    pub fn next_write(&self, game: &sango_gamesupport::Game, image: Option<&[u8]>) -> Option<Vec<u8>> {
        self.merge(image?, |image| game.parse_save(image).is_ok())
    }

    /// Record that `file` (as [`next_write`](Self::next_write) returned
    /// it) reached storage. A host whose write failed skips this, and
    /// the next check offers the same bytes again.
    pub fn mark_written(&mut self, file: Vec<u8>) {
        self.written = file;
    }

    fn merge(&self, image: &[u8], is_save: impl FnOnce(&[u8]) -> bool) -> Option<Vec<u8>> {
        if !is_save(image) {
            return None;
        }
        let file = if image.len() >= self.original.len() {
            image.to_vec()
        } else {
            let mut file = self.original.clone();
            file[..image.len()].copy_from_slice(image);
            file
        };
        (file != self.written).then_some(file)
    }
}

impl crate::Session for SinglePlayerSession {
    fn local_game(&self) -> &'static sango_gamesupport::Game {
        self.game
    }

    fn frame(&self) -> Vec<u8> {
        self.screen.read()
    }

    fn main_engine_history(&self) -> Option<[bool; 3]> {
        self.screen.main_engine_history()
    }

    fn frame_scaled(&self) -> (u32, std::sync::Arc<Vec<u8>>) {
        self.screen.read_scaled()
    }

    fn shareable_screen(&self) -> Option<std::sync::Arc<crate::Framebuffer>> {
        Some(self.screen.clone())
    }

    fn set_display_renderer(&self, renderer: sango_match::DisplayRenderer) {
        let mut applied = self.display_applied.lock().unwrap();
        if *applied != Some(renderer.to_bits()) {
            self.console.set_display_renderer(renderer);
            *applied = Some(renderer.to_bits());
        }
    }

    fn screen_layout(&self) -> sango_match::ScreenLayout {
        self.layout.clone()
    }

    fn wake(&self) -> Arc<tokio::sync::Notify> {
        self.wake.clone()
    }

    fn set_input(&self, input: crate::HostInput) {
        self.input.store(input);
    }

    fn set_speed(&self, factor: f32) {
        self.pacing.set_speed(factor);
    }
}

impl Drop for SinglePlayerSession {
    /// Tell whoever is driving to stop. A host running the driver on a
    /// thread joins it itself; the next `tick` there returns false.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The session's emulation step, and everything it needs for the
/// session's life — each an `Arc` shared with the session (and, for the
/// machine, the audio pull). Whoever holds this turns the crank: a
/// drive thread on the desktop, the event loop in a browser.
pub struct Driver {
    console: sango_match::Solo,
    input: Arc<InputCell>,
    pacing: Pacing,
    stop: Arc<AtomicBool>,
    screen: Arc<crate::Framebuffer>,
    wake: Arc<tokio::sync::Notify>,
    /// The buffer the next frame is read into, swapped with the screen's
    /// (no per-tick allocation of a display renderer's big frame).
    spare: std::sync::Mutex<Vec<u8>>,
    /// The timing log, while the diagnostics logs are on.
    timing: std::sync::Mutex<Option<SoloTiming>>,
    /// When the sound's glitch counts were last read: logged every
    /// [`AUDIO_LOG_EVERY`] when there were any (gaps, skips), to tell
    /// whether the faster-sound setting holds on a PC.
    audio_log: std::sync::Mutex<Option<std::time::Instant>>,
}

const AUDIO_LOG_EVERY: std::time::Duration = std::time::Duration::from_secs(10);

/// Frames single player shows ahead of the real one (run-ahead): every
/// input's effect appears that many frames sooner than the game shows
/// it, for that many extra frames of emulation per frame. The host's
/// setting, read every tick; 0 is off.
pub static RUN_AHEAD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The most frames [`RUN_AHEAD`] may ask for.
pub const RUN_AHEAD_MAX: u32 = 2;

/// Single-player's timing log: one line a second of where the time went,
/// written only while the diagnostics logs are on
/// ([`crate::diag::log_dir`]). Times in milliseconds, average/max over
/// the second: from one tick's start to the next, emulating the tick
/// (the display renderer draws and reads back inside it), taking and
/// publishing its picture; on the UI thread, reading the frame and
/// preparing it on the GPU; the window's presents (waiting for the
/// surface texture, drawing and submitting, presenting); then the
/// picture's scale.
struct SoloTiming {
    out: std::io::BufWriter<std::fs::File>,
    started: std::time::Instant,
    second: std::time::Instant,
    last: Option<std::time::Instant>,
    ticks: u32,
    /// Tick to tick, emulate, publish: summed and max.
    parts: [(std::time::Duration, std::time::Duration); 3],
}

impl SoloTiming {
    fn open() -> Option<Self> {
        use std::io::Write as _;
        let dir = crate::diag::log_dir()?;
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join(format!("single_timing_{}.log", std::process::id()));
        let mut out = std::io::BufWriter::new(std::fs::File::create(&path).ok()?);
        log::info!("sango diag: single-player timing log {}", path.display());
        let _ = writeln!(
            out,
            "# secs ticks | period emulate publish (avg/max ms) | ui: read prep_main prep_opp (avg/max ms, count) | present: acquire draw present (avg/max ms, count) | scale"
        );
        let now = std::time::Instant::now();
        Some(Self {
            out,
            started: now,
            second: now,
            last: None,
            ticks: 0,
            parts: Default::default(),
        })
    }

    fn tick(&mut self, start: std::time::Instant, emulate: std::time::Duration, publish: std::time::Duration, scale: u32) {
        use std::io::Write as _;
        let period = self.last.map_or(std::time::Duration::ZERO, |l| start - l);
        self.last = Some(start);
        self.ticks += 1;
        for (acc, d) in self.parts.iter_mut().zip([period, emulate, publish]) {
            acc.0 += d;
            acc.1 = acc.1.max(d);
        }
        if self.second.elapsed() < std::time::Duration::from_secs(1) {
            return;
        }
        let n = self.ticks.max(1) as f64;
        let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
        let mut line = format!("{:7.1} {:4} |", self.started.elapsed().as_secs_f64(), self.ticks);
        for (sum, max) in self.parts {
            line += &format!(" {:6.2}/{:6.2}", ms(sum) / n, ms(max));
        }
        line += " | ui:";
        for w in &crate::diag::HOST_WORK {
            let sum = w[0].swap(0, Ordering::Relaxed);
            let count = w[1].swap(0, Ordering::Relaxed);
            let max = w[2].swap(0, Ordering::Relaxed);
            let avg = if count > 0 { sum as f64 / count as f64 / 1000.0 } else { 0.0 };
            line += &format!(" {avg:6.2}/{:6.2} x{count:<4}", max as f64 / 1000.0);
        }
        line += " | present:";
        for w in &crate::diag::PRESENT_WORK {
            let sum = w[0].swap(0, Ordering::Relaxed);
            let count = w[1].swap(0, Ordering::Relaxed);
            let max = w[2].swap(0, Ordering::Relaxed);
            let avg = if count > 0 { sum as f64 / count as f64 / 1000.0 } else { 0.0 };
            line += &format!(" {avg:6.2}/{:6.2} x{count:<4}", max as f64 / 1000.0);
        }
        let _ = writeln!(self.out, "{line} | {scale}x");
        let _ = self.out.flush();
        self.second = std::time::Instant::now();
        self.ticks = 0;
        self.parts = Default::default();
    }
}

impl crate::Drive for Driver {
    fn tick(&mut self) -> bool {
        Driver::tick(self)
    }

    fn fps_target(&self) -> f32 {
        Driver::fps_target(self)
    }

    fn set_input(&mut self, input: crate::HostInput) {
        self.input.store(input);
    }
}

impl Driver {
    /// Run one emulated frame and publish it. `false` once the session
    /// has been dropped, or once emulation has failed — a corrupt core
    /// ends the session rather than panicking the host.
    pub fn tick(&self) -> bool {
        if self.stop.load(Ordering::Relaxed) {
            return false;
        }
        self.pacing.note_tick();
        let start = std::time::Instant::now();
        let ahead = RUN_AHEAD.load(Ordering::Relaxed).min(RUN_AHEAD_MAX);
        if let Err(e) = self.console.tick_ahead(self.input.load(), ahead) {
            log::error!("single-player emulation failed: {e}");
            self.stop.store(true, Ordering::Relaxed);
            return false;
        }
        let emulated = std::time::Instant::now();
        let mut spare = self.spare.lock().unwrap();
        let mut shown = 0;
        self.console.set_display_share(self.screen.share());
        if let Some((scale, frame)) = self.console.frame_scaled_shared(&mut spare) {
            shown = scale;
            self.screen.put_shared(scale, frame, &mut spare);
            self.screen.push_main_engine(self.console.main_engine_upper());
        }
        // The picture is read: back to the real frame.
        if let Err(e) = self.console.settle() {
            log::error!("single-player run-ahead failed: {e}");
            self.stop.store(true, Ordering::Relaxed);
            return false;
        }
        if let Some(timing) = self.timing.lock().unwrap().as_mut() {
            timing.tick(start, emulated - start, emulated.elapsed(), shown);
        }
        {
            let mut last = self.audio_log.lock().unwrap();
            let since = *last.get_or_insert(start);
            if start - since >= AUDIO_LOG_EVERY {
                *last = Some(start);
                let [short, missing, silent, reprimes, skips, switches] = crate::audio::glitches::take();
                if short + silent + reprimes + skips + switches > 0 {
                    log::info!(
                        "single player audio, last {AUDIO_LOG_EVERY:?} (faster sound {}): {short} short fills ({missing} frames missing), {silent} silent fills, {reprimes} re-primes, {skips} skips, {switches} pitch-keeping switches",
                        crate::audio::LOW_LATENCY_SOLO.load(Ordering::Relaxed),
                    );
                }
            }
        }
        // Wake the host's frame subscription so the UI rebuilds the
        // texture for this frame. Notify coalesces — a slow UI doesn't
        // queue up wakes.
        self.wake.notify_one();
        true
    }

    /// The session's current pacing target in fps — what a host paces
    /// `tick` to, and what the audio stream's faux clock follows.
    pub fn fps_target(&self) -> f32 {
        self.pacing.fps_target()
    }
}

#[cfg(test)]
mod tests {
    use super::SaveWriteback;

    fn not_blank(image: &[u8]) -> bool {
        image.iter().any(|&b| b != 0xff)
    }

    #[test]
    fn a_blank_image_is_never_written() {
        let writeback = SaveWriteback::new(vec![1, 2, 3, 4]);
        assert_eq!(writeback.merge(&[0xff; 4], not_blank), None);
    }

    #[test]
    fn a_short_image_keeps_the_file_tail() {
        let mut writeback = SaveWriteback::new(vec![1, 2, 3, 4]);
        let file = writeback.merge(&[5, 6], not_blank).unwrap();
        assert_eq!(file, [5, 6, 3, 4]);
        writeback.mark_written(file);
        assert_eq!(
            writeback.merge(&[7, 8, 9, 10, 11], not_blank).unwrap(),
            [7, 8, 9, 10, 11]
        );
    }

    #[test]
    fn an_unchanged_save_is_skipped_until_written() {
        let mut writeback = SaveWriteback::new(vec![1, 2, 3, 4]);
        assert_eq!(writeback.merge(&[1, 2], not_blank), None);
        // A failed write isn't marked, so the next check retries it.
        assert!(writeback.merge(&[5, 6], not_blank).is_some());
        let file = writeback.merge(&[5, 6], not_blank).unwrap();
        writeback.mark_written(file);
        assert_eq!(writeback.merge(&[5, 6], not_blank), None);
    }
}
