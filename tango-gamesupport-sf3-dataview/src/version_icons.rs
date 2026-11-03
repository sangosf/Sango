//! Each SF3 version's DS menu icon, from the SF3 carts the ROM scan
//! found: a Brother can play the version that isn't loaded. Nothing is
//! built in; a version with no cart in the scan has no icon.

use std::sync::RwLock;

use crate::save::Version;

static FOUND: RwLock<[Option<image::RgbaImage>; 2]> = RwLock::new([None, None]);

fn slot(version: Version) -> usize {
    (version == Version::RedJoker) as usize
}

/// One ROM scan's SF3 carts: offer each, then [`finish`](Scan::finish)
/// to make their icons the ones [`icon`] gives. The first cart of each
/// version wins (US and JP carts have the same icon).
#[derive(Default)]
pub struct Scan {
    icons: [Option<image::RgbaImage>; 2],
}

impl Scan {
    pub fn offer(&mut self, rom: &[u8]) {
        if let Some((version, icon)) = crate::rom::version_icon(rom) {
            self.icons[slot(version)].get_or_insert(icon);
        }
    }

    pub fn finish(self) {
        *FOUND.write().unwrap_or_else(|e| e.into_inner()) = self.icons;
    }
}

/// `version`'s icon from the last scan's carts, 32x32.
pub fn icon(version: Version) -> Option<image::RgbaImage> {
    FOUND.read().unwrap_or_else(|e| e.into_inner())[slot(version)].clone()
}
