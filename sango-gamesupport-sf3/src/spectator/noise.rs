//! The Noise number's cover: the owner's ranges and question marks.

use super::frame::Rect;

/// The Noise number in the top-right box (up to "999.9", the % sign
/// right of it stays): covered with the box's own colour, taken per row
/// just left of it, so the box keeps its colour. From row 2: row 1 is
/// the box's top border, whose colour differs left of the digits.
pub(super) const NOISE_DIGITS: Rect = Rect { x: 214, y: 2, w: 34, h: 13 };
pub(super) const NOISE_BOX_SAMPLE_X: usize = 213;
/// Where the Noise box's own colour (green under 50%, orange to 200%,
/// red from there) is read: left of the digits, never drawn over.
pub(super) const NOISE_BOX_COLOUR_AT: (usize, usize) = (213, 8);
/// What stands in the hidden number's place: the project owner's art,
/// sheets of three gauges (green, orange, red; 20 rows apart), drawn on
/// the preview sheet of the game's gauge graphics. Their digits' place
/// (x 2..39, y 1..13) is the screen's x 210..247, y 2..14; in it, the
/// greys and the digits' shadow colour are the letters, the rest box.
const NOISE_RANGES: &[u8] = include_bytes!("../../assets/noise_ranges.png");
const NOISE_QUESTIONS: [&[u8]; 3] = [
    include_bytes!("../../assets/noise_question_1.png"),
    include_bytes!("../../assets/noise_question_2.png"),
    include_bytes!("../../assets/noise_question_3.png"),
];
const NOISE_SHEET_ROW: usize = 20;
/// The letters start left of the digits' place: "<200" / ">200" reach
/// x 211 (the box is there; only the sheets' greys and shadow count).
const NOISE_LETTERS_FROM_X: usize = 210;
pub(super) const NOISE_SHEET_TO_SCREEN: (usize, usize) = (208, 1);
/// The question marks' decimal changes as the game's own decimal does
/// (measured frame by frame): a step every 2 frames, taken about 2
/// times in 3, so mostly 2-frame holds, now and then 4 to 8.
pub(super) const NOISE_STEP_TICKS: u64 = 2;
pub(super) const NOISE_CHANGE_PERCENT: u32 = 68;
/// The box's colours on an ordinary frame (green, orange, red); a fade
/// or flash moves them, and the letters are moved the same way.
pub(super) const NOISE_BOX_COLOURS: [[u8; 3]; 3] = [[0, 146, 0], [211, 154, 56], [195, 0, 0]];

/// One gauge's letters from a sheet: (screen x, y, colour) by band.
type NoiseLetters = [Vec<(usize, usize, [u8; 4])>; 3];

fn noise_letters(png: &[u8]) -> NoiseLetters {
    let sheet = image::load_from_memory(png).unwrap().to_rgba8();
    // The sheet's colours are 5-bit ones as the preview drew them (c *
    // 255 / 31); the screen's are 6-bit ones (see `hidden_text`).
    let screen = |c: u8| {
        let v = ((c as u32 * 31 + 127) / 255 * 2) as u8;
        (v << 2) | (v >> 4)
    };
    std::array::from_fn(|band| {
        let mut letters = Vec::new();
        for y in NOISE_DIGITS.y..NOISE_DIGITS.y + NOISE_DIGITS.h {
            for x in NOISE_LETTERS_FROM_X..NOISE_DIGITS.x + NOISE_DIGITS.w {
                let (sx, sy) = (x - NOISE_SHEET_TO_SCREEN.0, band * NOISE_SHEET_ROW + y - NOISE_SHEET_TO_SCREEN.1);
                let p = sheet.get_pixel(sx as u32, sy as u32).0;
                let grey = p[0] == p[1] && p[1] == p[2];
                // The digits' shadow, and the "<" and ">"'s.
                if p[3] != 0 && (grey || p[..3] == [41, 41, 57] || p[..3] == [40, 40, 56]) {
                    letters.push((x, y, [screen(p[0]), screen(p[1]), screen(p[2]), 0xff]));
                }
            }
        }
        letters
    })
}

/// The sheets, decoded: the ranges, then the three question marks.
pub(super) fn noise_sheets() -> &'static [NoiseLetters; 4] {
    static SHEETS: std::sync::OnceLock<[NoiseLetters; 4]> = std::sync::OnceLock::new();
    SHEETS.get_or_init(|| [NOISE_RANGES, NOISE_QUESTIONS[0], NOISE_QUESTIONS[1], NOISE_QUESTIONS[2]].map(noise_letters))
}

/// The Noise box's band from its colour: 0 green, 1 orange, 2 red.
pub(super) fn noise_band(c: [u8; 4]) -> usize {
    if c[1] > c[0] {
        0
    } else if c[1] >= c[0] / 3 {
        1
    } else {
        2
    }
}
