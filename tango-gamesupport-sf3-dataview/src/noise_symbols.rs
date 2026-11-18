//! The Noise symbols (the Brother page's, right of the face) from the
//! SF3 carts the ROM scan found, for the save picker: each save row
//! leads with the symbol of Mega Man's Noise form. Nothing is built in;
//! with no SF3 cart in the scan there are no symbols.

use std::sync::RwLock;

static FOUND: RwLock<Vec<image::RgbaImage>> = RwLock::new(Vec::new());

/// One ROM scan's SF3 carts: offer each, then [`finish`](Scan::finish)
/// to make their symbols the ones [`symbol`] gives. The first cart
/// whose symbols read wins (they are the same in all four carts).
#[derive(Default)]
pub struct Scan {
    symbols: Option<Vec<image::RgbaImage>>,
}

impl Scan {
    pub fn offer(&mut self, rom: &[u8]) {
        if self.symbols.is_none() {
            self.symbols = crate::rom::noise_symbols(rom);
        }
    }

    pub fn finish(self) {
        *FOUND.write().unwrap_or_else(|e| e.into_inner()) = self.symbols.map(squared).unwrap_or_default();
    }
}

/// Each symbol centred in one transparent square as big as the largest
/// symbol's longer side, so all are drawn at the same scale.
fn squared(symbols: Vec<image::RgbaImage>) -> Vec<image::RgbaImage> {
    let side = symbols.iter().map(|s| s.width().max(s.height())).max().unwrap_or(0);
    symbols
        .into_iter()
        .map(|symbol| {
            let mut square = image::RgbaImage::new(side, side);
            let (x, y) = ((side - symbol.width()) / 2, (side - symbol.height()) / 2);
            image::imageops::overlay(&mut square, &symbol, x as i64, y as i64);
            square
        })
        .collect()
}

/// Noise form `form`'s symbol from the last scan's carts, cut to its
/// opaque part and centred in a square shared by all forms.
pub fn symbol(form: usize) -> Option<image::RgbaImage> {
    FOUND.read().unwrap_or_else(|e| e.into_inner()).get(form).cloned()
}
