//! Driving a render: a slice of ticks per pump, then the close, and
//! [`render`] pumping one to the end.

use crate::{Canceller, Error, Render, Request, Result, Writer};

/// How far ahead of its encoders a render may get before a pump slice
/// gives up its turn — half a second of frames. Only bites on a backend
/// that queues instead of blocking; a blocking one never reports a depth
/// at all.
const MAX_ENCODER_QUEUE: u32 = 30;

/// Ticks one [`render`] pump slice runs before reporting progress. Small
/// enough that a progress bar moves several times a second, large enough
/// that the per-slice bookkeeping is noise next to the emulation.
const BLOCKING_SLICE_TICKS: usize = 8;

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
pub(super) enum Phase {
    Rendering,
    Flushing,
    Finished,
}

impl<W: Writer> Render<W> {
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
