//! A render's choices as [`encoder_facade`] settings, and the clock and
//! sound constants they come from.

use num_rational::Ratio;
use num_traits::ToPrimitive;

use crate::{ColorMode, Encoding};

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

/// Translate a render's choices into encoder settings. `width` and
/// `height` are the composed frame's native size; `tps` is the
/// console's exact frame clock
/// ([`sango_match::Backend::tps`]).
pub(super) fn encoder_settings(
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
                full_chroma: encoding.color == ColorMode::FullDetail,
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

/// The encoder's upscale of a composed frame of `width` x `height`,
/// doubled for [`Encoding::sharp_colors`]; an even one already keeps
/// every composed pixel's colour.
pub(super) fn sharp_scale(scale: u32, encoding: Encoding, width: u32, height: u32) -> u32 {
    if scale % 2 == 1 && encoding.doubles(width * scale, height * scale) {
        scale * 2
    } else {
        scale
    }
}

/// Frames between an MP4's keyframes: two seconds at the console's
/// exact frame clock (120 at the DS's ~59.83 fps). Keyframes are the
/// costliest frames, and half a second apart they spent bits a replay
/// is better off keeping in the picture; two seconds is still fine
/// granularity for scrubbing.
pub(super) fn keyframe_interval(tps: Ratio<u32>) -> u32 {
    (tps.to_f64().unwrap_or(60.0) * KEYFRAME_SECONDS).round().max(1.0) as u32
}

const KEYFRAME_SECONDS: f64 = 2.0;

/// AAC exports stay at the broadly-supported 48 kHz rate. Raw exports
/// use the rate reported by the emulator instead.
pub(super) const LOSSY_SAMPLE_RATE: f64 = 48_000.0;

pub(super) const AUDIO_CHANNELS: usize = 2;

/// Frames between a raw render's keyframes, which are every frame in
/// all but name: the flag only spaces out Matroska's clusters and seek
/// points, half a second apart as always.
pub(super) const RAW_KEYFRAME_INTERVAL: u32 = 30;
