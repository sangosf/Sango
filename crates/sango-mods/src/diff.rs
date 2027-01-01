//! Turning ROM edits into a package: compare a clean cart with an edited
//! one, file by file, and write down each difference as a change Sango
//! can apply.
//!
//! - a new file or overlay becomes `add_file` / `add_overlay`;
//! - a region whose size changed, or with many bytes changed, becomes a
//!   `replace_file` with a BPS `patch` from the clean copy to the edited
//!   one, so only the new bytes go in the package;
//! - a region with a few bytes changed becomes `edit`s, each checked
//!   against a hash of the clean bytes first.
//!
//! Nothing of the game itself goes in: what a new file copies from the
//! game is found ([`crate::own`]) and comes from the player's own cart
//! too, as the rest does.
//!
//! Several versions can go in one package: a file that comes out the same
//! in every version is stored once and changed in all of them, the rest
//! per version with a `games` filter. What the diff can't carry is
//! refused or reported: a removed file, and changes outside the named
//! regions (the header, the banner).

use crate::apply::Package;
use crate::manifest::{Change, Display, Kind, Manifest, Netplay, RomTarget, FORMAT};
use crate::nds::{Cart, Region};
use crate::Error;
use std::collections::BTreeMap;

/// Changed bytes closer than this go in one edit.
const MERGE_GAP: usize = 8;
/// A region with more changed bytes than this (or more than half of it)
/// is replaced whole instead of edited.
const MAX_EDIT_BYTES: usize = 4096;

/// One version's ROMs.
pub struct Pair {
    pub target: RomTarget,
    pub clean: Vec<u8>,
    pub edited: Vec<u8>,
}

/// What the diff found, beyond the package.
#[derive(Default)]
pub struct Report {
    /// Differences the package can't carry, which the edited ROM has but
    /// the package won't reproduce (header and banner fields).
    pub not_carried: Vec<String>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

/// A path inside the package for `region`'s new contents.
fn package_path(region: &Region, version: Option<RomTarget>) -> String {
    let name = match region {
        Region::Arm9 => "arm9.bin".to_owned(),
        Region::Arm7 => "arm7.bin".to_owned(),
        Region::Overlay(id) => format!("overlay_{id}.bin"),
        Region::File(path) => path.clone(),
    };
    match version {
        Some(t) => format!("files/{t}/{name}"),
        None => format!("files/{name}"),
    }
}

/// What one version puts in a region: the bytes the package carries, an
/// overlay's table entry, and the region they're a patch of.
type Content = (RomTarget, Vec<u8>, Option<[u32; 8]>, Option<Region>);

/// One version's changes, before they're merged across versions.
enum Found {
    /// The new region's contents, or a patch that makes them from the
    /// clean region named last.
    Add(Region, Vec<u8>, Option<[u32; 8]>, Option<Region>),
    Replace(Region, Vec<u8>),
    Edits(Region, Vec<(usize, Vec<u8>, Vec<u8>)>),
}

fn find(pair: &Pair, report: &mut Report) -> Result<Vec<Found>, Error> {
    let before = Cart::parse(pair.clean.clone())?;
    let after = Cart::parse(pair.edited.clone())?;
    let mut found = Vec::new();
    let old: std::collections::BTreeSet<Region> = before.regions().collect();
    let new: std::collections::BTreeSet<Region> = after.regions().collect();
    if let Some(gone) = old.difference(&new).next() {
        return Err(Error::Invalid(format!(
            "{}: the edited ROM has no {gone}; removing files isn't supported",
            pair.target
        )));
    }
    // New regions first: adds go on before anything is edited.
    let added: Vec<&Region> = new.difference(&old).collect();
    let contents: Vec<&[u8]> = added
        .iter()
        .map(|r| after.get(r).filter(|_| matches!(r, Region::File(_))).unwrap_or_default())
        .collect();
    let sources = crate::own::sources(&before, &contents);
    for (region, source) in added.into_iter().zip(sources) {
        let data = after.get(region).unwrap_or_default().to_vec();
        let entry = match region {
            Region::Overlay(id) => Some(
                after
                    .overlay_entry(*id)
                    .ok_or_else(|| Error::BadRom(format!("no table entry for overlay {id}")))?,
            ),
            Region::Arm9 | Region::Arm7 => {
                return Err(Error::Invalid(format!("{}: the clean ROM has no {region}", pair.target)))
            }
            Region::File(_) => None,
        };
        let (data, of) = match source {
            Some((of, _)) => (crate::bps_encode::encode(before.get(&of).unwrap_or_default(), &data), Some(of)),
            None => (data, None),
        };
        found.push(Found::Add(region.clone(), data, entry, of));
    }
    for region in old.intersection(&new) {
        let (a, b) = (before.get(region).unwrap_or_default(), after.get(region).unwrap_or_default());
        if a == b {
            continue;
        }
        if a.len() != b.len() {
            found.push(Found::Replace(region.clone(), crate::bps_encode::encode(a, b)));
            continue;
        }
        let changed: Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i]).collect();
        if changed.len() > MAX_EDIT_BYTES || changed.len() * 2 > a.len() {
            found.push(Found::Replace(region.clone(), crate::bps_encode::encode(a, b)));
            continue;
        }
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for i in changed {
            match runs.last_mut() {
                Some(run) if i - run.1 <= MERGE_GAP => run.1 = i,
                _ => runs.push((i, i)),
            }
        }
        found.push(Found::Edits(
            region.clone(),
            runs.into_iter()
                .map(|(s, e)| (s, a[s..=e].to_vec(), b[s..=e].to_vec()))
                .collect(),
        ));
    }
    // Overlays already there whose table entry changed (load address and
    // the like) can't be carried.
    for id in before.regions().filter_map(|r| match r {
        Region::Overlay(id) => Some(id),
        _ => None,
    }) {
        let (x, y) = (before.overlay_entry(id), after.overlay_entry(id));
        if let (Some(x), Some(y)) = (x, y) {
            // The file id and stored size follow from the layout; the rest
            // is what the game loads the overlay with.
            if x[1] != y[1] || x[3] != y[3] || x[4] != y[4] || x[5] != y[5] {
                report.not_carried.push(format!(
                    "{}: overlay {id}'s table entry changed (load address, bss or init)",
                    pair.target
                ));
            }
        }
    }
    // The header's game fields and the banner.
    if pair.clean.get(..0x20) != pair.edited.get(..0x20) {
        report.not_carried.push(format!("{}: the header's title or game code changed", pair.target));
    }
    if before.banner() != after.banner() {
        report.not_carried.push(format!("{}: the banner (menu icon and title) changed", pair.target));
    }
    Ok(found)
}

/// A package (kind Patch, isolated, named `name`) that turns each pair's
/// clean ROM into its edited one, with a report of what it can't carry.
pub fn package(name: &str, pairs: &[Pair]) -> Result<(Package, Report), Error> {
    let mut report = Report::default();
    let mut per_version: Vec<(RomTarget, Vec<Found>)> = Vec::new();
    for pair in pairs {
        per_version.push((pair.target, find(pair, &mut report)?));
    }
    let games: Vec<RomTarget> = pairs.iter().map(|p| p.target).collect();
    let all = |t: &[RomTarget]| t.len() == games.len();

    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut adds = Vec::new();
    let mut replaces = Vec::new();
    let mut edits = Vec::new();

    // Whole-file contents (adds and replaces), shared where every version
    // has the same bytes.
    let mut contents: BTreeMap<(u8, Region), Vec<Content>> = BTreeMap::new();
    for (t, found) in &per_version {
        for f in found {
            match f {
                Found::Add(r, d, e, of) => {
                    contents.entry((0, r.clone())).or_default().push((*t, d.clone(), *e, of.clone()));
                }
                Found::Replace(r, d) => contents.entry((1, r.clone())).or_default().push((*t, d.clone(), None, None)),
                Found::Edits(r, runs) => {
                    for (offset, original, bytes) in runs {
                        edits.push(Change::Edit {
                            file: r.to_string(),
                            offset: *offset as u32,
                            original: None,
                            original_sha256: Some(crate::index::sha256_hex(original)),
                            bytes: hex(bytes),
                            games: (games.len() > 1).then(|| vec![*t]),
                        });
                    }
                }
            }
        }
    }
    for ((kind, region), versions) in contents {
        let targets: Vec<RomTarget> = versions.iter().map(|v| v.0).collect();
        let same = versions.windows(2).all(|w| w[0].1 == w[1].1 && w[0].2 == w[1].2 && w[0].3 == w[1].3);
        #[allow(clippy::type_complexity)]
        let groups: Vec<(Option<Vec<RomTarget>>, &Vec<u8>, Option<[u32; 8]>, Option<RomTarget>, &Option<Region>)> =
            if same && (all(&targets) || versions.len() == 1) {
                let filter = (!all(&targets)).then(|| targets.clone());
                vec![(filter, &versions[0].1, versions[0].2, None, &versions[0].3)]
            } else {
                versions.iter().map(|v| (Some(vec![v.0]), &v.1, v.2, Some(v.0), &v.3)).collect()
            };
        for (filter, data, entry, version, of) in groups {
            let filter = filter.filter(|_| games.len() > 1);
            let mut path = package_path(&region, version.filter(|_| games.len() > 1));
            if kind == 1 || of.is_some() {
                path.push_str(".bps");
            }
            files.insert(path.clone(), data.clone());
            match (kind, &region) {
                (0, Region::Overlay(id)) => {
                    let e = entry.unwrap_or_default();
                    adds.push(Change::AddOverlay {
                        overlay: *id,
                        from_package: path,
                        ram_address: e[1],
                        bss_size: e[3],
                        static_init_start: e[4],
                        static_init_end: e[5],
                        flags: e[7],
                        games: filter,
                    });
                }
                (0, region) => adds.push(Change::AddFile {
                    file: region.to_string(),
                    from_package: of.is_none().then(|| path.clone()),
                    patch: of.is_some().then(|| path.clone()),
                    patch_of: of.as_ref().map(ToString::to_string),
                    games: filter,
                }),
                _ => replaces.push(Change::ReplaceFile {
                    file: region.to_string(),
                    from_rom: None,
                    from_package: None,
                    patch: Some(path),
                    games: filter,
                }),
            }
        }
    }
    // Files before overlays, both in the order they'd be numbered.
    adds.sort_by_key(|c| matches!(c, Change::AddOverlay { .. }));

    let manifest = Manifest {
        format: FORMAT,
        kind: Kind::Patch,
        name: name.to_owned(),
        version: semver::Version::new(1, 0, 0),
        title: name.to_owned(),
        description: String::new(),
        authors: Vec::new(),
        source: None,
        netplay: Netplay::Isolated,
        games,
        incompatible_with: Vec::new(),
        only_with: Vec::new(),
        reveal_version: false,
        changes: adds.into_iter().chain(replaces).chain(edits).collect(),
        display: Display::default(),
        editor: Default::default(),
        startup: Default::default(),
    };
    manifest.validate()?;
    let mut package = Package::new(manifest);
    package.files = files;
    Ok((package, report))
}

/// Does `package` turn each pair's clean ROM into one whose every region
/// matches the edited ROM? The list of regions that don't, empty when
/// it does.
pub fn check(package: &Package, pairs: &[Pair]) -> Result<Vec<String>, Error> {
    let mut wrong = Vec::new();
    for pair in pairs {
        let built = crate::build(pair.clean.clone(), pair.target, &[package], &|_| None)?;
        let got = Cart::parse(built.rom)?;
        let want = Cart::parse(pair.edited.clone())?;
        for region in want.regions() {
            if got.get(&region) != want.get(&region) {
                wrong.push(format!("{}: {region}", pair.target));
            }
        }
    }
    Ok(wrong)
}
