//! The live spectating list's pictures, from the game's banner glyphs.

use super::noise::{noise_sheets, NOISE_SHEET_TO_SCREEN};

/// The owner's dash for the list's score banner: a bar glyph (8x16)
/// with a dash on it, as the game's set has none.
const SCORE_DASH: &[u8] = include_bytes!("../../assets/score_dash.png");

/// The banner glyphs in a row, 8 px apart, with `over` glyphs drawn on
/// top at their x (the digits over the bar, as the game puts them).
fn banner_row(art: &crate::dataview::rom::HudArt, parts: &[&image::RgbaImage], over: &[(usize, i64)]) -> image::RgbaImage {
    let mut out = image::RgbaImage::new(8 * parts.len() as u32, 16);
    for (i, part) in parts.iter().enumerate() {
        image::imageops::overlay(&mut out, *part, 8 * i as i64, 0);
    }
    for &(glyph, x) in over {
        image::imageops::overlay(&mut out, &art.banner[glyph], x, 0);
    }
    out
}

/// The live spectating list's final score for an ended match, "a - b"
/// on the turn banner's orange bar: the bar's ends, each number's digits
/// over bar glyphs, the owner's dash between with a glyph's room either
/// side.
pub fn list_score_banner(art: &crate::dataview::rom::HudArt, a: u32, b: u32) -> image::RgbaImage {
    static DASH: std::sync::OnceLock<image::RgbaImage> = std::sync::OnceLock::new();
    let dash = DASH.get_or_init(|| image::load_from_memory(SCORE_DASH).unwrap().to_rgba8());
    let (a, b) = (a.min(99).to_string(), b.min(99).to_string());
    let bar = &art.banner[1];
    let mut parts = vec![&art.banner[0], bar];
    let mut over = vec![];
    for (i, side) in [&a, &b].into_iter().enumerate() {
        // A bar's width of room either side of the dash.
        if i == 1 {
            parts.extend([bar, dash, bar]);
        }
        for d in side.bytes() {
            over.push((30 + (d - b'0') as usize, 8 * parts.len() as i64));
            parts.push(bar);
        }
    }
    parts.extend([bar, &art.banner[2]]);
    banner_row(art, &parts, &over)
}

/// Its width in pixels (16 high).
pub fn list_score_banner_width(a: u32, b: u32) -> u32 {
    8 * (7 + a.min(99).to_string().len() + b.min(99).to_string().len()) as u32
}

/// The game's own "DRAW!" banner (72x16), for an ended match neither
/// player won.
pub fn list_draw_banner(art: &crate::dataview::rom::HudArt) -> image::RgbaImage {
    let letter = |c: u8| &art.banner[3 + (c - b'A') as usize];
    let parts = [&art.banner[0], &art.banner[1], letter(b'D'), letter(b'R'), letter(b'A'), letter(b'W'), &art.banner[29], &art.banner[1], &art.banner[2]];
    banner_row(art, &parts, &[])
}

/// The owner's "?" glyph (8x16, as the game's letters) and "D/C" mark
/// (39x16, its own bar ends), as the game's set has neither.
const QUESTION_MARK: &[u8] = include_bytes!("../../assets/question_mark.png");
const DISCONNECTED_DC: &[u8] = include_bytes!("../../assets/disconnected_dc.png");

/// What goes under an ended match's player's HP box.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ListResult {
    Lost,
    Won,
    /// The other player disconnected.
    WonMaybe,
    /// This player disconnected.
    Disconnected,
}

impl ListResult {
    /// Its width in pixels (16 high).
    pub fn width(self) -> u32 {
        match self {
            Self::Disconnected => 39,
            _ => 48,
        }
    }
}

/// [`ListResult`]'s picture: "LOST", "WON!" or "WON?" (48x16), the
/// banner's letters between its slanted ends; or the owner's "D/C".
pub fn list_result_banner(art: &crate::dataview::rom::HudArt, result: ListResult) -> image::RgbaImage {
    static OWN: std::sync::OnceLock<[image::RgbaImage; 2]> = std::sync::OnceLock::new();
    let [question, dc] = OWN.get_or_init(|| {
        [QUESTION_MARK, DISCONNECTED_DC].map(|png| image::load_from_memory(png).unwrap().to_rgba8())
    });
    let word: &[u8] = match result {
        ListResult::Disconnected => return dc.clone(),
        ListResult::Lost => b"LOST",
        ListResult::Won => b"WON!",
        ListResult::WonMaybe => b"WON?",
    };
    let mut parts = vec![&art.banner[0]];
    parts.extend(word.iter().map(|&c| match c {
        b'!' => &art.banner[29],
        b'?' => question,
        _ => &art.banner[3 + (c - b'A') as usize],
    }));
    parts.push(&art.banner[2]);
    banner_row(art, &parts, &[])
}

/// A word on the banner's bar between its ends, as the game's banners
/// (letters and "!").
fn word_banner(art: &crate::dataview::rom::HudArt, word: &[u8]) -> image::RgbaImage {
    let mut parts = vec![&art.banner[0], &art.banner[1]];
    parts.extend(word.iter().map(|&c| if c == b'!' { &art.banner[29] } else { &art.banner[3 + (c - b'A') as usize] }));
    parts.extend([&art.banner[1], &art.banner[2]]);
    banner_row(art, &parts, &[])
}

/// "ERROR" on the banner's bar (72x16), for a match the relay ended
/// (its limits or errors, its network, its shutdown).
pub fn list_error_banner(art: &crate::dataview::rom::HudArt) -> image::RgbaImage {
    word_banner(art, b"ERROR")
}

/// "ONGOING" on the banner's bar (88x16, the turn banner's width), for
/// the link embed's picture of a live match.
pub fn list_ongoing_banner(art: &crate::dataview::rom::HudArt) -> image::RgbaImage {
    word_banner(art, b"ONGOING")
}

/// "START!" on the banner's bar (80x16; STARTING would be 96, past the
/// turn banner's 88), for a live match before its first turn.
pub fn list_start_banner(art: &crate::dataview::rom::HudArt) -> image::RgbaImage {
    word_banner(art, b"START!")
}

/// "! D/C !" on the banner's bar (88x16, the turn banner's width), for
/// an ended match that ended by a disconnect: the game's glyphs and the
/// "/" from the owner's D/C mark (its third 8 px cell, at x 15).
pub fn list_disconnect_banner(art: &crate::dataview::rom::HudArt) -> image::RgbaImage {
    static SLASH: std::sync::OnceLock<image::RgbaImage> = std::sync::OnceLock::new();
    let slash = SLASH.get_or_init(|| {
        let dc = image::load_from_memory(DISCONNECTED_DC).unwrap().to_rgba8();
        image::imageops::crop_imm(&dc, 15, 0, 8, 16).to_image()
    });
    let letter = |c: u8| &art.banner[3 + (c - b'A') as usize];
    let (bar, bang) = (&art.banner[1], &art.banner[29]);
    let parts = [&art.banner[0], bar, bang, bar, letter(b'D'), slash, letter(b'C'), bar, bang, bar, &art.banner[2]];
    banner_row(art, &parts, &[])
}

/// The live spectating list's Noise Gauge with its number hidden: the
/// box in `band` (0 green, 1 orange, 2 red) and "%", with the owner's
/// ranges, question marks or nothing where the number would be (`hidden`), as
/// [`HudArt::noise_gauge`] draws it (its x 0 the box's, the screen's 208;
/// its rows the screen's).
///
/// [`HudArt::noise_gauge`]: crate::dataview::rom::HudArt::noise_gauge
///
/// `question` is the question marks' decimal (0 ?, 1 !, 2 ¿).
pub fn list_hidden_noise(
    art: &crate::dataview::rom::HudArt,
    band: usize,
    hidden: sango_match::spectator::HiddenNoise,
    question: usize,
) -> image::RgbaImage {
    const GAUGE_X: usize = NOISE_SHEET_TO_SCREEN.0;
    let band = band.min(2);
    let mut out = art.noise_gauge(band, None);
    image::imageops::overlay(&mut out, &art.noise_percent, 40, 0);
    let sheet = match hidden {
        sango_match::spectator::HiddenNoise::Ranges => 0,
        sango_match::spectator::HiddenNoise::QuestionMarks => 1 + question.min(2),
        sango_match::spectator::HiddenNoise::ColourOnly => return out,
    };
    for &(x, y, colour) in &noise_sheets()[sheet][band] {
        if let Some(p) = out.get_pixel_mut_checked((x - GAUGE_X) as u32, y as u32) {
            p.0 = colour;
        }
    }
    out
}
