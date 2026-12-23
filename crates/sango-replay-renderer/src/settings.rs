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
    /// [`Self::ShareSafe`]'s range and tags with every pixel's own colour
    /// (4:4:4): the colours of [`Encoding::sharp_colors`] at the video's
    /// own size. For a PC's video player: some browsers, phones and
    /// editors can't play it, and a video site halves the colour again.
    FullDetail,
}

impl ColorMode {
    pub fn color_info(self) -> encoder_facade::ColorInfo {
        match self {
            ColorMode::ShareSafe => encoder_facade::ColorInfo::BT709_LIMITED,
            ColorMode::Editing => encoder_facade::ColorInfo::SRGB_FULL,
            ColorMode::FullDetail => encoder_facade::ColorInfo::BT709_LIMITED,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Encoding {
    pub quality: Quality,
    pub speed: Speed,
    pub color: ColorMode,
    /// Write the video at twice its size, every pixel doubled, where
    /// players can still show that ([`Self::doubles`]). A video keeps the
    /// colour of each 2 x 2 pixels as one (4:2:0): at its own size, a DS
    /// pixel drawn an odd number of video pixels wide has edges in the
    /// middle of one, and shows a fringe of the wrong colour there.
    /// Doubled, each 2 x 2 is one pixel of the picture, wherever the
    /// screens are and whatever their scale.
    pub sharp_colors: bool,
}

impl Default for Encoding {
    fn default() -> Self {
        Self {
            quality: Default::default(),
            speed: Default::default(),
            color: Default::default(),
            sharp_colors: true,
        }
    }
}

impl Encoding {
    /// Whether an MP4 laid out at `width` x `height` is written at twice
    /// that: asked for, of use (a lossless one keeps every colour, and so
    /// does [`ColorMode::FullDetail`]), and
    /// no larger than 4K (H.264's level 5.2, 4096 x 2304), past which
    /// few phones and graphics cards decode it.
    pub fn doubles(&self, width: u32, height: u32) -> bool {
        let blocks = |side: u32| (side * 2).div_ceil(16);
        self.sharp_colors
            && self.quality != Quality::Lossless
            && self.color != ColorMode::FullDetail
            && width.max(height) <= 2048
            && blocks(width) * blocks(height) <= 36_864
    }
}
