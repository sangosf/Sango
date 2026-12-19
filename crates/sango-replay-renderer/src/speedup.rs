//! The custom screens played at twice the speed.

use num_rational::Ratio;
use num_traits::ToPrimitive;

use crate::encoder::AUDIO_CHANNELS;

/// A sped-up stretch's state (see
/// [`Request::custom_screen_speedup`](crate::Request::custom_screen_speedup)).
pub(super) struct Fast {
    /// In one now.
    pub(super) active: bool,
    /// The next tick's frame is skipped.
    pub(super) skip: bool,
    /// Frames written and audio frames written per track, since the
    /// stretch began: the audio is held to exactly the frames' length.
    pub(super) frames: u64,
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
    /// Not in a stretch, for sound at `audio_sample_rate` and frames at
    /// `tps`, keeping its pitch or not.
    pub(super) fn new(audio_sample_rate: Ratio<u32>, tps: Ratio<u32>, keep_pitch: bool) -> Self {
        Fast {
            active: false,
            skip: false,
            frames: 0,
            audio: [0; 2],
            per_frame: audio_sample_rate.to_f64().unwrap_or(48_000.0) / tps.to_f64().unwrap_or(60.0),
            keep_pitch,
            stretch: std::array::from_fn(|_| {
                sango_match::stretch::Stretcher::new(audio_sample_rate.to_integer().max(1))
            }),
            plain: Default::default(),
            out: Vec::new(),
        }
    }

    pub(super) fn reset(&mut self) {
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

    pub(super) fn push(&mut self, track: usize, samples: &[i16]) {
        if self.keep_pitch {
            self.stretch[track].push(samples);
        } else {
            self.plain[track].extend_from_slice(samples);
        }
    }

    /// The audio for one written frame of `track`: twice the time's worth
    /// played in one frame, padded with silence while the stretcher
    /// fills at a stretch's start.
    pub(super) fn take(&mut self, track: usize) -> &[i16] {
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
