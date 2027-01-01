//! Turning a clean ROM and a stack of packages into the image a match
//! runs.

use crate::footprint::{self, Extent, Touch};
use crate::manifest::{parse_hex, Change, Kind, Manifest, RomTarget};
use crate::nds::{Cart, Region};
use crate::Error;
use std::collections::{BTreeMap, HashMap};

/// A package in memory: its manifest and the files it carries.
#[derive(Debug, Clone)]
pub struct Package {
    pub manifest: Manifest,
    pub files: BTreeMap<String, Vec<u8>>,
    /// The package's README.md, when it has one.
    pub readme: Option<String>,
    /// The package's CHANGELOG.md: what this version changed, shown when
    /// a player picks it after an older one.
    pub changelog: Option<String>,
    /// The `.sangomod` it was read from; `None` for a built-in.
    pub file: Option<std::path::PathBuf>,
    /// [`Package::rom_hash`], once worked out. Leave it empty.
    pub hashed: std::sync::OnceLock<[u8; 32]>,
}

impl Package {
    pub fn new(manifest: Manifest) -> Self {
        Package {
            manifest,
            files: BTreeMap::new(),
            readme: None,
            changelog: None,
            file: None,
            hashed: Default::default(),
        }
    }

    /// A hash of everything the package does to the ROM: its changes and
    /// the files they carry. Two players whose packages differ here would
    /// run different carts. The rest (title, README, authors) isn't in
    /// it, so a new description doesn't keep them apart.
    pub fn rom_hash(&self) -> [u8; 32] {
        use sha2::Digest;
        *self.hashed.get_or_init(|| {
            let mut hash = sha2::Sha256::new();
            let mut add = |bytes: &[u8]| {
                hash.update((bytes.len() as u64).to_le_bytes());
                hash.update(bytes);
            };
            add(&serde_json::to_vec(&self.manifest.changes).expect("changes always serialize"));
            // Sango 1.0.0 left a resized overlay's old size in the overlay
            // table, so it builds another cart from the same package. The
            // mark keeps the two from playing each other with one.
            if self.manifest.changes.iter().any(|c| {
                matches!(c, Change::ReplaceFile { file, .. } if matches!(file.parse(), Ok(Region::Overlay(_))))
            }) {
                add(b"overlay sizes");
            }
            // What a match presses at the start is part of the match.
            if let Some(button) = self.manifest.startup.press {
                add(format!("startup press {}", button.bit()).as_bytes());
            }
            for (name, data) in &self.files {
                add(name.as_bytes());
                add(data);
            }
            hash.finalize().into()
        })
    }
}

/// Where a built image says which buttons start it ([`note_startup`]):
/// the end of the cart's header area, which the game can't read and the
/// clean carts leave empty. `sango_match::startup` reads it.
pub const STARTUP_NOTE: usize = 0x3ff0;
pub const STARTUP_MAGIC: &[u8; 8] = b"SANGOKEY";

/// Note the packages' `[startup] press` buttons in the image itself, so
/// whatever boots it (a match on either PC, a replay, a live view, an
/// export) presses the same ones. Nothing is written when none is set.
pub(crate) fn note_startup(rom: &mut [u8], keys: u16) {
    if keys == 0 {
        return;
    }
    if let Some(at) = rom.get_mut(STARTUP_NOTE..STARTUP_NOTE + 10) {
        at[..8].copy_from_slice(STARTUP_MAGIC);
        at[8..].copy_from_slice(&keys.to_le_bytes());
    }
}

/// What a build did: the image, and what each package touched, for the
/// UI to show.
pub struct Built {
    pub rom: Vec<u8>,
    pub touches: Vec<(String, Vec<Touch>)>,
}

/// Put the stack in load order and refuse an impossible one: at most
/// one Mod, and it goes first; the Patches follow in the order given.
pub fn order<'a>(stack: &[&'a Package]) -> Result<Vec<&'a Package>, Error> {
    let mods: Vec<_> = stack.iter().filter(|p| p.manifest.kind == Kind::Mod).collect();
    if let [a, b, ..] = mods.as_slice() {
        return Err(Error::TwoMods(a.manifest.label(), b.manifest.label()));
    }
    let mut seen = std::collections::HashSet::new();
    for p in stack {
        if !seen.insert(&p.manifest.name) {
            return Err(Error::Duplicate(p.manifest.name.clone()));
        }
    }
    // Each package's own list of what it won't go with, and of the only
    // ones it will.
    for p in stack {
        for q in stack.iter().filter(|q| q.manifest.name != p.manifest.name) {
            let refused = p.manifest.incompatible_with.contains(&q.manifest.name)
                || (!p.manifest.only_with.is_empty() && !p.manifest.only_with.contains(&q.manifest.name));
            if refused {
                return Err(Error::Incompatible {
                    package: p.manifest.title.clone(),
                    other: q.manifest.title.clone(),
                });
            }
        }
    }
    let mut out: Vec<&Package> = mods.into_iter().copied().collect();
    // Patches come in priority order, the first one winning; the one
    // that wins goes on last.
    out.extend(stack.iter().rev().filter(|p| p.manifest.kind == Kind::Patch).copied());
    Ok(out)
}

/// Apply `stack` to the clean image of `target`.
///
/// The Mod goes on first. The Patches follow in priority order, the
/// first listed winning: where two of them (or a Patch and the Mod)
/// change the same thing, the higher one's change is what stays. An
/// edit's `original` bytes are checked against the cart as the Mod left
/// it, before any Patch, so a Patch that overrides another still loads.
/// Two clashes are never resolved by priority, because one package
/// would break the other rather than replace it: a resized ARM9 or ARM7
/// binary next to another code change, and two packages adding or
/// removing files.
///
/// A package that replaces a whole file keeps what the packages below
/// it changed in that file wherever the replacement left the game's own
/// bytes alone (see [`carry_over`]): a Patch that redraws one picture of
/// an archive doesn't undo the Mod's edits to the other pictures.
///
/// `roms` hands over the clean image of any other game the player has
/// imported, for changes that take their contents from one.
pub fn build(
    clean: Vec<u8>,
    target: RomTarget,
    stack: &[&Package],
    roms: &dyn Fn(RomTarget) -> Option<Vec<u8>>,
) -> Result<Built, Error> {
    let stack = order(stack)?;
    let press = stack.iter().filter_map(|p| p.manifest.startup.press).fold(0, |keys, b| keys | b.bit());
    let mut sources: HashMap<RomTarget, Option<Cart>> = HashMap::new();
    // The game's own cart, what a replacement is compared with and what a
    // replacement's patch applies to.
    let patches = stack.iter().any(|p| {
        p.manifest.changes.iter().any(|c| {
            matches!(c, Change::ReplaceFile { patch: Some(_), .. } | Change::AddFile { patch: Some(_), .. })
        })
    });
    let pristine = if stack.len() > 1 || patches { Some(Cart::parse(clean.clone())?) } else { None };
    let mut rom = clean;
    let mut touched: Vec<(String, Vec<Touch>)> = Vec::new();
    // The cart before the first Patch: what Patch edits check against.
    let mut base: Option<Cart> = None;

    for package in stack {
        let label = package.manifest.label();
        if !package.manifest.games.contains(&target) {
            return Err(Error::NotForGame { package: label, target });
        }
        // Two packages adding files clash whatever the files are. Say so
        // by name before the cart refuses a file that's already there.
        let adds_files = package
            .manifest
            .changes
            .iter()
            .filter(|c| c.applies_to(target))
            .any(|c| matches!(c, Change::AddFile { .. } | Change::AddOverlay { .. }));
        if adds_files {
            if let Some((earlier, _)) = touched.iter().find(|(_, t)| t.contains(&Touch::FileTable)) {
                return Err(Error::Conflict {
                    first: earlier.clone(),
                    second: label,
                    why: footprint::Collision::FileTable,
                });
            }
        }
        if package.manifest.kind == Kind::Patch && base.is_none() {
            base = Some(Cart::parse(rom.clone())?);
        }
        let (next, touches) = apply_one(rom, target, package, &mut sources, roms, base.as_ref(), pristine.as_ref())?;
        for (earlier, theirs) in &touched {
            for a in theirs {
                for b in &touches {
                    let why = footprint::collides(a, b);
                    // The same thing changed twice: the later (higher
                    // priority) package overrides, which is allowed.
                    if let Some(footprint::Collision::SameRegion(_)) | None = why {
                        continue;
                    }
                    if let Some(why) = why {
                        return Err(Error::Conflict {
                            first: earlier.clone(),
                            second: label,
                            why,
                        });
                    }
                }
            }
        }
        touched.push((label, touches));
        rom = next;
    }
    note_startup(&mut rom, press);
    Ok(Built { rom, touches: touched })
}

fn apply_one(
    rom: Vec<u8>,
    target: RomTarget,
    package: &Package,
    sources: &mut HashMap<RomTarget, Option<Cart>>,
    roms: &dyn Fn(RomTarget) -> Option<Vec<u8>>,
    base: Option<&Cart>,
    pristine: Option<&Cart>,
) -> Result<(Vec<u8>, Vec<Touch>), Error> {
    let label = package.manifest.label();
    let mut cart = Cart::parse(rom)?;
    let mut pending: BTreeMap<Region, Vec<u8>> = BTreeMap::new();
    let mut touches = Vec::new();

    let flush = |cart: Cart, pending: &mut BTreeMap<Region, Vec<u8>>| -> Result<Cart, Error> {
        if pending.is_empty() {
            return Ok(cart);
        }
        let rebuilt = cart.rebuild(pending)?;
        pending.clear();
        Cart::parse(rebuilt)
    };

    for change in package.manifest.changes.iter().filter(|c| c.applies_to(target)) {
        match change {
            Change::AddFile {
                file,
                from_package,
                patch,
                patch_of,
                ..
            } => {
                cart = flush(cart, &mut pending)?;
                let path = from_package.as_ref().or(patch.as_ref()).expect("validated");
                let raw = package.files.get(path).ok_or_else(|| Error::MissingPackageFile {
                    package: label.clone(),
                    file: path.clone(),
                })?;
                let data = match patch_of {
                    Some(of) => {
                        let of: Region = of.parse()?;
                        let own = pristine
                            .and_then(|p| p.get(&of))
                            .ok_or_else(|| Error::NoSuchRegion(of.clone()))?;
                        bps::Patch::decode(raw)
                            .map_err(|e| Error::Bps(label.clone(), e.to_string()))?
                            .apply(own)
                            .map_err(|e| Error::Bps(label.clone(), format!("{file}: {e}")))?
                    }
                    None => raw.clone(),
                };
                let added = cart.with_additions(
                    &[crate::nds::NewFile {
                        path: file.clone(),
                        data,
                    }],
                    &[],
                )?;
                touches.push(Touch::FileTable);
                touches.push(Touch::Region {
                    region: file.parse()?,
                    extent: Extent::Whole,
                    resizes: false,
                });
                cart = Cart::parse(added)?;
            }
            Change::AddOverlay {
                overlay,
                from_package,
                ram_address,
                bss_size,
                static_init_start,
                static_init_end,
                flags,
                ..
            } => {
                cart = flush(cart, &mut pending)?;
                let data = package
                    .files
                    .get(from_package)
                    .ok_or_else(|| Error::MissingPackageFile {
                        package: label.clone(),
                        file: from_package.clone(),
                    })?
                    .clone();
                let added = cart.with_additions(
                    &[],
                    &[crate::nds::NewOverlay {
                        id: *overlay,
                        data,
                        ram_address: *ram_address,
                        bss_size: *bss_size,
                        static_init_start: *static_init_start,
                        static_init_end: *static_init_end,
                        flags: *flags,
                    }],
                )?;
                // New code, but it moves none already there.
                touches.push(Touch::FileTable);
                touches.push(Touch::Region {
                    region: Region::Overlay(*overlay),
                    extent: Extent::Whole,
                    resizes: false,
                });
                cart = Cart::parse(added)?;
            }
            Change::Bps { patch, .. } => {
                cart = flush(cart, &mut pending)?;
                let raw = package.files.get(patch).ok_or_else(|| Error::MissingPackageFile {
                    package: label.clone(),
                    file: patch.clone(),
                })?;
                let patched = bps::Patch::decode(raw)
                    .map_err(|e| Error::Bps(label.clone(), e.to_string()))?
                    .apply(cart.rom())
                    .map_err(|e| match e {
                        // A whole-ROM patch only fits the exact cart it was
                        // made from: as a Patch, the lowest one, with no Mod.
                        bps::ApplyError::InvalidSourceChecksum(_) if package.manifest.kind == Kind::Patch => {
                            Error::BpsNeedsPlainRom(label.clone())
                        }
                        e => Error::Bps(label.clone(), e.to_string()),
                    })?;
                let after = Cart::parse(patched)?;
                touches.extend(footprint::diff(&cart, &after));
                cart = after;
            }
            Change::ReplaceFile {
                file,
                from_rom,
                from_package,
                patch,
                ..
            } => {
                let region: Region = file.parse()?;
                let old_len = cart
                    .get(&region)
                    .ok_or_else(|| Error::NoSuchRegion(region.clone()))?
                    .len();
                let data = match (from_rom, from_package.as_ref().or(patch.as_ref())) {
                    (Some(from), _) => {
                        let from_region: Region = from.file.parse()?;
                        let mut found = None;
                        for game in &from.games {
                            let source = sources
                                .entry(*game)
                                .or_insert_with(|| roms(*game).and_then(|raw| Cart::parse(raw).ok()));
                            if let Some(data) = source.as_ref().and_then(|c| c.get(&from_region)) {
                                found = Some(data.to_vec());
                                break;
                            }
                        }
                        found.ok_or_else(|| Error::MissingSourceRom {
                            package: label.clone(),
                            games: from.games.iter().map(|g| g.to_string()).collect::<Vec<_>>().join(", "),
                        })?
                    }
                    (None, Some(path)) => {
                        let raw = package.files.get(path).ok_or_else(|| Error::MissingPackageFile {
                            package: label.clone(),
                            file: path.clone(),
                        })?;
                        if patch.is_some() {
                            let own = pristine
                                .as_ref()
                                .and_then(|p| p.get(&region))
                                .ok_or_else(|| Error::NoSuchRegion(region.clone()))?;
                            bps::Patch::decode(raw)
                                .map_err(|e| Error::Bps(label.clone(), e.to_string()))?
                                .apply(own)
                                .map_err(|e| Error::Bps(label.clone(), format!("{file}: {e}")))?
                        } else {
                            raw.clone()
                        }
                    }
                    (None, None) => unreachable!("validated"),
                };
                let mut data = data;
                // What the packages below changed in it, where the
                // replacement didn't touch those bytes.
                if !pending.contains_key(&region) {
                    if let (Some(clean), Some(below)) = (pristine.and_then(|p| p.get(&region)), cart.get(&region)) {
                        carry_over(clean, below, &mut data);
                    }
                }
                touches.push(Touch::Region {
                    region: region.clone(),
                    extent: Extent::Whole,
                    resizes: data.len() != old_len,
                });
                pending.insert(region, data);
            }
            Change::Edit {
                file,
                offset,
                original,
                original_sha256,
                bytes,
                ..
            } => {
                let region: Region = file.parse()?;
                let mut data = match pending.remove(&region) {
                    Some(data) => data,
                    None => cart
                        .get(&region)
                        .ok_or_else(|| Error::NoSuchRegion(region.clone()))?
                        .to_vec(),
                };
                let new = parse_hex(bytes)?;
                let at = *offset as usize;
                let range = at..at + new.len();
                if range.end > data.len() {
                    return Err(Error::EditOutOfRange {
                        package: label.clone(),
                        region,
                        offset: *offset,
                    });
                }
                // What the edit expects is what the cart held before any
                // Patch: a Patch below this one may have changed it.
                let before: &[u8] = base
                    .and_then(|b| b.get(&region))
                    .and_then(|b| b.get(range.clone()))
                    .unwrap_or(&data[range.clone()]);
                let before = before.to_vec();
                if let Some(original) = original {
                    if before[..] != parse_hex(original)?[..] {
                        return Err(Error::OriginalMismatch {
                            package: label.clone(),
                            region,
                            offset: *offset,
                        });
                    }
                }
                if let Some(hash) = original_sha256 {
                    if crate::index::sha256_hex(&before) != hash.to_ascii_lowercase() {
                        return Err(Error::OriginalMismatch {
                            package: label.clone(),
                            region,
                            offset: *offset,
                        });
                    }
                }
                data[range.clone()].copy_from_slice(&new);
                touches.push(Touch::Region {
                    region: region.clone(),
                    extent: Extent::Bytes(range.start as u32..range.end as u32),
                    resizes: false,
                });
                pending.insert(region, data);
            }
        }
    }
    let cart = flush(cart, &mut pending)?;
    Ok((cart.into_rom(), touches))
}

/// Bytes of the game's own on each side of a change that must still be
/// there, at the same place, for the change to be carried.
const CARRY_CONTEXT: usize = 16;

/// Carry onto `replacement` (a file a package replaces whole) the
/// changes the packages below made to it: `below` is the file as they
/// left it, `clean` the game's own. A change (a run of bytes where
/// `below` differs from `clean`) is carried when the replacement holds
/// the game's own bytes there and for [`CARRY_CONTEXT`] bytes on each
/// side, at the same offsets: the replacement left that spot alone, so
/// both packages' changes can stand, as in a three-way merge. Where the
/// replacement changed the spot itself, or moved it (its content shifted
/// by an insertion before it, so the bytes around the change no longer
/// line up), the replacement wins, as priority says. The bytes around a
/// change must say something (four different values at least) for the
/// match to count: a run of padding would line up after any shift.
/// Nothing is carried when a package below resized the file: its
/// offsets no longer name the game's bytes.
pub(crate) fn carry_over(clean: &[u8], below: &[u8], replacement: &mut [u8]) {
    if clean.len() != below.len() || clean == below {
        return;
    }
    // What the replacement held before any change was carried onto it
    // (a carried change is no longer the game's own byte, and may sit in
    // the next one's context).
    let given = replacement.to_vec();
    let mut at = 0;
    while at < clean.len() {
        if clean[at] == below[at] {
            at += 1;
            continue;
        }
        let start = at;
        while at < clean.len() && clean[at] != below[at] {
            at += 1;
        }
        let lo = start.saturating_sub(CARRY_CONTEXT);
        let hi = (at + CARRY_CONTEXT).min(clean.len());
        if hi > given.len() || given[lo..hi] != clean[lo..hi] {
            continue;
        }
        let mut seen = [false; 256];
        for &b in clean[lo..start].iter().chain(&clean[at..hi]) {
            seen[b as usize] = true;
        }
        if seen.iter().filter(|&&s| s).count() < 4 {
            continue;
        }
        replacement[start..at].copy_from_slice(&below[start..at]);
    }
}
