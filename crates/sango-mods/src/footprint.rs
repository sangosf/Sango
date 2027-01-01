//! What a package touches, and when two packages are in each other's
//! way.
//!
//! The rules:
//!
//! - Two changes to the same region collide when either replaces it
//!   whole, or when their byte ranges overlap. Edits to different
//!   bytes of one file are fine together.
//! - A change that resizes the ARM9 or ARM7 binary collides with every
//!   other change to code, anywhere: the binary's own later parts move.
//! - Resizing an overlay moves no other code. Every overlay loads at the
//!   fixed address its table entry names, so it only collides with
//!   changes to that same overlay.
//! - Resizing a data file moves nothing the game can see — it finds
//!   files through the allocation table, which the rebuild rewrites —
//!   so it only collides with changes to that same file.
//! - A package that adds or removes files collides with any other that
//!   does too.

use crate::nds::{Cart, Region};
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Extent {
    Whole,
    Bytes(Range<u32>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Touch {
    Region {
        region: Region,
        extent: Extent,
        /// The region's size changes.
        resizes: bool,
    },
    /// Files were added or removed.
    FileTable,
}

/// Why two touches can't share a cart, for the message the player sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Collision {
    SameRegion(Region),
    CodeLayout { resized: Region, other: Region },
    FileTable,
}

impl std::fmt::Display for Collision {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Collision::SameRegion(r) => write!(f, "both change {r}"),
            Collision::CodeLayout { resized, other } => {
                write!(f, "one resizes {resized}, which moves the code the other changes in {other}")
            }
            Collision::FileTable => f.write_str("both add or remove files"),
        }
    }
}

pub fn collides(a: &Touch, b: &Touch) -> Option<Collision> {
    match (a, b) {
        (Touch::FileTable, Touch::FileTable) => Some(Collision::FileTable),
        (Touch::FileTable, _) | (_, Touch::FileTable) => None,
        (
            Touch::Region {
                region: ra,
                extent: ea,
                resizes: za,
            },
            Touch::Region {
                region: rb,
                extent: eb,
                resizes: zb,
            },
        ) => {
            if ra == rb {
                let overlap = match (ea, eb) {
                    (Extent::Bytes(x), Extent::Bytes(y)) => x.start < y.end && y.start < x.end,
                    _ => true,
                };
                return overlap.then(|| Collision::SameRegion(ra.clone()));
            }
            let moves = |region: &Region, resizes: bool| resizes && matches!(region, Region::Arm9 | Region::Arm7);
            if ra.is_code() && rb.is_code() && (moves(ra, *za) || moves(rb, *zb)) {
                let (resized, other) = if moves(ra, *za) { (ra, rb) } else { (rb, ra) };
                return Some(Collision::CodeLayout {
                    resized: resized.clone(),
                    other: other.clone(),
                });
            }
            None
        }
    }
}

/// Bytes closer together than this are reported as one range.
const MERGE_GAP: u32 = 32;

/// What changed between two images of the same game, region by region.
pub fn diff(before: &Cart, after: &Cart) -> Vec<Touch> {
    let mut touches = Vec::new();
    let before_regions: std::collections::BTreeSet<Region> = before.regions().collect();
    let after_regions: std::collections::BTreeSet<Region> = after.regions().collect();
    if before_regions != after_regions {
        touches.push(Touch::FileTable);
    }
    for region in before_regions.union(&after_regions) {
        let (Some(old), Some(new)) = (before.get(region), after.get(region)) else {
            // Added or removed: that's the file table's change (above),
            // and a new overlay moves no code already there.
            touches.push(Touch::Region {
                region: region.clone(),
                extent: Extent::Whole,
                resizes: false,
            });
            continue;
        };
        if old.len() != new.len() {
            touches.push(Touch::Region {
                region: region.clone(),
                extent: Extent::Whole,
                resizes: true,
            });
            continue;
        }
        let mut current: Option<Range<u32>> = None;
        for (i, (x, y)) in old.iter().zip(new).enumerate() {
            if x == y {
                continue;
            }
            let i = i as u32;
            current = match current {
                Some(r) if i <= r.end + MERGE_GAP => Some(r.start..i + 1),
                Some(r) => {
                    touches.push(Touch::Region {
                        region: region.clone(),
                        extent: Extent::Bytes(r),
                        resizes: false,
                    });
                    Some(i..i + 1)
                }
                None => Some(i..i + 1),
            };
        }
        if let Some(r) = current {
            touches.push(Touch::Region {
                region: region.clone(),
                extent: Extent::Bytes(r),
                resizes: false,
            });
        }
    }
    touches
}
