//! A DS's screen settings ([`DsDisplay`]): their layout, the Custom
//! sizing's multipliers, a new setup's sizes for the monitor, and how
//! the picture is rendered ([`DsRendering`]).

use super::{Config, DsLayoutKey, DsPlacements};
use crate::platform::video::ds_layout;
use serde::{Deserialize, Serialize};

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

/// How the screens are set up in Settings > Graphics: with the rows of
/// settings, or in the screens editor.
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
pub(super) fn new_ds_display(monitor: Option<(u32, u32)>) -> DsDisplay {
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
