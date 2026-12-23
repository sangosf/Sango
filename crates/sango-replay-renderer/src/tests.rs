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
use crate::audio::{audio_track_count, fade, mix_pending, AudioConverter, Passthrough, Resampler};
use crate::compose::{blit_seat, readback_scale};
use crate::cut::OkSeen;
use crate::encoder::{encoder_settings, keyframe_interval, AUDIO_CHANNELS, LOSSY_SAMPLE_RATE, RAW_KEYFRAME_INTERVAL};
use num_rational::Ratio;
use num_traits::ToPrimitive;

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

/// A video opening on a later round leaves out what is still playing of
/// the round before; the recording's first round and a clip from the
/// middle of one have their sound from the start.
#[test]
fn a_later_round_opens_without_the_one_befores_sound() {
    use crate::audio::{muted_until, OLD_ROUND_SOUND};
    assert_eq!(muted_until(None), 0);
    assert_eq!(muted_until(Some(23_043)), 23_043 + OLD_ROUND_SOUND);
    // A clip that starts 100 ticks into the round.
    assert!(23_143 >= muted_until(Some(23_043)));
}

/// "Sharp colors" doubles a video in the encoder, up to 4K, unless it is
/// lossless or its pixels are already an even number across.
#[test]
fn sharp_colors_double_the_video_up_to_4k() {
    use crate::encoder::sharp_scale;
    let on = Encoding::default();
    assert!(on.sharp_colors);
    assert_eq!(sharp_scale(1, on, 1920, 1080), 2);
    assert_eq!(sharp_scale(1, on, 1080, 1920), 2);
    assert_eq!(sharp_scale(1, on, 2048, 1152), 2);
    assert_eq!(sharp_scale(1, on, 2560, 1440), 1);
    assert_eq!(sharp_scale(1, on, 2048, 2048), 1);
    assert_eq!(sharp_scale(1, on, 3840, 2160), 1);
    assert_eq!(sharp_scale(3, on, 256, 384), 6);
    assert_eq!(sharp_scale(4, on, 256, 384), 4);
    let off = Encoding {
        sharp_colors: false,
        ..on
    };
    assert_eq!(sharp_scale(1, off, 1920, 1080), 1);
    let lossless = Encoding {
        quality: Quality::Lossless,
        ..on
    };
    assert_eq!(sharp_scale(1, lossless, 1920, 1080), 1);
    let full = Encoding {
        color: ColorMode::FullDetail,
        ..on
    };
    assert_eq!(sharp_scale(1, full, 1920, 1080), 1);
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

    // Full detail: share-safe's colours, at every pixel.
    assert!(!standard.h264.full_chroma);
    let full = settings(Encoding {
        color: ColorMode::FullDetail,
        ..Encoding::default()
    });
    assert!(full.h264.full_chroma);
    assert_eq!(full.color, standard.color);

    let editing = settings(Encoding {
        quality: Quality::High,
        speed: Speed::SmallerFile,
        color: ColorMode::Editing,
        sharp_colors: true,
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
