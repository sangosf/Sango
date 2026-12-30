//! The single point where games are registered with the app.
//!
//! Every game Tango supports lives in its own `sango-<game>`
//! crate, which groups its variants and their localized strings into one
//! or more [`sango_gamesupport::Family`] values exported as `FAMILIES`.
//! The registration list below pairs these families with their optional
//! editors. It supplies [`FAMILIES`], the [`GAMES`] registry ([`detect`] /
//! [`find_by_family_and_variant`] / [`find_by_rom_info`]), and the
//! game-name localizer ([`family_str`] and the display helpers). Add games
//! here and forward their features through the frontend manifests.
//!
//! Game-name localization is deliberately separate from the app's general
//! `crate::i18n` path: each family owns its own Fluent bundle keyed by
//! *bare* names (`name`, `short`, `variant-<n>`, `match-type-<m>-<s>`,
//! `save-<template>`), so there's no `game-<family>` key prefix to keep in
//! sync — the family supplies the namespace.

use crate::rom::GameRef;
use std::collections::HashMap;
use std::sync::LazyLock;

use fluent_templates::fluent_bundle::concurrent::FluentBundle;
use fluent_templates::fluent_bundle::FluentResource;

pub use sango_gamesupport::{Family, Game, Region};

/// A game's core families and, in editor builds, its UI implementation.
/// Keeping the editor here leaves `Family` independent of Cargo feature
/// unification: a headless game can coexist with an editor consumer.
struct GameSupport {
    families: &'static [&'static Family],
    #[cfg(feature = "ui")]
    editor: &'static dyn sango_gamesupport::SaveEditor,
}

macro_rules! register_games {
    (
        $(
            $feature:literal => $crate_name:ident $(:: $crate_rest:ident)*
        ),*
        $(,)?
    ) => {
        static SUPPORT: &[GameSupport] = &[
            $(
                #[cfg(feature = $feature)]
                GameSupport {
                    families: $crate_name $(:: $crate_rest)* ::FAMILIES,
                    #[cfg(feature = "ui")]
                    editor: &$crate_name $(:: $crate_rest)* ::ui::SAVE_EDITOR,
                },
            )*
        ];
    };
}

// The sole registration list. Order is the series order used by pickers.
register_games! {
    "gamesupport-sf3" => sango_sf3,
}

/// Star Force 3's direct input feed (skipping the game's own two-frame
/// wireless input delay), for every match started from here on. Peers
/// must agree; the game's sim version follows it, so the lobby turns
/// away a peer on the other setting. A no-op without SF3 support.
pub fn set_sf3_direct_input(on: bool) {
    #[cfg(feature = "gamesupport-sf3")]
    sango_sf3::pvp::set_direct_input(on);
    #[cfg(not(feature = "gamesupport-sf3"))]
    let _ = on;
}

/// Star Force 3 matches on sim 14 instead of the default sim 15 (sim 14
/// with CPU slices of up to 1024 system cycles instead of 256), for
/// every match started from here on. Peers
/// must agree; the game's sim version follows it, so the lobby turns
/// away a peer on the other one. A no-op without SF3 support.
pub fn set_sf3_sim14(on: bool) {
    #[cfg(feature = "gamesupport-sf3")]
    sango_sf3::pvp::set_long_slices(!on);
    #[cfg(not(feature = "gamesupport-sf3"))]
    let _ = on;
}

/// A netplay setting both players must have the same way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharedSetting {
    DirectInput,
    Sim14,
}

/// The settings two players of `game` have different when their sim
/// versions (`sims`: the local one, the other's) don't match: each with
/// whether it is the local side that has it off (else the other's).
/// `sim15` is whether each side is on sim 15 (its Sim 14 setting off), which a sim version hides
/// while the direct input is off. Empty when settings don't explain the
/// difference, so one of the two builds is older.
pub fn setting_mismatches(game: GameRef, sims: (u32, u32), sim15: (bool, bool)) -> Vec<(SharedSetting, bool)> {
    #[cfg(feature = "gamesupport-sf3")]
    if is_sf3(game) {
        return sf3_setting_mismatches(sims, sim15);
    }
    let _ = (game, sims, sim15);
    Vec::new()
}

#[cfg(feature = "gamesupport-sf3")]
fn sf3_setting_mismatches((local, remote): (u32, u32), sim15: (bool, bool)) -> Vec<(SharedSetting, bool)> {
    use sango_sf3::pvp::settings_of;
    let mut off = Vec::new();
    // The same sim plays together, and another engine half is another build.
    if local == remote || local >> 16 != remote >> 16 {
        return off;
    }
    let (Some(mine), Some(theirs)) = (settings_of(local as u16), settings_of(remote as u16)) else {
        return off;
    };
    if mine.0 != theirs.0 {
        off.push((SharedSetting::DirectInput, !mine.0));
    }
    // What a sim tells goes before what its player reports.
    let (mine, theirs) = (mine.1.unwrap_or(sim15.0), theirs.1.unwrap_or(sim15.1));
    if mine != theirs {
        // On sim 15 is what having the Sim 14 setting off means.
        off.push((SharedSetting::Sim14, mine));
    }
    off
}

/// Whether `game` is Star Force 3 in any version: the English family
/// (`sf3`) or the Japanese one (`rnr3`).
pub fn is_sf3(game: GameRef) -> bool {
    matches!(game.family.id, "sf3" | "rnr3")
}

/// How many ticks `game`'s own link takes to bring the other player's
/// press onto the screen, for the ping-based Frame Delay suggestion
/// (`sango_session::pvp::suggest_frame_delay`). `None`: not known.
pub fn peer_input_delay(game: GameRef) -> Option<u32> {
    #[cfg(feature = "gamesupport-sf3")]
    if is_sf3(game) {
        return Some(sango_sf3::pvp::PEER_INPUT_DELAY);
    }
    let _ = game;
    None
}

/// The Frame Delay under which a `game` lobby warns, and which the
/// ping-based suggestion never goes under: Star Force 3 with the direct
/// input feed on (below the original hardware's own link delay); 0 for
/// anything else.
pub fn min_recommended_frame_delay(game: GameRef) -> u32 {
    #[cfg(feature = "gamesupport-sf3")]
    if is_sf3(game) && sango_sf3::pvp::direct_input() {
        return sango_sf3::pvp::MIN_RECOMMENDED_FRAME_DELAY;
    }
    let _ = game;
    0
}

/// Star Force 3's "No battle music": this PC leaves the battle music out
/// of what it plays (the consoles still play it). Live. A no-op without
/// SF3 support.
pub fn set_sf3_no_battle_music(on: bool) {
    #[cfg(feature = "gamesupport-sf3")]
    sango_sf3::spectator::set_no_battle_music(on);
    #[cfg(not(feature = "gamesupport-sf3"))]
    let _ = on;
}

/// The Noise form a player's save goes into battle with (0 none, then
/// Libra ... Rogue; the same in every version): the Transformation
/// Archive's on the equipped folder, as `rom` (the ROM the match runs for
/// them, their Mod and Patches in) has it, else Mega Man's own. For the
/// live spectating list's portraits. `None` for another game, or a save
/// that doesn't read.
pub fn spectate_noise_form(family: &str, save: &[u8], rom: &[u8]) -> Option<u32> {
    #[cfg(feature = "gamesupport-sf3")]
    if family == "sf3" || family == "rnr3" {
        let save = sango_sf3::dataview::save::Save::new(save).ok()?;
        let archives = sango_sf3::dataview::rom::archives_from_rom(rom).unwrap_or_default();
        return Some(save.archive_noise(&archives).unwrap_or_else(|| save.profile_noise(0)) as u32);
    }
    let _ = (family, save, rom);
    None
}

/// The battle screen's HP box and Noise Gauge, read from an SF3 cart,
/// for the live spectating list's boxes (RGBA8 pictures: width,
/// height, pixels).
pub struct SpectateHud {
    #[cfg(feature = "gamesupport-sf3")]
    art: sango_sf3::dataview::rom::HudArt,
}

impl std::fmt::Debug for SpectateHud {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SpectateHud")
    }
}

/// A picture as RGBA8: width, height, pixels.
pub type RgbaPicture = (u32, u32, Vec<u8>);

impl SpectateHud {
    /// From an SF3 cart; `None` for any other.
    pub fn from_rom(rom: &[u8]) -> Option<Self> {
        #[cfg(feature = "gamesupport-sf3")]
        {
            return Some(Self { art: sango_sf3::dataview::rom::hud_art(rom)? });
        }
        #[allow(unreachable_code)]
        {
            let _ = rom;
            None
        }
    }

    /// The HP box showing `hp` in `palette` (0 normal, 1 orange: low HP
    /// or HP going down, 2 green: HP going up).
    pub fn hp(&self, hp: u32, palette: u32) -> RgbaPicture {
        #[cfg(feature = "gamesupport-sf3")]
        {
            let p = self.art.hp_box(hp, palette as usize);
            return (p.width(), p.height(), p.into_raw());
        }
        #[allow(unreachable_code)]
        {
            let _ = (hp, palette);
            (0, 0, vec![])
        }
    }

    /// An ended match's final score banner, "a - b".
    pub fn score(&self, a: u32, b: u32) -> RgbaPicture {
        #[cfg(feature = "gamesupport-sf3")]
        {
            let p = sango_sf3::spectator::list_score_banner(&self.art, a, b);
            return (p.width(), p.height(), p.into_raw());
        }
        #[allow(unreachable_code)]
        {
            let _ = (a, b);
            (0, 0, vec![])
        }
    }

    /// The width of [`Self::score`]'s banner (16 high).
    pub fn score_width(a: u32, b: u32) -> u32 {
        #[cfg(feature = "gamesupport-sf3")]
        {
            return sango_sf3::spectator::list_score_banner_width(a, b);
        }
        #[allow(unreachable_code)]
        {
            let _ = (a, b);
            0
        }
    }

    /// What goes under an ended match's player's HP box: 0 "LOST", 1
    /// "WON!", 2 "WON?" (the other player disconnected), 3 "D/C" (this
    /// one did).
    pub fn result(&self, kind: u8) -> RgbaPicture {
        #[cfg(feature = "gamesupport-sf3")]
        {
            let p = sango_sf3::spectator::list_result_banner(&self.art, Self::result_kind(kind));
            return (p.width(), p.height(), p.into_raw());
        }
        #[allow(unreachable_code)]
        {
            let _ = kind;
            (0, 0, vec![])
        }
    }

    #[cfg(feature = "gamesupport-sf3")]
    fn result_kind(kind: u8) -> sango_sf3::spectator::ListResult {
        use sango_sf3::spectator::ListResult as R;
        [R::Lost, R::Won, R::WonMaybe, R::Disconnected][kind.min(3) as usize]
    }

    /// [`Self::result`]'s width (16 high).
    pub fn result_width(kind: u8) -> u32 {
        #[cfg(feature = "gamesupport-sf3")]
        {
            return Self::result_kind(kind).width();
        }
        #[allow(unreachable_code)]
        {
            let _ = kind;
            0
        }
    }

    /// "START!" on the banner's bar, for a live match before its first
    /// turn.
    pub fn start(&self) -> RgbaPicture {
        #[cfg(feature = "gamesupport-sf3")]
        {
            let p = sango_sf3::spectator::list_start_banner(&self.art);
            return (p.width(), p.height(), p.into_raw());
        }
        #[allow(unreachable_code)]
        (0, 0, vec![])
    }

    /// "ERROR" on the banner's bar, for a match the relay ended.
    pub fn error(&self) -> RgbaPicture {
        #[cfg(feature = "gamesupport-sf3")]
        {
            let p = sango_sf3::spectator::list_error_banner(&self.art);
            return (p.width(), p.height(), p.into_raw());
        }
        #[allow(unreachable_code)]
        (0, 0, vec![])
    }

    /// "! D/C !" on the banner's bar, for a match that ended by a
    /// disconnect.
    pub fn disconnect(&self) -> RgbaPicture {
        #[cfg(feature = "gamesupport-sf3")]
        {
            let p = sango_sf3::spectator::list_disconnect_banner(&self.art);
            return (p.width(), p.height(), p.into_raw());
        }
        #[allow(unreachable_code)]
        (0, 0, vec![])
    }

    /// The game's "DRAW!" banner, for an ended match neither player won.
    pub fn draw(&self) -> RgbaPicture {
        #[cfg(feature = "gamesupport-sf3")]
        {
            let p = sango_sf3::spectator::list_draw_banner(&self.art);
            return (p.width(), p.height(), p.into_raw());
        }
        #[allow(unreachable_code)]
        (0, 0, vec![])
    }

    /// The short turn banner, "TURN n" (1-99).
    pub fn turn(&self, turn: u32) -> RgbaPicture {
        #[cfg(feature = "gamesupport-sf3")]
        {
            let p = self.art.turn_banner(turn);
            return (p.width(), p.height(), p.into_raw());
        }
        #[allow(unreachable_code)]
        {
            let _ = turn;
            (0, 0, vec![])
        }
    }

    /// The Noise Gauge in `band` (0 green, 1 orange, 2 red) with `noise`
    /// (tenths of a percent), or with the number hidden: the ranges,
    /// question marks or nothing in its place (`hidden`).
    /// `question`: the question marks' decimal (0 ?, 1 !, 2 ¿).
    pub fn noise(&self, band: u32, noise: Option<u32>, hidden: sango_match::spectator::HiddenNoise, question: u8) -> RgbaPicture {
        #[cfg(feature = "gamesupport-sf3")]
        {
            let p = match noise {
                Some(n) => self.art.noise_gauge(band as usize, Some(n)),
                None => sango_sf3::spectator::list_hidden_noise(&self.art, band as usize, hidden, question as usize),
            };
            return (p.width(), p.height(), p.into_raw());
        }
        #[allow(unreachable_code)]
        {
            let _ = (band, noise, hidden, question);
            (0, 0, vec![])
        }
    }
}

/// Every Noise form's portrait (RGBA8: width, height, pixels; 0 none ...
/// 11 Rogue) from an SF3 cart, for the live spectating list. Slow (the
/// cart's whole art is read): call it off the UI thread, once. `None` for
/// a cart that isn't SF3.
pub fn spectate_noise_portraits(rom: &[u8]) -> Option<Vec<Option<(u32, u32, Vec<u8>)>>> {
    #[cfg(feature = "gamesupport-sf3")]
    {
        let portraits = sango_sf3::dataview::rom::noise_portraits(rom)?;
        return Some(
            portraits
                .into_iter()
                .map(|p| p.map(|p| (p.width(), p.height(), p.into_raw())))
                .collect(),
        );
    }
    #[allow(unreachable_code)]
    {
        let _ = rom;
        None
    }
}

/// Every enabled family, in registration order.
pub static FAMILIES: LazyLock<Vec<&'static Family>> = LazyLock::new(|| {
    SUPPORT
        .iter()
        .flat_map(|support| support.families.iter().copied())
        .collect()
});

/// Editor for a game from this registry. UI support is optional and enables
/// editors for exactly the registered games, including the empty editor
/// for games with no editable save model.
#[cfg(feature = "ui")]
pub fn save_editor(game: GameRef) -> Option<&'static dyn sango_gamesupport::SaveEditor> {
    SUPPORT
        .iter()
        .find(|support| support.families.iter().any(|family| std::ptr::eq(*family, game.family)))
        .map(|support| support.editor)
}

/// The flat game registry, derived from [`FAMILIES`].
pub static GAMES: LazyLock<Vec<GameRef>> = LazyLock::new(|| sango_gamesupport::games_of(&FAMILIES));

/// Identify a ROM dump against the registry. A dump trimmed below its
/// cart size is grown back to the full image in place — see
/// [`sango_gamesupport::detect`].
pub fn detect(rom: &mut Vec<u8>) -> Option<GameRef> {
    sango_gamesupport::detect(&GAMES, rom)
}

/// A dump whose header names a registered game but whose CRC32 isn't the
/// clean dump's (see [`sango_gamesupport::detect_by_header`]).
pub fn detect_by_header(rom: &mut Vec<u8>) -> Option<GameRef> {
    sango_gamesupport::detect_by_header(&GAMES, rom)
}

/// Look a registered game up by `(family, variant)`.
pub fn find_by_family_and_variant(family: &str, variant: u8) -> Option<GameRef> {
    sango_gamesupport::find_by_family_and_variant(&GAMES, family, variant)
}

/// Look a registered game up by ROM code + revision.
pub fn find_by_rom_info(code: &[u8; 4], revision: u8) -> Option<GameRef> {
    sango_gamesupport::find_by_rom_info(&GAMES, code, revision)
}

/// Why a replay side's recorded game can't be resolved for re-simulation.
#[derive(thiserror::Error, Debug)]
pub enum ReplaySideError {
    /// No registration for the recorded family/variant — the game's
    /// crate isn't compiled in, or the recording is from a build that
    /// knew games this one doesn't.
    #[error("unsupported game {family} v{variant}")]
    UnknownGame { family: String, variant: u32 },
    /// The family's simulation version has moved since the recording
    /// (or the recording is from a newer build). Either way the engine
    /// support isn't the one the match ran on.
    #[error("this recording's {family} simulation version ({recorded}) doesn't match this build's ({current})")]
    SimVersionMismatch {
        family: String,
        recorded: u32,
        current: u32,
    },
}

/// Resolve a replay side's recorded game info to its registration, for
/// re-simulating the recording.
///
/// A replay is re-simulated, not decoded, so playing one back on engine
/// support that has changed since it was recorded produces a different
/// match. `sango_match::Backend::sim_version` is the lever for that:
/// bumping it invalidates the games that changed and their existing
/// recordings, and nobody else's, unless the backend keeps the older
/// behavior around for them (`replays_sim_version`). This is the one place the recorded and
/// current versions are compared — every path that re-simulates a
/// replay (playback, stats, export, the library scan's filter) resolves
/// its sides through here.
pub fn find_for_replay_side(gi: &sango_replay::metadata::GameInfo) -> Result<GameRef, ReplaySideError> {
    let unknown = || ReplaySideError::UnknownGame {
        family: gi.rom_family.clone(),
        variant: gi.rom_variant,
    };
    let game = u8::try_from(gi.rom_variant)
        .ok()
        .and_then(|variant| find_by_family_and_variant(&gi.rom_family, variant))
        .ok_or_else(unknown)?;
    if !game.pvp.replays_sim_version(gi.sim_version) {
        return Err(ReplaySideError::SimVersionMismatch {
            family: gi.rom_family.clone(),
            recorded: gi.sim_version,
            current: game.pvp.sim_version(),
        });
    }
    Ok(game)
}

// ---------- game-name localization (dedicated path, separate from i18n) ----------

/// Per-family Fluent bundles, one per `(family id, locale)`, built from
/// each enabled family's `translations`. Keyed by the family id (so a
/// borrowed `&str` family looks up directly) then by language.
static FAMILY_LOCALES: LazyLock<
    HashMap<&'static str, HashMap<unic_langid::LanguageIdentifier, FluentBundle<FluentResource>>>,
> = LazyLock::new(|| {
    let mut map: HashMap<&'static str, HashMap<unic_langid::LanguageIdentifier, FluentBundle<FluentResource>>> =
        HashMap::new();
    for family in FAMILIES.iter() {
        let by_lang = map.entry(family.id).or_default();
        for (lang_str, ftl) in family.translations {
            let Ok(lang) = lang_str.parse::<unic_langid::LanguageIdentifier>() else {
                continue;
            };
            // The fragments are checked in; on a partial parse keep
            // what parsed (a missing key just falls back).
            let res = match FluentResource::try_new(ftl.to_string()) {
                Ok(r) => r,
                Err((r, _errs)) => r,
            };
            let mut bundle = FluentBundle::new_concurrent(vec![lang.clone()]);
            // Plain strings, no placeholders — skip the bidi isolation
            // marks fluent wraps args in by default.
            bundle.set_use_isolating(false);
            let _ = bundle.add_resource(res);
            by_lang.insert(lang, bundle);
        }
    }
    map
});

/// Look the bare `key` up in `family`'s bundle for `lang`, falling back to
/// the en-US fragment. Returns `None` if the family/key isn't defined.
/// This is the dedicated game-string path — game names never go through
/// `crate::i18n::t_opt`.
pub fn family_str(family: &str, lang: &unic_langid::LanguageIdentifier, key: &str) -> Option<String> {
    fn get(bundle: &FluentBundle<FluentResource>, key: &str) -> Option<String> {
        let msg = bundle.get_message(key)?;
        let pattern = msg.value()?;
        let mut errors = vec![];
        let out = bundle.format_pattern(pattern, None, &mut errors);
        if !errors.is_empty() {
            return None;
        }
        Some(out.into_owned())
    }

    let by_lang = FAMILY_LOCALES.get(family)?;
    if let Some(bundle) = by_lang.get(lang) {
        if let Some(s) = get(bundle, key) {
            return Some(s);
        }
    }
    if *lang != crate::lang::FALLBACK_LANG {
        if let Some(bundle) = by_lang.get(&crate::lang::FALLBACK_LANG) {
            if let Some(s) = get(bundle, key) {
                return Some(s);
            }
        }
    }
    None
}

pub fn region_to_language(region: Region) -> unic_langid::LanguageIdentifier {
    match region {
        Region::US => unic_langid::langid!("en-US"),
        Region::JP => unic_langid::langid!("ja-JP"),
    }
}

/// Best-effort full display name (e.g. "Mega Man Star Force 3: Red
/// Joker"). Looks up the family's `variant-<variant>` string;
/// falls back to the family `name`, then to "<family> v<variant>".
pub fn display_name(lang: &unic_langid::LanguageIdentifier, game: GameRef) -> String {
    let (family, variant) = game.family_and_variant();
    family_str(family, lang, &format!("variant-{variant}"))
        .or_else(|| family_str(family, lang, "name"))
        .unwrap_or_else(|| format!("{family} v{variant}"))
}

/// Short tag (e.g. "SF3") via the family's `short` string; falls back to
/// `<family> v<variant>` so unknowns still produce something identifying.
pub fn short_name(lang: &unic_langid::LanguageIdentifier, game: GameRef) -> String {
    let (family, variant) = game.family_and_variant();
    family_str(family, lang, "short").unwrap_or_else(|| format!("{family} v{variant}"))
}

/// Short *variant* tag (e.g. "Red Joker", "Black Ace") via the family's
/// `variant-<variant>-short` string — the bare color/team name without
/// the series title, for disambiguating saves/templates within a family.
/// Falls back to the family short tag for single-variant families.
pub fn variant_short_name(lang: &unic_langid::LanguageIdentifier, game: GameRef) -> String {
    let (family, variant) = game.family_and_variant();
    family_str(family, lang, &format!("variant-{variant}-short")).unwrap_or_else(|| short_name(lang, game))
}

/// Localized match-type label for a (mode, subtype) pair (e.g.
/// "Single" / "Triple"). Falls back to "M.S" for
/// pairs the locale doesn't name.
pub fn match_type_name(
    lang: &unic_langid::LanguageIdentifier,
    family: &str,
    match_type: u8,
    match_subtype: u8,
) -> String {
    family_str(family, lang, &format!("match-type-{match_type}-{match_subtype}"))
        .unwrap_or_else(|| format!("{match_type}.{match_subtype}"))
}

/// All registered games belonging to a family (e.g. "sf3" → US Red Joker +
/// US Black Ace). The family string is region-specific (`rnr3` JP vs `sf3` US
/// are distinct families), so the members differ only by color variant.
/// The other variant of a two-variant family (Red Joker for Black Ace),
/// `None` for a family of one or of more than two.
pub fn other_variant(game: GameRef) -> Option<GameRef> {
    let family = game.family_and_variant().0;
    let mut others = games_in_family(family).filter(|g| *g != game);
    let other = others.next()?;
    others.next().is_none().then_some(other)
}

pub fn games_in_family(family: &str) -> impl Iterator<Item = GameRef> + '_ {
    GAMES
        .iter()
        .copied()
        .filter(move |g| g.family_and_variant().0 == family)
}

/// Best-effort family display name (e.g. "Mega Man Star Force 3") via
/// the family's `name` string; falls back to the raw family string.
pub fn family_display_name(lang: &unic_langid::LanguageIdentifier, family: &str) -> String {
    family_str(family, lang, "name").unwrap_or_else(|| family.to_string())
}

/// The family's display name for a `(family, variant)` pair off the wire
/// or out of a recording, which may name a family this build has no
/// support for: then the raw pair, rather than pretending not to know
/// what the peer said.
pub fn family_display_name_or_raw(
    lang: &unic_langid::LanguageIdentifier,
    family: &str,
    variant: impl std::fmt::Display,
) -> String {
    family_str(family, lang, "name").unwrap_or_else(|| format!("{family} v{variant}"))
}

/// Resolve a (possibly persisted) family string to its `&'static`
/// form, or None if no game uses it. Lets restored config — owned
/// `String`s — drive the `&'static str` family state.
pub fn family_static(family: &str) -> Option<&'static str> {
    GAMES.iter().map(|g| g.family_and_variant().0).find(|f| *f == family)
}

/// Does any game in `family` match the UI language's region? Used to
/// sort the family picker so the user's own-region families lead.
pub fn family_matches_language(lang: &unic_langid::LanguageIdentifier, family: &str) -> bool {
    games_in_family(family).any(|g| region_to_language(g.region()).matches(lang, true, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "gamesupport-sf3")]
    #[test]
    fn sf3_match_types_load_in_every_supported_language() {
        for family in ["sf3", "rnr3"] {
            for lang in crate::lang::SUPPORTED_LANGS {
                let bundle = &FAMILY_LOCALES[family][lang];
                for (mode, subtype) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                    let key = format!("match-type-{mode}-{subtype}");
                    let message = bundle.get_message(&key).unwrap_or_else(|| panic!("{family} {lang}: {key}"));
                    let mut errors = vec![];
                    let output = bundle.format_pattern(message.value().unwrap(), None, &mut errors);
                    assert!(errors.is_empty() && !output.is_empty(), "{family} {lang}: {key} {errors:?}");
                    assert_eq!(output, match_type_name(lang, family, mode, subtype));
                }
            }
        }
    }

    /// Every SF3 version, Japanese ones included, gets the lobby's
    /// Frame Delay warning level and the game's link delay.
    #[cfg(feature = "gamesupport-sf3")]
    #[test]
    fn every_sf3_version_has_the_frame_delay_rules() {
        assert!(!GAMES.is_empty());
        for &game in GAMES.iter() {
            assert!(is_sf3(game), "{}", game.family.id);
            assert_eq!(peer_input_delay(game), Some(sango_sf3::pvp::PEER_INPUT_DELAY));
        }
        for family in ["sf3", "rnr3"] {
            assert!(games_in_family(family).next().is_some(), "{family}");
        }
    }

    #[cfg(feature = "gamesupport-sf3")]
    #[test]
    fn a_sim_mismatch_names_the_setting_that_is_off() {
        use SharedSetting::{DirectInput, Sim14};
        // A player's sim and settings, from what they have on.
        let player = |direct: bool, sim15: bool| {
            let sim = match (direct, sim15) {
                (false, _) => 8,
                (true, false) => 14,
                (true, true) => 15,
            };
            ((6 << 16) | sim, sim15)
        };
        let settings = [(false, false), (false, true), (true, false), (true, true)];
        for mine in settings {
            for theirs in settings {
                let ((local, my_sim15), (remote, their_sim15)) = (player(mine.0, mine.1), player(theirs.0, theirs.1));
                let mut expected = Vec::new();
                // With the direct input off on both sides, the Sim 14 setting changes nothing.
                if mine.0 || theirs.0 {
                    if mine.0 != theirs.0 {
                        expected.push((DirectInput, !mine.0));
                    }
                    if mine.1 != theirs.1 {
                        expected.push((Sim14, mine.1));
                    }
                }
                assert_eq!(
                    sf3_setting_mismatches((local, remote), (my_sim15, their_sim15)),
                    expected,
                    "{mine:?} against {theirs:?}"
                );
            }
        }
        // An older or newer build, by the game's half or the engine's.
        let sim = |n: u32| (6 << 16) | n;
        let none = (false, false);
        assert_eq!(sf3_setting_mismatches((sim(14), sim(12)), none), []);
        assert_eq!(sf3_setting_mismatches((sim(14), sim(16)), none), []);
        assert_eq!(sf3_setting_mismatches((sim(14), (5 << 16) | 15), none), []);
    }

    #[test]
    fn every_game_round_trips_through_its_family_and_rom_identity() {
        let mut families = std::collections::HashSet::new();
        for family in FAMILIES.iter() {
            assert!(families.insert(family.id), "duplicate family {}", family.id);
            for &game in family.games {
                assert!(std::ptr::eq(game.family, *family));
                assert_eq!(find_by_family_and_variant(family.id, game.variant), Some(game));
                assert_eq!(find_by_rom_info(game.rom_code, game.revision), Some(game));
                #[cfg(feature = "ui")]
                assert!(save_editor(game).is_some(), "missing editor for {}", family.id);
            }
        }
        assert_eq!(
            GAMES.len(),
            FAMILIES.iter().map(|family| family.games.len()).sum::<usize>()
        );
    }
}
