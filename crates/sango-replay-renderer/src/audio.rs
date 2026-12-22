//! A seat's sound on its way to the encoder: rate conversion, the fades
//! at a cut, and the tracks the audio setting writes.

use num_traits::ToPrimitive;

use crate::encoder::{AUDIO_CHANNELS, LOSSY_SAMPLE_RATE};
use crate::{ExportAudio, Render, Result, Writer};

/// One audio track's path from emulator PCM to encoder PCM. Raw output
/// uses [`Passthrough`]; encoded output uses [`Resampler`].
/// The render loop doesn't need to know which one it owns.
pub(super) trait AudioConverter: Send {
    /// Convert interleaved stereo `samples`, using `out` when conversion
    /// needs storage, and return the PCM to hand to the encoder.
    fn convert<'a>(&mut self, source_rate: f64, samples: &'a [i16], out: &'a mut Vec<i16>) -> &'a [i16];

    /// Forget any conversion state when a new written span begins.
    fn reset(&mut self) {}
}

/// Native-rate PCM handed straight through to the encoder.
pub(super) struct Passthrough;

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
pub(super) struct Resampler {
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

pub(super) fn audio_converter(raw_output: bool) -> Box<dyn AudioConverter> {
    if raw_output {
        Box::new(Passthrough)
    } else {
        Box::new(Resampler::default())
    }
}

impl<W: Writer> Render<W> {
    /// The tick's sound, as the render's audio setting has it: faded in
    /// after a cut, and out into the next.
    pub(super) fn write_tick_audio(
        &mut self,
        fade_in: bool,
        fade_out: bool,
        fast: bool,
        write_frame: bool,
    ) -> Result<()> {
        if fade_in || fade_out {
            for pending in &mut self.pending {
                fade(pending, fade_in);
            }
        }
        self.write_pending_audio(fast, write_frame)
    }

    /// Write the seats' converted sound for this tick to the tracks the
    /// audio setting says: the shown seat's alone (the other's dropped),
    /// a track each, or the two mixed into one. A sped-up stretch takes
    /// it through [`Fast`](crate::speedup::Fast) like any other track's.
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
}

/// Drain one seat's tick of audio from `side` through `scratch`, and
/// when the tick is written, convert it into `pending`.
pub(super) fn drain_seat_audio(
    side: &mut dyn sango_match::Side,
    should_write: bool,
    scratch: &mut [i16],
    converter: &mut dyn AudioConverter,
    samples: &mut Vec<i16>,
    pending: &mut Vec<i16>,
) {
    let rate = side.audio_sample_rate().to_f64().unwrap();
    loop {
        // What landed is whatever fit: a drain fills as far as
        // it goes and reports the console's whole total.
        let written = side.drain_audio(scratch).min(scratch.len() / AUDIO_CHANNELS);
        if written == 0 {
            break;
        }
        if should_write {
            let drained = &scratch[..written * AUDIO_CHANNELS];
            let samples = converter.convert(rate, drained, samples);
            pending.extend_from_slice(samples);
        }
    }
}

/// How long the round before may still be heard into a new one, in
/// ticks. Star Force 3 stops its music 3 ticks after the round starts
/// (a white screen) and says nothing for about 30 more; a video that
/// opens on the round would start with those 3 ticks, a loud pop.
pub(super) const OLD_ROUND_SOUND: u32 = 12;

/// The tick from which a span opened in a round has its sound: past
/// what is left of the round before, when `round_start` says there was
/// one (`None` in a recording's first, which opens with its own sound).
pub(super) fn muted_until(round_start: Option<u32>) -> u32 {
    round_start.map_or(0, |start| start.saturating_add(OLD_ROUND_SOUND))
}

/// Fade a tick's interleaved stereo sound in from silence (`up`) or out
/// to it, along its whole length: a cut's edge without a click.
pub(super) fn fade(samples: &mut [i16], up: bool) {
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

/// How many audio tracks a render with this sound writes.
pub(super) fn audio_track_count(audio: ExportAudio) -> usize {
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
pub(super) fn mix_pending(pending: &mut [Vec<i16>; 2], slack: usize, out: &mut Vec<i16>) {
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
