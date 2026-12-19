//! The message text's character codes, US and JP.

/// A message's text. The US carts write ASCII as itself, except that
/// the space is 0x5f; the few other codes the cards use are the version
/// marks after Mega and Giga names. Control codes (0xe000 up, numbers
/// the game fills in) drop out, and so does the padding that fills a
/// description's lines out to 12.
pub(super) fn decode(codes: &[u16]) -> String {
    let mut text = String::new();
    for &code in codes {
        match code {
            0x0a => text.push('\n'),
            0x5f => text.push(' '),
            0x20..=0x7e => text.push(code as u8 as char),
            0x5d50 => text.push_str("[V2]"),
            0x25c7 => text.push_str("[V3]"),
            0x2165 => text.push_str("[GA]"),
            0x2163 => text.push_str("[GX]"),
            0xff1f => text.push('?'),
            // The full-width R of the bosses' [R] names (SpadMgnesR).
            0xff32 => text.push('R'),
            _ => {}
        }
    }
    text.split('\n').map(str::trim_end).collect::<Vec<_>>().join("\n")
}

/// A JP cart's message. Its character codes are Unicode code points
/// (TextPet's `rnr3-utf8.tbl` differs from Unicode only in the marks):
/// kana and kanji, full-width digits and letters, 0xff3f the padding
/// space. The marks are the US carts' codes. Control codes (0xe000 up
/// to the full-width forms) drop out, and so does the padding at the
/// ends of a description's lines.
pub(super) fn decode_japanese(codes: &[u16]) -> String {
    let mut text = String::new();
    for &code in codes {
        match code {
            0x0a => text.push('\n'),
            0xff3f => text.push('\u{3000}'),
            0x5d50 => text.push_str("[V2]"),
            0x25c7 => text.push_str("[V3]"),
            0x2165 => text.push_str("[GA]"),
            0x2163 => text.push_str("[GX]"),
            0x0000..=0x001f | 0xe000..=0xf8ff => {}
            c => text.extend(char::from_u32(c as u32)),
        }
    }
    text.split('\n').map(str::trim_end).collect::<Vec<_>>().join("\n")
}
