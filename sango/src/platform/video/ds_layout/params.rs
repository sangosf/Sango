//! The settings a DS's screens are laid out by: the layout, rotation,
//! sizing and aspects, and the Custom layout's screen places.

use super::layout::Layout;
use super::matrix::{down_scale, screen_bounds, share_of_room};

/// How the two screens are placed relative to each other.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum LayoutType {
    /// Top screen above the bottom one, whatever the rotation.
    #[default]
    Natural,
    Vertical,
    Horizontal,
    /// One screen large, both small beside it, the screen gap apart.
    /// Settings no longer offer it (it is Hybrid mode, [`Params::hybrid`]);
    /// an exported video's layout still does.
    Hybrid,
    /// Sango's own: each screen wherever it was dragged, at the size it
    /// was dragged to ([`Placement`], one for matches, one for replays
    /// and one for live spectating).
    Custom,
}

/// Where one screen sits in Sango's Custom layout.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct ScreenPlace {
    /// Where the screen sits across the pane's free room: 0 against the
    /// left edge, 1 against the right one. Kept as a share of the room
    /// left beside the screen, so a screen against an edge stays there
    /// whatever the window's size.
    pub x: f32,
    /// The same, down: 0 against the top edge, 1 against the bottom.
    pub y: f32,
    /// Pane pixels per native pixel (along the screen's height, which no
    /// aspect stretches). Shrunk only as far as the pane needs.
    pub scale: f32,
}

/// One of the places a Custom layout keeps: a screen's own, or Hybrid
/// mode's large copy's.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Spot {
    Top,
    Bottom,
    /// Hybrid mode's large copy of the top screen (of the bottom one
    /// with "Swap screens").
    Large,
}

impl From<Screen> for Spot {
    fn from(screen: Screen) -> Self {
        match screen {
            Screen::Top => Spot::Top,
            Screen::Bottom => Spot::Bottom,
        }
    }
}

impl Spot {
    /// The screen a spot shows: Hybrid mode's large copy is the top
    /// screen's, the bottom one's when `swap`.
    pub fn screen(self, swap: bool) -> Screen {
        match self {
            Spot::Top => Screen::Top,
            Spot::Bottom => Screen::Bottom,
            Spot::Large if swap => Screen::Bottom,
            Spot::Large => Screen::Top,
        }
    }
}

/// Both screens' places in Sango's Custom layout, and Hybrid mode's
/// large copy's.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Placement {
    pub top: ScreenPlace,
    pub bottom: ScreenPlace,
    /// The pane size the places were last set in. In a pane of another
    /// size (a match's netgraph takes height, a window resized), two
    /// screens touching or the screen gap apart there stay so, along
    /// that axis, instead of each moving with its own share.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made_in: Option<(f32, f32)>,
    /// Hybrid mode's large copy of a screen ([`Spot::Large`]), drawn
    /// only with Hybrid mode on; `None` without one (older builds don't
    /// read it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hybrid: Option<ScreenPlace>,
}

impl Placement {
    /// Both places, set in no particular pane.
    pub fn new(top: ScreenPlace, bottom: ScreenPlace) -> Self {
        Self {
            top,
            bottom,
            made_in: None,
            hybrid: None,
        }
    }

    /// The place of `spot`, if it has one (the large copy may not).
    pub fn place(&self, spot: Spot) -> Option<ScreenPlace> {
        match spot {
            Spot::Top => Some(self.top),
            Spot::Bottom => Some(self.bottom),
            Spot::Large => self.hybrid,
        }
    }

    /// The place of `spot`, to change, if it has one.
    pub fn place_mut(&mut self, spot: Spot) -> Option<&mut ScreenPlace> {
        match spot {
            Spot::Top => Some(&mut self.top),
            Spot::Bottom => Some(&mut self.bottom),
            Spot::Large => self.hybrid.as_mut(),
        }
    }

    /// The place of `screen`.
    pub fn get(&self, screen: Screen) -> ScreenPlace {
        match screen {
            Screen::Top => self.top,
            Screen::Bottom => self.bottom,
        }
    }

    /// The place of `screen`, to change.
    pub fn get_mut(&mut self, screen: Screen) -> &mut ScreenPlace {
        match screen {
            Screen::Top => &mut self.top,
            Screen::Bottom => &mut self.bottom,
        }
    }

    /// "Swap screens" and "Swap screen emphasis" in the Custom layout:
    /// the screens trade positions (each keeps its own size), and with
    /// emphasis swapped they trade sizes. Its own inverse. With Hybrid
    /// mode's large copy, "Swap screens" only picks which screen the copy
    /// shows, as in melonDS's Hybrid, so the two keep their positions.
    pub fn swapped(self, swap: bool, emphasis: bool) -> Self {
        let (mut top, mut bottom) = (self.top, self.bottom);
        if swap && self.hybrid.is_none() {
            std::mem::swap(&mut top.x, &mut bottom.x);
            std::mem::swap(&mut top.y, &mut bottom.y);
        }
        if emphasis {
            std::mem::swap(&mut top.scale, &mut bottom.scale);
        }
        Self { top, bottom, ..self }
    }

    /// The places a laid-out pane of `w` × `h` shows its screens at, for
    /// starting a Custom layout from what is on screen. A screen the
    /// layout doesn't draw keeps the other's size, centered.
    pub fn from_layout(layout: &Layout, w: f32, h: f32) -> Self {
        Self::from_layout_at(layout, (0.0, 0.0), w, h)
    }

    /// As [`Self::from_layout`], for a layout drawn at `offset` inside a
    /// bigger area of `w` × `h` (one console's pane among two). Hybrid's
    /// large copy takes the [`Self::hybrid`] place.
    pub fn from_layout_at(layout: &Layout, offset: (f32, f32), w: f32, h: f32) -> Self {
        let place = |spot: Spot| {
            layout.spot(spot).map(|m| {
                let (x0, y0, x1, y1) = screen_bounds(&m);
                let (x0, y0, x1, y1) = (x0 + offset.0, y0 + offset.1, x1 + offset.0, y1 + offset.1);
                ScreenPlace {
                    x: share_of_room(x0, w - (x1 - x0)),
                    y: share_of_room(y0, h - (y1 - y0)),
                    scale: down_scale(&m),
                }
            })
        };
        let top = place(Spot::Top);
        let bottom = place(Spot::Bottom);
        let fallback = |other: Option<ScreenPlace>| ScreenPlace {
            x: 0.5,
            y: 0.5,
            scale: other.map(|p| p.scale).unwrap_or(1.0),
        };
        Self {
            hybrid: place(Spot::Large),
            ..Self::new(top.unwrap_or_else(|| fallback(bottom)), bottom.unwrap_or_else(|| fallback(top)))
        }
    }
}

/// Clockwise rotation of both screens.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Rotation {
    #[default]
    Deg0,
    Deg90,
    Deg180,
    Deg270,
}

impl Rotation {
    pub(super) fn index(self) -> i32 {
        self as i32
    }
}

/// How the pane is shared between the screens.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Sizing {
    #[default]
    Even,
    EmphasizeTop,
    EmphasizeBottom,
    /// Emphasize whichever screen the game draws its 3D on (melonDS's
    /// guess; see [`auto_sizing`](super::auto_sizing)).
    Auto,
    TopOnly,
    BottomOnly,
    /// Sango's own: each screen at its own size multiplier
    /// ([`Params::custom`]), shrunk only as far as the pane needs.
    Custom,
}

/// A screen's horizontal stretch, as melonDS offers it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Aspect {
    /// 4:3, the console's own.
    #[default]
    Native,
    /// 5:3, a 3DS's.
    Ds3,
    Wide16x9,
    Wide21x9,
    /// Whatever the pane's own aspect is.
    Window,
}

impl Aspect {
    /// The stretch factor against 4:3, for a pane of `w` × `h`.
    pub fn ratio(self, w: f32, h: f32) -> f32 {
        match self {
            Aspect::Native => 1.0,
            Aspect::Ds3 => (5.0 / 3.0) / (4.0 / 3.0),
            Aspect::Wide16x9 => (16.0 / 9.0) / (4.0 / 3.0),
            Aspect::Wide21x9 => (21.0 / 9.0) / (4.0 / 3.0),
            Aspect::Window => (w / h) / (4.0 / 3.0),
        }
    }
}

/// Everything the layout depends on besides the pane's size.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Params {
    pub layout: LayoutType,
    pub rotation: Rotation,
    /// Already resolved: never [`Sizing::Auto`].
    pub sizing: Sizing,
    /// Gap between the screens, in the screens' own pixels.
    pub gap: u32,
    pub integer: bool,
    pub swap: bool,
    pub aspect_top: Aspect,
    pub aspect_bottom: Aspect,
    /// Sango's Custom sizing: the top and bottom screens' size
    /// multipliers (times native). With [`Sizing::Custom`] they pick the
    /// sizing (the larger one emphasized, Even when equal) and cap it.
    pub custom: Option<(f32, f32)>,
    /// Sango's Custom layout's screen places; without one, Custom lays
    /// out as Natural does.
    pub placement: Option<Placement>,
    /// Sango's Hybrid mode: Natural, Vertical and Horizontal lay out as
    /// melonDS's Hybrid; Custom draws its places' large copy
    /// ([`Placement::hybrid`]) too, every screen at 4:3 as Hybrid draws
    /// them.
    pub hybrid: bool,
}

impl Params {
    /// These lay out as melonDS's Hybrid, both screens whatever the
    /// sizing: the Hybrid layout, or Hybrid mode with melonDS's layouts
    /// (Custom without places among them, which lays out as Natural).
    pub fn draws_as_hybrid(&self) -> bool {
        self.layout == LayoutType::Hybrid
            || (self.hybrid && (self.layout != LayoutType::Custom || self.placement.is_none()))
    }
}

/// Which DS screen a transform draws.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Top,
    Bottom,
}
