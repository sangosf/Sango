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
//! local file, a folder, or a URL. It may also be a full `https://` (or
//! `http://`) address, so a package can live on any site: such an entry
//! must give `size` and `sha256`, which is how the client knows it got
//! the package the list means. Otherwise `size` and `sha256` are what a
//! client checks a package against; a list written by hand for local use
//! may leave them out.
//!
//! A list may also hand a package name to its author: `sources` maps the
//! name to the address of the author's own list, which the author keeps
//! up to date with every version of that one package, hosted wherever
//! they like. Sango's main list is mostly such entries: adding a package
//! goes through us, its versions don't.
//!
//! ```json
//! {
//!   "format": 1,
//!   "sources": {
//!     "sf3_example": "https://example.invalid/sango/sf3_example.json"
//!   }
//! }
//! ```
//!
//! [`Index::merge_source`] takes the author's list in: only that name,
//! and only versions with `size` and `sha256`.
//!
//! `redacted` names versions nobody should pick any more, a broken one
//! say. They stay in the list (and on the site): Sango stops offering
//! them, but an opponent who still uses one, a replay and a live match
//! that were played with one keep working, and nothing is deleted from
//! anyone's PC.
//!
//! ```json
//! "redacted": { "sf3_example": ["1.0.0"] }
//! ```
//!
//! The main list can redact any package's versions, an author's list
//! those of its own package.
//!
//! Fields this Sango doesn't know are ignored, so a list can gain new
//! ones without every older copy of Sango refusing it whole.

use crate::manifest::{Kind, Manifest, Netplay, RomTarget};
use crate::Error;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FORMAT: u32 = 1;
pub const FILE_NAME: &str = "index.json";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Index {
    pub format: u32,
    /// Package name → version → entry.
    #[serde(default)]
    pub packages: BTreeMap<String, BTreeMap<semver::Version, Entry>>,
    /// Package name → the address of its author's own list.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sources: BTreeMap<String, String>,
    /// Package name → versions that can't be picked any more.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub redacted: BTreeMap<String, Vec<semver::Version>>,
}

impl Default for Index {
    fn default() -> Self {
        Index {
            format: FORMAT,
            packages: BTreeMap::new(),
            sources: BTreeMap::new(),
            redacted: BTreeMap::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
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
    /// The package, relative to the list, or a full http(s) address.
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Hex SHA-256 of the package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// A full http(s) address, as opposed to a path relative to the list.
pub fn is_url(path: &str) -> bool {
    let lower = path.get(..8).unwrap_or(path).to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

/// Hex SHA-256.
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

impl Entry {
    /// Is `path` a full address rather than one relative to the list?
    pub fn is_url(&self) -> bool {
        is_url(&self.path)
    }

    /// Where to download the package, for a list fetched from `list_url`.
    pub fn package_url(&self, list_url: &str) -> String {
        if self.is_url() {
            return self.path.clone();
        }
        let base = list_url.rsplit_once('/').map_or(list_url, |(base, _)| base);
        format!("{base}/{}", self.path.trim_start_matches('/'))
    }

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
        for (name, url) in &index.sources {
            tango_patch::validate_name(name).map_err(|e| Error::Invalid(format!("mod list: {name}: {e}")))?;
            if !is_url(url) {
                return Err(Error::Invalid(format!("mod list: {name}: its source must be a full http(s) address")));
            }
        }
        for (name, version, entry) in index.entries() {
            if entry.is_url() && (entry.size.is_none() || entry.sha256.is_none()) {
                return Err(Error::Invalid(format!(
                    "mod list: {name} {version}: a package at a full address needs size and sha256"
                )));
            }
        }
        Ok(index)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("an index always serializes")
    }

    pub fn insert(&mut self, name: String, version: semver::Version, entry: Entry) {
        self.packages.entry(name).or_default().insert(version, entry);
    }

    /// Take in `author`, the list fetched from `list_url` for the package
    /// `name` this list hands to its author: every version of `name` it
    /// has with `size` and `sha256`, at full addresses, except versions
    /// this list gives itself. Returns what was left out and why.
    pub fn merge_source(&mut self, name: &str, list_url: &str, author: &Index) -> Vec<String> {
        let mut skipped = Vec::new();
        for (n, version, entry) in author.entries() {
            if n != name {
                skipped.push(format!("{list_url}: lists {n}, but it may only list {name}"));
                continue;
            }
            if entry.size.is_none() || entry.sha256.is_none() {
                skipped.push(format!("{list_url}: {n} {version} needs size and sha256"));
                continue;
            }
            if self.packages.get(n).is_some_and(|v| v.contains_key(version)) {
                continue;
            }
            let mut entry = entry.clone();
            entry.path = entry.package_url(list_url);
            self.insert(n.clone(), version.clone(), entry);
        }
        for version in author.redacted.get(name).into_iter().flatten() {
            let list = self.redacted.entry(name.to_owned()).or_default();
            if !list.contains(version) {
                list.push(version.clone());
            }
        }
        if !author.sources.is_empty() {
            skipped.push(format!("{list_url}: an author's list can't hand packages on"));
        }
        skipped
    }

    /// Whether nobody should pick this version any more.
    pub fn is_redacted(&self, name: &str, version: &semver::Version) -> bool {
        self.redacted.get(name).is_some_and(|versions| versions.contains(version))
    }

    /// Every `(name, version, entry)`.
    pub fn entries(&self) -> impl Iterator<Item = (&String, &semver::Version, &Entry)> {
        self.packages
            .iter()
            .flat_map(|(name, versions)| versions.iter().map(move |(v, e)| (name, v, e)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, hashed: bool) -> String {
        let check = if hashed { r#","size":1,"sha256":"00""# } else { "" };
        format!(
            r#"{{"format":1,"packages":{{"p":{{"1.0.0":{{"kind":"patch","title":"p","games":["CRBE_00"],"path":"{path}"{check}}}}}}}}}"#
        )
    }

    #[test]
    fn a_package_may_live_at_a_full_address_with_its_size_and_hash() {
        let index = Index::parse(&entry("https://files.example.invalid/p.sangomod", true)).unwrap();
        let (_, _, e) = index.entries().next().unwrap();
        assert!(e.is_url());
        assert_eq!(e.package_url("https://list.example.invalid/mods/index.json"), "https://files.example.invalid/p.sangomod");
        assert!(Index::parse(&entry("HTTP://files.example.invalid/p.sangomod", true)).unwrap().entries().next().unwrap().2.is_url());
        // Without them there's no telling the site's file is the listed one.
        assert!(Index::parse(&entry("https://files.example.invalid/p.sangomod", false)).is_err());
        // A relative path is still relative to the list, hashed or not.
        let index = Index::parse(&entry("/p/p-1.0.0.sangomod", false)).unwrap();
        let (_, _, e) = index.entries().next().unwrap();
        assert!(!e.is_url());
        assert_eq!(e.package_url("https://list.example.invalid/mods/index.json"), "https://list.example.invalid/mods/p/p-1.0.0.sangomod");
    }

    #[test]
    fn fields_from_a_newer_sango_are_ignored() {
        let index = Index::parse(
            r#"{"format":1,"later":["x"],"packages":{"p":{"1.0.0":{"kind":"patch","title":"p","games":["CRBE_00"],"path":"p.sangomod","later":true}}}}"#,
        )
        .unwrap();
        assert_eq!(index.entries().count(), 1);
    }

    #[test]
    fn an_author_redacts_only_its_own_package() {
        let mut main = Index::parse(r#"{"format":1,"redacted":{"q":["2.0.0"]}}"#).unwrap();
        let author = Index::parse(r#"{"format":1,"redacted":{"p":["1.0.0"],"q":["1.0.0"]}}"#).unwrap();
        main.merge_source("p", "https://author.example.invalid/p.json", &author);
        assert!(main.is_redacted("p", &semver::Version::new(1, 0, 0)));
        assert!(main.is_redacted("q", &semver::Version::new(2, 0, 0)));
        assert!(!main.is_redacted("q", &semver::Version::new(1, 0, 0)));
    }

    #[test]
    fn an_author_list_adds_only_its_own_package() {
        let main = Index::parse(r#"{"format":1,"sources":{"p":"https://author.example.invalid/sango/p.json"}}"#).unwrap();
        assert!(Index::parse(r#"{"format":1,"sources":{"p":"p.json"}}"#).is_err(), "a source is a full address");
        assert!(Index::parse(r#"{"format":1,"sources":{"Bad Name":"https://x.invalid/a.json"}}"#).is_err());

        let e = |path: &str, hashed: bool| {
            let check = if hashed { r#","size":1,"sha256":"00""# } else { "" };
            format!(r#"{{"kind":"patch","title":"p","games":["CRBE_00"],"path":"{path}"{check}}}"#)
        };
        let author = Index::parse(&format!(
            r#"{{"format":1,"packages":{{"p":{{"1.0.0":{},"1.1.0":{}}},"q":{{"1.0.0":{}}}}}}}"#,
            e("p-1.0.0.sangomod", true),
            e("p-1.1.0.sangomod", false),
            e("q-1.0.0.sangomod", true),
        ))
        .unwrap();
        let mut merged = main.clone();
        let skipped = merged.merge_source("p", "https://author.example.invalid/sango/p.json", &author);
        assert_eq!(skipped.len(), 2, "{skipped:?}");
        let listed: Vec<_> = merged.entries().map(|(n, v, e)| (n.clone(), v.to_string(), e.path.clone())).collect();
        assert_eq!(
            listed,
            vec![("p".into(), "1.0.0".into(), "https://author.example.invalid/sango/p-1.0.0.sangomod".into())]
        );
        // The merged list is a list like any other.
        Index::parse(&merged.to_json()).unwrap();
    }
}
