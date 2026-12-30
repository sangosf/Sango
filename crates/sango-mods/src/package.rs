//! `.sangomod` files: one version of one Mod or Patch, as a plain zip.
//!
//! ```text
//! sango.toml             required, the manifest
//! README.md              optional
//! CHANGELOG.md           optional, what this version changed
//! anything else          the files the manifest's changes name
//!                        (`from_package`, `bps`), by their path here
//! ```
//!
//! A package ships no game data of its own unless its author put some
//! in: the built-in recipes read what they need from the player's other
//! imported ROMs, and a package can do the same with `from_rom`.

use crate::apply::Package;
use crate::manifest::{Change, Manifest, FILE_NAME};
use crate::Error;
use std::collections::BTreeMap;
use std::io::{Read, Seek, Write};

pub const EXTENSION: &str = "sangomod";
pub const README: &str = "README.md";
pub const CHANGELOG: &str = "CHANGELOG.md";

/// Ceilings on what one archive entry may inflate to: a package is
/// untrusted input. A whole-image BPS is bounded by the 64 MiB cart it
/// patches.
const MAX_MANIFEST: u64 = 256 * 1024;
const MAX_FILE: u64 = 80 * 1024 * 1024;

fn zip_err(e: zip::result::ZipError) -> Error {
    Error::Invalid(format!("not a readable .{EXTENSION}: {e}"))
}

fn read_capped(entry: impl Read, limit: u64, name: &str) -> Result<Vec<u8>, Error> {
    let mut buf = Vec::new();
    entry.take(limit + 1).read_to_end(&mut buf).map_err(|e| Error::Invalid(e.to_string()))?;
    if buf.len() as u64 > limit {
        return Err(Error::Invalid(format!("{name} is larger than {limit} bytes")));
    }
    Ok(buf)
}

/// The files a manifest says it carries.
fn wanted_files(manifest: &Manifest) -> Vec<&str> {
    manifest
        .changes
        .iter()
        .filter_map(|c| match c {
            Change::ReplaceFile { from_package, patch, .. } => from_package.as_deref().or(patch.as_deref()),
            Change::Bps { patch, .. } => Some(patch.as_str()),
            Change::AddFile { from_package, patch, .. } => from_package.as_deref().or(patch.as_deref()),
            Change::AddOverlay { from_package, .. } => Some(from_package.as_str()),
            Change::Edit { .. } => None,
        })
        .collect()
}

/// Read a package: its manifest, its README, and exactly the files its
/// changes name (anything else in the archive is ignored).
pub fn read(reader: impl Read + Seek) -> Result<(Package, Option<String>), Error> {
    let mut zip = zip::ZipArchive::new(reader).map_err(zip_err)?;
    let raw = {
        let entry = zip.by_name(FILE_NAME).map_err(|_| Error::Invalid(format!("no {FILE_NAME}")))?;
        read_capped(entry, MAX_MANIFEST, FILE_NAME)?
    };
    let manifest = Manifest::parse(&String::from_utf8_lossy(&raw))?;
    let mut files = BTreeMap::new();
    for name in wanted_files(&manifest) {
        let entry = zip
            .by_name(name)
            .map_err(|_| Error::MissingPackageFile {
                package: manifest.label(),
                file: name.to_owned(),
            })?;
        files.insert(name.to_owned(), read_capped(entry, MAX_FILE, name)?);
    }
    let readme = match zip.by_name(README) {
        Ok(entry) => Some(String::from_utf8_lossy(&read_capped(entry, MAX_MANIFEST * 16, README)?).into_owned()),
        Err(_) => None,
    };
    let changelog = match zip.by_name(CHANGELOG) {
        Ok(entry) => Some(String::from_utf8_lossy(&read_capped(entry, MAX_MANIFEST * 16, CHANGELOG)?).into_owned()),
        Err(_) => None,
    };
    let package = Package {
        manifest,
        files,
        readme: readme.clone(),
        changelog,
        file: None,
        hashed: Default::default(),
    };
    Ok((package, readme))
}

/// Write a package. Entries are stored in name order with fixed
/// timestamps, so packing the same inputs twice gives the same bytes
/// (and the same hash in a mod list).
pub fn write(package: &Package, readme: Option<&str>, out: impl Write + Seek) -> Result<(), Error> {
    for name in wanted_files(&package.manifest) {
        if !package.files.contains_key(name) {
            return Err(Error::MissingPackageFile {
                package: package.manifest.label(),
                file: name.to_owned(),
            });
        }
    }
    let mut zip = zip::ZipWriter::new(out);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());
    let mut put = |name: &str, data: &[u8]| -> Result<(), Error> {
        zip.start_file(name, options).map_err(zip_err)?;
        zip.write_all(data).map_err(|e| Error::Invalid(e.to_string()))
    };
    put(FILE_NAME, package.manifest.to_toml()?.as_bytes())?;
    if let Some(readme) = readme {
        put(README, readme.as_bytes())?;
    }
    if let Some(changelog) = package.changelog.as_deref().filter(|c| !c.trim().is_empty()) {
        put(CHANGELOG, changelog.as_bytes())?;
    }
    for (name, data) in &package.files {
        put(name, data)?;
    }
    zip.finish().map_err(zip_err)?;
    Ok(())
}

/// `<name>-<version>.sangomod`.
pub fn file_name(manifest: &Manifest) -> String {
    format!("{}-{}.{EXTENSION}", manifest.name, manifest.version)
}
