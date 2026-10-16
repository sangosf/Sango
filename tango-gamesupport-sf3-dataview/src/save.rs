//! A Star Force 3 cartridge save, recognized but not yet mapped.
//!
//! The cart carries a 2 Mbit flash (0x40000 bytes). Every dump seen so
//! far opens with the game's build tag, NUL-padded: `rr3_r080711` for
//! Red Joker and `rr3_b080711` for Black Ace. The US and JP builds of a
//! version write the same tag, so the tag says which version a dump is,
//! not which region.

use tango_gamesupport_common_dataview::save::{self, Error};

/// The flash's size, which is what a raw dump of it is.
pub const SIZE: usize = 0x40000;

/// The build tag each version writes at offset 0.
pub const TAG_RED_JOKER: &[u8] = b"rr3_r080711";
pub const TAG_BLACK_ACE: &[u8] = b"rr3_b080711";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Version {
    RedJoker,
    BlackAce,
}

#[derive(Clone)]
pub struct Save {
    buf: Vec<u8>,
    version: Version,
}

impl Save {
    /// Recognize a dump. Shorter dumps are padded with erased flash, the
    /// way a trimmed dump would be; anything longer than the flash is
    /// not one of this cart's saves.
    pub fn new(buf: &[u8]) -> Result<Self, Error> {
        if buf.len() > SIZE {
            return Err(Error::InvalidSize(buf.len()));
        }
        let mut buf = buf.to_vec();
        buf.resize(SIZE, 0xff);
        let version = if buf.starts_with(TAG_RED_JOKER) {
            Version::RedJoker
        } else if buf.starts_with(TAG_BLACK_ACE) {
            Version::BlackAce
        } else {
            return Err(Error::InvalidGameName(buf[..TAG_RED_JOKER.len()].to_vec()));
        };
        Ok(Save { buf, version })
    }

    pub fn version(&self) -> Version {
        self.version
    }
}

impl save::Save for Save {
    fn to_sram_dump(&self) -> Vec<u8> {
        self.buf.clone()
    }

    fn as_raw_wram(&self) -> std::borrow::Cow<'_, [u8]> {
        std::borrow::Cow::Borrowed(&self.buf)
    }

    /// Nothing is edited, so nothing needs restamping.
    fn rebuild_checksum(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_both_versions_and_rejects_others() {
        let mut dump = vec![0u8; SIZE];
        dump[..TAG_RED_JOKER.len()].copy_from_slice(TAG_RED_JOKER);
        assert_eq!(Save::new(&dump).unwrap().version(), Version::RedJoker);
        dump[..TAG_BLACK_ACE.len()].copy_from_slice(TAG_BLACK_ACE);
        assert_eq!(Save::new(&dump).unwrap().version(), Version::BlackAce);
        dump[0] = b'x';
        assert!(Save::new(&dump).is_err());
        assert!(Save::new(&vec![0u8; SIZE + 1]).is_err());
    }
}
