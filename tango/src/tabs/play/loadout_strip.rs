//! The loadout strip: the family, save, patch, and version pickers
//! over the App-level [`Selection`], and the messages they emit.
//!
//! The selection policy — what each pick does to the rest of the
//! selection, and what's remembered per family and per save — is
//! [`tango_library::loadout::Selection`]'s, shared with the browser
//! host. What's here is only the iced side: option lists, pickers, and
//! the download strip that stands in for them.

use crate::config;
use crate::i18n::t;
use crate::library::Catalog;
use crate::library::mods::{self, Kind, ModKey};
use crate::library::{game, rom};
use crate::ui::style::TEXT_CAPTION;
use crate::ui::widgets;
use iced::widget::{container, row, text};
use iced::{Alignment, Element, Length};
use tango_library::loadout::Selection;
use unic_langid::LanguageIdentifier;

#[derive(Debug, Clone)]
pub enum Message {
    FamilySelected(FamilyOption),
    /// One version of the selected game (Red Joker / Black Ace).
    VersionSelected(rom::GameRef),
    SaveSelected(SaveOption),
    /// A file of a multi-file dump (Star Force 3's DATA01 / DATA02).
    DataFileSelected(DataFileOption),
    /// Real patch name; empty string is the "no patch" sentinel.
    PatchSelected(String),
    PatchVersionSelected(semver::Version),
    /// Start a failed patch download again / stop one in flight. Act on
    /// the fetch, not on the selection.
    RetryPatchDownload(crate::library::patch::VersionKey),
    CancelPatchDownload(crate::library::patch::VersionKey),
    /// The whole new Sango Mod and Patches stack, from the Mod and Mod
    /// version pickers. The App checks it can be built before taking it.
    ModsChanged(Vec<crate::library::mods::ModKey>),
    /// A Sango Patch (or one of its versions) picked in the patch
    /// picker: the new stack, as with `ModsChanged`, and the Tango patch
    /// goes, since the picker holds one patch.
    SangoPatchPicked(Vec<crate::library::mods::ModKey>),
}

/// Side-effects bubble-up, mirroring the tab modules' convention:
/// pure state mutations happen inside [`update`]; anything
/// that needs App-level collaborators comes back as an `Effect`.
#[derive(Debug, Clone, Copy)]
pub enum Effect {
    /// Selection (family / game / save / patch / version) changed.
    /// App should rebuild its `LoadedSave` cache, persist config, and
    /// resend lobby settings if one is live.
    SelectionChanged,
    /// The selected save's file was picked: remember it for the save
    /// and rebuild the `LoadedSave`.
    DataFileSelected(u8),
    /// Start a failed patch download again.
    RetryDownload,
    /// Stop the download the play strip is reporting on.
    CancelDownload,
}

/// Apply a strip message to the selection.
pub fn update(selection: &mut Selection, msg: Message, scanners: &Catalog, config: &config::Config) -> Option<Effect> {
    match msg {
        Message::FamilySelected(f) => selection.pick_family(f.family, scanners, config),
        Message::VersionSelected(game) => selection.pick_game(game, scanners, config),
        Message::SaveSelected(s) => selection.pick_save(s.game, s.path, scanners, config),
        // Empty string is the "no patch" sentinel. Either way a Sango
        // Patch picked before goes: the picker holds one patch.
        Message::PatchSelected(name) => {
            let stack = without_kind(selection.mods(), Kind::Patch);
            selection.set_mods(stack);
            selection.pick_patch((!name.is_empty()).then_some(name), scanners, config)
        }
        Message::PatchVersionSelected(v) => selection.pick_patch_version(v),
        Message::RetryPatchDownload(_) => return Some(Effect::RetryDownload),
        Message::CancelPatchDownload(_) => return Some(Effect::CancelDownload),
        Message::DataFileSelected(f) => return Some(Effect::DataFileSelected(f.file)),
        Message::ModsChanged(stack) => selection.set_mods(stack),
        Message::SangoPatchPicked(stack) => {
            selection.pick_patch(None, scanners, config);
            selection.set_mods(stack);
        }
    }
    Some(Effect::SelectionChanged)
}

/// Single source of truth for the local side's `protocol::Settings`.
/// App calls this when actually sending settings on the wire; the lobby
/// view calls it as the "You" slot fallback during
/// Connecting/Negotiating (before `lobby.local` has been populated by
/// the netplay loop).
pub fn local_settings(
    selection: &Selection,
    config: &config::Config,
    lobby: &crate::netplay::LobbyState,
) -> tango_net_protocol::control::Settings {
    tango_net_protocol::control::Settings {
        nickname: config.nickname.clone().unwrap_or_default(),
        match_type: lobby.match_type,
        game_info: selection.game_info(),
        blind_setup: lobby.blind_setup,
    }
}

// ---------- Family / Save pick_list options ----------

#[derive(Clone)]
pub struct FamilyOption {
    /// Region-specific gamedb family string (e.g. `"bn3"`).
    pub family: &'static str,
    pub display: String,
    /// `false` unless *every* game in this family has a ROM in the scan
    /// results. Drives sweeten's `.disabled()` closure on the picker so
    /// the row renders greyed out and refuses clicks.
    pub available: bool,
}

impl PartialEq for FamilyOption {
    fn eq(&self, o: &Self) -> bool {
        self.family == o.family
    }
}
impl Eq for FamilyOption {}
impl std::hash::Hash for FamilyOption {
    fn hash<H: std::hash::Hasher>(&self, s: &mut H) {
        self.family.hash(s);
    }
}
impl std::fmt::Display for FamilyOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.display)
    }
}
impl std::fmt::Debug for FamilyOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.display)
    }
}

#[derive(Clone, Debug)]
pub struct SaveOption {
    pub path: std::path::PathBuf,
    /// Pre-computed display label: the save's path relative to the
    /// saves dir, forward-slash separated (so nested folders show up
    /// in the picker), behind the short variant tag when the family has
    /// more than one variant to tell apart. Built when the option list
    /// is constructed because `Display::fmt` gets neither the saves root
    /// nor the language as input.
    pub display: String,
    /// The concrete game this save resolves to *within its family*
    /// (White/Blue picked from the save's own contents). Selecting the
    /// save sets `game` to this.
    pub game: rom::GameRef,
    /// `false` when `game`'s ROM isn't owned — the row greys out and
    /// can't be selected.
    pub available: bool,
}

// Identity is the path: a save is the same option regardless of which
// game/availability the family aggregation tagged it with, so picker
// selection-matching and de-dup stay path-based.
impl PartialEq for SaveOption {
    fn eq(&self, o: &Self) -> bool {
        self.path == o.path
    }
}
impl Eq for SaveOption {}
impl std::hash::Hash for SaveOption {
    fn hash<H: std::hash::Hasher>(&self, s: &mut H) {
        self.path.hash(s);
    }
}

impl SaveOption {
    /// `variant` is the save's short variant tag (e.g. "Blue Moon"),
    /// `None` for families with only one variant — nothing to tell apart
    /// there, so the row stays bare.
    pub fn new(
        saves_path: &std::path::Path,
        path: std::path::PathBuf,
        game: rom::GameRef,
        available: bool,
        variant: Option<&str>,
    ) -> Self {
        let name = path
            .strip_prefix(saves_path)
            .ok()
            .map(|rel| {
                rel.components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .or_else(|| path.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| path.display().to_string());
        // Variant first: the list intermingles a family's variants, and a
        // save's file name seldom says which one it belongs to. Same
        // "<variant> – <name>" shape the new-save template picker uses.
        let display = match variant {
            Some(variant) => format!("{variant} \u{2013} {name}"),
            None => name,
        };
        Self {
            path,
            display,
            game,
            available,
        }
    }
}

impl std::fmt::Display for SaveOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.display)
    }
}

// ---------- Option builders ----------

/// Every supported family — not just the ones we have ROMs for, so
/// users can see what tango knows about. sweeten's `.disabled()` greys
/// out families with no game's ROM owned; available
/// families stable-sort to the top (then own-region first) so the live
/// ones lead.
///
/// What survives both of those is the order the library itself lists
/// the games in, because the sort is stable and that is the order they
/// were collected in. It is the series' own order, which is the one a
/// player already knows them by — alphabetical on the family string
/// sorted BN1..BN6 by accident and would have sorted the next family
/// wherever its letters happened to fall.
pub fn family_options(lang: &LanguageIdentifier, scanners: &Catalog) -> Vec<FamilyOption> {
    let roms = scanners.roms.read();
    let mut families: Vec<&'static str> = Vec::new();
    for g in crate::library::game::GAMES.iter() {
        let fam = g.family_and_variant().0;
        if !families.contains(&fam) {
            families.push(fam);
        }
    }
    let mut family_options: Vec<FamilyOption> = families
        .iter()
        .map(|fam| FamilyOption {
            family: fam,
            display: game::family_display_name(lang, fam),
            // One owned version is enough to pick the game (Black Ace
            // alone, say): its saves of the other version stay greyed
            // out, and the lobby says so if an opponent picks a version
            // whose ROM isn't here.
            available: game::games_in_family(fam).any(|g| roms.contains_key(&g)),
        })
        .collect();
    family_options.sort_by(|a, b| {
        (!a.available).cmp(&(!b.available)).then_with(|| {
            let ar = !game::family_matches_language(lang, a.family);
            let br = !game::family_matches_language(lang, b.family);
            ar.cmp(&br)
        })
    });
    family_options
}

/// Every save of the selected version (the concrete game), tagged with
/// that game and whether its ROM is owned (so the row can grey out).
/// De-duped defensively. The list itself isn't trimmed by the active
/// patch — `save_picker` instead greys out (disables) saves the active
/// patch can't run, so the set stays stable while the patch comes and
/// goes.
pub fn save_options(
    loadout: &Selection,
    scanners: &Catalog,
    config: &config::Config,
) -> Vec<SaveOption> {
    let saves_path = config.saves_path();
    let roms = scanners.roms.read();
    let saves = scanners.saves.read();
    let mut save_options: Vec<SaveOption> = Vec::new();
    // Only the picked version's saves: the version picker beside the
    // game says which, so the rows need no version tag.
    if let Some(g) = loadout.game() {
        let available = roms.contains_key(&g);
        let mut seen: std::collections::HashSet<std::path::PathBuf> = std::collections::HashSet::new();
        if let Some(saves_for_game) = saves.get(&g) {
            for s in saves_for_game {
                if seen.insert(s.path.clone()) {
                    save_options.push(SaveOption::new(&saves_path, s.path.clone(), g, available, None));
                }
            }
        }
    }
    // One block per variant, folders first — see `save::picker_order`.
    save_options.sort_by(|a, b| crate::library::save::picker_order(&saves_path, (a.game, &a.path), (b.game, &b.path)));
    save_options
}

/// Patch picker options (with the "no patch" sentinel first) and the
/// currently-selected entry. Filtered to patches that support *any*
/// variant in the selected family — but NOT narrowed to the specific
/// save's variant, so a patch for the family's other variant still
/// shows. Within-family incompatibility is resolved by *deselection*
/// at pick time (selecting a save drops an incompatible patch;
/// selecting a patch drops an incompatible save), never by hiding.
/// With no family selected, the list is empty. Favorites sort first
/// (and get a "★ " label prefix), alphabetical within each group.
pub fn patch_options(
    loadout: &Selection,
    lang: &LanguageIdentifier,
    scanners: &Catalog,
    config: &config::Config,
) -> (Vec<widgets::Choice<String>>, Option<widgets::Choice<String>>) {
    let patches = scanners.patches.read();
    let family_games: Vec<rom::GameRef> = loadout
        .family()
        .map(|f| game::games_in_family(f).collect())
        .unwrap_or_default();
    // Tango's patch repo has nothing for Star Force 3 and isn't offered;
    // only a Tango patch already picked (an old config) still lists, so
    // it can be switched off.
    let names: Vec<String> = tango_library::loadout::patch_names_for(&patches, &family_games, &config.favorite_patches)
        .into_iter()
        .filter(|n| loadout.patch_name() == Some(n.as_str()))
        .collect();
    let no_patch_option = widgets::Choice::new(String::new(), t!(lang, "play-no-patch"));
    let patch_options: Vec<widgets::Choice<String>> = std::iter::once(no_patch_option.clone())
        .chain(names.into_iter().map(|n| {
            // The list offers everything the repo has, so say which ones
            // aren't here yet — picking one downloads it.
            let mut display = String::new();
            if config.favorite_patches.contains(&n) {
                display.push_str("\u{2605} ");
            }
            if !patches.installed.contains_key(&n) {
                display.push_str("\u{2193} ");
            }
            display.push_str(&n);
            widgets::Choice::new(n, display)
        }))
        .collect();
    // Sango's own Patches for the picked version, after Tango's.
    let mut patch_options = patch_options;
    if let Some(game) = loadout.game() {
        for p in mods::available_for(game).into_iter().filter(|p| p.manifest.kind == Kind::Patch) {
            patch_options.push(widgets::Choice::new(
                format!("{SANGO_PREFIX}{}", p.manifest.name),
                p.manifest.title.clone(),
            ));
        }
    }
    let selected_patch = match (sango_pick(loadout, Kind::Patch), loadout.patch_name()) {
        (Some((name, _)), _) => {
            let value = format!("{SANGO_PREFIX}{name}");
            patch_options.iter().find(|o| o.value == value).cloned()
        }
        (None, Some(n)) => patch_options.iter().find(|o| o.value == n).cloned(),
        (None, None) => Some(no_patch_option),
    };
    (patch_options, selected_patch)
}

/// Marks a patch picker value as a Sango Patch rather than a Tango one,
/// so the two name spaces can't collide.
const SANGO_PREFIX: &str = "sango:";

/// The picked Sango package of `kind`. The pickers hold one of each.
fn sango_pick(loadout: &Selection, kind: Kind) -> Option<&ModKey> {
    loadout
        .mods()
        .iter()
        .find(|(name, version)| mods::find(name, version).is_some_and(|p| p.manifest.kind == kind))
}

fn without_kind(stack: &[ModKey], kind: Kind) -> Vec<ModKey> {
    stack
        .iter()
        .filter(|(name, version)| mods::find(name, version).is_none_or(|p| p.manifest.kind != kind))
        .cloned()
        .collect()
}

/// The stack with the package of `kind` swapped for `pick` (or dropped).
fn with_pick(loadout: &Selection, kind: Kind, pick: Option<ModKey>) -> Vec<ModKey> {
    let mut stack = without_kind(loadout.mods(), kind);
    stack.extend(pick);
    stack
}

/// Versions of a Sango package that support the current game, newest
/// first.
fn sango_versions(loadout: &Selection, name: &str) -> Vec<semver::Version> {
    let mut vs: Vec<semver::Version> = mods::all()
        .iter()
        .filter(|p| p.manifest.name == name && loadout.game().is_some_and(|g| mods::supports(p, g)))
        .map(|p| p.manifest.version.clone())
        .collect();
    vs.sort_by(|a, b| b.cmp(a));
    vs
}

/// Mod picker options ("No Mod" first) and the selected entry.
fn mod_options(loadout: &Selection, lang: &LanguageIdentifier) -> (Vec<widgets::Choice<String>>, Option<widgets::Choice<String>>) {
    let none = widgets::Choice::new(String::new(), t!(lang, "play-mods-no-mod"));
    let mut options = vec![none.clone()];
    if let Some(game) = loadout.game() {
        let mut seen = std::collections::HashSet::new();
        for p in mods::available_for(game).into_iter().filter(|p| p.manifest.kind == Kind::Mod) {
            if seen.insert(p.manifest.name.clone()) {
                options.push(widgets::Choice::new(p.manifest.name.clone(), p.manifest.title.clone()));
            }
        }
    }
    let selected = match sango_pick(loadout, Kind::Mod) {
        Some((name, _)) => options.iter().find(|o| &o.value == name).cloned(),
        None => Some(none),
    };
    (options, selected)
}

/// Versions of the selected patch that support the current game, newest
/// first. Empty when no patch is selected. Includes versions that aren't
/// downloaded — the repo keeps every release forever, and an old one is
/// exactly what a replay or an opponent may need — marked with a ↓, same
/// as the patch list.
pub fn version_options(loadout: &Selection, scanners: &Catalog) -> Vec<widgets::Choice<semver::Version>> {
    if let Some((name, _)) = sango_pick(loadout, Kind::Patch) {
        return sango_versions(loadout, name)
            .into_iter()
            .map(|v| widgets::Choice::new(v.clone(), v.to_string()))
            .collect();
    }
    let patches = scanners.patches.read();
    loadout
        .patch_name()
        .map(|name| {
            let game = loadout.game();
            let mut vs: Vec<semver::Version> = patches
                .versions(name)
                .into_keys()
                .filter(|v| {
                    game.map(|g| patches.supported_games(name, v).contains(&g))
                        .unwrap_or(true)
                })
                .collect();
            vs.sort_by(|a, b| b.cmp(a));
            vs.into_iter()
                .map(|v| {
                    let label = if patches.is_installed(name, &v) {
                        v.to_string()
                    } else {
                        format!("\u{2193} {v}")
                    };
                    widgets::Choice::new(v, label)
                })
                .collect()
        })
        .unwrap_or_default()
}

// ---------- Views ----------

/// The selector strip's controls (game, patch, version, save, DATA slot
/// pickers and the buttons beside them): one pixel more top and bottom
/// padding than elsewhere, so a save's DS banner (32 screen pixels)
/// sits inside the save picker with room to spare at 125% UI scale.
pub const STRIP_PADDING: [f32; 2] = [crate::ui::style::STANDARD_PADDING[0] + 1.0, crate::ui::style::STANDARD_PADDING[1]];
/// The height a strip picker lays out to (see [`crate::ui::style::PICKER_HEIGHT`]).
pub const STRIP_PICKER_HEIGHT: f32 = crate::ui::style::TEXT_BODY * 1.3 + STRIP_PADDING[0] * 2.0;


/// The full game row for the Play tab's selector strip: family
/// picker, patch + version pickers. The patch controls are always
/// visible. No rescan button — scans re-run on their own (tab
/// entry, session close).
pub fn game_row<'a>(
    loadout: &'a Selection,
    lang: &'a LanguageIdentifier,
    scanners: &'a Catalog,
    config: &'a config::Config,
    downloads: &'a crate::library::patch::Downloads,
) -> Element<'a, Message> {
    // Gaps are explicit children rather than row spacing, because a
    // fetch replaces the patch AND version pickers with one unbroken
    // download strip -- and a uniform spacing would leave a seam down
    // the middle of it. Laid out this way the fixed 8 + 8 + version
    // width comes off the row identically in both states, so the game
    // picker never moves.
    let gap = || iced::widget::space::horizontal().width(Length::Fixed(8.0));
    let download = patch_download(loadout, lang, downloads);
    let downloading = download.is_some();
    // The game the download belongs to can't be changed out from under
    // it, so its picker goes inert for the duration -- same footprint,
    // same name on it, just not something you can open. Cancelling the
    // fetch hands it back.
    let game: Element<'a, Message> = match (&download, family_label(loadout, lang, scanners)) {
        (Some(_), Some(label)) => widgets::disabled_pick_list(label).width(Length::FillPortion(3)).into(),
        _ => family_picker(loadout, lang, scanners)
            .width(Length::FillPortion(3))
            .into(),
    };
    // The old patch slot, halved: the Mod and its version, then the
    // patch and its version. A patch download stands in for the patch
    // half only.
    let mut rest: Vec<Element<'a, Message>> = vec![
        mod_picker(loadout, lang).width(Length::FillPortion(1)).into(),
        gap().into(),
        mod_version_picker(loadout, lang),
        gap().into(),
    ];
    match download {
        Some((bar, controls)) => rest.extend([bar, controls]),
        None => rest.extend([
            patch_picker(loadout, lang, scanners, config)
                .width(Length::FillPortion(1))
                .into(),
            gap().into(),
            version_picker(loadout, lang, scanners),
        ]),
    }

    // The version beside the game it belongs to, inert with the game
    // picker while a download runs. The two share the game picker's old
    // slot, so the patch pickers keep their width.
    let mut game_slot = row![game].spacing(0).align_y(Alignment::Center);
    if let Some(version) = game_version_picker(loadout, lang, scanners, downloading) {
        game_slot = game_slot.push(gap()).push(version);
    }
    let mut strip = row![game_slot.width(Length::FillPortion(3)), gap()]
        .spacing(0)
        .align_y(Alignment::Center);
    for element in rest {
        strip = strip.push(element);
    }
    strip.into()
}

/// Width of the version slot. Shared by the picker and the download
/// strip that replaces it, so a swap can't change the row's shape.
const VERSION_PICKER_WIDTH: f32 = 100.0;

/// The download strip that replaces the patch and version pickers
/// while a fetch is in flight or has failed: one continuous run of
/// bar, percent and a ✕ to call it off, returned as the two adjacent
/// pieces the row needs to keep its widths (they abut, so it reads as
/// one). `None` whenever there's nothing to report, which is the
/// normal case.
///
/// The pieces carry exactly the width and height the pickers they
/// stand in for lay out to, so nothing around them moves.
fn patch_download<'a>(
    loadout: &'a Selection,
    lang: &'a LanguageIdentifier,
    downloads: &'a crate::library::patch::Downloads,
) -> Option<(Element<'a, Message>, Element<'a, Message>)> {
    let key = (loadout.patch_name()?.to_owned(), loadout.patch_version()?.clone());
    let piece = |content: Element<'a, Message>, width| {
        Element::from(
            container(content)
                .width(width)
                .height(Length::Fixed(STRIP_PICKER_HEIGHT))
                .align_y(Alignment::Center),
        )
    };
    // The trailing piece swallows the gap the pickers had between them,
    // so the strip has no seam.
    let trailing = Length::Fixed(VERSION_PICKER_WIDTH + 8.0);

    match downloads.get(&key) {
        Some(download) if download.is_running() => {
            let caption = match download.percent() {
                Some(percent) => t!(lang, "play-patch-downloading-progress", percent = percent as i64),
                None => t!(lang, "play-patch-downloading"),
            };
            Some((
                piece(
                    iced::widget::progress_bar(0.0..=1.0, download.fraction().unwrap_or(0.0))
                        .girth(Length::Fixed(4.0))
                        .length(Length::Fill)
                        .style(widgets::slim_progress_bar)
                        .into(),
                    Length::FillPortion(1),
                ),
                piece(
                    // Percent and ✕ sit as one group at the row's right
                    // edge, which puts the slack in a single place
                    // instead of splitting it either side of the
                    // readout. Right-aligning also pins the number's
                    // right edge, so 9% → 100% grows leftwards into
                    // that slack and moves nothing.
                    row![
                        iced::widget::space::horizontal(),
                        text(caption).size(TEXT_CAPTION).style(widgets::muted_text_style),
                        // Calling it off puts both pickers straight back.
                        widgets::icon_button(
                            lucide_icons::Icon::X,
                            t!(lang, "patches-cancel"),
                            Message::CancelPatchDownload(key),
                            [1.0, 1.0],
                        ),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .into(),
                    trailing,
                ),
            ))
        }
        Some(crate::library::patch::Download::Failed) => Some((
            piece(
                text(t!(lang, "play-patch-download-failed"))
                    .size(TEXT_CAPTION)
                    .style(widgets::danger_text_style)
                    .into(),
                Length::FillPortion(1),
            ),
            piece(
                row![
                    iced::widget::space::horizontal(),
                    widgets::icon_button(
                        lucide_icons::Icon::RefreshCw,
                        t!(lang, "patches-retry"),
                        Message::RetryPatchDownload(key),
                        [1.0, 1.0],
                    ),
                ]
                .align_y(Alignment::Center)
                .into(),
                trailing,
            ),
        )),
        _ => None,
    }
}

/// What the family picker currently reads, for the inert stand-in that
/// replaces it while a download runs. `None` with nothing selected —
/// then the picker itself (with its placeholder) is the better thing
/// to show anyway.
fn family_label(loadout: &Selection, lang: &LanguageIdentifier, scanners: &Catalog) -> Option<String> {
    let family = loadout.family()?;
    Some(
        family_options(lang, scanners)
            .into_iter()
            .find(|opt| opt.family == family)?
            .to_string(),
    )
}

fn family_picker<'a>(
    loadout: &'a Selection,
    lang: &'a LanguageIdentifier,
    scanners: &'a Catalog,
) -> sweeten::widget::PickList<'a, FamilyOption, Vec<FamilyOption>, FamilyOption, Message> {
    let options = family_options(lang, scanners);
    let selected = loadout
        .family()
        .and_then(|fam| options.iter().find(|opt| opt.family == fam).cloned());
    widgets::picker(options, selected, Message::FamilySelected)
        .padding(STRIP_PADDING)
        .disabled(|opts: &[FamilyOption]| opts.iter().map(|o| !o.available).collect())
        .placeholder(t!(lang, "play-no-game"))
}

/// The version picker beside the game picker (Red Joker / Black Ace),
/// each version with its DS banner, in the game's own order. A version
/// whose ROM isn't here is greyed out. `None` for a game of one version,
/// and with no game picked.
fn game_version_picker<'a>(
    loadout: &'a Selection,
    lang: &'a LanguageIdentifier,
    scanners: &'a Catalog,
    inert: bool,
) -> Option<Element<'a, Message>> {
    let family = loadout.family()?;
    let games: Vec<rom::GameRef> = game::games_in_family(family).collect();
    if games.len() < 2 {
        return None;
    }
    let owned: Vec<bool> = {
        let roms = scanners.roms.read();
        games.iter().map(|g| roms.contains_key(g)).collect()
    };
    let size = banner_size();
    let icon = |game| size.and_then(|_| banner(game, scanners));
    let selected = loadout
        .game()
        .filter(|g| games.contains(g))
        .map(|g| (icon(g), game::variant_short_name(lang, g)));
    let lines = games
        .iter()
        .zip(owned)
        .map(|(&g, owned)| widgets::IconLine {
            icon: icon(g),
            label: game::variant_short_name(lang, g),
            on_select: (owned && !inert).then_some(Message::VersionSelected(g)),
        })
        .collect();
    Some(
        container(widgets::icon_pick_list(
            lines,
            selected,
            t!(lang, "play-no-version"),
            iced::Size::new(size.unwrap_or(0.0), size.unwrap_or(0.0)),
            STRIP_PADDING,
        ))
        .width(Length::FillPortion(2))
        .into(),
    )
}

/// The save picker on its own — the Play tab embeds it in its
/// save-action row (next to the rename / delete / new buttons), which
/// is that tab's own furniture.
pub fn save_picker<'a>(
    loadout: &'a Selection,
    lang: &'a LanguageIdentifier,
    scanners: &'a Catalog,
    config: &'a config::Config,
) -> Element<'a, Message> {
    let options = save_options(loadout, scanners, config);
    // Grey out saves the active patch can't run (alongside saves whose
    // ROM isn't owned) so an incompatible save can't be picked under a
    // patch — switch/clear the patch first. `None` (no patch) disables
    // nothing on this axis.
    let patch_supported = loadout.patch_supported_games(scanners);
    // Each save leads with what the game draws for it (Star Force 3: the
    // card with the most copies in its equipped folder), in the file it
    // plays.
    let (size, factor) = save_icon_size();
    let icon = |o: &SaveOption| {
        let id = {
            let saves = scanners.saves.read();
            let save = &saves.get(&o.game)?.iter().find(|s| s.path == o.path)?.save;
            save.picker_icon_id(picked_file(config, &o.path, save.as_ref()))?
        };
        save_icon(id, factor)
    };
    let selected = loadout
        .save()
        .and_then(|p| options.iter().find(|s| s.path == p))
        .map(|s| (icon(s), s.display.clone()));
    let lines = options
        .into_iter()
        .map(|o| {
            let pickable = o.available && patch_supported.as_ref().is_none_or(|s| s.contains(&o.game));
            widgets::IconLine {
                icon: icon(&o),
                label: o.display.clone(),
                on_select: pickable.then(|| Message::SaveSelected(o)),
            }
        })
        .collect();
    widgets::icon_pick_list(lines, selected, t!(lang, "play-no-save"), size, STRIP_PADDING)
}

/// The picture save `path` (of `game`) leads with for its file `file`,
/// as the save picker draws it, for the other pickers of saves (Copy
/// DATA0n to…). None for a file with none, or that doesn't read.
pub(super) fn save_file_icon(
    scanners: &Catalog,
    game: rom::GameRef,
    path: &std::path::Path,
    file: usize,
) -> Option<iced::widget::image::Handle> {
    let (_, factor) = save_icon_size();
    let id = {
        let saves = scanners.saves.read();
        let save = &saves.get(&game)?.iter().find(|s| s.path == path)?.save;
        save.picker_icon_id(file)?
    };
    save_icon(id, factor)
}

/// The size [`save_file_icon`]'s pictures are drawn at.
pub(super) fn save_file_icon_size() -> iced::Size {
    save_icon_size().0
}

/// The file of `save` that is shown and played: the one picked for it,
/// or the save's own first readable one.
fn picked_file(config: &config::Config, path: &std::path::Path, save: &dyn tango_gamesupport::SaveData) -> usize {
    config
        .data_relative_string(path)
        .and_then(|rel| config.save_file_per_save.get(&rel).copied())
        .map(|f| f as usize)
        .filter(|&f| f < save.files().len())
        .unwrap_or_else(|| save.selected_file())
}

/// The pictures save rows lead with: Star Force 3's Battle Card art.
const SAVE_ICON: (u32, u32) = (72, 54);

/// How much of [`SAVE_ICON`] a save row keeps at the current display
/// scale, and the whole multiple it is drawn at: the same steps as every
/// list card (`tango_ui::widgets::card_art_level`).
fn save_icon_level() -> (f32, u32) {
    let (level, multiple) = tango_ui::widgets::card_art_level();
    (tango_ui::widgets::CARD_ART_FACTORS[level], multiple as u32)
}

/// The scaled-down picture's size in screen pixels at `factor`.
fn save_icon_pixels(factor: f32) -> (u32, u32) {
    let (w, h) = SAVE_ICON;
    (((w as f32 * factor).round() as u32).max(1), ((h as f32 * factor).round() as u32).max(1))
}

/// A save row's picture's size in logical pixels, and the factor its art
/// is scaled down by ([`save_icon_level`]).
fn save_icon_size() -> (iced::Size, u32) {
    let scale = widgets::pixel_scale();
    let (factor, multiple) = save_icon_level();
    let (w, h) = save_icon_pixels(factor);
    let size = iced::Size::new((w * multiple) as f32 / scale, (h * multiple) as f32 / scale);
    (size, (factor * 1000.0).round() as u32)
}

/// Picture `id` (see `tango_library::rom::save_picker_icon`) scaled down
/// (Lanczos) by `factor` thousandths, never enlarged; the field draws it
/// at the whole multiple [`save_icon_size`] gives, pixel for pixel. Made
/// once per picture and size and kept (iced uploads an image once per
/// handle).
fn save_icon(id: u32, factor: u32) -> Option<iced::widget::image::Handle> {
    static HANDLES: std::sync::LazyLock<
        std::sync::Mutex<std::collections::HashMap<(u32, u32), iced::widget::image::Handle>>,
    > = std::sync::LazyLock::new(Default::default);
    let mut handles = HANDLES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(handle) = handles.get(&(id, factor)) {
        return Some(handle.clone());
    }
    let (w, h, pixels) = tango_library::rom::save_picker_icon(id)?;
    let mut picture = image::RgbaImage::from_raw(w, h, pixels)?;
    let (pw, ph) = save_icon_pixels(factor as f32 / 1000.0);
    if (pw, ph) != picture.dimensions() {
        picture = image::imageops::resize(&picture, pw, ph, image::imageops::FilterType::Lanczos3);
    }
    let handle = iced::widget::image::Handle::from_rgba(pw, ph, picture.into_raw());
    // A miss isn't kept: the ROM scan that brings the pictures may not
    // have landed yet.
    handles.insert((id, factor), handle.clone());
    Some(handle)
}

/// A game's DS cartridge banner icon, from its scanned ROM; `None` for a
/// cart with none (every GBA game) or a ROM that isn't owned. Made once
/// per game and kept (iced uploads an image once per handle).
fn banner(game: rom::GameRef, scanners: &Catalog) -> Option<iced::widget::image::Handle> {
    static HANDLES: std::sync::LazyLock<
        std::sync::Mutex<std::collections::HashMap<rom::GameRef, iced::widget::image::Handle>>,
    > = std::sync::LazyLock::new(Default::default);
    let mut handles = HANDLES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(handle) = handles.get(&game) {
        return Some(handle.clone());
    }
    let icon = tango_library::rom::banner_icon(scanners.roms.read().get(&game)?)?;
    let (w, h) = icon.dimensions();
    let handle = iced::widget::image::Handle::from_rgba(w, h, icon.into_raw());
    handles.insert(game, handle.clone());
    Some(handle)
}

/// The banner icon's size in logical pixels: a whole number of screen
/// pixels per icon pixel, the most that fit the save picker with 2
/// screen pixels clear above and below. `None` when even one screen
/// pixel per icon pixel doesn't (100% UI scale: 32 + 4 px against a
/// ~31 px field); the pickers then show no banners and keep no room for
/// them.
fn banner_size() -> Option<f32> {
    let scale = widgets::pixel_scale();
    let times = ((STRIP_PICKER_HEIGHT * scale - 4.0) / 32.0).floor();
    (times >= 1.0).then(|| 32.0 * times / scale)
}

/// One file of a multi-file dump, as the file picker offers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataFileOption {
    pub file: u8,
    /// A Japanese cart, which names its files in full-width text.
    pub japanese: bool,
}

impl std::fmt::Display for DataFileOption {
    /// The game's own name for it: DATA01, DATA02 (データ０１, データ０２
    /// on a Japanese cart).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.japanese {
            let n = self.file + 1;
            let digit = |d: u8| char::from_u32(0xff10 + d as u32).unwrap_or('?');
            write!(f, "データ{}{}", digit(n / 10), digit(n % 10))
        } else {
            write!(f, "DATA{:02}", self.file + 1)
        }
    }
}

/// The selected save's files as on disk, for a dump holding more than
/// one (Star Force 3's DATA01 / DATA02). `None` for every other save.
pub struct DataFiles {
    /// Whether each file reads; one that doesn't is empty.
    pub files: Vec<bool>,
    /// A Japanese cart, which names its files in full-width text.
    pub japanese: bool,
    /// The file shown and played: the one picked for this save, or the
    /// first that reads when none is.
    pub picked: u8,
}

impl DataFiles {
    pub fn option(&self, file: u8) -> DataFileOption {
        DataFileOption {
            file,
            japanese: self.japanese,
        }
    }

    /// Whether the picked file has anything in it.
    pub fn picked_reads(&self) -> bool {
        self.files.get(self.picked as usize).copied().unwrap_or(false)
    }
}

pub fn data_files(loadout: &Selection, scanners: &Catalog, config: &config::Config) -> Option<DataFiles> {
    let (game, path) = (loadout.game()?, loadout.save()?);
    let (files, first) = {
        let saves = scanners.saves.read();
        let save = &saves.get(&game)?.iter().find(|s| s.path == path)?.save;
        (save.files(), save.selected_file() as u8)
    };
    if files.len() < 2 {
        return None;
    }
    let picked = config
        .data_relative_string(path)
        .and_then(|rel| config.save_file_per_save.get(&rel).copied())
        .filter(|&f| (f as usize) < files.len())
        .unwrap_or(first);
    Some(DataFiles {
        files,
        japanese: game.region() == tango_gamesupport::Region::JP,
        picked,
    })
}

/// Which file of the selected save is shown and played, for a dump
/// holding more than one (Star Force 3's DATA01 / DATA02). `None` for
/// every other save. An empty file can be picked too: the Play tab then
/// says it's empty.
pub fn data_file_picker<'a>(
    loadout: &Selection,
    scanners: &Catalog,
    config: &config::Config,
) -> Option<Element<'a, Message>> {
    let files = data_files(loadout, scanners, config)?;
    let options: Vec<DataFileOption> = (0..files.files.len() as u8).map(|f| files.option(f)).collect();
    Some(
        widgets::picker(options, Some(files.option(files.picked)), Message::DataFileSelected)
            .padding(STRIP_PADDING)
            .into(),
    )
}

fn patch_picker<'a>(
    loadout: &'a Selection,
    lang: &'a LanguageIdentifier,
    scanners: &'a Catalog,
    config: &'a config::Config,
) -> sweeten::widget::PickList<
    'a,
    widgets::Choice<String>,
    Vec<widgets::Choice<String>>,
    widgets::Choice<String>,
    Message,
> {
    let (options, selected) = patch_options(loadout, lang, scanners, config);
    widgets::picker(options, selected, move |c: widgets::Choice<String>| {
        match c.value.strip_prefix(SANGO_PREFIX) {
            // A Sango Patch, at its newest version for this game.
            Some(name) => {
                let pick = sango_versions(loadout, name).into_iter().next().map(|v| (name.to_owned(), v));
                Message::SangoPatchPicked(with_pick(loadout, Kind::Patch, pick))
            }
            None => Message::PatchSelected(c.value),
        }
    })
    .padding(STRIP_PADDING)
}

fn mod_picker<'a>(
    loadout: &'a Selection,
    lang: &'a LanguageIdentifier,
) -> sweeten::widget::PickList<
    'a,
    widgets::Choice<String>,
    Vec<widgets::Choice<String>>,
    widgets::Choice<String>,
    Message,
> {
    let (options, selected) = mod_options(loadout, lang);
    widgets::picker(options, selected, move |c: widgets::Choice<String>| {
        let pick = (!c.value.is_empty())
            .then(|| sango_versions(loadout, &c.value).into_iter().next().map(|v| (c.value.clone(), v)))
            .flatten();
        Message::ModsChanged(with_pick(loadout, Kind::Mod, pick))
    })
    .padding(STRIP_PADDING)
}

/// The picked Mod's versions, or the locked placeholder with no Mod.
fn mod_version_picker<'a>(loadout: &'a Selection, lang: &'a LanguageIdentifier) -> Element<'a, Message> {
    let Some((name, version)) = sango_pick(loadout, Kind::Mod) else {
        return widgets::disabled_pick_list(t!(lang, "play-version-placeholder"))
            .padding(STRIP_PADDING)
            .width(Length::Fixed(VERSION_PICKER_WIDTH))
            .into();
    };
    let options: Vec<widgets::Choice<semver::Version>> = sango_versions(loadout, name)
        .into_iter()
        .map(|v| widgets::Choice::new(v.clone(), v.to_string()))
        .collect();
    let selected = options.iter().find(|o| &o.value == version).cloned();
    let name = name.clone();
    widgets::picker(options, selected, move |c: widgets::Choice<semver::Version>| {
        Message::ModsChanged(with_pick(loadout, Kind::Mod, Some((name.clone(), c.value))))
    })
    .placeholder(t!(lang, "play-version-placeholder"))
    .padding(STRIP_PADDING)
    .width(Length::Fixed(VERSION_PICKER_WIDTH))
    .into()
}

/// No patch selected (or none with matching versions) → render the
/// shared disabled-dropdown placeholder so the version slot reads as
/// locked-off instead of an empty picker users can still click.
fn version_picker<'a>(
    loadout: &'a Selection,
    lang: &'a LanguageIdentifier,
    scanners: &'a Catalog,
) -> Element<'a, Message> {
    let options = version_options(loadout, scanners);
    if options.is_empty() {
        return widgets::disabled_pick_list(t!(lang, "play-version-placeholder"))
            .padding(STRIP_PADDING)
            .width(Length::Fixed(VERSION_PICKER_WIDTH))
            .into();
    }

    // Plain: the patch slot beside it reports any fetch.
    let sango = sango_pick(loadout, Kind::Patch).cloned();
    let selected = match &sango {
        Some((_, version)) => options.iter().find(|o| &o.value == version).cloned(),
        None => loadout
            .patch_version()
            .and_then(|version| options.iter().find(|o| &o.value == version).cloned()),
    };
    widgets::picker(options, selected, move |c: widgets::Choice<semver::Version>| match &sango {
        Some((name, _)) => Message::SangoPatchPicked(with_pick(loadout, Kind::Patch, Some((name.clone(), c.value)))),
        None => Message::PatchVersionSelected(c.value),
    })
    .placeholder(t!(lang, "play-version-placeholder"))
    .padding(STRIP_PADDING)
    .width(Length::Fixed(VERSION_PICKER_WIDTH))
    .into()
}
