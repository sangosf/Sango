//! Finding the game's own bytes in a file a package adds.
//!
//! A new file has no original to be compared with, so what it copies
//! from the game (a font built from the game's letters, say) has to be
//! searched for: the file is cut in 64-byte blocks, and every place of
//! the clean cart is checked for one of them, with a rolling hash. The
//! file then goes in the package as a patch against the region most of
//! its blocks are from (`add_file` with `patch` and `patch_of`), and
//! those bytes come from the player's own cart.
//!
//! Only exact copies are found: data redrawn or stored another way is
//! not.

use crate::nds::{Cart, Region};
use std::collections::{BTreeMap, HashMap, HashSet};

const BLOCK: usize = 64;
/// Fewer matching blocks than this are left alone: chance, or too little
/// to be worth a patch.
const MIN_BLOCKS: usize = 4;

const BASE: u64 = 0x0000_0100_0000_01b3;
const FILTER_BITS: u32 = 20;

fn hash(block: &[u8]) -> u64 {
    block.iter().fold(0u64, |h, &b| h.wrapping_mul(BASE).wrapping_add(u64::from(b) + 1))
}

fn slot(h: u64) -> usize {
    (h.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> (64 - FILTER_BITS)) as usize
}

/// For each of `files`, the region of `cart` that holds most of its
/// blocks and how many bytes that is; `None` when it copies next to
/// nothing. One pass over the cart, however many files.
pub fn sources(cart: &Cart, files: &[&[u8]]) -> Vec<Option<(Region, usize)>> {
    // Blocks of one repeated byte are everywhere and nobody's.
    let mut blocks: HashMap<u64, Vec<(usize, usize)>> = HashMap::new();
    let mut filter = vec![0u64; (1usize << FILTER_BITS) / 64];
    for (file, data) in files.iter().enumerate() {
        for at in (0..data.len() / BLOCK).map(|i| i * BLOCK) {
            let block = &data[at..at + BLOCK];
            if block.iter().all(|b| *b == block[0]) {
                continue;
            }
            let h = hash(block);
            filter[slot(h) / 64] |= 1 << (slot(h) % 64);
            blocks.entry(h).or_default().push((file, at));
        }
    }
    let mut best: Vec<Option<(Region, usize)>> = vec![None; files.len()];
    if blocks.is_empty() {
        return best;
    }
    // What the byte leaving the window counts for.
    let leaving = (0..BLOCK - 1).fold(1u64, |p, _| p.wrapping_mul(BASE));
    for region in cart.regions() {
        let Some(data) = cart.get(&region).filter(|d| d.len() >= BLOCK) else { continue };
        let mut found: HashSet<(usize, usize)> = HashSet::new();
        let mut h = hash(&data[..BLOCK]);
        for at in 0..=data.len() - BLOCK {
            if at > 0 {
                let out = u64::from(data[at - 1]) + 1;
                let into = u64::from(data[at + BLOCK - 1]) + 1;
                h = h.wrapping_sub(out.wrapping_mul(leaving)).wrapping_mul(BASE).wrapping_add(into);
            }
            if filter[slot(h) / 64] & (1 << (slot(h) % 64)) == 0 {
                continue;
            }
            for &(file, from) in blocks.get(&h).into_iter().flatten() {
                if files[file][from..from + BLOCK] == data[at..at + BLOCK] {
                    found.insert((file, from));
                }
            }
        }
        let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
        for (file, _) in found {
            *counts.entry(file).or_default() += 1;
        }
        for (file, n) in counts {
            if n >= MIN_BLOCKS && best[file].as_ref().is_none_or(|(_, most)| n * BLOCK > *most) {
                best[file] = Some((region.clone(), n * BLOCK));
            }
        }
    }
    best
}
