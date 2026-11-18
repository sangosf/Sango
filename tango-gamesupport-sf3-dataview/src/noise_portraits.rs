//! The Noise faces (the Brother tab's portraits) from the SF3 carts the
//! ROM scan found, for the save picker: each save row leads with the
//! face of Mega Man's Noise form. Nothing is built in; with no SF3 cart
//! in the scan there are no faces.

use std::sync::RwLock;

static FOUND: RwLock<Vec<image::RgbaImage>> = RwLock::new(Vec::new());

/// One ROM scan's SF3 carts: offer each, then [`finish`](Scan::finish)
/// to make their faces the ones [`portrait`] gives. The first cart
/// whose faces read wins (the faces are the same in all four carts).
#[derive(Default)]
pub struct Scan {
    portraits: Option<Vec<image::RgbaImage>>,
}

impl Scan {
    pub fn offer(&mut self, rom: &[u8]) {
        if self.portraits.is_none() {
            self.portraits = crate::rom::noise_portraits(rom);
        }
    }

    pub fn finish(self) {
        *FOUND.write().unwrap_or_else(|e| e.into_inner()) = self.portraits.unwrap_or_default();
    }
}

/// Noise form `form`'s face from the last scan's carts, 40x48.
pub fn portrait(form: usize) -> Option<image::RgbaImage> {
    FOUND.read().unwrap_or_else(|e| e.into_inner()).get(form).cloned()
}
