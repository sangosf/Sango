//! What a host knows about its own side of a pairing, resolved against
//! its library: the input to the lobby's compatibility verdict.
//!
//! Lives here, below both the library (which resolves it) and the lobby
//! (which judges it), because neither may depend on the other. Never
//! crosses the wire.

/// Resolved local availability for a pairing of two peers' Settings.
/// Contains neither locks nor ROM bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// We hold the ROM the peer picked — the shadow core runs their
    /// side of the match from it.
    pub remote_rom_available: bool,
    /// Both picks resolve to the same compatibility tag.
    pub matching_tags: bool,
    /// Both sides' shared Sango Mod and Patches are the same, and we
    /// have every package the peer uses (we run their console with it).
    pub matching_mods: bool,
    /// A package the opponent uses that isn't here yet, to download.
    pub missing_package: Option<(String, semver::Version)>,
    /// A package either player uses that both have under one name and
    /// version, but that does different things to the ROM.
    pub different_package: Option<DifferentPackage>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DifferentPackage {
    pub name: String,
    pub version: semver::Version,
    /// Whether our file is the one on Sango's mod list (then theirs
    /// isn't). `None`: the list doesn't have this version.
    pub ours_is_listed: Option<bool>,
}
