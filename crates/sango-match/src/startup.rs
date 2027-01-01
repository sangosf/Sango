//! The buttons a cart image asks for before its game starts.
//!
//! A Mod or Patch can show a screen of its own before the game and wait
//! for a button there. It names that button (`[startup] press`), and the
//! image built with it carries the note read here, so every boot of it
//! presses the same one.

/// Where the note is, and how it opens: as `sango_mods::apply` writes it.
const AT: usize = 0x3ff0;
const MAGIC: &[u8; 8] = b"SANGOKEY";

/// The buttons to tap until the game starts (see [`keys`](crate::keys)),
/// 0 for an image that asks for none.
pub fn keys(rom: &[u8]) -> u32 {
    match rom.get(AT..AT + 10) {
        Some(note) if &note[..8] == MAGIC => u16::from_le_bytes([note[8], note[9]]) as u32,
        _ => 0,
    }
}
