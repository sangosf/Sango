//! Native wiring for [`sango_replay_renderer`]: all this adds is the
//! file to write into, a thread to run on, and a stream of what the
//! render reports. The re-simulation, the clip/round selection and the
//! chapter bookkeeping live in the renderer crate; which encoder runs is
//! [`encoder_facade`]'s to decide, and on a desktop that means ffmpeg
//! subprocesses.
//!
//! ffmpeg is only an *encoder* there: each stream comes back as a
//! fragmented MP4 that carries nothing but itself, and the container the
//! render writes is assembled in Rust from all of them. That means the
//! bundled ffmpeg has to be built with the MP4 muxer —
//! `--enable-muxer=mp4` — and a render that finds one without it says
//! so before it starts.

pub use sango_replay_renderer::{
    container, Canceller, Canvas, Clip, ColorMode, Encoding, Error, ExportAudio, Overlay, Placement, Quality, Request,
    SeatPlacement, Speed,
};

/// Everything one render needs, owned so it can move onto the render
/// thread. The app prepares it: the resolved engine replay, the section
/// mask and localized chapter titles, and the clip (the whole recording,
/// for a whole-replay export).
pub struct Job {
    pub engine: sango_session::replay::EngineReplay,
    pub rounds_mask: Vec<bool>,
    pub round_titles: Vec<String>,
    pub clip: Clip,
    /// `None` for raw output (RGB24 + PCM, no upscale); otherwise a
    /// lossy render at that nearest-neighbor upscale.
    pub scale: Option<usize>,
    /// The MP4 encoder's quality, speed and colour choices.
    pub encoding: Encoding,
    pub twosided: bool,
    /// A two-console video's sound (see [`ExportAudio`]).
    pub audio: ExportAudio,
    /// The players' nicknames by player number, naming separate tracks.
    pub seat_names: [String; 2],
    pub swap_sides: bool,
    /// The 3D renderer the picture is drawn with (presentation only).
    pub renderer: sango_match::DisplayRenderer,
    /// A fixed-size video with the screens laid out on it, instead of
    /// the screens stacked.
    pub canvas: Option<Canvas>,
    /// Drawn over each frame (the input display).
    pub overlay: Option<Box<dyn Overlay>>,
    /// Open custom screens at 2x, the sound keeping its pitch or not.
    pub custom_screen_speedup: bool,
    pub keep_pitch: bool,
    /// Tick spans left out of the video ("Skip Custom Screen").
    pub cuts: Vec<sango_replay_renderer::Cut>,
    /// Wait for the shown player's OK, keeping this many ticks of it.
    pub ok_hold: Option<u32>,
}

/// Why a spawned render wrote no file.
#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    /// The render itself failed, or was cancelled through its
    /// [`Canceller`].
    #[error(transparent)]
    Render(#[from] Error),
    #[error("spawn replay-export thread: {0}")]
    Spawn(std::io::Error),
    /// The video was rendered in full but couldn't be moved over the
    /// picked file (an old export still open in a player, say). The
    /// finished video is left at `part` so the render isn't lost.
    #[error("could not replace {}: {source} (the finished video was left at {})", dest.display(), part.display())]
    Finish {
        part: std::path::PathBuf,
        dest: std::path::PathBuf,
        source: std::io::Error,
    },
    /// The render thread went away without reporting (it panicked).
    #[error("export task ended without result")]
    NoResult,
}

/// What a running render reports.
pub enum Event {
    /// The render is past its startup (booting the consoles, opening
    /// the encoders) and its frames start now: whether an OpenGL
    /// renderer that was asked for couldn't start, so the video is drawn
    /// in Software instead, and the console's frame clock (ticks per
    /// second), for turning progress into real time.
    Started { software_fallback: bool, tps: f64 },
    /// `(completed, total)` ticks rendered.
    Progress { completed: usize, total: usize },
    /// Every frame is in; the encoders are finishing and the file is
    /// being closed.
    Finalizing,
    /// The render ended: the written file, or why it didn't get written
    /// (including a cancel through the [`Canceller`]). Always the last
    /// event.
    Finished(Result<std::path::PathBuf, RenderError>),
}

/// Start `job` rendering to `output_path` on a dedicated thread and
/// stream its progress, ending with [`Event::Finished`]. The caller keeps
/// a clone of `canceller` to stop it.
pub fn spawn(
    job: Job,
    output_path: std::path::PathBuf,
    canceller: Canceller,
) -> impl futures::Stream<Item = Event> + Send + 'static {
    use futures::StreamExt;

    let (progress_tx, progress_rx) = futures::channel::mpsc::unbounded::<Event>();
    let done: std::sync::Arc<std::sync::Mutex<Option<Result<std::path::PathBuf, RenderError>>>> = Default::default();
    let done_thread = done.clone();
    // The export is fully synchronous (std::process ffmpeg subprocesses,
    // no async), so it lives entirely outside the iced/tokio worker pool
    // — no shared-runtime starvation regardless of how tight the export
    // inner loop runs.
    let spawned = std::thread::Builder::new()
        .name("replay-export".to_string())
        .spawn(move || {
            // Clone the sender into the callback. The original
            // `progress_tx` stays alive on the thread until *after*
            // `done_thread` is set; otherwise the channel closes the
            // moment the callback (and thus the moved sender) is dropped,
            // and the stream below reads `done` while it's still unset.
            let cb_tx = progress_tx.clone();
            let cb = move |report: sango_replay_renderer::Report| {
                use sango_replay_renderer::Report as R;
                let _ = cb_tx.unbounded_send(match report {
                    R::Started { software_fallback, tps } => Event::Started { software_fallback, tps },
                    R::Rendering { done, total } => Event::Progress { completed: done, total },
                    R::Finalizing => Event::Finalizing,
                });
            };
            let Job {
                engine,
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
                cuts,
                ok_hold,
            } = job;
            let request = Request {
                backend: engine.backend,
                config: engine.config,
                rounds_mask: &rounds_mask,
                round_titles: &round_titles,
                clip: &clip,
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
                cuts,
                ok_hold,
            };
            // Below the app's own threads, so a render left running when
            // a match starts can't make its ticks late.
            crate::platform::lower_current_thread_priority();
            let result = render(request, &output_path, &canceller, cb).map(|()| output_path);
            *done_thread.lock().unwrap() = Some(result);
            // Closing the channel here is what tells the stream to read
            // `done` — which is now safely set above.
            drop(progress_tx);
        });
    if let Err(e) = spawned {
        *done.lock().unwrap() = Some(Err(RenderError::Spawn(e)));
    }
    progress_rx.chain(futures::stream::once(async move {
        Event::Finished(done.lock().unwrap().take().unwrap_or(Err(RenderError::NoResult)))
    }))
}

/// Render `request` to `output_path`, telling `report` how far along it
/// is. Fully synchronous; [`spawn`] runs it on a thread of its own.
///
/// The video is written to [`part_path`] beside the picked file and only
/// renamed over it once it is complete: a cancelled or failed render
/// leaves nothing behind, and an older export under the same name stays
/// intact until the new one is ready to take its place.
fn render(
    request: Request<'_>,
    output_path: &std::path::Path,
    canceller: &Canceller,
    report: impl FnMut(sango_replay_renderer::Report),
) -> Result<(), RenderError> {
    let part = PartFile::new(part_path(output_path));
    let file = sango_replay_renderer::render(
        request,
        || {
            // Opened for reading as well: a faststart MP4 relocates its
            // index, which moves the media that follows it.
            Ok(std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(true)
                .open(&part.path)?)
        },
        canceller,
        report,
    )?;
    // Closed before the rename: Windows won't move a file that is open.
    drop(file);
    part.finish(output_path)
}

/// Where a render writes before it is finished: the picked file's name
/// with `.part` added ("match.mp4" -> "match.mp4.part"), in the same
/// folder so the final rename never has to copy across drives. The
/// container is assembled in Rust rather than by ffmpeg, so nothing
/// picks the format from this name.
fn part_path(output_path: &std::path::Path) -> std::path::PathBuf {
    let mut name = output_path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    output_path.with_file_name(name)
}

/// A render's in-progress file. Deleted when dropped — a cancel, a
/// failure, even a panic on the render thread — unless [`finish`]
/// moved it into place.
///
/// [`finish`]: PartFile::finish
struct PartFile {
    path: std::path::PathBuf,
    keep: bool,
}

impl PartFile {
    fn new(path: std::path::PathBuf) -> Self {
        Self { path, keep: false }
    }

    /// Move the finished file over `dest`, replacing an older export
    /// there. When that fails the finished video is kept where it is, and
    /// the error says where.
    fn finish(mut self, dest: &std::path::Path) -> Result<(), RenderError> {
        self.keep = true;
        std::fs::rename(&self.path, dest).map_err(|source| RenderError::Finish {
            part: self.path.clone(),
            dest: dest.to_path_buf(),
            source,
        })
    }
}

impl Drop for PartFile {
    fn drop(&mut self) {
        if self.keep {
            return;
        }
        match std::fs::remove_file(&self.path) {
            Ok(()) => {}
            // Never created: the render failed before opening it.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => log::warn!("replay export: could not delete {}: {e}", self.path.display()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_path_adds_part_to_the_whole_name() {
        let dir = std::path::Path::new("videos");
        assert_eq!(part_path(&dir.join("match.mp4")), dir.join("match.mp4.part"));
        assert_eq!(part_path(&dir.join("raw.mkv")), dir.join("raw.mkv.part"));
    }

    fn scratch_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sango-part-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A render that ends early (cancel, failure) deletes its part file
    /// and leaves an older export under the same name as it was.
    #[test]
    fn dropped_part_file_is_deleted_and_old_export_kept() {
        let dir = scratch_dir("drop");
        let dest = dir.join("match.mp4");
        std::fs::write(&dest, b"old").unwrap();
        let part = PartFile::new(part_path(&dest));
        std::fs::write(&part.path, b"half").unwrap();
        let part_file = part.path.clone();
        drop(part);
        assert!(!part_file.exists());
        assert_eq!(std::fs::read(&dest).unwrap(), b"old");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A finished render replaces the older export and leaves no part
    /// file.
    #[test]
    fn finished_part_file_replaces_old_export() {
        let dir = scratch_dir("finish");
        let dest = dir.join("match.mp4");
        std::fs::write(&dest, b"old").unwrap();
        let part = PartFile::new(part_path(&dest));
        std::fs::write(&part.path, b"new").unwrap();
        let part_file = part.path.clone();
        part.finish(&dest).unwrap();
        assert!(!part_file.exists());
        assert_eq!(std::fs::read(&dest).unwrap(), b"new");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
