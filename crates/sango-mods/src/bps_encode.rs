//! Writing BPS patches, so a package can carry how a file changed
//! instead of the changed file: the game's own bytes are copied from the
//! player's cart when the patch is applied, and only bytes that are new
//! travel in the package.
//!
//! Greedy and simple: at each point of the target, the longest match in
//! the source wins (the same offset first, then anywhere a 4-byte hash
//! points), and what matches nothing goes in as new bytes. Plenty for
//! files of a few MB.

use std::collections::HashMap;

/// Matches shorter than this aren't worth an instruction.
const MIN_MATCH: usize = 4;
/// Source positions kept per 4-byte key.
const MAX_CANDIDATES: usize = 64;

fn number(out: &mut Vec<u8>, mut n: u64) {
    loop {
        let x = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(0x80 | x);
            break;
        }
        out.push(x);
        n -= 1;
    }
}

fn action(out: &mut Vec<u8>, kind: u64, len: usize) {
    number(out, ((len as u64 - 1) << 2) | kind);
}

const SOURCE_READ: u64 = 0;
const TARGET_READ: u64 = 1;
const SOURCE_COPY: u64 = 2;

fn key(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

fn run(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

/// A BPS patch that turns `source` into `target`.
pub fn encode(source: &[u8], target: &[u8]) -> Vec<u8> {
    let mut index: HashMap<u32, Vec<usize>> = HashMap::new();
    for at in 0..source.len().saturating_sub(MIN_MATCH - 1) {
        let list = index.entry(key(&source[at..])).or_default();
        if list.len() < MAX_CANDIDATES {
            list.push(at);
        }
    }

    let mut out = b"BPS1".to_vec();
    number(&mut out, source.len() as u64);
    number(&mut out, target.len() as u64);
    number(&mut out, 0);

    let mut literal_from = None::<usize>;
    let flush = |out: &mut Vec<u8>, from: &mut Option<usize>, to: usize| {
        if let Some(start) = from.take() {
            action(out, TARGET_READ, to - start);
            out.extend_from_slice(&target[start..to]);
        }
    };
    let mut source_relative: i64 = 0;
    let mut at = 0;
    while at < target.len() {
        let same_place = if at < source.len() { run(&source[at..], &target[at..]) } else { 0 };
        let mut best = (0usize, 0usize);
        if same_place < 64 && at + MIN_MATCH <= target.len() {
            if let Some(list) = index.get(&key(&target[at..])) {
                for &from in list {
                    let len = run(&source[from..], &target[at..]);
                    if len > best.1 {
                        best = (from, len);
                    }
                }
            }
        }
        if same_place >= MIN_MATCH && same_place >= best.1 {
            flush(&mut out, &mut literal_from, at);
            action(&mut out, SOURCE_READ, same_place);
            at += same_place;
        } else if best.1 >= MIN_MATCH {
            flush(&mut out, &mut literal_from, at);
            action(&mut out, SOURCE_COPY, best.1);
            let delta = best.0 as i64 - source_relative;
            number(&mut out, (delta.unsigned_abs() << 1) | u64::from(delta < 0));
            source_relative = (best.0 + best.1) as i64;
            at += best.1;
        } else {
            literal_from.get_or_insert(at);
            at += 1;
        }
    }
    flush(&mut out, &mut literal_from, target.len());

    for crc in [crc32fast::hash(source), crc32fast::hash(target)] {
        out.extend_from_slice(&crc.to_le_bytes());
    }
    let own = crc32fast::hash(&out);
    out.extend_from_slice(&own.to_le_bytes());
    out
}

/// How many bytes of the patch are new target bytes rather than copies
/// from the source: what a package carries of the file.
pub fn new_bytes(patch: &[u8]) -> Result<usize, bps::DecodeError> {
    let patch = bps::Patch::decode(patch)?;
    Ok(patch
        .instructions()
        .filter_map(Result::ok)
        .map(|i| match i.action {
            bps::Action::TargetRead { buf } => buf.len(),
            _ => 0,
        })
        .sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(source: &[u8], target: &[u8]) -> Vec<u8> {
        let patch = encode(source, target);
        let applied = bps::Patch::decode(&patch).unwrap().apply(source).unwrap();
        assert_eq!(applied, target);
        patch
    }

    #[test]
    fn patches_apply_back_to_the_target() {
        let source: Vec<u8> = (0..20_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
        round_trip(&source, &source);
        round_trip(&source, &[]);
        round_trip(&[], b"brand new");
        // A few bytes changed in place.
        let mut edited = source.clone();
        edited[100..110].copy_from_slice(b"0123456789");
        let patch = round_trip(&source, &edited);
        assert!(new_bytes(&patch).unwrap() <= 10);
        // Grown in the middle: what follows is copied, not carried.
        let mut grown = source[..5000].to_vec();
        grown.extend_from_slice(&[0xaa; 300]);
        grown.extend_from_slice(&source[5000..]);
        let patch = round_trip(&source, &grown);
        assert!(new_bytes(&patch).unwrap() <= 300 + MIN_MATCH, "{}", new_bytes(&patch).unwrap());
        assert!(patch.len() < 400);
        // Moved around.
        let mut moved = source[10_000..].to_vec();
        moved.extend_from_slice(&source[..10_000]);
        assert!(new_bytes(&round_trip(&source, &moved)).unwrap() < 16);
    }
}
