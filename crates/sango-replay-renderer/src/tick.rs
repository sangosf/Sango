//! One re-simulated tick: whether it is written, its sound drained and
//! its frame composed, and the chapters it opens and closes.

use crate::audio::{drain_seat_audio, muted_until};
use crate::compose::{draw_on_canvas, place_in_column, read_seat_frame};
use crate::render::seat_order;
use crate::{Chapter, Error, Placement, Render, Result, Writer};

impl<W: Writer> Render<W> {
    /// One re-simulated tick: gate it, blit and drain what it produced,
    /// and pass the encoders' output on to the sink.
    pub(super) fn write_tick(&mut self, tick: u32, cur_round: usize) -> Result<()> {
        let should_write = self.in_render(tick, cur_round);
        self.follow_chapter(should_write, cur_round);
        let (should_write, fade_in) = self.gate_cut(tick, should_write);
        // A span opening mid-sound fades in, as after a cut.
        let fade_in = self.begin_written_span(should_write, cur_round) || fade_in;

        // The tick before a cut (or before the render leaves off) ends
        // any sped-up stretch, so its faded sound is written as it is
        // rather than held back in one.
        let next = tick.saturating_add(1);
        let fade_out = should_write && (self.cut_at(next) || !self.in_render(next, self.round_at(next)));
        self.faded_out = fade_out;
        let (fast, write_frame) = self.speed_up(tick, should_write, fade_out);

        let order: [usize; 2] = seat_order(self.first_seat);
        self.follow_auto_placements(order);
        // Drain each seat's tick of audio; raw PCM goes straight
        // through at the emulator's rate, while encoded audio is
        // converted to 48 kHz. Then blit the seat's frame.
        // Track/screen order: shown perspective first. An unwritten
        // tick still drains — the consoles' own rings are small, and
        // sound left there would open the next span as a stale burst —
        // it just goes nowhere.
        for (slot, &seat) in order.iter().enumerate() {
            if !self.twosided && slot > 0 {
                break;
            }
            let mut side = self.playback.side(seat);
            drain_seat_audio(
                &mut *side,
                should_write,
                &mut self.scratch,
                &mut *self.audio_converters[slot],
                &mut self.samples,
                &mut self.pending[slot],
            );
            if write_frame {
                let drawn = read_seat_frame(&mut *side, self.display[seat]);
                if let (Some(canvas), Some((scale, fb))) = (&self.canvas, &drawn) {
                    draw_on_canvas(
                        &mut self.frame,
                        canvas,
                        &self.layout,
                        slot,
                        self.main_engine[seat],
                        *scale,
                        fb,
                    );
                } else if let Some((scale, fb)) = drawn.as_ref().map(|(s, f)| (*s, f)) {
                    place_in_column(
                        &mut self.frame,
                        &mut self.seat_scratch,
                        &self.layout,
                        self.side_size,
                        self.compose_scale,
                        self.twosided,
                        slot,
                        scale,
                        fb,
                    );
                }
            }
        }
        if should_write {
            if tick < self.muted_until {
                // Silence of the same length, so the sound stays in step.
                for pending in &mut self.pending {
                    pending.fill(0);
                }
            }
            self.write_tick_audio(fade_in, fade_out, fast, write_frame)?;
        }
        if fast && write_frame {
            self.fast.frames += 1;
        }
        if write_frame {
            self.write_video_frame(tick)?;
        }
        self.pass_on_output()
    }

    /// Close the open chapter when writing stops or the written round
    /// changes, and open one when writing starts.
    fn follow_chapter(&mut self, should_write: bool, cur_round: usize) {
        if let Some(open) = self.open_chapter {
            if !should_write || open.0 != cur_round {
                self.close_chapter(open);
                self.open_chapter = None;
            }
        }
        if should_write && self.open_chapter.is_none() {
            self.open_chapter = Some((cur_round, self.frames_written));
        }
    }

    /// Whether `tick`, in round `round`, is in the clip and a round the
    /// render was asked for (a cut can still leave it out).
    fn in_render(&self, tick: u32, round: usize) -> bool {
        (self.clip_start..=self.clip_end).contains(&tick) && self.rounds_mask.get(round).copied().unwrap_or(false)
    }

    /// The round `tick` falls in, as the recording's marks count them.
    pub(super) fn round_at(&self, tick: u32) -> usize {
        self.round_marks.partition_point(|&m| m <= tick)
    }

    /// Where a written span begins, each seat's conversion and waiting
    /// sound start over, and a round it opens on starts without the
    /// round before's sound. Whether one begins here.
    fn begin_written_span(&mut self, should_write: bool, cur_round: usize) -> bool {
        let begins = should_write && !self.prev_should_write;
        if begins {
            for converter in &mut self.audio_converters {
                converter.reset();
            }
            for pending in &mut self.pending {
                pending.clear();
            }
            let round_start = cur_round.checked_sub(1).and_then(|i| self.round_marks.get(i)).copied();
            self.muted_until = muted_until(round_start);
        }
        self.prev_should_write = should_write;
        begins
    }

    /// A sped-up stretch (an open custom screen): every other frame, and
    /// the sound sped up to match. Whether this tick is in one, and
    /// whether its frame is written.
    fn speed_up(&mut self, tick: u32, should_write: bool, fade_out: bool) -> (bool, bool) {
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
        (fast, write_frame)
    }

    /// Hand the composed frame to the video encoder, with the host's
    /// overlay drawn over a copy of it.
    fn write_video_frame(&mut self, tick: u32) -> Result<()> {
        if let Some(overlay) = self.overlay.as_mut() {
            self.overlaid.clear();
            self.overlaid.extend_from_slice(&self.frame);
            let order = seat_order(self.first_seat);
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
        Ok(())
    }

    /// Whatever the encoders have finished goes to the output as the
    /// render runs, so memory stays flat however long the replay is.
    fn pass_on_output(&mut self) -> Result<()> {
        let bytes = self.session.take_output();
        self.output.as_mut().ok_or(Error::AlreadyFinished)?.append(&bytes)?;
        Ok(())
    }

    pub(super) fn close_chapter(&mut self, (round, start): (usize, u64)) {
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
