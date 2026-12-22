//! The encoding and sound choices a host keeps in its config as they
//! are.

/// How hard the encoder works on an MP4 render: the quality target. A
/// raw render ignores it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Quality {
    /// Noticeably smaller files, for sharing where size matters.
    Small,
    /// What every render used before there was a choice.
    #[default]
    Standard,
    /// Closer to the emulator's picture, at a larger file.
    High,
    /// The picture exactly, as RGB H.264: very large, and only some
    /// players and editors open it.
    Lossless,
}

impl Quality {
    /// The encoder's target: x264's constant rate factor (lower is
    /// better), or its lossless mode.
    pub fn h264(self) -> encoder_facade::H264Quality {
        use encoder_facade::H264Quality as Q;
        match self {
            Quality::Small => Q::Crf(23),
            Quality::Standard => Q::Crf(18),
            Quality::High => Q::Crf(14),
            Quality::Lossless => Q::Lossless,
        }
    }
}

/// The encoder's speed/size trade for an MP4 render, at the same
/// quality. A raw render ignores it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Speed {
    /// Done sooner, a larger file.
    Faster,
    /// x264's own default, what every render used before there was a
    /// choice.
    #[default]
    Balanced,
    /// Takes longer, a smaller file.
    SmallerFile,
}

impl Speed {
    pub fn preset(self) -> encoder_facade::H264Preset {
        use encoder_facade::H264Preset as P;
        match self {
            Speed::Faster => P::Veryfast,
            Speed::Balanced => P::Medium,
            Speed::SmallerFile => P::Slow,
        }
    }
}

/// How an MP4 render's colour is stored and tagged. A lossless or raw
/// render stays RGB, which needs neither.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ColorMode {
    /// The video range with BT.709 tags, what video sites and phone
    /// players expect: some ignore or drop a full-range tag, and a
    /// full-range file played as the video range comes out with its
    /// darks crushed and its lights clipped.
    #[default]
    ShareSafe,
    /// Every level the emulator drew (full range), tagged as such: for
    /// an editor that reads the tags, before an upload re-encodes it.
    Editing,
}

impl ColorMode {
    pub fn color_info(self) -> encoder_facade::ColorInfo {
        match self {
            ColorMode::ShareSafe => encoder_facade::ColorInfo::BT709_LIMITED,
            ColorMode::Editing => encoder_facade::ColorInfo::SRGB_FULL,
        }
    }
}

/// What a video showing both players' consoles carries for sound. A
/// video of one console always has that console's sound alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ExportAudio {
    /// One track: the console of the player whose side the video is
    /// from. Video sites keep only a file's first track, so one track is
    /// what plays the same everywhere.
    #[default]
    ShownPlayer,
    /// One track: both consoles mixed, each at half its level (-6 dB),
    /// so the sum can't clip.
    BothMixed,
    /// A track per console, named after its player, the shown player's
    /// first and the only one a player picks on its own. For editing;
    /// a video site keeps only the first.
    SeparateTracks,
}

/// An MP4 render's encoder choices, kept by the host as they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Encoding {
    pub quality: Quality,
    pub speed: Speed,
    pub color: ColorMode,
    /// Every pixel's own colour (4:4:4). Off, a video keeps the colour
    /// of each 2 x 2 pixels as one, as nearly every video does: a DS
    /// pixel drawn an odd number of video pixels wide then has edges in
    /// the middle of one, and shows a fringe of the wrong colour there.
    /// Some phones, browsers and editors can't play it. Lossless and raw
    /// renders keep every colour either way.
    pub full_color: bool,
}
