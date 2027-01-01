//! The author's tool for Sango Mods and Patches.
//!
//!     sango_mod pack <folder> [out.sangomod]
//!         Pack a folder holding `sango.toml` (and README.md and the
//!         files its changes name) into a package. Without an output
//!         path it lands beside the folder as `<name>-<version>.sangomod`.
//!
//!     sango_mod index <folder>
//!         Write `<folder>/index.json`, the mod list, describing every
//!         `.sangomod` under the folder with its path, size and hash.
//!
//!     sango_mod files <rom.nds>
//!         List every region a change can name (arm9, arm7, overlay/N,
//!         file paths), with its size.
//!
//!     sango_mod extract <rom.nds> <region> <out>
//!         Copy one region out of a ROM, to edit and ship with
//!         `from_package`, or to look at.
//!
//!     sango_mod apply <package.sangomod> <rom.nds> <out.nds> [other.nds ...]
//!         Build a ROM with one package applied, as Sango would, to test
//!         it outside the app. The other ROMs serve `from_rom` changes.
//!
//!     sango_mod diff <folder> <clean.nds> <edited.nds> [<clean.nds> <edited.nds> ...]
//!         Make a package from your ROM edits: compare each clean ROM with
//!         your edited copy, file by file, and write <folder>/sango.toml
//!         and the files it needs. Give one pair per version the package
//!         is for. Run it again after more edits: the title, description,
//!         netplay and other settings you filled in are kept, only the
//!         changes are written again. It then checks the package rebuilds
//!         your edited ROMs, and says what it couldn't carry over.
//!
//!     sango_mod strip <folder> <clean.nds> [<clean.nds> ...]
//!         Take the game's own bytes out of a package folder: every
//!         `replace_file` from a file in the package becomes a BPS
//!         `patch` against the clean ROM's copy, and every edit's
//!         `original` becomes `original_sha256`. Give the clean ROM of
//!         each version the package is for. `sango.toml` is written
//!         again (its comments go) and the old files are left for you to
//!         delete.
//!
//! Point Sango's "Mod list" setting at that folder (or its index.json,
//! or the URL it's served from) and the packages show up in the Mod and
//! Patch pickers.

use std::path::{Path, PathBuf};
use sango_mods::index::{Entry, Index};
use sango_mods::manifest::{Change, Manifest};
use sango_mods::package;

fn pack(folder: &Path, out: Option<PathBuf>) -> Result<PathBuf, String> {
    let raw = std::fs::read_to_string(folder.join(sango_mods::manifest::FILE_NAME))
        .map_err(|e| format!("{}: {e}", folder.join(sango_mods::manifest::FILE_NAME).display()))?;
    let manifest = Manifest::parse(&raw).map_err(|e| e.to_string())?;
    let mut p = sango_mods::Package::new(manifest);
    for change in &p.manifest.changes.clone() {
        let name = match change {
            Change::ReplaceFile {
                from_package: Some(name),
                ..
            }
            | Change::ReplaceFile { patch: Some(name), .. } => name,
            Change::Bps { patch, .. } => patch,
            Change::AddFile {
                from_package: Some(name),
                ..
            }
            | Change::AddFile { patch: Some(name), .. } => name,
            Change::AddOverlay { from_package, .. } => from_package,
            _ => continue,
        };
        let data = std::fs::read(folder.join(name)).map_err(|e| format!("{name}: {e}"))?;
        p.files.insert(name.clone(), data);
    }
    let readme = std::fs::read_to_string(folder.join(package::README)).ok();
    p.changelog = std::fs::read_to_string(folder.join(package::CHANGELOG)).ok();
    let out = out.unwrap_or_else(|| {
        folder
            .parent()
            .unwrap_or(Path::new("."))
            .join(package::file_name(&p.manifest))
    });
    let mut buf = std::io::Cursor::new(Vec::new());
    package::write(&p, readme.as_deref(), &mut buf).map_err(|e| e.to_string())?;
    std::fs::write(&out, buf.into_inner()).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(out)
}

fn find_packages(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            find_packages(&path, out);
        } else if path.extension().is_some_and(|e| e == package::EXTENSION) {
            out.push(path);
        }
    }
}

fn index(folder: &Path) -> Result<Index, String> {
    let mut paths = Vec::new();
    find_packages(folder, &mut paths);
    let mut index = Index::default();
    // What isn't about the files in the folder stays as it was written.
    let list = folder.join(sango_mods::index::FILE_NAME);
    if list.is_file() {
        let raw = std::fs::read_to_string(&list).map_err(|e| format!("{}: {e}", list.display()))?;
        let old = Index::parse(&raw).map_err(|e| format!("{}: {e}", list.display()))?;
        index.sources = old.sources;
        index.redacted = old.redacted;
    }
    for path in paths {
        let raw = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let (p, _) = package::read(std::io::Cursor::new(&raw)).map_err(|e| format!("{}: {e}", path.display()))?;
        let rel = path
            .strip_prefix(folder)
            .unwrap()
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        println!("{} {} ({:?}) <- {rel}", p.manifest.name, p.manifest.version, p.manifest.kind);
        let entry = Entry::describe(&p.manifest, rel, &raw);
        index.insert(p.manifest.name.clone(), p.manifest.version.clone(), entry);
    }
    std::fs::write(&list, index.to_json()).map_err(|e| e.to_string())?;
    Ok(index)
}

fn files(rom: &Path) -> Result<(), String> {
    let cart = sango_mods::Cart::parse(std::fs::read(rom).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    for region in cart.regions() {
        println!("{:>10}  {region}", cart.get(&region).map_or(0, |d| d.len()));
    }
    Ok(())
}

fn extract(rom: &Path, region: &str, out: &Path) -> Result<(), String> {
    let cart = sango_mods::Cart::parse(std::fs::read(rom).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let region: sango_mods::Region = region.parse().map_err(|e: sango_mods::Error| e.to_string())?;
    let data = cart.get(&region).ok_or_else(|| format!("the ROM has no {region}"))?;
    std::fs::write(out, data).map_err(|e| e.to_string())?;
    println!("wrote {} bytes of {region} to {}", data.len(), out.display());
    Ok(())
}

fn strip(folder: &Path, roms: &[String]) -> Result<(), String> {
    use sango_mods::RomTarget;
    let toml_path = folder.join(sango_mods::manifest::FILE_NAME);
    let raw = std::fs::read_to_string(&toml_path).map_err(|e| format!("{}: {e}", toml_path.display()))?;
    let mut manifest = Manifest::parse(&raw).map_err(|e| e.to_string())?;
    let mut carts: Vec<(RomTarget, sango_mods::Cart)> = Vec::new();
    for rom in roms {
        let raw = std::fs::read(rom).map_err(|e| format!("{rom}: {e}"))?;
        let target = target_of(&raw);
        carts.push((target, sango_mods::Cart::parse(raw).map_err(|e| format!("{rom}: {e}"))?));
    }
    let clean = |t: RomTarget| carts.iter().find(|(c, _)| *c == t).map(|(_, cart)| cart);
    let mut changes = Vec::new();
    for change in std::mem::take(&mut manifest.changes) {
        let games: Vec<RomTarget> = change.games().map_or_else(|| manifest.games.clone(), <[_]>::to_vec);
        match change {
            Change::ReplaceFile { file, from_package: Some(path), games: filter, .. } => {
                let region: sango_mods::Region = file.parse().map_err(|e: sango_mods::Error| e.to_string())?;
                let new = std::fs::read(folder.join(&path)).map_err(|e| format!("{path}: {e}"))?;
                // One patch per distinct clean copy.
                let mut groups: Vec<(Vec<u8>, Vec<RomTarget>)> = Vec::new();
                for g in &games {
                    let cart = clean(*g).ok_or_else(|| format!("{file}: give the clean ROM for {g}"))?;
                    let own = cart.get(&region).ok_or_else(|| format!("{g} has no {file}"))?.to_vec();
                    match groups.iter_mut().find(|(o, _)| *o == own) {
                        Some((_, list)) => list.push(*g),
                        None => groups.push((own, vec![*g])),
                    }
                }
                for (i, (own, list)) in groups.iter().enumerate() {
                    let patch = sango_mods::bps_encode::encode(own, &new);
                    let name = if groups.len() == 1 { format!("{path}.bps") } else { format!("{path}.{i}.bps") };
                    let carried = sango_mods::bps_encode::new_bytes(&patch).map_err(|e| e.to_string())?;
                    println!("{file} for {list:?}: {} bytes -> {name} ({} bytes, {carried} new)", new.len(), patch.len());
                    std::fs::write(folder.join(&name), &patch).map_err(|e| format!("{name}: {e}"))?;
                    changes.push(Change::ReplaceFile {
                        file: file.clone(),
                        from_rom: None,
                        from_package: None,
                        patch: Some(name),
                        games: if groups.len() == 1 { filter.clone() } else { Some(list.clone()) },
                    });
                }
            }
            Change::AddFile { file, from_package: Some(path), games: filter, .. } => {
                let new = std::fs::read(folder.join(&path)).map_err(|e| format!("{path}: {e}"))?;
                // What each version's cart gives it, one patch per
                // distinct cart region.
                let mut groups: Vec<(Option<(sango_mods::Region, Vec<u8>)>, Vec<RomTarget>)> = Vec::new();
                for g in &games {
                    let cart = clean(*g).ok_or_else(|| format!("{file}: give the clean ROM for {g}"))?;
                    let started = std::time::Instant::now();
                    let found = sango_mods::own::sources(cart, &[&new]).remove(0);
                    println!("{file} on {g}: searched in {:.0?}, {found:?}", started.elapsed());
                    let own = found.map(|(region, _)| {
                        let data = cart.get(&region).unwrap_or_default().to_vec();
                        (region, data)
                    });
                    match groups.iter_mut().find(|(o, _)| *o == own) {
                        Some((_, list)) => list.push(*g),
                        None => groups.push((own, vec![*g])),
                    }
                }
                let one = groups.len() == 1;
                for (i, (own, list)) in groups.into_iter().enumerate() {
                    let games = if one { filter.clone() } else { Some(list) };
                    let Some((region, own)) = own else {
                        changes.push(Change::AddFile {
                            file: file.clone(),
                            from_package: Some(path.clone()),
                            patch: None,
                            patch_of: None,
                            games,
                        });
                        continue;
                    };
                    let patch = sango_mods::bps_encode::encode(&own, &new);
                    let name = if one { format!("{path}.bps") } else { format!("{path}.{i}.bps") };
                    let carried = sango_mods::bps_encode::new_bytes(&patch).map_err(|e| e.to_string())?;
                    println!("{file}: {} bytes -> {name}, from {region} ({} bytes, {carried} new)", new.len(), patch.len());
                    std::fs::write(folder.join(&name), &patch).map_err(|e| format!("{name}: {e}"))?;
                    changes.push(Change::AddFile {
                        file: file.clone(),
                        from_package: None,
                        patch: Some(name),
                        patch_of: Some(region.to_string()),
                        games,
                    });
                }
            }
            Change::Edit { file, offset, original: Some(original), original_sha256: None, bytes, games: filter } => {
                let original = sango_mods::manifest::parse_hex(&original).map_err(|e| e.to_string())?;
                changes.push(Change::Edit {
                    file,
                    offset,
                    original: None,
                    original_sha256: Some(sango_mods::index::sha256_hex(&original)),
                    bytes,
                    games: filter,
                });
            }
            other => changes.push(other),
        }
    }
    manifest.changes = changes;
    manifest.validate().map_err(|e| e.to_string())?;
    std::fs::write(&toml_path, manifest.to_toml().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    println!("wrote {}", toml_path.display());
    Ok(())
}

fn target_of(rom: &[u8]) -> sango_mods::RomTarget {
    sango_mods::RomTarget::new(rom[0xc..0x10].try_into().unwrap(), rom[0x1e])
}

fn apply(package: &Path, rom: &Path, out: &Path, others: &[String]) -> Result<(), String> {
    let raw = std::fs::read(package).map_err(|e| e.to_string())?;
    let (p, _) = package::read(std::io::Cursor::new(&raw)).map_err(|e| e.to_string())?;
    let clean = std::fs::read(rom).map_err(|e| e.to_string())?;
    let target = target_of(&clean);
    let others: Vec<Vec<u8>> = others.iter().filter_map(|o| std::fs::read(o).ok()).collect();
    let source = |t: sango_mods::RomTarget| others.iter().find(|r| target_of(r) == t).cloned();
    let built = sango_mods::build(clean, target, &[&p], &source).map_err(|e| e.to_string())?;
    std::fs::write(out, &built.rom).map_err(|e| e.to_string())?;
    for (label, touches) in &built.touches {
        println!("{label} on {target}: {} changes", touches.len());
    }
    println!("wrote {}", out.display());
    Ok(())
}

fn diff(folder: &Path, roms: &[String]) -> Result<(), String> {
    if roms.is_empty() || roms.len() % 2 != 0 {
        return Err("diff takes pairs of ROMs: <clean.nds> <edited.nds> for each version".into());
    }
    let mut pairs = Vec::new();
    for pair in roms.chunks(2) {
        let clean = std::fs::read(&pair[0]).map_err(|e| format!("{}: {e}", pair[0]))?;
        let edited = std::fs::read(&pair[1]).map_err(|e| format!("{}: {e}", pair[1]))?;
        if clean.len() < 0x200 || edited.len() < 0x200 {
            return Err("not a DS ROM".into());
        }
        if clean[0xc..0x10] != edited[0xc..0x10] {
            return Err(format!("{} and {} are different games", pair[0], pair[1]));
        }
        // The clean ROM names the version: an edited one may carry a
        // changed header.
        pairs.push(sango_mods::diff::Pair {
            target: target_of(&clean),
            clean,
            edited,
        });
    }
    let folder_name = folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "my_patch".into());
    let mut name: String = folder_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c.to_ascii_lowercase() } else { '_' })
        .collect();
    if !name.starts_with(|c: char| c.is_ascii_alphanumeric()) {
        name = format!("p{name}");
    }
    let (mut package, report) = sango_mods::diff::package(&name, &pairs).map_err(|e| e.to_string())?;

    // Keep what the author already filled in.
    let toml_path = folder.join(sango_mods::manifest::FILE_NAME);
    let kept = std::fs::read_to_string(&toml_path)
        .ok()
        .and_then(|raw| Manifest::parse(&raw).ok());
    if let Some(old) = &kept {
        let m = &mut package.manifest;
        m.kind = old.kind;
        m.name = old.name.clone();
        m.version = old.version.clone();
        m.title = old.title.clone();
        m.description = old.description.clone();
        m.authors = old.authors.clone();
        m.source = old.source.clone();
        m.netplay = old.netplay.clone();
        m.incompatible_with = old.incompatible_with.clone();
        m.only_with = old.only_with.clone();
        m.reveal_version = old.reveal_version;
        m.display = old.display;
        m.editor = old.editor.clone();
        m.startup = old.startup;
    }
    package.manifest.validate().map_err(|e| e.to_string())?;

    // Check before writing anything.
    let wrong = sango_mods::diff::check(&package, &pairs).map_err(|e| e.to_string())?;
    if !wrong.is_empty() {
        return Err(format!("the package wouldn't rebuild these: {}", wrong.join(", ")));
    }

    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let files_dir = folder.join("files");
    if files_dir.is_dir() {
        std::fs::remove_dir_all(&files_dir).map_err(|e| e.to_string())?;
    }
    for (rel, data) in &package.files {
        let path = folder.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&path, data).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let mut toml = String::new();
    if kept.is_none() {
        toml.push_str(
            "# Made by `sango_mod diff`. Fill in title, description, authors and\n\
             # netplay (\"isolated\": both players need it; \"vanilla\": plays the\n\
             # unpatched game; \"group:NAME\"), set kind = \"mod\" for a big change,\n\
             # then run `sango_mod pack` on this folder. Running diff again keeps\n\
             # these settings and writes the changes again.\n\n",
        );
    }
    toml.push_str(&package.manifest.to_toml().map_err(|e| e.to_string())?);
    std::fs::write(&toml_path, toml).map_err(|e| e.to_string())?;
    if !folder.join(package::README).exists() {
        let readme = format!("# {}\n\nWhat this changes, and anything players should know.\n", package.manifest.title);
        std::fs::write(folder.join(package::README), readme).map_err(|e| e.to_string())?;
    }

    // What it found.
    let mut counts: std::collections::BTreeMap<&str, usize> = Default::default();
    for c in &package.manifest.changes {
        *counts
            .entry(match c {
                Change::AddFile { .. } => "file added",
                Change::AddOverlay { .. } => "overlay added",
                Change::ReplaceFile { .. } => "file replaced",
                Change::Edit { .. } => "byte edit",
                Change::Bps { .. } => "bps",
            })
            .or_default() += 1;
    }
    println!("wrote {}", toml_path.display());
    for (what, n) in counts {
        println!("  {n} x {what}");
    }
    println!("  checked: it rebuilds every file of your edited ROM{}", if pairs.len() > 1 { "s" } else { "" });
    for warning in report.not_carried {
        println!("  not carried over: {warning}");
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("pack") if args.len() >= 2 => {
            pack(Path::new(&args[1]), args.get(2).map(PathBuf::from)).map(|out| println!("wrote {}", out.display()))
        }
        Some("index") if args.len() == 2 => index(Path::new(&args[1])).map(|i| {
            println!("wrote {} entries to index.json", i.entries().count());
        }),
        Some("apply") if args.len() >= 4 => apply(Path::new(&args[1]), Path::new(&args[2]), Path::new(&args[3]), &args[4..]),
        Some("files") if args.len() == 2 => files(Path::new(&args[1])),
        Some("diff") if args.len() >= 4 => diff(Path::new(&args[1]), &args[2..]),
        Some("strip") if args.len() >= 3 => strip(Path::new(&args[1]), &args[2..]),
        Some("extract") if args.len() == 4 => extract(Path::new(&args[1]), &args[2], Path::new(&args[3])),
        _ => Err("usage: sango_mod pack <folder> [out.sangomod] | index <folder> | apply <pkg> <rom> <out> [others] | files <rom.nds> | extract <rom.nds> <region> <out> | diff <folder> <clean.nds> <edited.nds> [...] | strip <folder> <clean.nds> [...]".into()),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
