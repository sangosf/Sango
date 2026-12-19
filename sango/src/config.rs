//! This frontend's config: the library's settings model plus the
//! preferences only this frontend has, and the platform locations it all
//! lives in.
//!
//! [`sango_library::config::Config`] holds what both hosts read: paths,
//! service endpoints, and the library's selection memory. Everything
//! else — identity, appearance, window geometry, audio, netplay knobs,
//! and the input mapping — is this frontend's, so it lives here,
//! `flatten`ed into the same JSON object. The on-disk format is the one
//! the single-struct config wrote, and [`Config`] derefs to the
//! library's, so every `config.<library field>` access reads as before.

use crate::platform::video::ds_layout;
use serde::{Deserialize, Serialize};

/// The folder Sango keeps its config, cache and (on a fresh install)
/// data in, under each of the platform's per-user directories (see
/// [`config_dir`], [`cache_dir`] and [`default_data_path`]).
const DATA_DIR_NAME: &str = "Sango";
/// File name of the config within the platform config directory.
const FILE_NAME: &str = "config.json";
const MAX_NICKNAME_CHARS: usize = 24;

/// Byte index where a nickname first exceeds the character limit.
pub(crate) fn nickname_overflow(nickname: &str) -> Option<usize> {
    nickname.char_indices().nth(MAX_NICKNAME_CHARS).map(|(index, _)| index)
}

fn default_spectate_public_preset() -> sango_net_protocol::control::SpectatorPreset {
    sango_net_protocol::control::Spectators::default().public_preset
}

/// What a preset shows spectators without the password, item by item.
pub fn preset_shown(preset: sango_net_protocol::control::SpectatorPreset) -> u32 {
    use sango_match::spectator as s;
    use sango_net_protocol::control::SpectatorPreset as P;
    match preset {
        P::ShowNothing => 0,
        // Everything but the Custom Screen itself, the cards picked in
        // it (shown once done with it) and the presses that pick them.
        // The setup is more than the hand: not with it either.
        P::ShowHand => s::EVERYTHING & !s::CUSTOM_SCREEN & !s::HAND_WHEN_DONE & !s::INPUTS_IN_CUSTOM & !s::SETUP,
        P::ShowEverything => s::EVERYTHING,
    }
}

/// The preset that shows exactly `shown`, if one does.
pub fn preset_of(shown: u32) -> Option<sango_net_protocol::control::SpectatorPreset> {
    use sango_net_protocol::control::SpectatorPreset as P;
    [P::ShowNothing, P::ShowHand, P::ShowEverything]
        .into_iter()
        .find(|&p| preset_shown(p) == sango_match::spectator::normalize(shown))
}

impl Config {
    /// What spectators without this player's password see.
    pub fn spectate_shown(&self) -> u32 {
        // "Show everything" saved before the inputs during the Custom
        // Screen (0x1ff) or the setup (0x3ff) were items: everything.
        let saved = self.spectate_public_shown.map(|s| match s {
            0x1ff | 0x3ff => sango_match::spectator::EVERYTHING,
            s => s,
        });
        sango_match::spectator::normalize(saved.unwrap_or_else(|| preset_shown(self.spectate_public_preset)))
    }

    /// Watching: what stands where a hidden Noise number would.
    pub fn spectate_hidden_noise(&self) -> sango_match::spectator::HiddenNoise {
        use sango_match::spectator::HiddenNoise;
        self.spectate_hidden_noise.unwrap_or(if self.spectate_noise_ranges {
            HiddenNoise::Ranges
        } else {
            HiddenNoise::QuestionMarks
        })
    }

    /// What spectators with this player's password see: what they choose
    /// for them, and always what everyone sees.
    pub fn spectate_password_shown(&self) -> u32 {
        let saved = self.spectate_password_shown.unwrap_or_else(|| preset_shown(self.spectate_password_preset));
        sango_match::spectator::normalize(saved | self.spectate_shown())
    }
}

fn default_spectate_password_preset() -> sango_net_protocol::control::SpectatorPreset {
    sango_net_protocol::control::Spectators::default().password_preset
}

fn default_true() -> bool {
    true
}

fn default_volume() -> f32 {
    1.0
}

fn default_frame_delay() -> u32 {
    crate::session::pvp::DEFAULT_FRAME_DELAY
}

fn both_players() -> [bool; 2] {
    [true; 2]
}

/// A new install's replay export scale: 4x, an even upscale, since the
/// encoder's 4:2:0 colour is stored per 2x2 block of pixels, and an odd
/// scale lets each DS pixel's colour bleed into its neighbour's block.
pub fn default_replay_export_scale() -> u8 {
    4
}

fn default_ui_scale() -> f32 {
    1.0
}

/// 0: the window's default (see the session's drawers).
fn default_setup_pane_widths() -> [f32; 2] {
    [0.0; 2]
}

fn default_language() -> unic_langid::LanguageIdentifier {
    sango_library::lang::FALLBACK_LANG
}

fn ser_language<S: serde::Serializer>(lang: &unic_langid::LanguageIdentifier, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&lang.to_string())
}

fn de_language<'de, D: serde::Deserializer<'de>>(d: D) -> Result<unic_langid::LanguageIdentifier, D::Error> {
    let s = String::deserialize(d)?;
    s.parse().map_err(serde::de::Error::custom)
}

fn de_nickname<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let mut nickname = Option::<String>::deserialize(d)?;
    if let Some(name) = nickname.as_mut() {
        if let Some(index) = nickname_overflow(name) {
            name.truncate(index);
        }
    }
    Ok(nickname)
}

/// A stored frame delay from outside the supported range (hand-edited,
/// or written when the range was wider) is pulled into it on load, so
/// everything downstream can take `frame_delay` as valid.
fn de_frame_delay<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    Ok(crate::session::pvp::clamp_frame_delay(u32::deserialize(d)?))
}

/// Where the game is drawn during a session: in the main window, as
/// always, or in windows of its own with nothing but the game in them
/// (for frame generation and fullscreen on another monitor).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum GameWindow {
    #[default]
    Main,
    /// Both screens in one window of their own.
    OneWindow,
    /// The top and bottom screens each in a window of their own.
    TwoWindows,
}

/// Where a game window was left, to open it there again.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Default, Debug)]
pub struct GameWindowPlace {
    /// Logical position of the window's top-left corner.
    pub position: Option<(f32, f32)>,
    /// Logical size, windowed.
    pub size: Option<(f32, f32)>,
    pub fullscreen: bool,
}

/// How the second player's screen is presented during modes that render
/// both perspectives (replay playback and training).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum OpponentView {
    /// Do not render the other perspective.
    #[default]
    Off,
    /// Float the other perspective over the main screen.
    PictureInPicture,
    /// Give both perspectives equal top/bottom panes.
    StackVertically,
    /// Give both perspectives equal left/right panes.
    StackHorizontally,
}

impl OpponentView {
    /// Every view in the order menus, chips and pickers list them.
    /// Alt+1 to Alt+4 follow it too. Saved configs store the name, so
    /// this order never changes what a config means.
    pub const ORDER: [OpponentView; 4] = [
        OpponentView::Off,
        OpponentView::PictureInPicture,
        OpponentView::StackVertically,
        OpponentView::StackHorizontally,
    ];

    /// The digit of this view's Alt shortcut: its place in [`Self::ORDER`], from 1.
    pub fn shortcut_digit(self) -> u8 {
        let i = Self::ORDER.iter().position(|v| *v == self).unwrap_or(0);
        b'1' + i as u8
    }

    /// The view Alt plus this digit picks, if any.
    pub fn from_shortcut_digit(digit: u8) -> Option<OpponentView> {
        Self::ORDER.get(usize::from(digit.checked_sub(b'1')?)).copied()
    }
}

/// Read the old `show_opponent_pip: bool` setting as well as the new
/// four-way enum. The field itself carries a serde alias below, so an
/// existing `true` becomes picture-in-picture without invalidating the
/// user's whole config file.
fn default_live_opponent_view() -> OpponentView {
    OpponentView::StackVertically
}

fn de_opponent_view<'de, D: serde::Deserializer<'de>>(d: D) -> Result<OpponentView, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Wire {
        View(OpponentView),
        LegacyPip(bool),
    }

    Ok(match Wire::deserialize(d)? {
        Wire::View(view) => view,
        Wire::LegacyPip(true) => OpponentView::PictureInPicture,
        Wire::LegacyPip(false) => OpponentView::Off,
    })
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum ThemeMode {
    Light,
    #[default]
    Dark,
}

/// Which color the UI chrome runs in — the palette `primary` that
/// paints CTA buttons, panel frames, glows, and the cyberworld
/// backdrop. The structure never changes; only the accent swaps.
/// Colors live in `theme::accent_color` (per dark/light shade),
/// this enum is just the persisted choice.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum AccentColor {
    #[default]
    TangoGreen,
    MegaManBlue,
    ProtoManRed,
    RollPink,
    GutsManYellow,
    /// Was `BassGold` before Bass went to his canon violet (the gold
    /// moved to GutsMan); the alias keeps existing configs loading.
    #[serde(alias = "BassGold")]
    BassPurple,
}

/// How a DS's screens are laid out in the emulator pane, the way melonDS
/// offers it (see [`crate::platform::video::ds_layout`]). Pure
/// presentation: the session always composes its frame the same way and
/// the frontend lays it out at draw time, so a change takes effect
/// mid-session and never reaches a match, a replay or the wire.
/// Integer scaling is the pane-wide [`Config::fractional_scaling`] (off).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(default)]
pub struct DsDisplay {
    pub layout: ds_layout::LayoutType,
    pub rotation: ds_layout::Rotation,
    /// Gap between the screens, in the screens' own pixels.
    pub gap: u32,
    pub sizing: ds_layout::Sizing,
    /// Swap the screens' places (in Hybrid mode: which one is large).
    pub swap: bool,
    /// melonDS's "Swap screen emphasis": Emphasize top shows as Emphasize
    /// bottom and the other way round. Like melonDS's hotkey, it leaves
    /// every other sizing alone.
    pub swap_emphasis: bool,
    pub aspect_top: ds_layout::Aspect,
    pub aspect_bottom: ds_layout::Aspect,
    /// melonDS's "Screen filtering": sample the screens smoothly where
    /// they aren't drawn at a whole multiple.
    pub filter: bool,
    /// The Custom sizing's top and bottom screen size multipliers (times
    /// native). Parsed from [`Config::ds_custom_top`] / `ds_custom_bottom`.
    pub custom_top: f32,
    pub custom_bottom: f32,
    /// The Custom layout's screen places, one set for each kind of
    /// session; `None` until the screens are first moved (Custom then
    /// lays out as Natural).
    #[serde(skip_serializing_if = "DsPlacements::is_empty")]
    pub placements: DsPlacements,
    /// Where the other console's picture-in-picture sits over the game
    /// area and its size (physical pixels per native one); `None` for
    /// the default, top right at a whole size.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pip: Option<ds_layout::ScreenPlace>,
    /// "Hybrid mode": melonDS's Hybrid layout's third screen, a large
    /// copy of the top screen (of the bottom one with "Swap screens").
    /// Natural, Vertical and Horizontal lay out as melonDS's Hybrid; the
    /// Custom layout places the copy like the other screens
    /// ([`ds_layout::Placement::hybrid`]). Nothing with the bottom
    /// screens hidden. An older build's Hybrid layout reads as Natural
    /// with this on ([`Self::migrated`]).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hybrid: bool,
}

/// Every configuration's screen settings, by [`DsLayoutKey::index`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DsDisplays(pub [DsDisplay; DS_CONFIGURATIONS]);

/// How many configurations keep their own screen settings
/// ([`DsLayoutKey::ALL`]).
pub const DS_CONFIGURATIONS: usize = 7;

impl DsDisplays {
    pub fn get(&self, key: DsLayoutKey) -> DsDisplay {
        self.0[key.index()]
    }
}

/// Which kind of session a DS pane shows: each has its own Custom
/// layout ([`DsPlacements`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum DsLayoutContext {
    /// A match being played, netplay or alone.
    Matches,
    /// A replay being watched.
    Replays,
    /// A live match being watched.
    Spectating,
}

/// One configuration (and its Custom layout): a kind of session, for
/// replays and live spectating whether both consoles are shown (four
/// screens, laid out over the whole game area) or one, and for live
/// spectating whether both players hide their Custom Screen (the bottom
/// screens black all battle, so only the top screens are drawn).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct DsLayoutKey {
    pub context: DsLayoutContext,
    pub both: bool,
    pub hidden: bool,
}

impl DsLayoutKey {
    /// Every configuration, in the order the settings list them.
    pub const ALL: [Self; DS_CONFIGURATIONS] = [
        Self::one(DsLayoutContext::Matches),
        Self::one(DsLayoutContext::Replays),
        Self::both(DsLayoutContext::Replays),
        Self::one(DsLayoutContext::Spectating),
        Self::one(DsLayoutContext::Spectating).with_hidden(true),
        Self::both(DsLayoutContext::Spectating),
        Self::both(DsLayoutContext::Spectating).with_hidden(true),
    ];

    pub const fn one(context: DsLayoutContext) -> Self {
        Self {
            context,
            both: false,
            hidden: false,
        }
    }

    pub const fn both(context: DsLayoutContext) -> Self {
        Self {
            context,
            both: true,
            hidden: false,
        }
    }

    /// Matches only ever show one console.
    pub fn new(context: DsLayoutContext, both: bool) -> Self {
        Self {
            context,
            both: both && context != DsLayoutContext::Matches,
            hidden: false,
        }
    }

    /// The same, with both bottom screens hidden or not (live spectating
    /// only).
    pub const fn with_hidden(self, hidden: bool) -> Self {
        Self {
            hidden: hidden && matches!(self.context, DsLayoutContext::Spectating),
            ..self
        }
    }

    /// Both consoles' top screens laid out as one console's two (both
    /// bottom screens hidden): console 1's as the top screen, console
    /// 2's as the bottom one.
    pub const fn joint(self) -> bool {
        self.both && self.hidden
    }

    /// The one it follows until it has settings of its own: with the
    /// bottom screens hidden, the same without; every other, Playing's
    /// (both consoles with Emphasize top, see [`Self::following`]).
    pub const fn follows(self) -> Self {
        if self.hidden {
            self.with_hidden(false)
        } else {
            Self::one(DsLayoutContext::Matches)
        }
    }

    /// What it shows while it still follows another: that one's
    /// settings, but both consoles (bottom screens shown) emphasize the
    /// top screen, as sizes picked for one console over the whole pane
    /// don't fit half of it.
    /// Both consoles' top screens as one console (see [`Self::joint`])
    /// start even, following the stacking, unswapped.
    fn following(self, followed: DsDisplay) -> DsDisplay {
        if self.joint() {
            DsDisplay {
                layout: ds_layout::LayoutType::Natural,
                sizing: ds_layout::Sizing::Even,
                swap: false,
                swap_emphasis: false,
                aspect_bottom: followed.aspect_top,
                custom_bottom: followed.custom_top,
                ..followed
            }
        } else if self.both && !self.hidden {
            DsDisplay {
                sizing: ds_layout::Sizing::EmphasizeTop,
                ..followed
            }
        } else {
            followed
        }
    }

    /// Its slot: 0-3 in [`Config::ds_display_for`] (stable: older
    /// configs keep theirs), 4 in [`Config::ds_display_hidden`], 5 in
    /// [`Config::ds_display_joint`]; `None` for Playing's
    /// ([`Config::ds_display`]).
    fn stored(self) -> Option<usize> {
        match (self.context, self.both, self.hidden) {
            (DsLayoutContext::Matches, _, _) => None,
            (DsLayoutContext::Replays, false, _) => Some(0),
            (DsLayoutContext::Replays, true, _) => Some(1),
            (DsLayoutContext::Spectating, false, false) => Some(2),
            (DsLayoutContext::Spectating, true, false) => Some(3),
            (DsLayoutContext::Spectating, false, true) => Some(4),
            (DsLayoutContext::Spectating, true, true) => Some(5),
        }
    }

    /// The number of consoles this layout places.
    pub fn consoles(self) -> usize {
        if self.both {
            2
        } else {
            1
        }
    }

    /// Its place in [`Self::ALL`].
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|k| *k == self).unwrap_or(0)
    }
}

/// The Custom layout's screen places for each [`DsLayoutKey`]: one
/// console's two screens, or both consoles' four (the main console's
/// first), each in the whole game area.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(default)]
pub struct DsPlacements {
    pub matches: Option<ds_layout::Placement>,
    pub replays: Option<ds_layout::Placement>,
    pub spectating: Option<ds_layout::Placement>,
    pub replays_both: Option<[ds_layout::Placement; 2]>,
    pub spectating_both: Option<[ds_layout::Placement; 2]>,
    /// Live spectating with both bottom screens hidden.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spectating_hidden: Option<ds_layout::Placement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spectating_both_hidden: Option<[ds_layout::Placement; 2]>,
}

impl DsPlacements {
    /// No places kept (what an older config says, too).
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The places of one console (0: the main one) in a layout.
    pub fn get(&self, key: DsLayoutKey, console: usize) -> Option<ds_layout::Placement> {
        match (key.context, key.both, key.hidden) {
            (DsLayoutContext::Replays, true, _) => self.replays_both.map(|p| p[console.min(1)]),
            (DsLayoutContext::Spectating, true, false) => self.spectating_both.map(|p| p[console.min(1)]),
            (DsLayoutContext::Spectating, true, true) => self.spectating_both_hidden.map(|p| p[console.min(1)]),
            _ if console > 0 => None,
            (DsLayoutContext::Matches, _, _) => self.matches,
            (DsLayoutContext::Replays, _, _) => self.replays,
            (DsLayoutContext::Spectating, _, false) => self.spectating,
            (DsLayoutContext::Spectating, _, true) => self.spectating_hidden,
        }
    }

    /// Both consoles' top screens as one console's places (see
    /// [`DsLayoutKey::joint`]): console 1's top place as the top, console
    /// 2's as the bottom.
    pub fn joint(&self) -> Option<ds_layout::Placement> {
        self.spectating_both_hidden.map(|[a, b]| ds_layout::Placement {
            top: a.top,
            bottom: b.top,
            made_in: a.made_in,
            hybrid: None,
        })
    }

    /// Keeps [`Self::joint`]'s places as each console's top screen's, as
    /// older builds read them.
    pub fn set_joint(&mut self, joint: Option<ds_layout::Placement>) {
        let one = |p: ds_layout::ScreenPlace, made_in| ds_layout::Placement {
            made_in,
            ..ds_layout::Placement::new(p, p)
        };
        self.spectating_both_hidden = joint.map(|j| [one(j.top, j.made_in), one(j.bottom, j.made_in)]);
    }

    /// Every console's places in a layout, if it has any.
    pub fn get_all(&self, key: DsLayoutKey) -> Option<Vec<ds_layout::Placement>> {
        (0..key.consoles()).map(|i| self.get(key, i)).collect()
    }

    /// Sets (or with `None` forgets) a layout's places: one per console
    /// it places.
    pub fn set_all(&mut self, key: DsLayoutKey, places: Option<&[ds_layout::Placement]>) {
        let one = places.and_then(|p| p.first().copied());
        let two = places.and_then(|p| (p.len() >= 2).then(|| [p[0], p[1]]));
        match (key.context, key.both, key.hidden) {
            (DsLayoutContext::Replays, true, _) => self.replays_both = two,
            (DsLayoutContext::Spectating, true, false) => self.spectating_both = two,
            (DsLayoutContext::Spectating, true, true) => self.spectating_both_hidden = two,
            (DsLayoutContext::Matches, _, _) => self.matches = one,
            (DsLayoutContext::Replays, _, _) => self.replays = one,
            (DsLayoutContext::Spectating, _, false) => self.spectating = one,
            (DsLayoutContext::Spectating, _, true) => self.spectating_hidden = one,
        }
    }
}

/// How the screens are set up in Settings > Graphics: with the rows of
/// settings, or in the screen editor.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DsEditMode {
    #[default]
    Manual,
    Interactive,
}

/// The largest size multiplier the Custom sizing takes.
pub const DS_CUSTOM_MAX: f32 = 64.0;

/// A size multiplier as typed: a number above 0 up to [`DS_CUSTOM_MAX`],
/// whole unless `fractional` (Fractional scaling on).
pub fn parse_ds_multiplier(text: &str, fractional: bool) -> Option<f32> {
    let v = text.trim().parse::<f32>().ok()?;
    (v.is_finite() && v > 0.0 && v <= DS_CUSTOM_MAX && (fractional || v.fract() == 0.0)).then_some(v)
}

/// Playing's screen settings as a new setup has them: Emphasize top,
/// or sizes picked for the monitor (`monitor`, physical pixels) when it
/// has room for more.
fn new_ds_display(monitor: Option<(u32, u32)>) -> DsDisplay {
    let mut d = Config::default().ds_display;
    if let Some((top, bottom)) = monitor.and_then(|(w, h)| smart_custom_sizes(w as f32, h as f32, &d)) {
        d.sizing = ds_layout::Sizing::Custom;
        d.custom_top = top;
        d.custom_bottom = bottom;
    }
    d
}

/// The default screen sizing's sizes for a `w` × `h` pane (the
/// monitor, fullscreen), with whole scaling: `None` when Emphasize top
/// keeps the top screen at most 2.5 times the bottom one's size; else
/// the largest top size that fits at no more than 2.5 times the bottom,
/// the bottom as large as fits beside it (the owner's rule: 6 and 3 at
/// 2560×1440, Emphasize top's 5 and 2 kept at 1920×1080).
pub fn smart_custom_sizes(w: f32, h: f32, display: &DsDisplay) -> Option<(f32, f32)> {
    let params = |sizing, custom| ds_layout::Params {
        layout: display.layout,
        rotation: display.rotation,
        sizing,
        gap: display.gap,
        integer: true,
        swap: display.swap,
        aspect_top: display.aspect_top,
        aspect_bottom: display.aspect_bottom,
        custom,
        placement: None,
        hybrid: display.hybrid,
    };
    let scales = |p| {
        let laid = ds_layout::setup(w, h, p);
        Some((laid.screen_scale(ds_layout::Screen::Top)?, laid.screen_scale(ds_layout::Screen::Bottom)?))
    };
    let (top, bottom) = scales(params(ds_layout::Sizing::EmphasizeTop, None))?;
    const MAX: f32 = 2.5;
    if top <= MAX * bottom {
        return None;
    }
    let fits = |t: f32, b: f32| {
        scales(params(ds_layout::Sizing::Custom, Some((t, b)))).is_some_and(|(gt, gb)| gt >= t && gb >= b)
    };
    let mut t = top.floor();
    while t >= 1.0 {
        let least = (t / MAX).ceil().max(1.0);
        if fits(t, least) {
            let mut b = least;
            while b < t && fits(t, b + 1.0) {
                b += 1.0;
            }
            return Some((t, b));
        }
        t -= 1.0;
    }
    None
}

/// Both consoles' top screens as one console's two, from an older
/// build's settings for them: a copy of those with both bottom screens
/// shown, where each console drew its own top screen in its half. What
/// meant nothing there starts as a new one does (Natural, Even,
/// unswapped); the rest, and a Custom layout's places (each console's
/// top screen's, as they are kept now), stay.
fn older_joint(older: DsDisplay) -> DsDisplay {
    let joint = DsLayoutKey::both(DsLayoutContext::Spectating).with_hidden(true);
    let new = joint.following(older);
    DsDisplay {
        layout: if older.layout == ds_layout::LayoutType::Custom {
            older.layout
        } else {
            new.layout
        },
        ..new
    }
}

/// A sizing as both consoles' top screens laid out as one console's
/// two take it (see [`DsLayoutKey::joint`]): those that place one
/// screen alone, or guess, are Even's.
pub fn joint_sizing(sizing: ds_layout::Sizing) -> ds_layout::Sizing {
    use ds_layout::Sizing::*;
    match sizing {
        EmphasizeTop | EmphasizeBottom | Custom | Even => sizing,
        Auto | TopOnly | BottomOnly => Even,
    }
}

fn default_ds_custom_top() -> String {
    "5".to_string()
}

fn default_ds_custom_bottom() -> String {
    "2".to_string()
}

impl DsDisplay {
    /// An older build's Hybrid layout as it is kept now: Natural with
    /// Hybrid mode on (read so, never rewritten until changed).
    pub fn migrated(self) -> Self {
        if self.layout == ds_layout::LayoutType::Hybrid {
            Self {
                layout: ds_layout::LayoutType::Natural,
                hybrid: true,
                ..self
            }
        } else {
            self
        }
    }

    /// Hybrid mode applies in `key`'s configuration: ticked, and the
    /// bottom screens shown.
    pub fn hybrid_for(&self, key: DsLayoutKey) -> bool {
        self.hybrid && !key.hidden
    }

    /// `p` without Hybrid mode's large copy's place where Hybrid mode
    /// doesn't apply in `key`'s configuration: no copy is drawn there, so
    /// "Swap screens" trades the two screens' spots (see
    /// [`ds_layout::Placement::swapped`]), whatever was kept before.
    fn copy_as_drawn(&self, key: DsLayoutKey, p: ds_layout::Placement) -> ds_layout::Placement {
        if self.hybrid_for(key) {
            p
        } else {
            ds_layout::Placement { hybrid: None, ..p }
        }
    }

    /// A Custom layout's places as drawn: "Swap screens" trades the two
    /// screens' spots, "Swap screen emphasis" their sizes.
    pub fn placement(&self, key: DsLayoutKey, console: usize) -> Option<ds_layout::Placement> {
        // Both top screens as one console's: "Swap screens" trades the
        // consoles' spots, "Swap screen emphasis" their sizes.
        if key.joint() {
            return (console == 0)
                .then(|| self.placements.joint())
                .flatten()
                .map(|p| p.swapped(self.swap, self.swap_emphasis));
        }
        let (swap, emphasis) = self.swaps(key);
        self.placements
            .get(key, console)
            .map(|p| self.copy_as_drawn(key, p).swapped(swap, emphasis))
    }

    /// The swaps a configuration's places are drawn with: none with the
    /// bottom screens hidden (only the top screens are placed).
    fn swaps(&self, key: DsLayoutKey) -> (bool, bool) {
        if key.hidden {
            (false, false)
        } else {
            (self.swap, self.swap_emphasis)
        }
    }

    /// Every console's places as drawn (see [`Self::placement`]).
    pub fn placements_of(&self, key: DsLayoutKey) -> Option<Vec<ds_layout::Placement>> {
        if key.joint() {
            return self.placement(key, 0).map(|p| vec![p]);
        }
        let (swap, emphasis) = self.swaps(key);
        self.placements
            .get_all(key)
            .map(|v| v.into_iter().map(|p| self.copy_as_drawn(key, p).swapped(swap, emphasis)).collect())
    }

    /// Keeps places as drawn (see [`Self::placement`]).
    pub fn set_placements(&mut self, key: DsLayoutKey, places: Option<&[ds_layout::Placement]>) {
        if key.joint() {
            let joint = places.and_then(|p| p.first()).map(|p| p.swapped(self.swap, self.swap_emphasis));
            self.placements.set_joint(joint);
            return;
        }
        let (swap, emphasis) = self.swaps(key);
        let stored: Option<Vec<_>> =
            places.map(|v| v.iter().map(|p| self.copy_as_drawn(key, *p).swapped(swap, emphasis)).collect());
        self.placements.set_all(key, stored.as_deref());
    }

    /// `sizing` (Auto already guessed) with "Swap screen emphasis"
    /// applied, and Custom's multipliers (swapped with it).
    pub fn resolve(&self, sizing: ds_layout::Sizing) -> (ds_layout::Sizing, Option<(f32, f32)>) {
        use ds_layout::Sizing::*;
        // melonDS's "Swap screen emphasis" flips only the Emphasize
        // settings (and Custom's sizes), never Auto's guess or a
        // one-screen one.
        let sizing = match (self.swap_emphasis && matches!(self.sizing, EmphasizeTop | EmphasizeBottom), sizing) {
            (true, EmphasizeTop) => EmphasizeBottom,
            (true, EmphasizeBottom) => EmphasizeTop,
            (_, s) => s,
        };
        let custom = (self.sizing == Custom).then(|| {
            if self.swap_emphasis {
                (self.custom_bottom, self.custom_top)
            } else {
                (self.custom_top, self.custom_bottom)
            }
        });
        (sizing, custom)
    }
}

impl Default for DsDisplay {
    fn default() -> Self {
        Self {
            layout: ds_layout::LayoutType::Natural,
            rotation: ds_layout::Rotation::Deg0,
            gap: 0,
            sizing: ds_layout::Sizing::Even,
            swap: false,
            swap_emphasis: false,
            aspect_top: ds_layout::Aspect::Native,
            aspect_bottom: ds_layout::Aspect::Native,
            filter: false,
            custom_top: 5.0,
            custom_bottom: 2.0,
            placements: DsPlacements::default(),
            pip: None,
            hybrid: false,
        }
    }
}

/// How a DS's picture is rendered for display, melonDS's video settings:
/// the renderer, and its OpenGL options. Presentation only: the console
/// always runs melonDS's software renderer for the match itself, and an
/// OpenGL renderer here only draws the picture shown (see melonds-rs
/// `set_display_renderer`), so this never reaches a match, a replay or
/// the opponent.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(default)]
pub struct DsRendering {
    pub renderer: DsRenderer3d,
    /// Internal resolution, 1 to 16 times native.
    pub scale: u8,
    /// OpenGL (Compute shader): "Use high resolution coordinates".
    pub hires_coordinates: bool,
    /// OpenGL (Classic): "Improved polygon splitting".
    pub better_polygons: bool,
}

impl Default for DsRendering {
    fn default() -> Self {
        Self {
            renderer: DsRenderer3d::Software,
            scale: 1,
            hires_coordinates: true,
            better_polygons: false,
        }
    }
}

/// melonDS's "3D renderer" choice.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum DsRenderer3d {
    #[default]
    Software,
    OpenGl,
    OpenGlCompute,
}

impl DsRendering {
    /// The setting as the engine takes it.
    pub fn display_renderer(self) -> sango_match::DisplayRenderer {
        sango_match::DisplayRenderer {
            kind: match self.renderer {
                DsRenderer3d::Software => sango_match::DisplayRendererKind::Native,
                DsRenderer3d::OpenGl => sango_match::DisplayRendererKind::OpenGl,
                DsRenderer3d::OpenGlCompute => sango_match::DisplayRendererKind::OpenGlCompute,
            },
            scale: self.scale.clamp(1, 16),
            hires_coordinates: self.hires_coordinates,
            better_polygons: self.better_polygons,
            output_scale: 0,
        }
    }
}

/// "Skip Custom Screen" in exported videos: each Custom Screen is cut
/// from `delay` seconds after it opens to `lead` seconds before the
/// next turn starts (the Custom Screen closing), so the video still
/// shows it open and the turn coming. A stretch shorter than the two
/// together is left whole.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(default)]
pub struct SkipCustomScreen {
    pub on: bool,
    /// "Delay before cut", in seconds.
    pub delay: f32,
    /// "Time left before Round start", in seconds.
    pub lead: f32,
    /// "Delay before first cut": the same for a round's first Custom
    /// Screen, which opens while the white transition into the round
    /// may still be playing.
    pub first_delay: f32,
    /// "Wait for "OK" sound": the cut ends when the shown player presses
    /// OK, keeps the OK sound, and cuts again (if there is still time) to
    /// `lead` before the turn starts.
    pub wait_ok: bool,
}

impl Default for SkipCustomScreen {
    fn default() -> Self {
        Self {
            on: false,
            delay: 1.0,
            lead: 1.0,
            first_delay: 2.0,
            wait_ok: false,
        }
    }
}

impl SkipCustomScreen {
    /// The longest either time may be, in seconds.
    pub const MAX_SECONDS: f32 = 30.0;

    /// How long the OK sound is kept after the shown player presses OK
    /// ("Wait for "OK" sound"), in ticks: the sound effect's length.
    pub const OK_SOUND_TICKS: u32 = 45;

    /// The spans to cut out of a recording whose Custom Screens stood
    /// open over `custom` (`[start, end)` ticks) and whose rounds start
    /// at `round_starts`, at the DS's frame rate: each Custom Screen's
    /// `(start, from, to)`, cut over `[from, to)` (from its delay, a
    /// round's first one from the first delay); none with the option
    /// off.
    pub fn cuts(&self, custom: &[(u32, u32)], round_starts: &[u32]) -> Vec<(u32, u32, u32)> {
        if !self.on {
            return Vec::new();
        }
        const DS_FPS: f32 = 59.8261;
        let ticks = |s: f32| (s.clamp(0.0, Self::MAX_SECONDS) * DS_FPS).round() as u32;
        let (delay, first_delay, lead) = (ticks(self.delay), ticks(self.first_delay), ticks(self.lead));
        let mut previous: Option<u32> = None;
        custom
            .iter()
            .filter_map(|&(start, end)| {
                // A round's first: no Custom Screen since the round began.
                let first = previous.is_none_or(|p| round_starts.iter().any(|&r| p < r && r <= start));
                previous = Some(start);
                let delay = if first { first_delay } else { delay };
                let (from, to) = (start.saturating_add(delay), end.saturating_sub(lead));
                (from < to).then_some((start, from, to))
            })
            .collect()
    }
}

/// Where a replay input display pad sits and how big it is, set by
/// dragging it in the replay viewer: the same place in the viewer and in
/// an exported video.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct PadPlace {
    /// The pad's top-left corner as a share of the viewer's pane / the
    /// video (0..1 across, 0..1 down).
    pub x: f32,
    pub y: f32,
    /// Times its normal size.
    pub scale: f32,
}

/// How a replay's screens are arranged in an exported video: the
/// export's own copy of the display settings, apart from the ones the
/// program's window uses.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(default)]
pub struct ReplayExportLayout {
    /// The video's size in pixels. `None` fits the video to the screens
    /// at the export's output resolution, with nothing around them; a
    /// size lays them out in it as the program's window would, on black.
    pub size: Option<(u32, u32)>,
    pub display: DsDisplay,
    /// Draw the screens at a whole multiple of their size (in a video
    /// of a set size).
    pub integer: bool,
    /// Whether and how the other player's screens are in the video.
    pub opponent: OpponentView,
    /// The replay viewer's game area (physical pixels) when its
    /// picture-in-picture place ([`DsDisplay::pip`]) was copied: that
    /// place's size is in the viewer's pixels, so the video grows or
    /// shrinks it by what the video is of this area. `None` keeps only
    /// where it sits, at the default size.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pip_made_in: Option<(f32, f32)>,
}

impl Default for ReplayExportLayout {
    fn default() -> Self {
        Self {
            size: None,
            display: DsDisplay::default(),
            integer: true,
            opponent: OpponentView::Off,
            pip_made_in: None,
        }
    }
}

/// What "Match the replay viewer" couldn't carry into the export's
/// layout, to say so under the button.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewerGap {
    /// The viewer places both consoles' four screens over the whole
    /// game area (a Custom layout made for both consoles); a video lays
    /// each console out in its own share, with the one-console places.
    FourScreens,
    /// The upscale algorithm (hq2x and the like) is only drawn in the
    /// window.
    Effect,
}

impl ReplayExportLayout {
    /// Takes the replay viewer's screen setup (Settings → Graphics):
    /// the opponent view, and the screen settings it draws with that
    /// view (the "Replays, both consoles" ones with both consoles one
    /// beside or over the other, else the one-console "Replays" ones,
    /// whose picture-in-picture place comes along). The video size
    /// stays the export's own. `viewer_area` is the viewer's game area
    /// (as the screen editor measures it), which the picture-in-
    /// picture's size is measured against. Returns what couldn't be
    /// carried over.
    pub fn match_viewer(&mut self, config: &Config, viewer_area: (f32, f32)) -> Vec<ViewerGap> {
        let mut gaps = Vec::new();
        let view = config.opponent_view;
        let one = DsLayoutKey::one(DsLayoutContext::Replays);
        let key = DsLayoutKey::new(
            DsLayoutContext::Replays,
            matches!(view, OpponentView::StackHorizontally | OpponentView::StackVertically),
        );
        let one_display = config.display(one);
        let mut d = config.display(key);
        if key.both {
            // The viewer's split panes take the one-console layout's
            // places, unless it has four-screen ones, which a video
            // (each console in its own share) can't draw.
            if d.layout == ds_layout::LayoutType::Custom && d.placements_of(key).is_some() {
                gaps.push(ViewerGap::FourScreens);
            }
            let drawn = one_display.placement(one, 0);
            d.set_placements(one, drawn.as_ref().map(std::slice::from_ref));
        }
        // Hybrid mode is the export's own Hybrid layout.
        if d.hybrid && d.layout != ds_layout::LayoutType::Custom {
            d.layout = ds_layout::LayoutType::Hybrid;
            d.hybrid = false;
        }
        d.pip = one_display.pip;
        self.pip_made_in = d.pip.map(|_| viewer_area);
        self.display = d;
        self.integer = !config.fractional_scaling;
        self.opponent = view;
        if !config.video_filter.is_empty() {
            gaps.push(ViewerGap::Effect);
        }
        gaps
    }
}

/// How a two-screen console's screens were arranged before
/// [`DsDisplay`]. Only read, to carry an old config over.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum DsScreenStacking {
    /// The console's own arrangement, one screen above the other. The
    /// default: it's the shape players know the games by.
    #[default]
    Vertical,
    /// Side by side.
    Horizontal,
    /// Only the primary screen (see [`DsPrimaryScreen`]), full pane.
    PrimaryOnly,
}

/// Which DS screen led the arrangement before [`DsDisplay`]. Only read,
/// to carry an old config over.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum DsPrimaryScreen {
    /// The console's upper screen — where these games put the battle.
    #[default]
    Upper,
    /// The touch screen.
    Touch,
}

/// Whether matchmaking connections may/must go through the TURN
/// relay. `Auto` lets ICE pick the best route (direct when possible,
/// relay as fallback); `Always` forces every candidate through the
/// relay (`ice_transport_policy = Relay`); `Never` strips the TURN
/// servers from the ICE config entirely, so only direct routes are
/// attempted.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum RelayMode {
    #[default]
    Auto,
    Always,
    Never,
}

impl RelayMode {
    /// The `use_relay` argument `tango_signaling::connect` expects.
    pub fn use_relay(self) -> Option<bool> {
        match self {
            RelayMode::Auto => None,
            RelayMode::Always => Some(true),
            RelayMode::Never => Some(false),
        }
    }
}

impl std::fmt::Display for ThemeMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ThemeMode::Light => "Light",
            ThemeMode::Dark => "Dark",
        })
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    #[serde(flatten)]
    pub library: sango_library::config::Config,

    #[serde(deserialize_with = "de_nickname")]
    pub nickname: Option<String>,
    /// Settings > General > Other "Show first launch screen": when on,
    /// the first-launch setup screen shows again on top of an existing
    /// config (for testing it). Passing that screen turns it back off.
    /// A config with no nickname shows the screen regardless.
    pub show_first_launch: bool,
    #[serde(serialize_with = "ser_language", deserialize_with = "de_language")]
    pub language: unic_langid::LanguageIdentifier,
    pub streamer_mode: bool,
    pub theme: ThemeMode,
    pub accent: AccentColor,
    pub firmware_color: Option<u8>,
    /// When `true`, a URL mod list is fetched again every 15 minutes
    /// (with the packages it names that aren't here yet). Defaults to
    /// true; off leaves the fetch at startup and on Reload / Rescan.
    /// The name is from Tango's patch autoupdater, kept so config
    /// files keep their setting.
    #[serde(default = "default_true")]
    pub enable_patch_autoupdate: bool,
    /// GPU upscale effect applied to the emulator frame while it's
    /// drawn (the native frame is uploaded once and magnified in the
    /// fragment shader). Empty = nearest-neighbor pass-through
    /// (default). Other values: "hq2x", "hq3x", "hq4x", "mmpx".
    /// See `video::framebuffer::EFFECTS`.
    #[serde(default)]
    pub video_filter: String,
    /// When true, the emulator frame uses the full fractional
    /// scale that fits the window. Default (false) snaps to the
    /// largest whole-integer multiple of the source texture so
    /// every source pixel maps to the same host-pixel count —
    /// no bilinear shimmer at non-integer scales.
    #[serde(default)]
    pub fractional_scaling: bool,
    /// How a DS game's screens are laid out in the emulator pane.
    /// Applied at draw time, so changing it mid-session re-lays the pane
    /// out immediately. Ignored for single-screen consoles.
    #[serde(default)]
    pub ds_display: DsDisplay,
    /// The other configurations' screen settings (Replays, Replays with
    /// both consoles, Live spectating, Live spectating with both
    /// consoles; see [`DsLayoutKey::stored`]); `None` while one still
    /// follows Playing's (both consoles with Emphasize top).
    #[serde(default)]
    pub ds_display_for: [Option<DsDisplay>; 4],
    /// Live spectating's two with both bottom screens hidden (one
    /// console, both); `None` while one still follows the same without
    /// ([`DsLayoutKey::follows`]). Apart from [`Self::ds_display_for`],
    /// whose length older builds read exactly (an unknown key they
    /// skip). The second is only read from older builds now (see
    /// [`Self::ds_display_joint`]).
    #[serde(default)]
    pub ds_display_hidden: [Option<DsDisplay>; 2],
    /// Both consoles' top screens as one console's two
    /// ([`DsLayoutKey::joint`]): their own settings, `None` while they
    /// follow. Apart from `ds_display_hidden[1]`, where older builds
    /// kept a copy of the settings with both bottom screens shown, read
    /// only while this is unset (see [`older_joint`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ds_display_joint: Option<DsDisplay>,
    /// The Custom sizing's size multipliers as typed; each valid edit
    /// sets [`DsDisplay::custom_top`] / `custom_bottom`.
    #[serde(default = "default_ds_custom_top")]
    pub ds_custom_top: String,
    #[serde(default = "default_ds_custom_bottom")]
    pub ds_custom_bottom: String,
    /// Settings > Graphics: the screens set up with rows of settings or
    /// in the screen editor.
    #[serde(default)]
    pub ds_edit_mode: DsEditMode,
    /// How a DS's picture is rendered for display (melonDS's video
    /// settings). Applied live to the presented console.
    #[serde(default)]
    pub ds_rendering: DsRendering,
    /// The same choice for watching a replay, apart from the one above:
    /// set from the replay player's bar.
    #[serde(default)]
    pub replay_view_rendering: DsRendering,
    /// The same choice for rendering a replay to video (the Render
    /// popover and the player's clip export).
    #[serde(default)]
    pub replay_export_rendering: DsRendering,
    /// The exported video's size and screen arrangement.
    #[serde(default)]
    pub replay_export_layout: ReplayExportLayout,
    /// The export's output scale: 0 writes raw video (RGB24 + PCM),
    /// 1 to 10 an MP4 at that whole multiple of the screens' size. With
    /// a set video size, only the raw-or-MP4 half of it counts.
    #[serde(default = "default_replay_export_scale")]
    pub replay_export_scale: u8,
    /// The MP4 encoder's quality, speed and colour choices (a raw render
    /// ignores them).
    #[serde(default)]
    pub replay_export_encoding: sango_replay_renderer::Encoding,
    /// Draw the input display into exported videos.
    #[serde(default)]
    pub replay_export_inputs: bool,
    /// Which players' pads exported videos show, by player number
    /// (player 1, player 2). The export's own pick, apart from the
    /// viewer's [`Self::replay_input_players`].
    #[serde(default = "both_players")]
    pub replay_export_input_players: [bool; 2],
    /// Play open custom screens at 2x in exported videos.
    #[serde(default)]
    pub replay_export_custom_speedup: bool,
    /// Leave the battle music out of exported videos (Star Force 3).
    /// The video's own choice, whatever the app's "Mute battle music".
    #[serde(default)]
    pub replay_export_no_battle_music: bool,
    /// The Export page shows every setting ("Advanced mode"), not only
    /// the few most changed.
    #[serde(default)]
    pub replay_export_advanced: bool,
    /// Cut the Custom Screens out of exported videos.
    #[serde(default)]
    pub replay_export_skip_custom: SkipCustomScreen,
    /// Draw the POV indicator (who is on which screens) into exported
    /// videos, where the replay viewer has its card.
    #[serde(default)]
    pub replay_export_pov: bool,
    /// Where exported videos put the input display's pads (shown player
    /// first) and the POV indicator, as shares of the video, dragged in
    /// the Export page's preview. `None` follows the replay viewer's
    /// spot ([`Self::replay_input_pads`], [`Self::replay_pov_place`]).
    #[serde(default)]
    pub replay_export_pads: [Option<PadPlace>; 2],
    #[serde(default)]
    pub replay_export_pov_place: Option<PadPlace>,
    /// The sound of exported videos showing both players' consoles: the
    /// shown player's, both mixed, or a track each. A video of one
    /// console always has that console's sound.
    #[serde(default)]
    pub replay_export_audio: sango_replay_renderer::ExportAudio,
    /// Where the input display's pads are, shown player first; `None`
    /// is the default spot (bottom left / bottom right).
    #[serde(default)]
    pub replay_input_pads: [Option<PadPlace>; 2],
    /// Which players' pads the viewer's input display shows, by player
    /// number (player 1, player 2).
    #[serde(default = "both_players")]
    pub replay_input_players: [bool; 2],
    /// Present in step with the display's refresh. Taken when the window
    /// is created, so a change applies after a restart.
    #[serde(default)]
    pub vsync: bool,
    /// With VSync on, present with one frame in flight instead of two:
    /// VSync's delay down to what it is without, at the cost of the
    /// window waiting on a busy GPU. Taken with `vsync`, at the start.
    #[serde(default)]
    pub fast_vsync: bool,
    /// The arrangement settings before [`ds_display`](Self::ds_display):
    /// read from an old config once, carried over, never written.
    #[serde(default, skip_serializing)]
    pub ds_screen_stacking: Option<DsScreenStacking>,
    #[serde(default, skip_serializing)]
    pub ds_primary_screen: Option<DsPrimaryScreen>,
    /// When true, the PvP telemetry bar (the netgraph) takes its height
    /// off the bottom of the game region only, moving the game screen up.
    /// Default (false) keeps the same space free at the top so the screen
    /// stays centred.
    #[serde(default)]
    pub netgraph_moves_screen: bool,
    /// Hide the PvP telemetry bar during matches.
    #[serde(default)]
    pub hide_netgraph: bool,
    /// Show the frames per second the game screen gets, in a corner of
    /// every session.
    #[serde(default)]
    pub show_fps: bool,
    /// Where the game is drawn during a session.
    #[serde(default)]
    pub game_window: GameWindow,
    /// The game windows' places: one-window mode and the top screen's
    /// window use the first, the bottom screen's window the second.
    #[serde(default)]
    pub game_window_places: [GameWindowPlace; 2],
    /// The Debug tab shows in the top bar. Turned on and off by clicking
    /// the logo 7 times, then searching "debug" in the Play tab.
    #[serde(default)]
    pub show_debug_tab: bool,
    /// Debug tab: the netgraph's network conditions flyout, for testing
    /// bad connections on purpose.
    #[serde(default)]
    pub net_sim_tester: bool,
    /// Settings > Netplay: Star Force 3 matches on sim 15 (longer CPU
    /// slices) instead of sim 14. Both players must agree.
    #[serde(default)]
    pub sf3_sim15: bool,
    /// Debug tab: in a match, show the frame before instead of one that
    /// may show a guessed opponent input (late input only).
    #[serde(default)]
    pub hold_guessed_frames: bool,
    /// When true, replay playback shows the input display overlay:
    /// one pad chip per side with the recorded buttons lit at the
    /// playhead. Toggled from the replay transport bar.
    #[serde(default)]
    pub show_replay_inputs: bool,
    /// When true, replay playback (and a live match being watched)
    /// shows the card naming whose view is on each screen. Toggled from
    /// the transport bar.
    #[serde(default = "default_true")]
    pub show_replay_pov: bool,
    /// Where that card was dragged; `None` is its default spot (top left).
    #[serde(default)]
    pub replay_pov_place: Option<PadPlace>,
    /// How replay playback and training present the opponent's screen.
    /// The renderer only runs while this is not [`OpponentView::Off`].
    /// `show_opponent_pip` is the pre-menu field name and remains a read
    /// alias so existing configs migrate in place.
    #[serde(default, alias = "show_opponent_pip", deserialize_with = "de_opponent_view")]
    pub opponent_view: OpponentView,
    /// The same, for watching a live match: its own, stacked vertically
    /// by default (both players at once).
    #[serde(default = "default_live_opponent_view", deserialize_with = "de_opponent_view")]
    pub live_opponent_view: OpponentView,
    /// Width in logical pixels of each PvP setup drawer, `[self,
    /// opponent]`. Dragged from the drawer's inner edge during a match
    /// and persisted on release, so the next one opens the panes where
    /// the user left them.
    #[serde(default = "default_setup_pane_widths")]
    pub pvp_setup_pane_widths: [f32; 2],
    /// When true, the self-updater (`updater::Updater`) runs in
    /// the background and downloads any newer GitHub release.
    /// Toggle takes effect immediately via Settings; downloaded
    /// updates are applied on the next launch (or via the
    /// "Update Now" button in About).
    #[serde(default = "default_true")]
    pub enable_updater: bool,
    /// When true, the updater treats prereleases (semver pre
    /// segment, or GitHub-marked) as upgrade candidates.
    /// Sampled once at start; toggling requires a restart.
    #[serde(default)]
    pub allow_prerelease_upgrades: bool,
    /// Last unmaximized window size (logical pixels). Used as the
    /// `iced::window::Settings::size` at startup so the window comes
    /// back at the size the user left it. Updated on every Resized
    /// event *only* when the window isn't currently maximized — so
    /// maximizing + closing doesn't overwrite the restore size with
    /// the screen dimensions.
    #[serde(default)]
    pub last_window_size: Option<(f32, f32)>,
    /// Whether the window was maximized at last shutdown. Used to set
    /// `iced::window::Settings::maximized` at startup.
    #[serde(default)]
    pub last_window_maximized: bool,
    /// Safe mode for the geometry above: written just before the window
    /// is built with it, cleared as soon as the window opens. Finding it
    /// still set at startup means the previous launch died on the way to
    /// its first frame — which a restored size can cause. The saved size
    /// is *logical*, so the surface it asks for is that size times the
    /// DPI scale of whatever monitor the window lands on: a window sized
    /// on a 4K screen at 100% asks for an 8700×6672 surface when it
    /// reopens on a 300%-scaled panel, past the 8192 px maximum texture
    /// dimension, and `Surface::configure` answers that with a panic
    /// rather than an error. Which monitor that will be is unknowable
    /// before the window exists, so instead we notice the crash after
    /// the fact and drop the geometry instead of looping on it.
    #[serde(default)]
    pub window_geometry_unverified: bool,
    /// Last *fullscreen* window position (logical pixels) — the
    /// monitor origin the window parks at while fullscreen. Updated on
    /// Moved events only while fullscreen, and restored as the startup
    /// position only for a fullscreen relaunch, so it puts a fullscreen
    /// Tango back on the right monitor. Windowed positions are not
    /// persisted: restoring an exact x/y is janky on multi-monitor
    /// setups (saved coords can land off-screen or on the wrong
    /// display).
    #[serde(default)]
    pub last_window_position: Option<(f32, f32)>,
    /// Whether the app should launch (and stay) in fullscreen. The
    /// graphics-settings toggle calls `iced::window::set_mode` live;
    /// this value persists the user's choice across restarts.
    #[serde(default)]
    pub fullscreen: bool,
    /// Global UI scale factor, fed to `iced::application().scale_factor`.
    /// `1.0` = native; higher values enlarge every widget uniformly.
    /// Independent of the OS DPI scale — multiplies on top of it.
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f32,

    /// Master output volume in `[0.0, 1.0]`. Multiplied into each
    /// audio sample by the frontend's audio binder; takes effect on
    /// the next buffer fill.
    #[serde(default = "default_volume")]
    pub volume: f32,
    /// Keep the music's pitch when playback runs at another speed
    /// (replay speeds, fast-forward, a sim that can't keep up): time
    /// stretched instead of pitched up or down.
    #[serde(default = "default_true")]
    pub keep_audio_pitch: bool,
    /// Hold a smaller sound queue in single player and training: sound
    /// ~25 ms sooner, but a gap on any tick that runs ~15 ms late.
    #[serde(default)]
    pub low_latency_audio: bool,
    /// Star Force 3: leave the battle music out of what this PC plays, in
    /// matches, training and replays (the consoles still play it, so it
    /// changes nothing for the opponent). Live.
    #[serde(default)]
    pub sf3_no_battle_music: bool,
    /// Local frame delay in frames for PvP — how far behind the live
    /// netcode frontier the display core renders. Purely local (not negotiated
    /// with the peer); snapshotted into the match at start.
    #[serde(default = "default_frame_delay", deserialize_with = "de_frame_delay")]
    pub frame_delay: u32,
    /// Relay (TURN) usage policy for matchmaking connections. See
    /// [`RelayMode`]. Sampled at connect time.
    #[serde(default)]
    pub relay_mode: RelayMode,
    /// Last "blind my setup from the opponent" choice made in the
    /// netplay lobby. Seeded into `LobbyState::blind_setup` at connect
    /// time so the checkbox comes back the way the user last left it;
    /// each lobby remains independently toggleable thereafter. Blind
    /// (Reveal setup off) until the user picks otherwise.
    #[serde(default = "default_true")]
    pub last_blind_setup: bool,
    /// Spectate tab: "Don't allow spectators" (keeps this player's
    /// matches out of the public list; they can still be watched with
    /// their code), and what viewers may see of this player's screens
    /// without and with this player's password (see
    /// `sango_net_protocol::control::Spectators`). The password itself
    /// is made fresh for every match, so it isn't stored.
    #[serde(default)]
    pub spectate_dont_allow: bool,
    #[serde(default = "default_spectate_public_preset")]
    pub spectate_public_preset: sango_net_protocol::control::SpectatorPreset,
    #[serde(default = "default_spectate_password_preset")]
    pub spectate_password_preset: sango_net_protocol::control::SpectatorPreset,
    /// What spectators without the password see, item by item
    /// (`sango_match::spectator` bits): set by the preset, then each
    /// advanced toggle. `None`: the preset's.
    #[serde(default)]
    pub spectate_public_shown: Option<u32>,
    /// The same for spectators with the password. `None`: the password
    /// preset's.
    #[serde(default)]
    pub spectate_password_shown: Option<u32>,
    /// Watching: a player's hidden Noise number shows as its range
    /// ("<50%", "<200%", ">200%") rather than question marks. Replaced
    /// by `spectate_hidden_noise`, which starts from it.
    #[serde(default)]
    pub spectate_noise_ranges: bool,
    /// Watching: what stands where a hidden Noise number would.
    #[serde(default)]
    pub spectate_hidden_noise: Option<sango_match::spectator::HiddenNoise>,
    /// Slide the opponent's setup drawer open automatically at PvP
    /// match start (when they haven't blinded their setup). Off, the
    /// drawer starts closed and the edge handle is the invitation.
    /// Sampled once when the session is installed; the drawer stays
    /// freely toggleable afterwards.
    #[serde(default)]
    pub show_opponent_setup: bool,

    /// Star Force 3: feed both players' buttons straight into the
    /// battle, skipping the game's own two-frame wireless input delay.
    /// Both players must have the same setting. Applied at launch and
    /// on change, for matches started afterwards.
    #[serde(default = "default_true")]
    pub sf3_direct_input: bool,

    /// Star Force 3 in single player: boot with the "Faster battle input"
    /// edit, so a local battle acts on this frame's buttons instead of
    /// last frame's. Sampled when a single-player session starts.
    #[serde(default = "default_true")]
    pub sf3_solo_input: bool,

    /// User-editable input bindings (keyboard + gamepad). See
    /// [`crate::platform::input::Mapping::default`] for the
    /// out-of-the-box layout. Each GBA key can have multiple bindings.
    pub input_mapping: crate::platform::input::Mapping,

    /// Replay-viewer preference: temporarily run at least 2× while either
    /// player is in the custom screen.
    pub replay_custom_screen_speedup: bool,

    /// Replay-viewer preference: when a queued replay finishes, start the
    /// next one automatically. Off leaves the finished replay parked on its
    /// last frame; the skip button still advances by hand.
    pub replay_autoplay_queue: bool,
    /// Per package name: the newest version whose README or changes the
    /// player was shown on picking it, and whether they asked not to be
    /// shown them again ("Don't show again").
    pub package_notes: std::collections::BTreeMap<String, PackageNotes>,
}

/// What a package's README / CHANGELOG popup remembers (see
/// [`Config::package_notes`]).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct PackageNotes {
    pub seen: Option<semver::Version>,
    pub silenced: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            library: sango_library::config::Config::default(),
            nickname: None,
            show_first_launch: false,
            language: default_language(),
            streamer_mode: false,
            theme: ThemeMode::default(),
            accent: AccentColor::GutsManYellow,
            firmware_color: None,
            enable_patch_autoupdate: true,
            video_filter: String::new(),
            fractional_scaling: false,
            ds_display: DsDisplay {
                layout: ds_layout::LayoutType::Horizontal,
                gap: 8,
                sizing: ds_layout::Sizing::EmphasizeTop,
                ..DsDisplay::default()
            },
            ds_display_for: [None; 4],
            ds_display_hidden: [None; 2],
            ds_display_joint: None,
            ds_custom_top: default_ds_custom_top(),
            ds_custom_bottom: default_ds_custom_bottom(),
            ds_edit_mode: DsEditMode::Manual,
            ds_rendering: DsRendering::default(),
            replay_view_rendering: DsRendering::default(),
            replay_export_rendering: DsRendering::default(),
            replay_export_layout: ReplayExportLayout::default(),
            replay_export_scale: default_replay_export_scale(),
            replay_export_encoding: Default::default(),
            replay_export_inputs: false,
            replay_export_input_players: [true; 2],
            replay_export_custom_speedup: false,
            replay_export_no_battle_music: false,
            replay_export_advanced: false,
            replay_export_skip_custom: SkipCustomScreen::default(),
            replay_export_pov: false,
            replay_export_pads: [None; 2],
            replay_export_pov_place: None,
            replay_export_audio: Default::default(),
            replay_input_pads: [None; 2],
            replay_input_players: [true; 2],
            vsync: false,
            ds_screen_stacking: None,
            ds_primary_screen: None,
            netgraph_moves_screen: false,
            hide_netgraph: false,
            show_debug_tab: false,
            net_sim_tester: false,
            sf3_sim15: false,
            hold_guessed_frames: false,
            show_fps: false,
            game_window: GameWindow::Main,
            game_window_places: Default::default(),
            fast_vsync: false,
            show_replay_inputs: false,
            show_replay_pov: true,
            replay_pov_place: None,
            opponent_view: OpponentView::Off,
            live_opponent_view: default_live_opponent_view(),
            pvp_setup_pane_widths: default_setup_pane_widths(),
            enable_updater: true,
            allow_prerelease_upgrades: false,
            last_window_size: None,
            last_window_maximized: false,
            window_geometry_unverified: false,
            last_window_position: None,
            fullscreen: true,
            ui_scale: default_ui_scale(),
            volume: default_volume(),
            keep_audio_pitch: true,
            low_latency_audio: false,
            sf3_no_battle_music: false,
            frame_delay: default_frame_delay(),
            relay_mode: RelayMode::default(),
            last_blind_setup: true,
            spectate_dont_allow: false,
            spectate_public_preset: default_spectate_public_preset(),
            spectate_password_preset: default_spectate_password_preset(),
            spectate_public_shown: None,
            spectate_password_shown: None,
            spectate_noise_ranges: false,
            spectate_hidden_noise: None,
            show_opponent_setup: true,
            sf3_direct_input: true,
            sf3_solo_input: true,
            input_mapping: crate::platform::input::Mapping::default(),
            replay_custom_screen_speedup: false,
            replay_autoplay_queue: true,
            package_notes: std::collections::BTreeMap::new(),
        }
    }
}

impl std::ops::Deref for Config {
    type Target = sango_library::config::Config;
    fn deref(&self) -> &Self::Target {
        &self.library
    }
}

impl std::ops::DerefMut for Config {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.library
    }
}


impl Config {
    /// Every configuration's screen settings.
    pub fn ds_displays(&self) -> DsDisplays {
        // An older build's Hybrid layout reads as Hybrid mode.
        let own = |key: DsLayoutKey| {
            match key.stored() {
                None => Some(self.ds_display),
                Some(i) => self.ds_slot(i),
            }
            .map(DsDisplay::migrated)
        };
        let mut all = [self.ds_display.migrated(); DS_CONFIGURATIONS];
        // Those that follow Playing's first, then those that follow them.
        for hidden in [false, true] {
            for (i, key) in DsLayoutKey::ALL.iter().enumerate() {
                if key.hidden == hidden {
                    all[i] = own(*key).unwrap_or_else(|| key.following(all[key.follows().index()]));
                }
                // Older builds only offered Top only there: the sizings
                // that place one screen (or guess) are Even's.
                if key.joint() {
                    all[i].sizing = joint_sizing(all[i].sizing);
                }
            }
        }
        DsDisplays(all)
    }

    /// One configuration's screen settings.
    pub fn display(&self, key: DsLayoutKey) -> DsDisplay {
        self.ds_displays().get(key)
    }

    /// Sets one configuration's screen settings. The others keep theirs
    /// (one still following Playing's gets a copy first).
    pub fn set_display(&mut self, key: DsLayoutKey, display: DsDisplay) {
        // Those following Playing's keep what they showed (both consoles
        // with Emphasize top); one with the bottom screens hidden goes on
        // following its own (the same settings, the top screens alone)
        // until it is changed itself.
        let before = self.ds_displays();
        for k in DsLayoutKey::ALL {
            if let Some(i) = k.stored().filter(|_| k.follows() == key && !k.hidden) {
                self.ds_slot_mut(i).get_or_insert(before.get(k));
            }
        }
        match key.stored() {
            None => self.ds_display = display,
            Some(i) => *self.ds_slot_mut(i) = Some(display),
        }
    }

    /// A configuration's own settings by [`DsLayoutKey::stored`].
    fn ds_slot(&self, i: usize) -> Option<DsDisplay> {
        match i {
            0..4 => self.ds_display_for[i],
            4 => self.ds_display_hidden[0],
            _ => self.ds_display_joint.or_else(|| self.ds_display_hidden[1].map(older_joint)),
        }
    }

    fn ds_slot_mut(&mut self, i: usize) -> &mut Option<DsDisplay> {
        match i {
            0..4 => &mut self.ds_display_for[i],
            4 => &mut self.ds_display_hidden[0],
            _ => &mut self.ds_display_joint,
        }
    }
}

impl Config {
    pub(crate) fn pick_default_firmware_color(&mut self) -> bool {
        use rand::Rng as _;
        use sango_net_protocol::control::DS_FIRMWARE_COLOR_COUNT;
        if self.firmware_color.is_some_and(|color| color < DS_FIRMWARE_COLOR_COUNT) {
            return false;
        }
        self.firmware_color = Some(rand::thread_rng().gen_range(0..DS_FIRMWARE_COLOR_COUNT));
        true
    }

    /// Whether the first-launch setup screen covers the app: always
    /// before a nickname is set, and again while the Settings tick
    /// asks for it.
    pub fn shows_first_launch(&self) -> bool {
        self.nickname.is_none() || self.show_first_launch
    }

    /// Where the crash supervisor rotates its session logs.
    pub fn logs_path(&self) -> std::path::PathBuf {
        self.data_path.join("logs")
    }

    pub fn load_or_create() -> Self {
        let Some(path) = config_path() else {
            log::warn!("could not resolve config dir, using defaults");
            return Self::default();
        };
        let mut config = sango_library::config::load_json_or_create(crate::library::storage(), &path, Self::defaults);
        // Host locations aren't persisted (see `cache_dir`), so bind
        // them on every load rather than only on a fresh default.
        config.library.cache_dir = cache_dir();
        config.library.bundled_mods_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("mods")));
        config.carry_over_ds_arrangement();
        config
    }

    /// An old config's DS arrangement as a [`DsDisplay`]: side by side
    /// stays side by side, "primary screen only" becomes that screen
    /// only, and the touch screen leading becomes a swap.
    fn carry_over_ds_arrangement(&mut self) {
        let (stacking, primary) = (self.ds_screen_stacking.take(), self.ds_primary_screen.take());
        if stacking.is_none() && primary.is_none() {
            return;
        }
        let touch_first = primary == Some(DsPrimaryScreen::Touch);
        let mut display = DsDisplay::default();
        match stacking.unwrap_or_default() {
            DsScreenStacking::Vertical => {}
            DsScreenStacking::Horizontal => display.layout = ds_layout::LayoutType::Horizontal,
            DsScreenStacking::PrimaryOnly => {
                display.sizing = if touch_first {
                    ds_layout::Sizing::BottomOnly
                } else {
                    ds_layout::Sizing::TopOnly
                };
            }
        }
        display.swap = touch_first && stacking != Some(DsScreenStacking::PrimaryOnly);
        self.ds_display = display;
    }

    /// Defaults with this platform's directories filled in.
    fn defaults() -> Self {
        let mut config = Self {
            library: sango_library::config::Config {
                cache_dir: cache_dir(),
                ..sango_library::config::Config::with_data_path(default_data_path())
            },
            ..Self::default()
        };
        // A new setup's screen sizing fits the monitor (fullscreen).
        config.ds_display = new_ds_display(crate::platform::primary_monitor_size());
        if config.ds_display.sizing == ds_layout::Sizing::Custom {
            config.ds_custom_top = format!("{}", config.ds_display.custom_top);
            config.ds_custom_bottom = format!("{}", config.ds_display.custom_bottom);
        }
        config
    }

    /// A configuration's screen settings as a new setup has them, on a
    /// monitor of `monitor` (physical pixels): what the screen editor's
    /// Reset goes back to.
    pub fn default_display(key: DsLayoutKey, monitor: Option<(u32, u32)>) -> DsDisplay {
        let config = Self {
            ds_display: new_ds_display(monitor),
            ..Self::default()
        };
        config.display(key)
    }

    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = config_path() else {
            return Err(std::io::Error::other("no config dir"));
        };
        sango_library::config::save_json(crate::library::storage(), &path, self)
    }
}

/// Debounced background writer for [`Config`]. The UI thread queues a
/// snapshot on every change ([`write`](Self::write)); a dedicated thread
/// coalesces bursts down to the newest snapshot and does the disk write,
/// so rapid selection changes cost one write and the render thread never
/// blocks on I/O. All writes happen on the one thread, so an older
/// snapshot can never land after a newer one.
pub struct Writer {
    tx: Option<std::sync::mpsc::Sender<Config>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Writer {
    pub fn new() -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<Config>();
        let thread = std::thread::Builder::new()
            .name("config-writer".to_string())
            .spawn(move || {
                while let Ok(mut config) = rx.recv() {
                    // Coalesce a burst into its newest snapshot.
                    while let Ok(newer) = rx.try_recv() {
                        config = newer;
                    }
                    if let Err(e) = config.save() {
                        log::error!("failed to save config: {e}");
                    }
                }
            })
            .expect("spawn config writer");
        Self {
            tx: Some(tx),
            thread: Some(thread),
        }
    }

    pub fn write(&self, config: Config) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(config);
        }
    }

    /// Drain the queue and stop the thread — called before exit so the
    /// final write (window geometry, last selection) is on disk before
    /// the process ends. Idempotent; `write` after `flush` is a no-op.
    pub fn flush(&mut self) {
        self.tx = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.flush();
    }
}

/// The platform config directory Sango stores `config.json` under:
/// `%APPDATA%\Sango` on Windows, `~/.config/Sango` on Linux and
/// `~/Library/Application Support/Sango` on macOS. `None` only when the
/// OS user-dirs lookup fails, the same degraded case
/// [`Config::load_or_create`] already tolerates.
pub fn config_dir() -> Option<std::path::PathBuf> {
    directories_next::BaseDirs::new().map(|b| b.config_dir().join(DATA_DIR_NAME))
}

/// The platform cache directory (`%LOCALAPPDATA%\Sango` on Windows,
/// `~/.cache/Sango` on Linux, `~/Library/Caches/Sango` on macOS) for
/// derived data the app can always recompute.
fn cache_dir() -> Option<std::path::PathBuf> {
    directories_next::BaseDirs::new().map(|b| b.cache_dir().join(DATA_DIR_NAME))
}

/// Where a fresh install puts its data: `%APPDATA%\Sango` on Windows,
/// `~/.local/share/Sango` (`$XDG_DATA_HOME`) on Linux and
/// `~/Library/Application Support/Sango` on macOS. An existing config
/// keeps the `data_path` it saved, so this only picks a new install's
/// folder. Falls back to `./sango-data` if the lookup fails, so the app
/// still runs in degraded form rather than panicking.
fn default_data_path() -> std::path::PathBuf {
    directories_next::BaseDirs::new()
        .map(|b| b.data_dir().join(DATA_DIR_NAME))
        .unwrap_or_else(|| std::path::PathBuf::from("./sango-data"))
}

fn config_path() -> Option<std::path::PathBuf> {
    config_dir().map(|d| d.join(FILE_NAME))
}

#[cfg(test)]
mod tests {

    /// Each Custom Screen is cut from the delay after it opens to the
    /// lead before it closes; one too short for both is left whole.
    #[test]
    fn skip_custom_screen_cuts_between_the_delay_and_the_lead() {
        let skip = SkipCustomScreen {
            on: true,
            delay: 1.0,
            lead: 0.5,
            first_delay: 2.0,
            wait_ok: false,
        };
        // The round's first one waits the first delay; a later round's
        // first one too.
        assert_eq!(
            skip.cuts(&[(100, 1000), (1100, 2000), (2100, 2180), (5000, 6000)], &[0, 4000]),
            vec![(100, 220, 970), (1100, 1160, 1970), (5000, 5120, 5970)]
        );
        assert!(SkipCustomScreen { on: false, ..skip }.cuts(&[(100, 1000)], &[0]).is_empty());
    }

    use super::*;
    use sango_library::config::DEFAULT_MATCHMAKING_ENDPOINT;

    /// A `config.json` as the single-struct config wrote it, every key
    /// present and every value off its default, so a key either half
    /// stops reading shows up as a changed value on the way back out.
    fn every_key() -> serde_json::Value {
        // Apart: one macro this deep overflows its recursion limit.
        let placements = serde_json::json!({
            "matches": {"top": {"x": 0.0, "y": 0.5, "scale": 2.0}, "bottom": {"x": 1.0, "y": 1.0, "scale": 1.5}},
            "replays": null,
            "spectating": null,
            "replays_both": [
                {"top": {"x": 0.0, "y": 0.0, "scale": 2.0}, "bottom": {"x": 0.0, "y": 1.0, "scale": 2.0}},
                {"top": {"x": 1.0, "y": 0.0, "scale": 2.0}, "bottom": {"x": 1.0, "y": 1.0, "scale": 2.0}},
            ],
            "spectating_both": null,
        });
        let mut every = serde_json::json!({
            "nickname": "someone",
            "show_first_launch": true,
            "language": "ja-JP",
            "streamer_mode": true,
            "theme": "Light",
            "accent": "RollPink",
            "firmware_color": 13,
            "data_path": "/home/someone/Tango",
            "matchmaking_endpoint": "wss://example.invalid/mm",
            "spectate_endpoint": "wss://example.invalid/spectate",
            "spectate_noise_ranges": true,
            "spectate_public_shown": 1023,
            "mod_list": "",
            "main_mod_list": "off",
            "enable_patch_autoupdate": false,
            "video_filter": "hq3x",
            "fractional_scaling": true,
            "ds_display": {
                "layout": "Hybrid",
                "rotation": "Deg90",
                "gap": 8,
                "sizing": "EmphasizeBottom",
                "swap": true,
                "swap_emphasis": true,
                "aspect_top": "Wide16x9",
                "aspect_bottom": "Ds3",
                "filter": true,
                "custom_top": 3.0,
                "custom_bottom": 2.0,
            },
            "ds_custom_top": "3",
            "ds_custom_bottom": "2",
            "ds_rendering": {
                "renderer": "OpenGlCompute",
                "scale": 5,
                "hires_coordinates": false,
                "better_polygons": true,
            },
            "replay_view_rendering": {
                "renderer": "OpenGl",
                "scale": 3,
                "hires_coordinates": true,
                "better_polygons": false,
            },
            "replay_export_rendering": {
                "renderer": "OpenGlCompute",
                "scale": 4,
                "hires_coordinates": true,
                "better_polygons": false,
            },
            "replay_export_layout": {
                "size": [1920, 1080],
                "display": {
                    "layout": "Horizontal",
                    "rotation": "Deg0",
                    "gap": 2,
                    "sizing": "Auto",
                    "swap": false,
                    "swap_emphasis": false,
                    "aspect_top": "Native",
                    "aspect_bottom": "Native",
                    "filter": true,
                    "custom_top": 3.0,
                    "custom_bottom": 2.0,
                },
                "integer": false,
                "opponent": "PictureInPicture",
                "pip_made_in": [1920.0, 1000.0],
            },
            "replay_export_scale": 2,
            "replay_export_encoding": { "quality": "Lossless", "speed": "SmallerFile", "color": "Editing" },
            "replay_export_inputs": true,
            "replay_export_input_players": [false, true],
            "replay_export_custom_speedup": true,
            "replay_export_no_battle_music": true,
            "replay_export_advanced": true,
            "replay_export_skip_custom": { "on": true, "delay": 0.25, "lead": 2.5, "first_delay": 3.0, "wait_ok": true },
            "replay_export_pov": true,
            "replay_export_pads": [null, { "x": 0.25, "y": 0.75, "scale": 1.5 }],
            "replay_export_pov_place": { "x": 0.5, "y": 0.0, "scale": 1.0 },
            "replay_export_audio": "SeparateTracks",
            "replay_input_pads": [{ "x": 0.25, "y": 0.5, "scale": 1.5 }, null],
            "replay_input_players": [true, false],
            "vsync": true,
            "netgraph_moves_screen": true,
            "hide_netgraph": true,
            "show_fps": true,
            "game_window": "TwoWindows",
            "game_window_places": [{ "position": [-1900.0, 40.0], "size": [800.0, 600.0], "fullscreen": true }, { "position": null, "size": null, "fullscreen": false }],
            "net_sim_tester": true,
            "sf3_sim15": true,
            "hold_guessed_frames": true,
            "fast_vsync": true,
            "show_replay_inputs": true,
            "show_replay_pov": false,
            "replay_pov_place": { "x": 0.5, "y": 0.25, "scale": 1.0 },
            "opponent_view": "StackVertically",
            "live_opponent_view": "PictureInPicture",
            "pvp_setup_pane_widths": [300.0, 512.5],
            "enable_updater": false,
            "allow_prerelease_upgrades": true,
            "last_game": ["sf3", 1],
            "last_family": "sf3",
            "last_save_per_family": { "sf3": "saves/black_ace.sav" },
            "last_save_per_version": { "sf3/0": "saves/red_joker.sav", "sf3/1": "saves/black_ace.sav" },
            "last_mods_per_version": { "sf3/1": [["sf3_jp_sound", "1.0.0"]] },
            "save_file_per_save": { "saves/black_ace.sav": 1 },
            "last_match_type_per_family": { "sf3": [1, 0] },
            "favorite_patches": ["sf3_pvp"],
            "last_window_size": [1280.0, 720.0],
            "last_window_maximized": true,
            "window_geometry_unverified": true,
            "last_window_position": [-1920.0, 0.0],
            "fullscreen": true,
            "ui_scale": 1.25,
            "volume": 0.5,
            "keep_audio_pitch": false,
            "low_latency_audio": true,
            "sf3_no_battle_music": true,
            "frame_delay": 7,
            "relay_mode": "Never",
            "last_blind_setup": true,
            "spectate_dont_allow": true,
            "spectate_public_preset": "ShowHand",
            "spectate_password_preset": "ShowEverything",
            "spectate_password_shown": null,
            "spectate_hidden_noise": null,
            "show_opponent_setup": true,
            "sf3_direct_input": false,
            "sf3_solo_input": false,
            "input_mapping": serde_json::to_value(crate::platform::input::Mapping::default()).unwrap(),
            "replay_custom_screen_speedup": true,
            "replay_autoplay_queue": false,
            "show_debug_tab": true,
            "package_notes": { "sf3_pvp": { "seen": "1.1.0", "silenced": true } },
        });
        every["ds_display"]["placements"] = placements;
        every["ds_edit_mode"] = serde_json::json!("Interactive");
        let mut replays = every["ds_display"].clone();
        replays["layout"] = serde_json::json!("Custom");
        replays["pip"] = serde_json::json!({"x": 0.25, "y": 0.75, "scale": 2.0});
        every["ds_display_for"] = serde_json::json!([replays.clone(), null, null, null]);
        every["ds_display_hidden"] = serde_json::json!([null, replays]);
        every
    }

    /// Splitting the settings model into a library half and a frontend
    /// half must not change what lands on disk: a full config loads into
    /// the two halves and writes back out as the same flat object, key
    /// for key and value for value.
    #[test]
    fn smart_default_at_1440p_is_six_and_three() {
        // The new-setup DS arrangement: side by side, an 8 px gap.
        let display = Config::default().ds_display;
        assert_eq!(smart_custom_sizes(2560.0, 1440.0, &display), Some((6.0, 3.0)));
        // Emphasize top's 5 and 2 is within 2.5x: kept.
        assert_eq!(smart_custom_sizes(1920.0, 1080.0, &display), None);
    }

    /// Playing's 1440p default (Custom 6 and 3) on a fresh config.
    fn smart_1440p() -> Config {
        let mut c = Config::default();
        c.ds_display.sizing = ds_layout::Sizing::Custom;
        c.ds_display.custom_top = 6.0;
        c.ds_display.custom_bottom = 3.0;
        c
    }

    #[test]
    fn both_consoles_default_to_emphasize_top() {
        let c = smart_1440p();
        let playing = c.ds_display;
        for context in [DsLayoutContext::Replays, DsLayoutContext::Spectating] {
            let both = c.display(DsLayoutKey::both(context));
            assert_eq!(both.sizing, ds_layout::Sizing::EmphasizeTop);
            // Everything else still Playing's.
            assert_eq!(DsDisplay { sizing: playing.sizing, ..both }, playing);
            // One console (and so the picture-in-picture) keeps Playing's.
            assert_eq!(c.display(DsLayoutKey::one(context)), playing);
        }
        // Both top screens as one console's two: even.
        let both_hidden = DsLayoutKey::both(DsLayoutContext::Spectating).with_hidden(true);
        assert_eq!(c.display(both_hidden).sizing, ds_layout::Sizing::Even);
        assert_eq!(c.display(DsLayoutKey::one(DsLayoutContext::Spectating).with_hidden(true)), playing);
        // Nothing is written while they follow.
        let json = serde_json::to_value(&c).unwrap();
        assert_eq!(json["ds_display_for"], serde_json::json!([null, null, null, null]));
    }

    /// An older build's Hybrid layout reads as Natural with Hybrid mode
    /// on, and is written back as it was until changed.
    #[test]
    fn a_stored_hybrid_layout_reads_as_hybrid_mode() {
        let mut every = every_key();
        assert_eq!(every["ds_display"]["layout"], serde_json::json!("Hybrid"));
        every["ds_display_for"][0]["layout"] = serde_json::json!("Hybrid");
        let c: Config = serde_json::from_value(every.clone()).unwrap();
        for key in DsLayoutKey::ALL {
            let d = c.display(key);
            assert_ne!(d.layout, ds_layout::LayoutType::Hybrid, "{key:?}");
        }
        let playing = c.display(DsLayoutKey::one(DsLayoutContext::Matches));
        assert_eq!((playing.layout, playing.hybrid), (ds_layout::LayoutType::Natural, true));
        let replays = c.display(DsLayoutKey::one(DsLayoutContext::Replays));
        assert_eq!((replays.layout, replays.hybrid), (ds_layout::LayoutType::Natural, true));
        assert_eq!(serde_json::to_value(&c).unwrap(), every);
        // Hybrid mode is written only when on.
        let mut d = DsDisplay::default();
        assert!(serde_json::to_value(d).unwrap().get("hybrid").is_none());
        d.hybrid = true;
        assert_eq!(serde_json::to_value(d).unwrap()["hybrid"], serde_json::json!(true));
        let back: DsDisplay = serde_json::from_value(serde_json::to_value(d).unwrap()).unwrap();
        assert_eq!(back, d);
    }

    /// A large copy's place kept from before is no place while Hybrid
    /// mode is off: "Swap screens" trades the two screens' spots again,
    /// and the copy isn't kept.
    #[test]
    fn a_kept_large_copy_is_left_out_while_hybrid_mode_is_off() {
        let key = DsLayoutKey::one(DsLayoutContext::Matches);
        let at = |x, y| ds_layout::ScreenPlace { x, y, scale: 2.0 };
        let three = ds_layout::Placement {
            hybrid: Some(at(0.5, 0.5)),
            ..ds_layout::Placement::new(at(0.0, 0.0), at(1.0, 1.0))
        };
        let mut d = DsDisplay {
            layout: ds_layout::LayoutType::Custom,
            hybrid: true,
            ..DsDisplay::default()
        };
        d.set_placements(key, Some(&[three]));
        d.swap = true;
        // On: "Swap screens" picks the copy's screen, the spots kept.
        assert_eq!(d.placement(key, 0), Some(three));
        // Off: two screens, their spots traded.
        d.hybrid = false;
        let p = d.placement(key, 0).unwrap();
        assert_eq!(p.hybrid, None);
        assert_eq!(((p.top.x, p.top.y), (p.bottom.x, p.bottom.y)), ((1.0, 1.0), (0.0, 0.0)));
        assert_eq!(d.placements_of(key), Some(vec![p]));
        // Kept so, the copy left out.
        d.set_placements(key, Some(&[p]));
        assert_eq!(d.placements.get(key, 0).unwrap().hybrid, None);
        assert_eq!(d.placement(key, 0), Some(p));
    }

    #[test]
    fn joint_default_is_even_natural() {
        let mut c = smart_1440p();
        let both = DsLayoutKey::both(DsLayoutContext::Spectating);
        let mut d = c.display(both);
        d.layout = ds_layout::LayoutType::Hybrid;
        d.swap = true;
        d.swap_emphasis = true;
        d.gap = 12;
        d.aspect_top = ds_layout::Aspect::Wide16x9;
        d.custom_top = 4.0;
        c.set_display(both, d);
        let joint = both.with_hidden(true);
        let one_hidden = DsLayoutKey::one(DsLayoutContext::Spectating).with_hidden(true);
        assert!(joint.joint() && !both.joint() && !one_hidden.joint());
        let j = c.display(joint);
        assert_eq!(j.layout, ds_layout::LayoutType::Natural);
        assert_eq!(j.sizing, ds_layout::Sizing::Even);
        assert!(!j.swap && !j.swap_emphasis);
        // The rest followed: one aspect and size for both top screens.
        assert_eq!(j.gap, 12);
        assert_eq!((j.aspect_top, j.aspect_bottom), (ds_layout::Aspect::Wide16x9, ds_layout::Aspect::Wide16x9));
        assert_eq!((j.custom_top, j.custom_bottom), (4.0, 4.0));
        // Nothing written for it while it follows.
        assert_eq!(c.ds_display_hidden, [None; 2]);
        assert_eq!(c.ds_display_joint, None);
        // Its own, saved apart from where older builds kept theirs.
        let mut own = j;
        own.sizing = ds_layout::Sizing::EmphasizeBottom;
        own.swap = true;
        c.set_display(joint, own);
        assert_eq!(c.ds_display_hidden, [None; 2]);
        assert_eq!(c.display(joint), own);
        let back: Config = serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
        assert_eq!(back.display(joint), own);
    }

    /// An older build's own settings for both bottom screens hidden are
    /// a copy of those with them shown: what meant nothing there (each
    /// console drew its own top screen in its half) doesn't now lay the
    /// two top screens out uneven, swapped or in a fixed stacking.
    #[test]
    fn an_older_joint_copy_starts_as_a_new_one() {
        let mut c = smart_1440p();
        let joint = DsLayoutKey::both(DsLayoutContext::Spectating).with_hidden(true);
        let older = DsDisplay {
            layout: ds_layout::LayoutType::Vertical,
            sizing: ds_layout::Sizing::Custom,
            swap: true,
            swap_emphasis: true,
            gap: 12,
            aspect_top: ds_layout::Aspect::Wide16x9,
            ..c.ds_display
        };
        c.ds_display_hidden[1] = Some(older);
        let j = c.display(joint);
        assert_eq!(j.layout, ds_layout::LayoutType::Natural);
        assert_eq!(j.sizing, ds_layout::Sizing::Even);
        assert!(!j.swap && !j.swap_emphasis);
        // What it set that still means the same stays.
        assert_eq!(j.gap, 12);
        assert_eq!((j.aspect_top, j.aspect_bottom), (ds_layout::Aspect::Wide16x9, ds_layout::Aspect::Wide16x9));
        // Top only (all older builds offered) is even too.
        c.ds_display_hidden[1] = Some(DsDisplay {
            sizing: ds_layout::Sizing::TopOnly,
            ..older
        });
        assert_eq!(c.display(joint).sizing, ds_layout::Sizing::Even);
        // A Custom layout keeps its places: each console's top screen's.
        let at = |x: f32| ds_layout::ScreenPlace { x, y: 0.5, scale: 2.0 };
        let mut custom = DsDisplay {
            layout: ds_layout::LayoutType::Custom,
            ..older
        };
        let one = |x: f32| ds_layout::Placement::new(at(x), at(x));
        custom.placements.spectating_both_hidden = Some([one(0.0), one(1.0)]);
        c.ds_display_hidden[1] = Some(custom);
        let j = c.display(joint);
        assert_eq!(j.layout, ds_layout::LayoutType::Custom);
        assert_eq!(j.placement(joint, 0).map(|p| (p.top.x, p.bottom.x)), Some((0.0, 1.0)));
        // Once changed here, its own is read, the older copy left as it
        // was for older builds.
        let mut own = j;
        own.sizing = ds_layout::Sizing::EmphasizeTop;
        c.set_display(joint, own);
        assert_eq!(c.display(joint).sizing, ds_layout::Sizing::EmphasizeTop);
        assert_eq!(c.ds_display_hidden[1], Some(custom));
    }

    #[test]
    fn joint_places_round_trip_and_swap() {
        use ds_layout::{Placement, ScreenPlace};
        let joint = DsLayoutKey::both(DsLayoutContext::Spectating).with_hidden(true);
        let at = |x: f32, scale: f32| ScreenPlace { x, y: 0.5, scale };
        let j = Placement {
            top: at(0.0, 3.0),
            bottom: at(1.0, 2.0),
            made_in: Some((1920.0, 1080.0)),
            hybrid: None,
        };
        let mut d = DsDisplay::default();
        d.set_placements(joint, Some(&[j]));
        // Kept as each console's top screen, as older builds read them.
        let [a, b] = d.placements.spectating_both_hidden.unwrap();
        assert_eq!((a.top, b.top), (j.top, j.bottom));
        assert_eq!((a.made_in, b.made_in), (j.made_in, j.made_in));
        assert_eq!(d.placement(joint, 0), Some(j));
        assert_eq!(d.placement(joint, 1), None);
        assert_eq!(d.placements_of(joint), Some(vec![j]));
        // Swaps trade the consoles' spots and sizes; set as drawn, they
        // read back the same.
        d.swap = true;
        d.swap_emphasis = true;
        let drawn = d.placement(joint, 0).unwrap();
        assert_eq!((drawn.top.x, drawn.top.scale), (1.0, 2.0));
        assert_eq!((drawn.bottom.x, drawn.bottom.scale), (0.0, 3.0));
        d.set_placements(joint, Some(&[drawn]));
        assert_eq!(d.placements.joint(), Some(j));
        d.set_placements(joint, None);
        assert_eq!(d.placements.spectating_both_hidden, None);
    }

    #[test]
    fn a_playing_change_freezes_both_at_emphasize_top() {
        let mut c = smart_1440p();
        let matches = DsLayoutKey::one(DsLayoutContext::Matches);
        let mut m = c.display(matches);
        m.gap = 16;
        c.set_display(matches, m);
        for i in [1, 3] {
            let kept = c.ds_display_for[i].expect("frozen when Playing's changed");
            assert_eq!(kept.sizing, ds_layout::Sizing::EmphasizeTop);
            assert_eq!(kept.gap, 8);
        }
        assert_eq!(c.ds_display_for[0].map(|d| d.sizing), Some(ds_layout::Sizing::Custom));
        assert_eq!(c.display(DsLayoutKey::both(DsLayoutContext::Replays)).gap, 8);
    }

    #[test]
    fn a_both_configuration_of_its_own_keeps_its_sizing() {
        let mut c = smart_1440p();
        let replays_both = DsLayoutKey::both(DsLayoutContext::Replays);
        let mut d = c.display(replays_both);
        d.sizing = ds_layout::Sizing::Custom;
        c.set_display(replays_both, d);
        assert_eq!(c.display(replays_both).sizing, ds_layout::Sizing::Custom);
        // A saved one (older configs' too) is read as it is.
        let back: Config = serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
        assert_eq!(back.display(replays_both).sizing, ds_layout::Sizing::Custom);
    }

    /// Why: in half a 1440p pane side by side, Playing's 6 and 3 shrink
    /// to an even 2 and 2; Emphasize top keeps the top screen large.
    #[test]
    fn emphasize_top_fits_half_a_1440p_pane() {
        let display = Config::default().ds_display;
        let scales = |sizing, custom| {
            let laid = ds_layout::setup(
                1270.0,
                1300.0,
                ds_layout::Params {
                    layout: display.layout,
                    rotation: display.rotation,
                    sizing,
                    gap: display.gap,
                    integer: true,
                    swap: display.swap,
                    aspect_top: display.aspect_top,
                    aspect_bottom: display.aspect_bottom,
                    custom,
                    placement: None,
                    hybrid: false,
                },
            );
            (
                laid.screen_scale(ds_layout::Screen::Top).unwrap(),
                laid.screen_scale(ds_layout::Screen::Bottom).unwrap(),
            )
        };
        assert_eq!(scales(ds_layout::Sizing::Custom, Some((6.0, 3.0))), (2.0, 2.0));
        assert_eq!(scales(ds_layout::Sizing::EmphasizeTop, None), (3.0, 1.0));
    }

    #[test]
    fn ds_multiplier_whole_unless_fractional() {
        assert_eq!(parse_ds_multiplier(" 6 ", false), Some(6.0));
        assert_eq!(parse_ds_multiplier("2.5", false), None);
        assert_eq!(parse_ds_multiplier("2.5", true), Some(2.5));
        assert_eq!(parse_ds_multiplier("0", true), None);
        assert_eq!(parse_ds_multiplier("x", true), None);
    }

    #[test]
    fn a_full_config_round_trips_unchanged() {
        let raw = every_key();
        let config: Config = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(serde_json::to_value(&config).unwrap(), raw);
    }

    /// A fresh config writes exactly the keys the single-struct config
    /// did: the library half isn't nested under a `library` key, and
    /// `cache_dir` (a host location, resolved per launch) stays out.
    #[test]
    fn a_default_config_writes_the_same_keys() {
        let keys = |v: &serde_json::Value| {
            v.as_object()
                .expect("config serializes as one object")
                .keys()
                .cloned()
                .collect::<std::collections::BTreeSet<_>>()
        };
        assert_eq!(
            keys(&serde_json::to_value(Config::default()).unwrap()),
            keys(&every_key())
        );
    }

    /// A config file from an older build — missing keys added since —
    /// still loads, with unset fields on both halves at their defaults.
    #[test]
    fn an_old_config_missing_keys_still_loads() {
        let raw = r#"{
            "nickname": "someone",
            "streamer_mode": true,
            "patch_repo": "https://example.invalid/patches",
            "frame_delay": 7,
            "input_mapping": { "keyboard": {} }
        }"#;
        let config: Config = serde_json::from_str(raw).unwrap();
        assert_eq!(config.nickname.as_deref(), Some("someone"));
        assert!(config.streamer_mode);
        assert_eq!(config.frame_delay, 7);
        assert_eq!(config.matchmaking_endpoint, DEFAULT_MATCHMAKING_ENDPOINT);
        assert!(config.enable_patch_autoupdate);
        assert!(config.enable_updater);
        assert!(!config.hide_netgraph);
        assert_eq!(config.ui_scale, 1.0);
        assert_eq!(config.volume, 1.0);
        assert_eq!(config.pvp_setup_pane_widths, [0.0; 2]);
        assert_eq!(config.language, sango_library::lang::FALLBACK_LANG);
        assert_eq!(config.opponent_view, OpponentView::Off);
    }

    #[test]
    fn legacy_names_still_load() {
        let config: Config =
            serde_json::from_value(serde_json::json!({ "show_opponent_pip": true, "accent": "BassGold" })).unwrap();
        assert_eq!(config.opponent_view, OpponentView::PictureInPicture);
        assert_eq!(config.accent, AccentColor::BassPurple);

        let off: Config = serde_json::from_value(serde_json::json!({ "show_opponent_pip": false })).unwrap();
        assert_eq!(off.opponent_view, OpponentView::Off);

        let json = serde_json::to_value(config).unwrap();
        assert_eq!(json.get("opponent_view"), Some(&serde_json::json!("PictureInPicture")));
        assert!(json.get("show_opponent_pip").is_none());
    }

    /// The old two DS settings carry over into the melonDS-style ones.
    #[test]
    fn an_old_ds_arrangement_carries_over() {
        let carried = |raw: serde_json::Value| {
            let mut config: Config = serde_json::from_value(raw).unwrap();
            config.carry_over_ds_arrangement();
            let json = serde_json::to_value(&config).unwrap();
            assert!(json.get("ds_screen_stacking").is_none());
            config.ds_display
        };
        let d = carried(serde_json::json!({ "ds_screen_stacking": "Horizontal", "ds_primary_screen": "Touch" }));
        assert_eq!(d.layout, ds_layout::LayoutType::Horizontal);
        assert!(d.swap);
        let d = carried(serde_json::json!({ "ds_screen_stacking": "PrimaryOnly", "ds_primary_screen": "Touch" }));
        assert_eq!(d.sizing, ds_layout::Sizing::BottomOnly);
        assert!(!d.swap);
        let d = carried(serde_json::json!({}));
        assert_eq!(d, DsDisplay::default());
    }

    #[test]
    fn firmware_color_is_picked_once_for_existing_profiles() {
        let mut config: Config = serde_json::from_str("{}").unwrap();
        assert!(config.pick_default_firmware_color());
        let color = config.firmware_color.unwrap();
        assert_eq!(sango_net_protocol::control::ds_firmware_color(color), Some(color));
        let mut reloaded: Config = serde_json::from_value(serde_json::to_value(config).unwrap()).unwrap();
        assert!(!reloaded.pick_default_firmware_color());
        assert_eq!(reloaded.firmware_color, Some(color));
    }

    #[test]
    fn nickname_limit_counts_unicode_characters() {
        let name = "星".repeat(24);
        assert_eq!(nickname_overflow(&name), None);
        assert_eq!(nickname_overflow(&format!("{name}光")), Some(name.len()));
    }

    #[test]
    fn a_long_saved_nickname_is_shortened_on_load() {
        let name = "星".repeat(24);
        let config: Config = serde_json::from_value(serde_json::json!({ "nickname": format!("{name}光") })).unwrap();
        assert_eq!(config.nickname.as_deref(), Some(name.as_str()));
    }

    /// The export scale is remembered, and a config from before it was
    /// starts at the even 4x.
    #[test]
    fn replay_export_scale_is_kept_and_defaults_to_4() {
        let config: Config = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(config.replay_export_scale, 4);
        assert_eq!(Config::default().replay_export_scale, 4);
        let config: Config = serde_json::from_value(serde_json::json!({ "replay_export_scale": 0 })).unwrap();
        assert_eq!(config.replay_export_scale, 0);
    }

    /// An export layout from before the picture-in-picture's area was
    /// kept reads with none, and none isn't written.
    #[test]
    fn replay_export_pip_area_defaults_to_none() {
        let config: Config =
            serde_json::from_value(serde_json::json!({ "replay_export_layout": { "opponent": "PictureInPicture" } }))
                .unwrap();
        assert_eq!(config.replay_export_layout.pip_made_in, None);
        assert_eq!(config.replay_export_layout.opponent, OpponentView::PictureInPicture);
        let json = serde_json::to_value(ReplayExportLayout::default()).unwrap();
        assert!(json.get("pip_made_in").is_none());
    }

    /// "Match the replay viewer" takes the opponent view and, one
    /// console shown, the Replays settings with their picture-in-picture
    /// place and the area it was set in; the video size stays.
    #[test]
    fn matching_the_viewer_takes_one_console_and_its_pip() {
        let mut c = Config::default();
        c.opponent_view = OpponentView::PictureInPicture;
        let one = DsLayoutKey::one(DsLayoutContext::Replays);
        let mut d = c.display(one);
        d.layout = ds_layout::LayoutType::Horizontal;
        d.gap = 8;
        d.pip = Some(ds_layout::ScreenPlace {
            x: 1.0,
            y: 0.0,
            scale: 3.0,
        });
        c.set_display(one, d);
        c.fractional_scaling = true;
        let mut l = ReplayExportLayout {
            size: Some((1280, 720)),
            ..Default::default()
        };
        assert_eq!(l.match_viewer(&c, (1920.0, 1000.0)), vec![]);
        assert_eq!(l.size, Some((1280, 720)));
        assert_eq!(l.opponent, OpponentView::PictureInPicture);
        assert_eq!(l.display, d);
        assert!(!l.integer);
        assert_eq!(l.pip_made_in, Some((1920.0, 1000.0)));
    }

    /// With both consoles one over the other, the both-consoles settings
    /// come over with the one-console places the viewer's split panes
    /// use; four-screen places and the upscale algorithm are said to be
    /// left out.
    #[test]
    fn matching_the_viewer_takes_both_consoles_and_says_what_it_leaves() {
        let mut c = Config::default();
        c.opponent_view = OpponentView::StackVertically;
        c.video_filter = "hq2x".into();
        let one = DsLayoutKey::one(DsLayoutContext::Replays);
        let both = DsLayoutKey::both(DsLayoutContext::Replays);
        let place = |x| {
            ds_layout::Placement::new(
                ds_layout::ScreenPlace { x, y: 0.0, scale: 2.0 },
                ds_layout::ScreenPlace { x, y: 1.0, scale: 2.0 },
            )
        };
        let mut d1 = c.display(one);
        d1.layout = ds_layout::LayoutType::Custom;
        d1.set_placements(one, Some(&[place(0.25)]));
        c.set_display(one, d1);
        let mut d2 = c.display(both);
        d2.layout = ds_layout::LayoutType::Custom;
        d2.sizing = ds_layout::Sizing::EmphasizeBottom;
        d2.swap = true;
        c.set_display(both, d2);
        let mut l = ReplayExportLayout::default();
        // No four-screen places: the split panes' one-console places.
        assert_eq!(l.match_viewer(&c, (1920.0, 1000.0)), vec![ViewerGap::Effect]);
        assert_eq!(l.opponent, OpponentView::StackVertically);
        assert_eq!(l.display.sizing, ds_layout::Sizing::EmphasizeBottom);
        assert_eq!(l.display.placement(one, 0), d1.placement(one, 0));
        assert_eq!(l.pip_made_in, None);
        d2.set_placements(both, Some(&[place(0.0), place(1.0)]));
        c.set_display(both, d2);
        c.video_filter.clear();
        assert_eq!(l.match_viewer(&c, (1920.0, 1000.0)), vec![ViewerGap::FourScreens]);
        assert_eq!(l.display.placement(one, 0), d1.placement(one, 0));
    }

    /// The encoder choices are remembered; a config from before them,
    /// or one missing a part, gets what renders always used (Standard,
    /// Balanced) with share-safe colour.
    #[test]
    fn replay_export_encoding_is_kept_and_defaults_to_standard() {
        use sango_replay_renderer::{ColorMode, Encoding, Quality, Speed};
        let config: Config = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(config.replay_export_encoding, Encoding::default());
        assert_eq!(
            Encoding::default(),
            Encoding {
                quality: Quality::Standard,
                speed: Speed::Balanced,
                color: ColorMode::ShareSafe
            }
        );
        let config: Config =
            serde_json::from_value(serde_json::json!({ "replay_export_encoding": { "quality": "High" } })).unwrap();
        assert_eq!(
            config.replay_export_encoding,
            Encoding {
                quality: Quality::High,
                ..Encoding::default()
            }
        );
    }

    /// The export's sound is remembered; a config from before it gets
    /// the shown player's console alone.
    #[test]
    fn replay_export_audio_is_kept_and_defaults_to_the_shown_player() {
        use sango_replay_renderer::ExportAudio;
        let config: Config = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(config.replay_export_audio, ExportAudio::ShownPlayer);
        let config: Config = serde_json::from_value(serde_json::json!({ "replay_export_audio": "BothMixed" })).unwrap();
        assert_eq!(config.replay_export_audio, ExportAudio::BothMixed);
    }

    #[test]
    fn an_out_of_range_frame_delay_is_clamped_on_load() {
        let config: Config = serde_json::from_value(serde_json::json!({ "frame_delay": 99 })).unwrap();
        assert_eq!(config.frame_delay, crate::session::pvp::MAX_FRAME_DELAY);
    }

    #[test]
    fn opponent_views_are_saved_by_name_not_by_place() {
        // The menus list Stack vertically first; a saved value keeps its meaning.
        for view in OpponentView::ORDER {
            let json = serde_json::to_string(&view).unwrap();
            assert_eq!(serde_json::from_str::<OpponentView>(&json).unwrap(), view);
        }
        assert_eq!(serde_json::to_string(&OpponentView::StackVertically).unwrap(), "\"StackVertically\"");
        assert_eq!(
            serde_json::from_str::<OpponentView>("\"StackHorizontally\"").unwrap(),
            OpponentView::StackHorizontally
        );
        let config: Config = serde_json::from_value(serde_json::json!({
            "opponent_view": "StackHorizontally",
            "live_opponent_view": "StackVertically",
        }))
        .unwrap();
        assert_eq!(config.opponent_view, OpponentView::StackHorizontally);
        assert_eq!(config.live_opponent_view, OpponentView::StackVertically);
    }
}
