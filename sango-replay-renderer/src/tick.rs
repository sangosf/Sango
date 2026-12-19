//! One re-simulated tick: whether it is written, its sound drained and
//! its frame composed, and the chapters it opens and closes.

use num_traits::ToPrimitive;
use sango_match::screens::Arrangement;

use crate::audio::fade;
use crate::compose::blit_seat;
use crate::encoder::AUDIO_CHANNELS;
use crate::{Chapter, Error, Placement, Render, Result, Writer};

impl<W: Writer> Render<W> {
    /// One re-simulated tick: gate it, blit and drain what it produced,
    /// and pass the encoders' output on to the sink.
    pub(super) fn write_tick(&mut self, tick: u32, cur_round: usize) -> Result<()> {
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
