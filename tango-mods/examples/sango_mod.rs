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
//! Point Sango's "Mod list" setting at that folder (or its index.json,
//! or the URL it's served from) and the packages show up in the Mod and
//! Patch pickers.

use std::path::{Path, PathBuf};
use tango_mods::index::{Entry, Index};
use tango_mods::manifest::{Change, Manifest};
use tango_mods::package;

fn pack(folder: &Path, out: Option<PathBuf>) -> Result<PathBuf, String> {
    let raw = std::fs::read_to_string(folder.join(tango_mods::manifest::FILE_NAME))
        .map_err(|e| format!("{}: {e}", folder.join(tango_mods::manifest::FILE_NAME).display()))?;
    let manifest = Manifest::parse(&raw).map_err(|e| e.to_string())?;
    let mut p = tango_mods::Package::new(manifest);
    for change in &p.manifest.changes.clone() {
        let name = match change {
            Change::ReplaceFile {
                from_package: Some(name),
                ..
            } => name,
            Change::Bps { patch, .. } => patch,
            Change::AddFile { from_package, .. } | Change::AddOverlay { from_package, .. } => from_package,
            _ => continue,
        };
        let data = std::fs::read(folder.join(name)).map_err(|e| format!("{name}: {e}"))?;
        p.files.insert(name.clone(), data);
    }
    let readme = std::fs::read_to_string(folder.join(package::README)).ok();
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
    std::fs::write(folder.join(tango_mods::index::FILE_NAME), index.to_json()).map_err(|e| e.to_string())?;
    Ok(index)
}

fn files(rom: &Path) -> Result<(), String> {
    let cart = tango_mods::Cart::parse(std::fs::read(rom).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    for region in cart.regions() {
        println!("{:>10}  {region}", cart.get(&region).map_or(0, |d| d.len()));
    }
    Ok(())
}

fn extract(rom: &Path, region: &str, out: &Path) -> Result<(), String> {
    let cart = tango_mods::Cart::parse(std::fs::read(rom).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let region: tango_mods::Region = region.parse().map_err(|e: tango_mods::Error| e.to_string())?;
    let data = cart.get(&region).ok_or_else(|| format!("the ROM has no {region}"))?;
    std::fs::write(out, data).map_err(|e| e.to_string())?;
    println!("wrote {} bytes of {region} to {}", data.len(), out.display());
    Ok(())
}

fn target_of(rom: &[u8]) -> tango_mods::RomTarget {
    tango_mods::RomTarget::new(rom[0xc..0x10].try_into().unwrap(), rom[0x1e])
}

fn apply(package: &Path, rom: &Path, out: &Path, others: &[String]) -> Result<(), String> {
    let raw = std::fs::read(package).map_err(|e| e.to_string())?;
    let (p, _) = package::read(std::io::Cursor::new(&raw)).map_err(|e| e.to_string())?;
    let clean = std::fs::read(rom).map_err(|e| e.to_string())?;
    let target = target_of(&clean);
    let others: Vec<Vec<u8>> = others.iter().filter_map(|o| std::fs::read(o).ok()).collect();
    let source = |t: tango_mods::RomTarget| others.iter().find(|r| target_of(r) == t).cloned();
    let built = tango_mods::build(clean, target, &[&p], &source).map_err(|e| e.to_string())?;
    std::fs::write(out, &built.rom).map_err(|e| e.to_string())?;
    for (label, touches) in &built.touches {
        println!("{label} on {target}: {} changes", touches.len());
    }
    println!("wrote {}", out.display());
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
        Some("extract") if args.len() == 4 => extract(Path::new(&args[1]), &args[2], Path::new(&args[3])),
        _ => Err("usage: sango_mod pack <folder> [out.sangomod] | index <folder> | apply <pkg> <rom> <out> [others] | files <rom.nds> | extract <rom.nds> <region> <out>".into()),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
