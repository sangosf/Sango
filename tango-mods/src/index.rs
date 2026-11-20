//! The mod list: one small JSON file describing every Mod and Patch a
//! source offers, like Tango's patch `index.json`.
//!
//! ```json
//! {
//!   "format": 1,
//!   "packages": {
//!     "sf3_example": {
//!       "1.0.0": {
//!         "kind": "patch",
//!         "title": "Example",
//!         "description": "What it does.",
//!         "authors": ["Someone"],
//!         "netplay": "isolated",
//!         "games": ["CRBE_00"],
//!         "path": "sf3_example/sf3_example-1.0.0.sangomod",
//!         "size": 1234,
//!         "sha256": "…"
//!       }
//!     }
//!   }
//! }
//! ```
//!
//! `path` is relative to the list itself, so a list works the same as a
//! local file, a folder, or a URL. `size` and `sha256` are what a client
//! checks a package against; a list written by hand for local use may
//! leave them out.

use crate::manifest::{Kind, Manifest, Netplay, RomTarget};
use crate::Error;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FORMAT: u32 = 1;
pub const FILE_NAME: &str = "index.json";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Index {
    pub format: u32,
    /// Package name → version → entry.
    #[serde(default)]
    pub packages: BTreeMap<String, BTreeMap<semver::Version, Entry>>,
}

impl Default for Index {
    fn default() -> Self {
        Index {
            format: FORMAT,
            packages: BTreeMap::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub kind: Kind,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub authors: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default)]
    pub netplay: Netplay,
    pub games: Vec<RomTarget>,
    /// The package, relative to the list.
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Hex SHA-256 of the package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// Hex SHA-256.
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

impl Entry {
    /// What a list says about a package it carries.
    pub fn describe(manifest: &Manifest, path: String, raw: &[u8]) -> Entry {
        Entry {
            kind: manifest.kind,
            title: manifest.title.clone(),
            description: manifest.description.clone(),
            authors: manifest.authors.clone(),
            license: None,
            source: manifest.source.clone(),
            netplay: manifest.netplay.clone(),
            games: manifest.games.clone(),
            path,
            size: Some(raw.len() as u64),
            sha256: Some(sha256_hex(raw)),
        }
    }

    /// Is `raw` the package this entry describes, as far as the entry
    /// says?
    pub fn verify(&self, raw: &[u8]) -> Result<(), Error> {
        if let Some(size) = self.size {
            if raw.len() as u64 != size {
                return Err(Error::Invalid(format!("{}: expected {size} bytes, got {}", self.path, raw.len())));
            }
        }
        if let Some(sha256) = &self.sha256 {
            if !sha256.eq_ignore_ascii_case(&sha256_hex(raw)) {
                return Err(Error::Invalid(format!("{}: hash mismatch", self.path)));
            }
        }
        Ok(())
    }

    /// The package must also be what the list says it is.
    pub fn matches(&self, name: &str, version: &semver::Version, manifest: &Manifest) -> Result<(), Error> {
        if manifest.name != name || &manifest.version != version {
            return Err(Error::Invalid(format!(
                "{}: listed as {name} {version} but contains {}",
                self.path,
                manifest.label()
            )));
        }
        if manifest.kind != self.kind || manifest.netplay != self.netplay {
            return Err(Error::Invalid(format!(
                "{}: the list and the package disagree on what it is",
                self.path
            )));
        }
        Ok(())
    }
}

impl Index {
    pub fn parse(raw: &str) -> Result<Self, Error> {
        let index: Index = serde_json::from_str(raw).map_err(|e| Error::Invalid(format!("mod list: {e}")))?;
        if index.format != FORMAT {
            return Err(Error::Invalid(format!("mod list format {} is not supported", index.format)));
        }
        for name in index.packages.keys() {
            tango_patch::validate_name(name).map_err(|e| Error::Invalid(format!("mod list: {name}: {e}")))?;
        }
        Ok(index)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("an index always serializes")
    }

    pub fn insert(&mut self, name: String, version: semver::Version, entry: Entry) {
        self.packages.entry(name).or_default().insert(version, entry);
    }

    /// Every `(name, version, entry)`.
    pub fn entries(&self) -> impl Iterator<Item = (&String, &semver::Version, &Entry)> {
        self.packages
            .iter()
            .flat_map(|(name, versions)| versions.iter().map(move |(v, e)| (name, v, e)))
    }
}
