//! Where a DS's two screens go in a pane: rotation, gap, layout, sizing,
//! aspect and integer scaling, exactly as melonDS lays them out, except
//! Hybrid, which keeps the screen gap between its big screen and the pair
//! and, with integer scaling, makes the big screen's scale whole too.
//! Sango's Hybrid mode ([`Params::hybrid`]) is melonDS's Hybrid layout
//! for its own layouts, and a third place in Sango's Custom one.
//!
//! A port of melonDS 1.1's `src/frontend/ScreenLayout.cpp` (GPLv3, like
//! Tango), kept close to the original so its behavior can be checked line
//! by line: [`setup`] is `ScreenLayout::Setup`, [`Layout::touch`] is
//! `GetTouchCoords`. Each screen comes out as a 2×3 affine transform from
//! the screen's own pixels (`0..256 × 0..192`) to the pane's pixels, X
//! right and Y down.
//!
//! Pure presentation: nothing here reaches the emulator, so no setting
//! can change a match, a replay or what goes over the wire.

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
    fn index(self) -> i32 {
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
    /// guess; see [`auto_sizing`]).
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

/// A drawn area (physical pixels) and how its consoles' panes are laid
/// out in it. The panes follow the screens' sizes, so they are worked
/// out again for whatever sizing is laid out in them.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum GamePane {
    /// The area is the pane.
    Whole((f32, f32)),
    /// Two consoles one over the other ([`stacked_panes`]), `margin`
    /// kept above and below and `extra` of strip under the area.
    Stacked { area: (f32, f32), margin: f32, extra: f32 },
    /// Two consoles' top screens laid out as one console's two
    /// ([`joint_pane`]), `extra` of strip under the area.
    Joint { area: (f32, f32), extra: f32 },
}

impl GamePane {
    /// Each console's pane for screens laid out with `p`.
    pub fn panes(self, p: Params) -> [Pane; 2] {
        match self {
            Self::Whole(size) => [((0.0, 0.0), size); 2],
            Self::Stacked { area, margin, extra } => stacked_panes(area.0, area.1, p, margin, extra),
            Self::Joint { area, extra } => [joint_pane(area.0, area.1, p, extra); 2],
        }
    }

    /// The size of the main console's pane for screens laid out with `p`.
    pub fn size(self, p: Params) -> (f32, f32) {
        self.panes(p)[0].1
    }
}

/// A game area as last drawn: its size (physical pixels) and how two
/// consoles split it there (`framebuffer::AreaOf`, as a number: 0 whole,
/// 1 side by side, 2 stacked).
pub type GameArea = ((f32, f32), u8);

/// How the game view was last drawn, which Settings and the screen
/// editor measure against. The draw (a widget's `draw`, and the
/// session view) can't reach the App, so it is kept here, in one
/// place, and only ever written while drawing.
struct LastDrawn {
    /// The game view's drawn area and how its panes are laid out: what
    /// the Graphics settings measure the Custom sizing against.
    pane: Option<GamePane>,
    /// The game area each Custom layout was drawn in, by the layout's
    /// index (`config::DsLayoutKey::index`): what the screen editor and
    /// the settings' pixel positions measure against.
    areas: [Option<GameArea>; 7],
    /// The physical pixels per logical one a Custom layout's area was
    /// drawn at (the screen editor's fallback before the UI has one).
    pixel_scale: Option<f32>,
    /// The stacking both top screens as one console's two were drawn
    /// with (a live viewer's window picks it): what Settings lays them
    /// out by.
    joint_view: Option<crate::config::OpponentView>,
}

static LAST_DRAWN: std::sync::Mutex<LastDrawn> = std::sync::Mutex::new(LastDrawn {
    pane: None,
    areas: [None; 7],
    pixel_scale: None,
    joint_view: None,
});

fn last_drawn() -> std::sync::MutexGuard<'static, LastDrawn> {
    LAST_DRAWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Remembers the game view's area (see [`last_game_pane`]).
pub fn remember_game_pane(pane: GamePane) {
    last_drawn().pane = Some(pane);
}

/// The game view's area the last time it was drawn, if it has been.
pub fn last_game_pane() -> Option<GamePane> {
    last_drawn().pane
}

/// Remembers a Custom layout's game area (see [`game_area`]).
pub fn remember_game_area(index: usize, w: f32, h: f32, split: u8) {
    if let Some(slot) = last_drawn().areas.get_mut(index) {
        *slot = Some(((w, h), split));
    }
}

/// A Custom layout's game area as last drawn, if it has been.
pub fn game_area(index: usize) -> Option<GameArea> {
    last_drawn().areas.get(index).copied().flatten()
}

/// Remembers the physical pixels per logical one the game was drawn at.
pub fn remember_pixel_scale(scale: f32) {
    last_drawn().pixel_scale = Some(scale);
}

/// The physical pixels per logical one the game was last drawn at.
pub fn pixel_scale() -> Option<f32> {
    last_drawn().pixel_scale
}

/// Remembers the stacking both top screens as one console's two were
/// drawn with (see [`last_joint_view`]).
pub fn remember_joint_view(view: crate::config::OpponentView) {
    last_drawn().joint_view = Some(view);
}

/// The stacking both top screens as one console's two were last drawn
/// with, if they have been.
pub fn last_joint_view() -> Option<crate::config::OpponentView> {
    last_drawn().joint_view
}

/// Which DS screen a transform draws.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Top,
    Bottom,
}

pub type M23 = [f32; 6];

/// A screen's scale down the screen (pane pixels per native pixel,
/// which no aspect stretches): the length of its transform's second
/// column.
pub fn down_scale(m: &M23) -> f32 {
    m[2].hypot(m[3])
}

/// A screen's scale across the screen (an aspect can stretch it): the
/// length of its transform's first column.
pub fn across_scale(m: &M23) -> f32 {
    m[0].hypot(m[1])
}

/// The most pane pixels a screen spreads one of its own over, along
/// either side.
pub fn largest_scale(m: &M23) -> f32 {
    across_scale(m).max(down_scale(m))
}

/// Where a screen sits in the room beside it, as a share of that room
/// (0 at its start, 1 at its end); one that fills the room (`free`, the
/// room left beside it, under half a pixel) keeps the middle.
pub fn share_of_room(at: f32, free: f32) -> f32 {
    if free > 0.5 {
        (at / free).clamp(0.0, 1.0)
    } else {
        0.5
    }
}

const IDENTITY: M23 = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn scale(m: &mut M23, s: f32) {
    m.iter_mut().for_each(|v| *v *= s);
}

fn scale_xy(m: &mut M23, x: f32, y: f32) {
    m[0] *= x;
    m[1] *= y;
    m[2] *= x;
    m[3] *= y;
    m[4] *= x;
    m[5] *= y;
}

fn rotate_fast(m: &mut M23, angle: i32) {
    let t = [m[0], m[1], m[2], m[3]];
    match angle {
        1 => {
            m[0] = t[2];
            m[1] = t[3];
            m[2] = -t[0];
            m[3] = -t[1];
        }
        2 => {
            m[0] = -t[0];
            m[1] = -t[1];
            m[2] = -t[2];
            m[3] = -t[3];
        }
        3 => {
            m[0] = -t[2];
            m[1] = -t[3];
            m[2] = t[0];
            m[3] = t[1];
        }
        _ => {}
    }
}

fn translate(m: &mut M23, tx: f32, ty: f32) {
    m[4] += tx;
    m[5] += ty;
}

fn multiply(a: &M23, b: &M23) -> M23 {
    [
        a[0] * b[0] + a[2] * b[1],
        a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3],
        a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4],
        a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}

/// `m` applied to a point.
pub fn transform(m: &M23, (x, y): (f32, f32)) -> (f32, f32) {
    (x * m[0] + y * m[2] + m[4], x * m[1] + y * m[3] + m[5])
}

/// A laid-out pane.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// The screens to draw, in drawing order.
    pub screens: Vec<(Screen, M23)>,
    touch: Option<M23>,
    /// Hybrid with the bottom screen as the large one: its own way back.
    hybrid_touch: Option<M23>,
    /// Which of [`Self::screens`] is Hybrid's large copy, if one is.
    large: Option<usize>,
}

impl Layout {
    /// The screens to draw, in drawing order, each with its [`Spot`]
    /// (Hybrid's large copy as [`Spot::Large`]).
    pub fn spots(&self) -> impl Iterator<Item = (Spot, Screen, M23)> + '_ {
        self.screens.iter().enumerate().map(|(i, (screen, m))| {
            let spot = if self.large == Some(i) { Spot::Large } else { Spot::from(*screen) };
            (spot, *screen, *m)
        })
    }

    /// The transform of `spot`, if it is drawn.
    pub fn spot(&self, spot: Spot) -> Option<M23> {
        self.spots().find(|(s, _, _)| *s == spot).map(|(_, _, m)| m)
    }

    /// The most screen pixels any drawn screen spreads one of its own
    /// over, along either side (physical pixels per native one).
    pub fn max_screen_scale(&self) -> f32 {
        self.screens
            .iter()
            .map(|(_, m)| largest_scale(m))
            .fold(0.0, f32::max)
    }

    /// A pane point back to the touch screen's pixels, if it lands on
    /// one (`clamp` keeps a drag that leaves the screen on its edge). The
    /// screen drawn last under the point takes it: a top screen drawn
    /// over the touch screen (a Custom layout lets Hybrid mode's large
    /// copy cover it) is no touch, and the large copy of the bottom
    /// screen over the small one is touched where it shows.
    pub fn touch(&self, (x, y): (f32, f32), clamp: bool) -> Option<(u16, u16)> {
        let to = |p: (f32, f32)| (p.0.clamp(0.0, 255.0) as u16, p.1.clamp(0.0, 191.0) as u16);
        let inside = |p: (f32, f32)| (0.0..256.0).contains(&p.0) && (0.0..192.0).contains(&p.1);
        let main = self.touch.map(|m| transform(&m, (x, y)));
        let hybrid = self.hybrid_touch.map(|m| transform(&m, (x, y)));
        let on_top = self.screens.iter().enumerate().rev().find(|(_, (_, m))| {
            let (x0, y0, x1, y1) = screen_bounds(m);
            (x0..x1).contains(&x) && (y0..y1).contains(&y)
        });
        let ways = match on_top {
            Some((_, (Screen::Top, _))) => [None, None],
            Some((i, _)) if self.large == Some(i) => [hybrid, main],
            _ => [main, hybrid],
        };
        for p in ways.into_iter().flatten() {
            if inside(p) {
                return Some(to(p));
            }
        }
        if clamp {
            return main.map(to);
        }
        None
    }

    /// How many pane pixels a pixel of `screen` takes (vertically, which
    /// no aspect stretches), if it is drawn.
    pub fn screen_scale(&self, screen: Screen) -> Option<f32> {
        self.screens.iter().find(|(s, _)| *s == screen).map(|(_, m)| down_scale(m))
    }

    /// One console's part of two consoles' top screens laid out as one
    /// console's two: console 0's is the top screen's transforms,
    /// console 1's the bottom one's, each drawn as that console's top
    /// screen. No touch screen.
    pub fn joint_part(&self, console: usize) -> Layout {
        let want = if console == 0 { Screen::Top } else { Screen::Bottom };
        Layout {
            screens: self
                .screens
                .iter()
                .filter(|(s, _)| *s == want)
                .map(|(_, m)| (Screen::Top, *m))
                .collect(),
            touch: None,
            hybrid_touch: None,
            large: None,
        }
    }

    /// Where a touch-screen pixel shows in the pane: on the bottom
    /// screen's transform (the first, when hybrid draws it twice).
    pub fn touch_spot(&self, (x, y): (u16, u16)) -> Option<(f32, f32)> {
        self.screens
            .iter()
            .find(|(s, _)| *s == Screen::Bottom)
            .map(|(_, m)| transform(m, (x as f32 + 0.5, y as f32 + 0.5)))
    }

    /// The layout moved `(dx, dy)` pixels: its screens, and the touch
    /// screen's way back with them, so a point on a moved screen still
    /// lands on the same pixel of it.
    pub fn translated(&self, (dx, dy): (f32, f32)) -> Layout {
        // The way back takes the point back first: m(p - d).
        let back = |mut m: M23| {
            m[4] -= dx * m[0] + dy * m[2];
            m[5] -= dx * m[1] + dy * m[3];
            m
        };
        Layout {
            screens: self
                .screens
                .iter()
                .map(|(s, m)| {
                    let mut m = *m;
                    translate(&mut m, dx, dy);
                    (*s, m)
                })
                .collect(),
            touch: self.touch.map(back),
            hybrid_touch: self.hybrid_touch.map(back),
            large: self.large,
        }
    }
}

/// The screen gap between two screens drawn `a` and `b` physical pixels
/// per DS pixel, as melonDS draws it: half of it beside each screen, at
/// that screen's size.
pub fn gap_between(gap: u32, a: f32, b: f32) -> f32 {
    gap as f32 * (a + b) / 2.0
}

/// Where one console's screens are laid out in a game area: the offset
/// of the pane and its size (physical pixels). [`setup`] in a pane of
/// that size, moved by the offset ([`Layout::translated`]), draws them.
pub type Pane = ((f32, f32), (f32, f32));

/// The top edge of a layout's highest screen and that screen's scale,
/// and the bottom edge of its lowest one and that one's scale.
fn vertical_ends(laid: &Layout) -> Option<((f32, f32), (f32, f32))> {
    let mut top: Option<(f32, f32)> = None;
    let mut bottom: Option<(f32, f32)> = None;
    for (_, m) in &laid.screens {
        let (_, y0, _, y1) = screen_bounds(m);
        // Pixels per DS pixel, as the gap is scaled (no aspect stretches it).
        let s = down_scale(m);
        if top.is_none_or(|(t, _)| y0 < t) {
            top = Some((y0, s));
        }
        if bottom.is_none_or(|(b, _)| y1 > b) {
            bottom = Some((y1, s));
        }
    }
    Some((top?, bottom?))
}

/// The largest `e` in `lo..=hi` that `fits` (it does at `lo`, and fits
/// less as `e` grows), to within a 16th halving.
fn largest_fitting(lo: f32, hi: f32, fits: impl Fn(f32) -> bool) -> f32 {
    if fits(hi) {
        return hi;
    }
    let (mut lo, mut hi) = (lo, hi);
    for _ in 0..16 {
        let mid = (lo + hi) / 2.0;
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// A taller pane draws the screens no smaller. Not so for a "Window"
/// aspect turned a quarter: it stretches the screens along their height
/// by the pane's width over its height, so a taller pane draws them
/// shorter once the width is what limits them.
fn taller_draws_bigger(p: &Params) -> bool {
    let turned = matches!(p.rotation, Rotation::Deg90 | Rotation::Deg270);
    !(turned && (p.aspect_top == Aspect::Window || p.aspect_bottom == Aspect::Window))
}

/// Two consoles one over the other in a `w` × `h` game area, `margin`
/// kept above and below: each console laid out as in its half of the
/// area (both alike), but with the halves sized as if the area were up
/// to `extra` taller (the strip kept under the stack for a bar) where
/// the pair still fits, and the pair packed: the screen gap (at the two
/// facing screens' sizes, as melonDS scales it) between the first
/// console's lowest screen and the second's highest. The pair is
/// centered as if the strip were part of the area (where it would be
/// with no bar), and only moves up as far as it must to stay above the
/// strip, inside the margins. Where the halves are filled, smooth sizes give
/// up what the gap between the consoles needs (about half of it each);
/// on whole sizes, which would drop a whole step, the gap shrinks to
/// what is left instead. A Custom layout's places are kept in the
/// halves.
pub fn stacked_panes(w: f32, h: f32, p: Params, margin: f32, extra: f32) -> [Pane; 2] {
    let half = ((h - 2.0 * margin) / 2.0).max(1.0);
    let halves = [((0.0, margin), (w, half)), ((0.0, margin + half), (w, half))];
    if p.layout == LayoutType::Custom && p.placement.is_some() {
        return halves;
    }
    let room = 2.0 * half;
    // The pane `e` taller than the halves (shorter, below 0): its
    // height, where its content starts, how tall the content is, and
    // the gap between two of it.
    let at = |e: f32| {
        let ph = half + e / 2.0;
        let ((y0, top_scale), (y1, bottom_scale)) = vertical_ends(&setup(w, ph, p))?;
        Some((ph, y0, y1 - y0, gap_between(p.gap, bottom_scale, top_scale)))
    };
    let fits = |e: f32| at(e).is_some_and(|(_, _, c, g)| 2.0 * c + g <= room + 0.01);
    let grows = taller_draws_bigger(&p);
    let e = if fits(0.0) {
        if extra > 0.0 && grows {
            largest_fitting(0.0, extra, fits)
        } else {
            0.0
        }
    } else {
        // The halves filled: a pane down to a pixel tall.
        let shortest = 2.0 * (1.0 - half);
        if !p.integer && grows && shortest < 0.0 && fits(shortest) {
            largest_fitting(shortest, 0.0, fits)
        } else {
            0.0
        }
    };
    let Some((ph, y0, c, g)) = at(e) else {
        return halves;
    };
    let g = g.min((room - 2.0 * c).max(0.0));
    let pair = 2.0 * c + g;
    let mut first = margin + ((room + extra.max(0.0) - pair) / 2.0).min(room - pair).max(0.0);
    let mut second = first + c + g;
    if p.integer {
        // On whole pixels, so whole scales stay crisp.
        first = first.floor();
        second = (first + c + g).round();
    }
    [((0.0, first - y0), (w, ph)), ((0.0, second - y0), (w, ph))]
}

/// Two consoles' top screens laid out as one console's two ([`setup_joint`])
/// in a `w` × `h` game area: the pane sized as if the area were up to
/// `extra` taller (the strip kept under it for a bar) where the content
/// still fits in the area and is no smaller. The content is centered as
/// if the strip were part of the area, and only moves up as far as it
/// must to stay above it. The whole area without `extra`, or for a
/// Custom layout's places.
pub fn joint_pane(w: f32, h: f32, p: Params, extra: f32) -> Pane {
    let whole = ((0.0, 0.0), (w, h));
    if extra <= 0.0 || (p.layout == LayoutType::Custom && p.placement.is_some()) {
        return whole;
    }
    // The pane `e` taller: where its content starts, and how tall it is.
    let at = |e: f32| {
        let ((y0, _), (y1, _)) = vertical_ends(&setup_joint(w, h + e, p))?;
        Some((y0, y1 - y0))
    };
    let fits = |e: f32| at(e).is_some_and(|(_, c)| c <= h + 0.01);
    if !fits(0.0) {
        return whole;
    }
    // Less than a pixel taller draws the same.
    let e = if taller_draws_bigger(&p) { largest_fitting(0.0, extra, fits) } else { 0.0 };
    let e = if e >= 0.5 { e } else { 0.0 };
    let Some((y0, c)) = at(e) else {
        return whole;
    };
    let mut top = ((h + extra - c) / 2.0).min(h - c).max(0.0);
    if p.integer {
        top = top.floor();
    }
    ((0.0, top - y0), (w, h + e))
}

/// melonDS's `ScreenLayout::Setup` for a pane of `w` × `h` pixels; when
/// the pane leaves a screen of two no room at all (whole scales in a
/// small pane: one at 0×), the top screen alone instead, at what fits
/// (melonDS would show the bottom one only, which shows little of a
/// battle). Hybrid mode lays melonDS's own layouts out as its Hybrid.
pub fn setup(w: f32, h: f32, p: Params) -> Layout {
    if p.hybrid && matches!(p.layout, LayoutType::Natural | LayoutType::Vertical | LayoutType::Horizontal) {
        return setup(
            w,
            h,
            Params {
                layout: LayoutType::Hybrid,
                hybrid: false,
                ..p
            },
        );
    }
    if p.layout == LayoutType::Custom {
        if let Some(placement) = p.placement {
            return setup_custom(w, h, p, placement);
        }
        return setup(w, h, Params { layout: LayoutType::Natural, ..p });
    }
    let laid = setup_melonds(w, h, p);
    let two = !matches!(p.sizing, Sizing::TopOnly | Sizing::BottomOnly);
    let dropped = laid.screens.iter().any(|(_, m)| largest_scale(m) < 0.5);
    if two && dropped {
        // Not as Hybrid, which would set its sizing back to Even.
        let layout = if p.layout == LayoutType::Hybrid { LayoutType::Natural } else { p.layout };
        return setup_melonds(w, h, Params { sizing: Sizing::TopOnly, layout, ..p });
    }
    laid
}

/// [`setup`] for two consoles' top screens laid out as one console's two
/// (see [`Layout::joint_part`]): where whole scales leave one of them no
/// room, both at what fits instead of the first alone.
pub fn setup_joint(w: f32, h: f32, p: Params) -> Layout {
    let laid = setup(w, h, p);
    let both = [Screen::Top, Screen::Bottom].iter().all(|s| laid.screens.iter().any(|(t, _)| t == s));
    if both || !p.integer {
        return laid;
    }
    setup(w, h, Params { integer: false, ..p })
}

fn setup_melonds(w: f32, h: f32, p: Params) -> Layout {
    let mut layout_type = p.layout;
    // Custom: whole multipliers without fractional scaling, the larger
    // screen emphasized, Even when they match.
    let custom = (p.sizing == Sizing::Custom)
        .then_some(p.custom)
        .flatten()
        .map(|(t, b)| if p.integer { (t.floor().max(1.0), b.floor().max(1.0)) } else { (t, b) });
    let mut sizing = match custom {
        Some((t, b)) if t > b => Sizing::EmphasizeTop,
        Some((t, b)) if t < b => Sizing::EmphasizeBottom,
        Some(_) => Sizing::Even,
        None if p.sizing == Sizing::Custom => Sizing::EmphasizeTop,
        None => p.sizing,
    };
    let mut swap = p.swap;
    let (mut top_aspect, mut bot_aspect) = (p.aspect_top.ratio(w, h), p.aspect_bottom.ratio(w, h));
    let rotation = p.rotation.index();
    let gap = p.gap as f32;

    let hyb_enable = layout_type == LayoutType::Hybrid;
    let mut hyb_screen = Screen::Top;
    if hyb_enable {
        layout_type = LayoutType::Natural;
        sizing = Sizing::Even;
        hyb_screen = if swap { Screen::Bottom } else { Screen::Top };
        swap = false;
        top_aspect = 1.0;
        bot_aspect = 1.0;
    }

    let mut refpoints: [[f32; 2]; 6] = [
        [0.0, 0.0],
        [256.0, 192.0],
        [0.0, 0.0],
        [256.0, 192.0],
        [0.0, 0.0],
        [256.0, 192.0],
    ];

    let layout = match layout_type {
        LayoutType::Natural => rotation % 2,
        LayoutType::Vertical => 0,
        LayoutType::Horizontal => 1,
        LayoutType::Hybrid | LayoutType::Custom => unreachable!(),
    };

    let bot_scale: f32;
    let mut hyb_scale = 1.0f32;
    let mut bot_trans = [0.0f32; 4];
    let mut hyb_trans = [0.0f32; 2];

    let mut top = IDENTITY;
    let mut bot = IDENTITY;
    let mut hyb = IDENTITY;

    translate(&mut top, -128.0, -96.0);
    translate(&mut bot, -128.0, -96.0);
    scale_xy(&mut top, top_aspect, 1.0);
    scale_xy(&mut bot, bot_aspect, 1.0);

    // rotation
    {
        let mut rot = IDENTITY;
        rotate_fast(&mut rot, rotation);
        top = multiply(&rot, &top);
        bot = multiply(&rot, &bot);
        hyb = multiply(&rot, &hyb);
        for (i, m) in [(0, &top), (1, &top), (2, &bot), (3, &bot)] {
            let (x, y) = transform(m, (refpoints[i][0], refpoints[i][1]));
            refpoints[i] = [x, y];
        }
    }

    let mut pos_offset = 0usize;
    let mut pos_count = if hyb_enable { 6 } else { 4 };
    let (mut top_enable, mut bot_enable) = (true, true);

    if sizing == Sizing::TopOnly || sizing == Sizing::BottomOnly {
        let top_only = sizing == Sizing::TopOnly;
        let prim = if top_only { 0 } else { 2 };
        let h_size = (refpoints[prim][0] - refpoints[prim + 1][0]).abs();
        let v_size = (refpoints[prim][1] - refpoints[prim + 1][1]).abs();
        let mut s = (w / h_size).min(h / v_size);
        if p.integer {
            s = s.floor();
        }
        top_enable = top_only;
        bot_enable = !top_only;
        bot_scale = s;
        scale(if top_only { &mut top } else { &mut bot }, s);
        for i in prim..prim + 2 {
            refpoints[i][0] *= s;
            refpoints[i][1] *= s;
        }
        pos_offset = prim;
        pos_count = 2;
    } else {
        // move screens apart
        {
            let idx = if layout == 0 { 1 } else { 0 };
            let move_v = rotation % 2 == layout;
            let mut offset_bot = (if move_v { 192.0 } else { 256.0 * bot_aspect }) / 2.0 + gap / 2.0;
            let mut offset_top = -((if move_v { 192.0 } else { 256.0 * top_aspect }) / 2.0 + gap / 2.0);
            if (rotation == 1 || rotation == 2) ^ swap {
                offset_top = -offset_top;
                offset_bot = -offset_bot;
            }
            translate(
                &mut top,
                if idx == 0 { offset_top } else { 0.0 },
                if idx == 1 { offset_top } else { 0.0 },
            );
            translate(
                &mut bot,
                if idx == 0 { offset_bot } else { 0.0 },
                if idx == 1 { offset_bot } else { 0.0 },
            );
            refpoints[0][idx] += offset_top;
            refpoints[1][idx] += offset_top;
            refpoints[2][idx] += offset_bot;
            refpoints[3][idx] += offset_bot;
            bot_trans[idx] = offset_bot;
        }

        // scale
        if sizing == Sizing::Even {
            let (mut min_x, mut max_x) = (refpoints[0][0], refpoints[0][0]);
            let (mut min_y, mut max_y) = (refpoints[0][1], refpoints[0][1]);
            for r in &refpoints[1..4] {
                min_x = min_x.min(r[0]);
                min_y = min_y.min(r[1]);
                max_x = max_x.max(r[0]);
                max_y = max_y.max(r[1]);
            }
            let mut h_size = max_x - min_x;
            let mut v_size = max_y - min_y;
            // The pair's own length, its gap included.
            let pair_len = if layout == 0 { v_size } else { h_size };
            // Hybrid: the big screen as long as the pair (as melonDS)
            // and, unlike melonDS, the screen gap between it and the pair.
            let mut hyb_ratio = 0.0f32;
            if hyb_enable {
                hyb_ratio = if layout == 0 {
                    (4.0 * v_size) / (3.0 * h_size)
                } else {
                    (4.0 * h_size) / (3.0 * v_size)
                };
                if layout == 0 {
                    h_size += (v_size * 4.0) / 3.0 + gap;
                } else {
                    v_size += (h_size * 4.0) / 3.0 + gap;
                }
            }
            let mut s = (w / h_size).min(h / v_size);
            // Custom with equal multipliers: no larger than them.
            if let Some((t, _)) = custom {
                s = s.min(t);
            }
            if p.integer {
                s = s.floor();
            }
            // Whole too with integer scaling (melonDS's is s × (384 +
            // gap) / 192, fractional with a gap).
            let hyb_whole = |s: f32| if p.integer { (hyb_ratio * s).floor() } else { hyb_ratio * s };
            // A whole big screen can free room for one more step.
            if p.integer && hyb_enable {
                let next = s + 1.0;
                let (across, along) = if layout == 0 { (w, h) } else { (h, w) };
                let fits = 256.0 * (hyb_whole(next) + next) + gap * next <= across && pair_len * next <= along;
                if fits && custom.is_none_or(|(t, _)| next <= t) {
                    s = next;
                }
            }
            hyb_scale = hyb_whole(s);
            scale(&mut top, s);
            scale(&mut bot, s);
            scale(&mut hyb, hyb_scale);
            for r in &mut refpoints[0..4] {
                r[0] *= s;
                r[1] *= s;
            }
            bot_scale = s;

            // move screens aside
            if hyb_enable {
                // The big screen's 256 side, then the gap at the pair's scale.
                let mut hyb_width = 256.0 * hyb_scale + gap * s;
                if rotation > 1 {
                    hyb_width = -hyb_width;
                }
                let (dx, dy) = if layout == 0 {
                    (hyb_width, 0.0)
                } else {
                    (0.0, hyb_width)
                };
                translate(&mut top, dx, dy);
                translate(&mut bot, dx, dy);
                for r in &mut refpoints[0..4] {
                    r[layout as usize] += hyb_width;
                }
                bot_trans[2 + layout as usize] += hyb_width;

                hyb_trans[0] = s * if rotation == 0 || rotation == 3 { min_x } else { max_x };
                hyb_trans[1] = s * if rotation == 0 || rotation == 1 { min_y } else { max_y };
                // A whole big scale can leave it shorter than the pair:
                // centred along the pair, on a whole pixel.
                let spare = ((pair_len * s - 192.0 * hyb_scale) / 2.0).floor().max(0.0);
                hyb_trans[(1 - layout) as usize] += if rotation == 0 || rotation == 3 { spare } else { -spare };
                translate(&mut hyb, hyb_trans[0], hyb_trans[1]);
                for i in 4..6 {
                    let (x, y) = transform(&hyb, (refpoints[i][0], refpoints[i][1]));
                    refpoints[i] = [x, y];
                }
            }
        } else {
            let emph_top = sizing == Sizing::EmphasizeTop;
            let (prim, sec) = if emph_top { (0, 2) } else { (2, 0) };
            let bounds = |a: usize| {
                let (x0, x1) = (refpoints[a][0], refpoints[a + 1][0]);
                let (y0, y1) = (refpoints[a][1], refpoints[a + 1][1]);
                (x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1))
            };
            let (p_min_x, p_max_x, p_min_y, p_max_y) = bounds(prim);
            let (s_min_x, s_max_x, s_min_y, s_max_y) = bounds(sec);
            let p_h = if layout == 1 {
                p_max_x.max(-p_min_x)
            } else {
                p_max_x - p_min_x
            };
            let p_v = if layout == 0 {
                p_max_y.max(-p_min_y)
            } else {
                p_max_y - p_min_y
            };
            let s_h = if layout == 1 {
                s_max_x.max(-s_min_x)
            } else {
                s_max_x - s_min_x
            };
            let s_v = if layout == 0 {
                s_max_y.max(-s_min_y)
            } else {
                s_max_y - s_min_y
            };

            let mut prim_scale = (w / p_h).min(h / p_v);
            let mut sec_scale = 1.0f32;
            if p.integer {
                prim_scale = prim_scale.floor();
            }
            if layout == 0 {
                if h - p_v * prim_scale < s_v {
                    prim_scale = (w / p_h).min((h - s_v) / p_v);
                } else {
                    sec_scale = ((h - p_v * prim_scale) / s_v).min(w / s_h);
                }
            } else if w - p_h * prim_scale < s_h {
                prim_scale = ((w - s_h) / p_h).min(h / p_v);
            } else {
                sec_scale = ((w - p_h * prim_scale) / s_h).min(h / s_v);
            }
            // Custom: the smaller screen at its multiplier where it fits,
            // the larger one at its own or what that leaves; when that
            // would make it the smaller, both shrink together (as Even).
            if let Some((t, b)) = custom {
                let (want_prim, want_sec) = if emph_top { (t, b) } else { (b, t) };
                let whole = |v: f32| if p.integer { v.floor() } else { v };
                let sec = whole(want_sec.min((w / s_h).min(h / s_v)));
                let room = if layout == 0 {
                    (w / p_h).min((h - s_v * sec) / p_v)
                } else {
                    ((w - s_h * sec) / p_h).min(h / p_v)
                };
                let prim = whole(want_prim.min(room));
                if prim >= sec {
                    (prim_scale, sec_scale) = (prim, sec);
                } else {
                    let even = if layout == 0 {
                        (h / (p_v + s_v)).min(w / p_h).min(w / s_h)
                    } else {
                        (w / (p_h + s_h)).min(h / p_v).min(h / s_v)
                    };
                    let both = even.min(want_sec);
                    (prim_scale, sec_scale) = (both, both);
                }
            }
            if p.integer {
                prim_scale = prim_scale.floor();
                sec_scale = sec_scale.floor();
            }
            let (prim_m, sec_m) = if emph_top {
                (&mut top, &mut bot)
            } else {
                (&mut bot, &mut top)
            };
            scale(prim_m, prim_scale);
            scale(sec_m, sec_scale);
            for i in prim..prim + 2 {
                refpoints[i][0] *= prim_scale;
                refpoints[i][1] *= prim_scale;
            }
            for i in sec..sec + 2 {
                refpoints[i][0] *= sec_scale;
                refpoints[i][1] *= sec_scale;
            }
            bot_scale = if emph_top { sec_scale } else { prim_scale };
        }
    }

    // position
    {
        let pts = &refpoints[pos_offset..pos_offset + pos_count];
        let (mut min_x, mut max_x) = (pts[0][0], pts[0][0]);
        let (mut min_y, mut max_y) = (pts[0][1], pts[0][1]);
        for r in &pts[1..] {
            min_x = min_x.min(r[0]);
            min_y = min_y.min(r[1]);
            max_x = max_x.max(r[0]);
            max_y = max_y.max(r[1]);
        }
        // melonDS halves the pane in integer arithmetic (`screenWidth/2`).
        let tx = (w as i32 / 2) as f32 - (max_x - min_x) / 2.0 - min_x;
        let ty = (h as i32 / 2) as f32 - (max_y - min_y) / 2.0 - min_y;
        translate(&mut top, tx, ty);
        translate(&mut bot, tx, ty);
        translate(&mut hyb, tx, ty);
        bot_trans[2] += tx;
        bot_trans[3] += ty;
        hyb_trans[0] += tx;
        hyb_trans[1] += ty;
    }

    // the touch screen's way back
    let mut touch = None;
    let mut hybrid_touch = None;
    if bot_enable {
        let mut m = IDENTITY;
        translate(&mut m, -bot_trans[2], -bot_trans[3]);
        scale(&mut m, 1.0 / bot_scale);
        translate(&mut m, -bot_trans[0], -bot_trans[1]);
        let mut rot = IDENTITY;
        rotate_fast(&mut rot, (4 - rotation) & 3);
        m = multiply(&rot, &m);
        scale_xy(&mut m, 1.0 / bot_aspect, 1.0);
        translate(&mut m, 128.0, 96.0);
        touch = Some(m);

        if hyb_enable && hyb_screen == Screen::Bottom {
            let mut hm = IDENTITY;
            translate(&mut hm, -hyb_trans[0], -hyb_trans[1]);
            scale(&mut hm, 1.0 / hyb_scale);
            hybrid_touch = Some(multiply(&rot, &hm));
        }
    }

    let mut screens = Vec::with_capacity(3);
    if top_enable {
        screens.push((Screen::Top, top));
    }
    if bot_enable {
        screens.push((Screen::Bottom, bot));
    }
    if hyb_enable {
        screens.push((hyb_screen, hyb));
    }
    Layout {
        large: hyb_enable.then(|| screens.len() - 1),
        screens,
        touch,
        hybrid_touch,
    }
}

/// melonDS's "Auto" sizing guess from the last three frames' main-engine
/// screen (`POWCNT1` bit 15: the 3D engine draws on the top screen),
/// newest first: flickering between the two means 3D on both, so even.
pub fn auto_sizing(history: [bool; 3]) -> Sizing {
    if history[0] == history[2] && history[0] != history[1] {
        Sizing::Even
    } else if history[0] {
        Sizing::EmphasizeTop
    } else {
        Sizing::EmphasizeBottom
    }
}

/// Sango's Custom layout: each screen on its own at its [`ScreenPlace`],
/// rotated and stretched like the others, shrunk to fit the pane (in
/// whole steps with integer scaling) and kept inside it, and with Hybrid
/// mode the large copy at its own place, drawn last, and every screen at
/// 4:3 (as melonDS's Hybrid draws them). Only the one-screen sizings
/// matter here; gap only keeps joined screens apart, and swap only picks
/// the screen the large copy shows.
fn setup_custom(w: f32, h: f32, p: Params, placement: Placement) -> Layout {
    let rotation = p.rotation.index();
    let (top_enable, bot_enable) = match p.sizing {
        Sizing::TopOnly => (true, false),
        Sizing::BottomOnly => (false, true),
        _ => (true, true),
    };
    let enabled = |screen: Screen| match screen {
        Screen::Top => top_enable,
        Screen::Bottom => bot_enable,
    };
    // Both screens, a hidden one too, so one shown alone sits where it
    // does beside the other.
    let mut boxes = custom_boxes(w, h, p, placement);
    // Hybrid mode's large copy: at its own place, or, where the places
    // have none yet, where melonDS's Hybrid draws it in this pane.
    let copied = Spot::Large.screen(p.swap);
    let own_copy = placement.hybrid.filter(|_| p.hybrid);
    let mut large = own_copy
        .or_else(|| p.hybrid.then(|| hybrid_place(w, h, p)).flatten())
        .map(|place| custom_box(w, h, p, copied, place));
    // Set in a pane of another size: two screens that were joined along
    // an axis there (touching or up to the screen gap apart, or lined up
    // on an edge or middle) stay so along it, moving as one box; the
    // large copy joined so to that pair stays so too, the pair moving
    // with it.
    if let (Some((rw, rh)), [a, b]) = (placement.made_in, &mut boxes[..]) {
        if (rw, rh) != (w, h) {
            let made = custom_boxes(rw, rh, p, placement);
            let gaps = |a: &CustomBox, b: &CustomBox| p.gap as f32 * (a.2 + b.2) / 2.0;
            for (axis, room, made_room) in [(0, w, rw), (1, h, rh)] {
                let shares = if axis == 0 {
                    [placement.top.x, placement.bottom.x]
                } else {
                    [placement.top.y, placement.bottom.y]
                };
                let gap = (gaps(&made[0], &made[1]), gaps(a, b));
                if let Some([at_a, at_b]) = keep_joined(axis, room, made_room, gap, (a, b), (&made[0], &made[1]), shares)
                {
                    a.4[axis] = at_a;
                    b.4[axis] = at_b;
                }
            }
            if let (Some(c), Some(place)) = (large.as_mut(), own_copy) {
                let made_copy = custom_box(rw, rh, p, copied, place);
                let made_pair = union_box(&made[0], &made[1]);
                for (axis, room, made_room) in [(0, w, rw), (1, h, rh)] {
                    let pair = union_box(a, b);
                    let shares = if axis == 0 { [place.x, placement.top.x] } else { [place.y, placement.top.y] };
                    // Hybrid's gap between the copy and the pair is at
                    // the pair's scale.
                    let gap = (gaps(&made[0], &made[1]), gaps(a, b));
                    if let Some([at_c, at_pair]) =
                        keep_joined(axis, room, made_room, gap, (c, &pair), (&made_copy, &made_pair), shares)
                    {
                        c.4[axis] = at_c;
                        let by = at_pair - pair.4[axis];
                        a.4[axis] += by;
                        b.4[axis] += by;
                    }
                }
            }
        }
    }
    boxes.retain(|b| enabled(b.0));
    // The large copy shows with the screen it copies.
    let large = large.filter(|b| enabled(b.0));
    let pair = boxes.len();
    let mut screens = Vec::with_capacity(3);
    let mut touch = None;
    let mut hybrid_touch = None;
    for (i, (screen, aspect, s, [sw, sh], [left, top])) in boxes.into_iter().chain(large).enumerate() {
        let (cx, cy) = (left + sw / 2.0, top + sh / 2.0);

        let mut m = IDENTITY;
        translate(&mut m, -128.0, -96.0);
        scale_xy(&mut m, aspect, 1.0);
        let mut rot = IDENTITY;
        rotate_fast(&mut rot, rotation);
        m = multiply(&rot, &m);
        scale(&mut m, s);
        translate(&mut m, cx, cy);
        screens.push((screen, m));

        if screen == Screen::Bottom {
            let mut t = IDENTITY;
            translate(&mut t, -cx, -cy);
            scale(&mut t, 1.0 / s);
            let mut back = IDENTITY;
            rotate_fast(&mut back, (4 - rotation) & 3);
            t = multiply(&back, &t);
            scale_xy(&mut t, 1.0 / aspect, 1.0);
            translate(&mut t, 128.0, 96.0);
            if i < pair {
                touch = Some(t);
            } else {
                hybrid_touch = Some(t);
            }
        }
    }
    Layout {
        large: (screens.len() > pair).then_some(pair),
        screens,
        touch,
        hybrid_touch,
    }
}

/// One screen of a Custom layout: which, its aspect, scale, size and near
/// corner.
type CustomBox = (Screen, f32, f32, [f32; 2], [f32; 2]);

/// Where melonDS's Hybrid draws its large screen in a `w` × `h` pane, as
/// a Custom place: a Custom layout's with Hybrid mode on whose places
/// have none of their own.
fn hybrid_place(w: f32, h: f32, p: Params) -> Option<ScreenPlace> {
    let hybrid = Params {
        layout: LayoutType::Hybrid,
        placement: None,
        hybrid: false,
        ..p
    };
    Placement::from_layout(&setup(w, h, hybrid), w, h).hybrid
}

/// The box two Custom boxes take together (its scale theirs on average).
fn union_box(a: &CustomBox, b: &CustomBox) -> CustomBox {
    let lo = [a.4[0].min(b.4[0]), a.4[1].min(b.4[1])];
    let hi = [
        (a.4[0] + a.3[0]).max(b.4[0] + b.3[0]),
        (a.4[1] + a.3[1]).max(b.4[1] + b.3[1]),
    ];
    (a.0, 1.0, (a.2 + b.2) / 2.0, [hi[0] - lo[0], hi[1] - lo[1]], lo)
}

/// The Custom layout's top and bottom screens in a `w` × `h` pane, each
/// at its own share of the room beside it.
fn custom_boxes(w: f32, h: f32, p: Params, placement: Placement) -> Vec<CustomBox> {
    vec![
        custom_box(w, h, p, Screen::Top, placement.top),
        custom_box(w, h, p, Screen::Bottom, placement.bottom),
    ]
}

/// One of the Custom layout's screens (or the large copy of it) at
/// `place` in a `w` × `h` pane. With Hybrid mode on every screen is 4:3,
/// as melonDS's Hybrid draws them, so its places are kept as they were
/// drawn there.
fn custom_box(w: f32, h: f32, p: Params, screen: Screen, place: ScreenPlace) -> CustomBox {
    let rotation = p.rotation.index();
    let aspect = match screen {
        _ if p.hybrid => 1.0,
        Screen::Top => p.aspect_top.ratio(w, h),
        Screen::Bottom => p.aspect_bottom.ratio(w, h),
    };
    // The screen's native size as rotated.
    let (nw, nh) = if rotation % 2 == 0 { (256.0 * aspect, 192.0) } else { (192.0, 256.0 * aspect) };
    let fit = (w / nw).min(h / nh);
    let mut s = place.scale.max(0.01).min(fit);
    if p.integer && s >= 1.0 {
        s = s.floor();
    }
    let size = [nw * s, nh * s];
    // Not rounded to whole pixels, as melonDS's own layouts aren't
    // (the picture is drawn at whole pixels all the same).
    let at = [
        place.x.clamp(0.0, 1.0) * (w - size[0]).max(0.0),
        place.y.clamp(0.0, 1.0) * (h - size[1]).max(0.0),
    ];
    (screen, aspect, s, size, at)
}

/// Along `axis`, where two screens go in a room `room` long (their
/// sizes here in `now`) when in the pane they were set in (`made`, a
/// room `made_room` long) they were joined: side by side touching or up
/// to the screen gap apart (`gap`: the gap there and here, physical),
/// or lined up on their near edges, far edges or middles (a pixel off
/// for middles, as melonDS's Hybrid centres its large screen in whole
/// pixels). The pair
/// keeps that, the gap at their sizes here, and moves as one box at its
/// share of the room (when the pair filled the room, the first one's
/// own share in `shares`, top then bottom). `None` when they weren't
/// joined or the pair doesn't fit.
fn keep_joined(
    axis: usize,
    room: f32,
    made_room: f32,
    (made_gap, now_gap): (f32, f32),
    now: (&CustomBox, &CustomBox),
    made: (&CustomBox, &CustomBox),
    shares: [f32; 2],
) -> Option<[f32; 2]> {
    const NEAR: f32 = 0.5;
    let (lo_a, len_a) = (made.0 .4[axis], made.0 .3[axis]);
    let (lo_b, len_b) = (made.1 .4[axis], made.1 .3[axis]);
    let (now_a, now_b) = (now.0 .3[axis], now.1 .3[axis]);
    let (first_a, apart) = if lo_a <= lo_b {
        (true, lo_b - (lo_a + len_a))
    } else {
        (false, lo_a - (lo_b + len_b))
    };
    // Each one's start in the pair's box, and the box's length, here.
    let (in_a, in_b) = if (-NEAR..=made_gap + NEAR).contains(&apart) {
        // Side by side: the gap kept as the gap, any other spacing kept.
        let between = if (apart - made_gap).abs() <= NEAR { now_gap } else { apart.max(0.0) };
        if first_a {
            (0.0, now_a + between)
        } else {
            (now_b + between, 0.0)
        }
    } else if (lo_a - lo_b).abs() <= NEAR {
        (0.0, 0.0)
    } else if (lo_a + len_a - (lo_b + len_b)).abs() <= NEAR {
        let span = now_a.max(now_b);
        (span - now_a, span - now_b)
    } else if (lo_a + len_a / 2.0 - (lo_b + len_b / 2.0)).abs() <= 2.0 * NEAR {
        let span = now_a.max(now_b);
        ((span - now_a) / 2.0, (span - now_b) / 2.0)
    } else {
        return None;
    };
    let span = (in_a + now_a).max(in_b + now_b);
    if span > room + NEAR {
        return None;
    }
    // The pair's box where it was, as a share of the room beside it.
    let made_lo = lo_a.min(lo_b);
    let made_span = (lo_a + len_a).max(lo_b + len_b) - made_lo;
    let free = made_room - made_span;
    let share = if free > NEAR {
        (made_lo / free).clamp(0.0, 1.0)
    } else {
        shares[if first_a { 0 } else { 1 }].clamp(0.0, 1.0)
    };
    let start = share * (room - span).max(0.0);
    Some([start + in_a, start + in_b])
}

/// The box one screen's transform covers in the pane.
pub fn screen_bounds(m: &M23) -> (f32, f32, f32, f32) {
    let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for c in [(0.0, 0.0), (256.0, 0.0), (0.0, 192.0), (256.0, 192.0)] {
        let (x, y) = transform(m, c);
        b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
    }
    b
}

/// The bounding box of a layout's screens, for sizing a box around it.
pub fn bounds(layout: &Layout) -> (f32, f32, f32, f32) {
    let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (_, m) in &layout.screens {
        for c in [(0.0, 0.0), (256.0, 0.0), (0.0, 192.0), (256.0, 192.0)] {
            let (x, y) = transform(m, c);
            b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
        }
    }
    b
}

/// The other console's picture-in-picture: its screens laid out as the
/// main pane's are (the Custom layout as Natural), in a box drawn at
/// `scale` physical pixels per native one.
pub fn pip_params(params: Params) -> Params {
    // The other console's top screen alone, at whole sizes.
    Params {
        layout: LayoutType::Natural,
        sizing: Sizing::TopOnly,
        custom: None,
        swap: false,
        integer: true,
        placement: None,
        hybrid: false,
        ..params
    }
}

/// The picture-in-picture box's size at 1x (native pixels).
pub fn pip_native(params: Params) -> (f32, f32) {
    let laid = setup(4096.0, 4096.0, pip_params(params));
    let (x0, y0, x1, y1) = bounds(&laid);
    let s = laid.screens.first().map(|(_, m)| down_scale(m)).filter(|s| *s > 0.0).unwrap_or(1.0);
    (((x1 - x0) / s).max(1.0), ((y1 - y0) / s).max(1.0))
}

/// Where the picture-in-picture box goes in a game area of `area`
/// (physical pixels), and its scale: at `place`, else beside the main
/// top screen (laid out by `params`): right of it the screen gap apart,
/// their tops lined up, at the biggest whole size up to `default_scale`
/// (the main bottom screen's) that fits there `margin.0` in from the
/// right edge without covering a screen. With no room there, top right
/// `margin` (right, top) in from the corner at `default_scale`. Always a
/// whole size, never bigger than the area.
pub fn pip_rect(
    area: (f32, f32),
    params: Params,
    place: Option<ScreenPlace>,
    default_scale: f32,
    margin: (f32, f32),
) -> ((f32, f32, f32, f32), f32) {
    let (nw, nh) = pip_native(params);
    let fit = (area.0 / nw).min(area.1 / nh);
    // Whole sizes only, unless even 1x doesn't fit.
    let mut scale = place.map(|p| p.scale).unwrap_or(default_scale).floor().max(1.0);
    if scale > fit {
        scale = if fit >= 1.0 { fit.floor() } else { fit };
    }
    if place.is_none() {
        if let Some(beside) = pip_beside_top(area, params, (nw, nh), scale, margin.0) {
            return beside;
        }
    }
    let (w, h) = (nw * scale, nh * scale);
    let (x0, y0) = match place {
        Some(p) => (p.x.clamp(0.0, 1.0) * (area.0 - w).max(0.0), p.y.clamp(0.0, 1.0) * (area.1 - h).max(0.0)),
        None => ((area.0 - w - margin.0).max(0.0), margin.1.min((area.1 - h).max(0.0))),
    };
    // On whole pixels, so a whole size stays whole where it is drawn.
    let (x0, y0) = (x0.round().min((area.0 - w).max(0.0).floor()), y0.round().min((area.1 - h).max(0.0).floor()));
    ((x0, y0, x0 + w, y0 + h), scale)
}

/// The picture-in-picture's default place beside the main top screen
/// (see [`pip_rect`]): the biggest whole size up to `largest` that fits
/// right of it, the screen gap apart and tops lined up, `right` in from
/// the area's right edge and over no drawn screen.
fn pip_beside_top(
    area: (f32, f32),
    params: Params,
    (nw, nh): (f32, f32),
    largest: f32,
    right: f32,
) -> Option<((f32, f32, f32, f32), f32)> {
    let laid = setup(area.0, area.1, params);
    let boxes: Vec<(f32, f32, f32, f32)> = laid.screens.iter().map(|(_, m)| screen_bounds(m)).collect();
    // The biggest top screen (Hybrid draws one twice).
    let (top, top_scale) = laid
        .screens
        .iter()
        .filter(|(s, _)| *s == Screen::Top)
        .map(|(_, m)| (screen_bounds(m), largest_scale(m)))
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    let mut scale = largest.floor().max(1.0);
    while scale >= 1.0 {
        let (w, h) = (nw * scale, nh * scale);
        let x0 = (top.2 + gap_between(params.gap, top_scale, scale)).round();
        let y0 = top.1.round();
        let r = (x0, y0, x0 + w, y0 + h);
        let inside = r.0 >= 0.0 && r.1 >= 0.0 && r.2 <= area.0 - right && r.3 <= area.1;
        let clear = boxes.iter().all(|b| r.2 <= b.0 + 0.5 || r.0 >= b.2 - 0.5 || r.3 <= b.1 + 0.5 || r.1 >= b.3 - 0.5);
        if inside && clear {
            return Some((r, scale));
        }
        scale -= 1.0;
    }
    None
}

/// The main pane's bottom screen size in `area`: the picture-in-
/// picture's default. A layout without one (Top only) takes the size
/// it would have with Emphasize top.
pub fn pip_default_scale(area: (f32, f32), params: Params) -> f32 {
    let bottom = |p: Params| {
        setup(area.0, area.1, p)
            .screens
            .iter()
            .rev()
            .find(|(s, _)| *s == Screen::Bottom)
            .map(|(_, m)| down_scale(m))
    };
    bottom(params)
        .or_else(|| {
            bottom(Params {
                sizing: Sizing::EmphasizeTop,
                custom: None,
                placement: None,
                layout: if params.layout == LayoutType::Custom {
                    LayoutType::Natural
                } else {
                    params.layout
                },
                ..params
            })
        })
        .unwrap_or(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> Params {
        Params {
            custom: None,
            layout: LayoutType::Natural,
            rotation: Rotation::Deg0,
            sizing: Sizing::Even,
            gap: 0,
            integer: false,
            swap: false,
            aspect_top: Aspect::Native,
            aspect_bottom: Aspect::Native,
            placement: None,
            hybrid: false,
        }
    }

    /// Top only has no bottom screen to size the inset by: it takes the
    /// one Emphasize top would show, not 1x.
    #[test]
    fn the_picture_in_picture_default_with_the_top_screen_alone() {
        let area = (1920.0, 1080.0);
        // Side by side, where the bottom screen gets more than 1x.
        let top = Params {
            layout: LayoutType::Horizontal,
            sizing: Sizing::EmphasizeTop,
            integer: true,
            ..params()
        };
        let emphasized = pip_default_scale(area, top);
        assert!(emphasized > 1.0);
        assert_eq!(pip_default_scale(area, Params { sizing: Sizing::TopOnly, ..top }), emphasized);
        // A Custom layout with no places lays out as Natural.
        let natural = Params { layout: LayoutType::Natural, ..top };
        let custom = Params {
            sizing: Sizing::TopOnly,
            layout: LayoutType::Custom,
            ..top
        };
        assert_eq!(pip_default_scale(area, custom), pip_default_scale(area, natural));
    }

    #[test]
    fn the_picture_in_picture_sits_on_whole_pixels_at_a_whole_size() {
        let place = ScreenPlace { x: 0.337, y: 0.611, scale: 2.6 };
        for (area, place) in [((1918.75, 1003.75), Some(place)), ((1918.75, 1003.75), None)] {
            let ((x0, y0, x1, y1), scale) = pip_rect(area, params(), place, 3.4, (18.75, 73.75));
            assert_eq!(scale, scale.floor());
            assert_eq!((x0, y0), (x0.round(), y0.round()));
            assert_eq!((x1 - x0, y1 - y0), (256.0 * scale, 192.0 * scale));
            assert!(x1 <= area.0 && y1 <= area.1);
        }
    }

    fn rect(layout: &Layout, i: usize) -> (f32, f32, f32, f32) {
        let m = layout.screens[i].1;
        let (x0, y0) = transform(&m, (0.0, 0.0));
        let (x1, y1) = transform(&m, (256.0, 192.0));
        (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1))
    }

    #[test]
    fn natural_stacks_top_over_bottom_at_native_size() {
        let l = setup(256.0, 384.0, params());
        assert_eq!(l.screens[0].0, Screen::Top);
        assert_eq!(rect(&l, 0), (0.0, 0.0, 256.0, 192.0));
        assert_eq!(rect(&l, 1), (0.0, 192.0, 256.0, 384.0));
        assert_eq!(l.touch((10.0, 200.0), false), Some((10, 8)));
        assert_eq!(l.touch((10.0, 100.0), false), None);
    }

    #[test]
    fn integer_scaling_floors_the_scale_and_centers() {
        let l = setup(
            700.0,
            900.0,
            Params {
                integer: true,
                ..params()
            },
        );
        // min(700/256, 900/384) = 2.34 -> 2: 512 x 768, centered.
        assert_eq!(rect(&l, 0), (94.0, 66.0, 606.0, 450.0));
        assert_eq!(rect(&l, 1), (94.0, 450.0, 606.0, 834.0));
    }

    #[test]
    fn joint_part_splits_the_two_top_screens() {
        let p = Params {
            layout: LayoutType::Horizontal,
            gap: 8,
            integer: true,
            ..params()
        };
        let laid = setup_joint(1100.0, 400.0, p);
        let (a, b) = (laid.joint_part(0), laid.joint_part(1));
        assert_eq!((a.screens.len(), b.screens.len()), (1, 1));
        assert!(a.screens.iter().chain(&b.screens).all(|(s, _)| *s == Screen::Top));
        assert_eq!((a.screen_scale(Screen::Top), b.screen_scale(Screen::Top)), (Some(2.0), Some(2.0)));
        let (ra, rb) = (rect(&a, 0), rect(&b, 0));
        // Console 1's on the left, the gap (at their scale) between.
        assert_eq!(rb.0 - ra.2, 16.0);
        assert_eq!(a.touch((ra.0 + 10.0, ra.1 + 10.0), true), None);
        assert_eq!(b.touch_spot((10, 10)), None);
        // Swapped, console 2's on the left.
        let swapped = setup_joint(1100.0, 400.0, Params { swap: true, ..p });
        assert_eq!(rect(&swapped.joint_part(1), 0).0, ra.0);
        // Hybrid: console 1's big, and small beside console 2's.
        let hybrid = setup_joint(1100.0, 400.0, Params { layout: LayoutType::Hybrid, ..p });
        assert_eq!((hybrid.joint_part(0).screens.len(), hybrid.joint_part(1).screens.len()), (2, 1));
    }

    #[test]
    fn joint_keeps_both_top_screens_where_whole_sizes_would_drop_one() {
        let p = Params {
            layout: LayoutType::Vertical,
            sizing: Sizing::EmphasizeTop,
            integer: true,
            ..params()
        };
        assert_eq!(setup(256.0, 300.0, p).screens.len(), 1);
        let laid = setup_joint(256.0, 300.0, p);
        assert_eq!((laid.joint_part(0).screens.len(), laid.joint_part(1).screens.len()), (1, 1));
    }

    #[test]
    fn a_gap_and_a_swap_move_the_screens() {
        let l = setup(
            256.0,
            400.0,
            Params {
                gap: 16,
                swap: true,
                ..params()
            },
        );
        assert_eq!(rect(&l, 0), (0.0, 208.0, 256.0, 400.0));
        assert_eq!(rect(&l, 1), (0.0, 0.0, 256.0, 192.0));
    }

    #[test]
    fn rotation_by_90_puts_the_screens_side_by_side() {
        let l = setup(
            384.0,
            256.0,
            Params {
                rotation: Rotation::Deg90,
                ..params()
            },
        );
        // Natural at 90°: the top screen is on the right.
        assert_eq!(rect(&l, 0), (192.0, 0.0, 384.0, 256.0));
        assert_eq!(rect(&l, 1), (0.0, 0.0, 192.0, 256.0));
        // The touch screen's own (0, 0) is at its top-right corner.
        let p = l.touch((191.5, 0.5), false).unwrap();
        assert_eq!(p, (0, 0));
    }

    #[test]
    fn only_one_screen_and_aspect_stretch() {
        let l = setup(
            1000.0,
            400.0,
            Params {
                sizing: Sizing::TopOnly,
                aspect_top: Aspect::Wide16x9,
                ..params()
            },
        );
        assert_eq!(l.screens.len(), 1);
        let (x0, y0, x1, y1) = rect(&l, 0);
        assert!((y1 - y0 - 400.0).abs() < 0.01);
        assert!(((x1 - x0) / (y1 - y0) - 16.0 / 9.0).abs() < 0.01);
        assert_eq!(l.touch((500.0, 200.0), false), None);
    }

    #[test]
    fn emphasize_top_gives_the_top_screen_the_room() {
        let l = setup(
            512.0,
            600.0,
            Params {
                sizing: Sizing::EmphasizeTop,
                ..params()
            },
        );
        let (_, _, tw, _) = {
            let r = rect(&l, 0);
            (r.0, r.1, r.2 - r.0, r.3 - r.1)
        };
        let r = rect(&l, 1);
        assert!(tw > r.2 - r.0);
    }

    #[test]
    fn custom_sizes_each_screen_and_shrinks_only_as_needed() {
        let custom = |t: f32, b: f32, w: f32, h: f32| {
            let l = setup(
                w,
                h,
                Params { layout: LayoutType::Vertical, sizing: Sizing::Custom, custom: Some((t, b)), integer: true, ..params() },
            );
            (l.screen_scale(Screen::Top).unwrap(), l.screen_scale(Screen::Bottom).unwrap())
        };
        // Room for both: exactly as asked.
        assert_eq!(custom(3.0, 2.0, 1920.0, 1000.0), (3.0, 2.0));
        assert_eq!(custom(2.0, 3.0, 1920.0, 1000.0), (2.0, 3.0));
        // The larger one gives way first: the bottom keeps its 2.
        assert_eq!(custom(5.0, 2.0, 1920.0, 1000.0), (3.0, 2.0));
        // Not even room for that: both shrink together.
        assert_eq!(custom(6.0, 4.0, 1920.0, 1000.0), (2.0, 2.0));
        // Equal: Even, capped.
        assert_eq!(custom(2.0, 2.0, 1920.0, 1000.0), (2.0, 2.0));
    }

    #[test]
    fn hybrid_draws_three_screens_and_touch_hits_both_bottoms() {
        let l = setup(
            1200.0,
            600.0,
            Params {
                layout: LayoutType::Hybrid,
                swap: true,
                ..params()
            },
        );
        assert_eq!(l.screens.len(), 3);
        assert_eq!(l.screens[2].0, Screen::Bottom);
        let small = rect(&l, 1);
        let big = rect(&l, 2);
        let center = |r: (f32, f32, f32, f32)| ((r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0);
        assert_eq!(l.touch(center(small), false), Some((128, 96)));
        assert_eq!(l.touch(center(big), false), Some((128, 96)));
    }

    fn hybrid(w: f32, h: f32, rotation: Rotation, gap: u32, integer: bool, swap: bool) -> Layout {
        setup(
            w,
            h,
            Params {
                layout: LayoutType::Hybrid,
                rotation,
                gap,
                integer,
                swap,
                ..params()
            },
        )
    }

    fn near_rect(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
        [(a.0, b.0), (a.1, b.1), (a.2, b.2), (a.3, b.3)].iter().all(|(x, y)| (x - y).abs() < 0.01)
    }

    #[test]
    fn hybrid_without_a_gap_lays_out_as_melonds() {
        // 1200 / 768 = 600 / 384: small 1.5625×, big twice that.
        let l = hybrid(1200.0, 600.0, Rotation::Deg0, 0, false, false);
        assert_eq!(l.screens[2].0, Screen::Top);
        assert!(near_rect(rect(&l, 2), (0.0, 0.0, 800.0, 600.0)));
        assert!(near_rect(rect(&l, 0), (800.0, 0.0, 1200.0, 300.0)));
        assert!(near_rect(rect(&l, 1), (800.0, 300.0, 1200.0, 600.0)));
    }

    #[test]
    fn hybrid_keeps_the_screen_gap_between_the_big_screen_and_the_pair() {
        let l = hybrid(1600.0, 900.0, Rotation::Deg0, 16, false, false);
        let (top, bottom, big) = (rect(&l, 0), rect(&l, 1), rect(&l, 2));
        let s = (top.2 - top.0) / 256.0;
        assert!((top.0 - big.2 - 16.0 * s).abs() < 0.01);
        assert!((bottom.1 - top.3 - 16.0 * s).abs() < 0.01);
        // As long as the pair, its gap included.
        assert!(((big.3 - big.1) - (bottom.3 - top.1)).abs() < 0.01);
        assert!(big.0 >= -0.01 && bottom.2 <= 1600.01);
    }

    #[test]
    fn hybrid_integer_scales_every_screen_whole() {
        let mut checked = 0;
        for rotation in [Rotation::Deg0, Rotation::Deg90, Rotation::Deg180, Rotation::Deg270] {
            for gap in [0, 5, 8, 16, 90] {
                for (w, h) in [
                    (1920.0, 1080.0),
                    (1280.0, 720.0),
                    (2560.0, 1440.0),
                    (1366.0, 768.0),
                    (1080.0, 1920.0),
                    (720.0, 1280.0),
                ] {
                    for swap in [false, true] {
                        let l = hybrid(w, h, rotation, gap, true, swap);
                        if l.screens.len() != 3 {
                            // Too small for a whole pair: the top screen alone.
                            assert_eq!(l.screens.len(), 1);
                            assert_eq!(l.screens[0].0, Screen::Top);
                            assert!(l.screens[0].1[0].hypot(l.screens[0].1[1]) >= 1.0);
                            continue;
                        }
                        checked += 1;
                        let case = format!("{rotation:?} gap {gap} {w}x{h} swap {swap}");
                        assert_eq!(l.screens[2].0, if swap { Screen::Bottom } else { Screen::Top }, "{case}");
                        for (_, m) in &l.screens {
                            for v in [m[0].hypot(m[1]), m[2].hypot(m[3])] {
                                assert!((v - v.round()).abs() < 1e-4 && v >= 1.0, "{case}: scale {v}");
                            }
                        }
                        let s = l.screens[0].1[0].hypot(l.screens[0].1[1]);
                        let (top, bottom, big) = (rect(&l, 0), rect(&l, 1), rect(&l, 2));
                        let pair = (top.0.min(bottom.0), top.1.min(bottom.1), top.2.max(bottom.2), top.3.max(bottom.3));
                        // The pair lies along x when rotated a quarter turn.
                        let across_x = matches!(rotation, Rotation::Deg0 | Rotation::Deg180);
                        let span = |r: (f32, f32, f32, f32), x: bool| if x { (r.0, r.2) } else { (r.1, r.3) };
                        let ((p0, p1), (b0, b1)) = (span(pair, across_x), span(big, across_x));
                        let apart = (p0 - b1).max(b0 - p1);
                        assert!((apart - gap as f32 * s).abs() < 0.01, "{case}: {apart} apart");
                        let ((t0, t1), (u0, u1)) = (span(top, !across_x), span(bottom, !across_x));
                        assert!(((t0 - u1).max(u0 - t1) - gap as f32 * s).abs() < 0.01, "{case}");
                        let ((p0, p1), (b0, b1)) = (span(pair, !across_x), span(big, !across_x));
                        assert!(b0 >= p0 - 0.01 && b1 <= p1 + 0.01, "{case}: big outside the pair");
                        assert!(((b0 - p0) - (p1 - b1)).abs() <= 1.0, "{case}: big off centre");
                        for r in [top, bottom, big] {
                            let inside = r.0 >= -0.01 && r.1 >= -0.01 && r.2 <= w + 0.01 && r.3 <= h + 0.01;
                            assert!(inside, "{case}: {r:?}");
                        }
                    }
                }
            }
        }
        assert!(checked >= 150, "{checked}");

        // melonDS gave the big screen 2 × 392 / 192 = 4.083×; now 4×,
        // 8 px short of the pair at each end.
        let l = hybrid(1920.0, 1080.0, Rotation::Deg0, 8, true, false);
        let (top, bottom, big) = (rect(&l, 0), rect(&l, 1), rect(&l, 2));
        assert_eq!(big.2 - big.0, 1024.0);
        assert_eq!(top.2 - top.0, 512.0);
        assert_eq!((big.1 - top.1, bottom.3 - big.3), (8.0, 8.0));
        assert_eq!(top.0 - big.2, 16.0);
    }

    #[test]
    fn hybrid_touch_lands_on_both_bottoms_with_a_gap() {
        let center = |r: (f32, f32, f32, f32)| ((r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0);
        for rotation in [Rotation::Deg0, Rotation::Deg90, Rotation::Deg180, Rotation::Deg270] {
            let (w, h) = if matches!(rotation, Rotation::Deg0 | Rotation::Deg180) {
                (1920.0, 1080.0)
            } else {
                (1080.0, 1920.0)
            };
            let l = hybrid(w, h, rotation, 8, true, true);
            assert_eq!(l.screens[2].0, Screen::Bottom);
            let (small, big) = (rect(&l, 1), rect(&l, 2));
            assert_eq!(l.touch(center(small), false), Some((128, 96)), "{rotation:?}");
            assert_eq!(l.touch(center(big), false), Some((128, 96)), "{rotation:?}");
            let big_m = l.screens[2].1;
            assert_eq!(l.touch(transform(&big_m, (3.5, 4.5)), false), Some((3, 4)), "{rotation:?}");
            let small_m = l.screens[1].1;
            assert_eq!(l.touch(transform(&small_m, (250.5, 2.5)), false), Some((250, 2)), "{rotation:?}");
            // Midway between the big screen and the pair: neither.
            let top = rect(&l, 0);
            let pair = (top.0.min(small.0), top.1.min(small.1), top.2.max(small.2), top.3.max(small.3));
            let mid = if matches!(rotation, Rotation::Deg0 | Rotation::Deg180) {
                let x = if pair.0 > big.2 { (pair.0 + big.2) / 2.0 } else { (big.0 + pair.2) / 2.0 };
                (x, center(pair).1)
            } else {
                let y = if pair.1 > big.3 { (pair.1 + big.3) / 2.0 } else { (big.1 + pair.3) / 2.0 };
                (center(pair).0, y)
            };
            assert_eq!(l.touch(mid, false), None, "{rotation:?}");
        }
    }

    #[test]
    fn hybrid_integer_takes_the_step_a_whole_big_screen_frees() {
        // 1560 / (256 + 256 × 392 / 192 + 8) = 1.98, floored to 1; but at
        // 2× the big screen is a whole 4×: 1024 + 16 + 512 = 1552 fits.
        let l = hybrid(1560.0, 2000.0, Rotation::Deg0, 8, true, false);
        let (top, big) = (rect(&l, 0), rect(&l, 2));
        assert_eq!(top.2 - top.0, 512.0);
        assert_eq!(big.2 - big.0, 1024.0);
        assert!(big.0 >= 0.0 && top.2 <= 1560.0);
    }

    #[test]
    fn auto_follows_the_3d_screen() {
        assert_eq!(auto_sizing([true, true, true]), Sizing::EmphasizeTop);
        assert_eq!(auto_sizing([false, false, false]), Sizing::EmphasizeBottom);
        assert_eq!(auto_sizing([true, false, true]), Sizing::Even);
    }

    fn near(a: &M23, b: &M23) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
    }

    #[test]
    fn custom_from_a_layout_draws_that_layout_again() {
        // Every rotation and a stretched screen: the Custom layout
        // started from what is on screen puts each screen back exactly,
        // and touches land on the same pixels.
        for rotation in [Rotation::Deg0, Rotation::Deg90, Rotation::Deg180, Rotation::Deg270] {
            for layout in [LayoutType::Natural, LayoutType::Horizontal] {
                let p = Params {
                    rotation,
                    layout,
                    integer: true,
                    gap: 8,
                    aspect_bottom: Aspect::Wide16x9,
                    ..params()
                };
                let (w, h) = (1500.0, 1100.0);
                let laid = setup(w, h, p);
                let placement = Placement::from_layout(&laid, w, h);
                let custom = setup(
                    w,
                    h,
                    Params {
                        layout: LayoutType::Custom,
                        placement: Some(placement),
                        ..p
                    },
                );
                assert_eq!(custom.screens.len(), 2);
                for (screen, m) in &laid.screens {
                    let (_, c) = custom.screens.iter().find(|(s, _)| s == screen).unwrap();
                    assert!(near(m, c), "{rotation:?} {layout:?} {screen:?}: {m:?} vs {c:?}");
                }
                for spot in [(3, 4), (128, 96), (250, 190)] {
                    let at = laid.touch_spot(spot).unwrap();
                    assert_eq!(custom.touch(at, false), laid.touch(at, false), "{rotation:?} {layout:?}");
                }
            }
        }
    }

    #[test]
    fn custom_keeps_a_screen_against_its_edge_and_shrinks_to_fit() {
        let placement = Placement::new(
            ScreenPlace { x: 1.0, y: 0.0, scale: 3.0 },
            ScreenPlace { x: 0.0, y: 1.0, scale: 9.0 },
        );
        let p = Params {
            layout: LayoutType::Custom,
            placement: Some(placement),
            integer: true,
            ..params()
        };
        let l = setup(1000.0, 800.0, p);
        // Top: 3x against the top-right corner.
        assert_eq!(rect(&l, 0), (232.0, 0.0, 1000.0, 576.0));
        // Bottom: 9x doesn't fit, so the most whole size that does (3x),
        // against the bottom-left corner.
        assert_eq!(rect(&l, 1), (0.0, 224.0, 768.0, 800.0));
        // Without a placement, Custom lays out as Natural.
        let natural = setup(1000.0, 800.0, Params { placement: None, ..p });
        assert_eq!(natural, setup(1000.0, 800.0, Params { layout: LayoutType::Natural, ..p }));
    }

    /// Two consoles one over the other, as [`stacked_panes`] lays them
    /// out: each console's layout moved into the area.
    fn stacked(w: f32, h: f32, p: Params, margin: f32, extra: f32) -> [Layout; 2] {
        stacked_panes(w, h, p, margin, extra).map(|(offset, (pw, ph))| setup(pw, ph, p).translated(offset))
    }

    /// A layout's top and bottom edges.
    fn span_y(l: &Layout) -> (f32, f32) {
        let (_, y0, _, y1) = bounds(l);
        (y0, y1)
    }

    #[test]
    fn stacked_consoles_touch_without_a_gap_and_sit_centered() {
        let p = Params { integer: true, ..params() };
        let [a, b] = stacked(1000.0, 1000.0, p, 12.0, 0.0);
        let ((a0, a1), (b0, b1)) = (span_y(&a), span_y(&b));
        assert_eq!(a1, b0);
        // 1x (488 / 384) each: 768 between the margins' 976, 104 above
        // and below.
        assert_eq!((a0, b1), (116.0, 884.0));
        // As big as in the halves, and laid out alike.
        let halves = setup(1000.0, 488.0, p);
        assert_eq!(a.screen_scale(Screen::Top), halves.screen_scale(Screen::Top));
        assert_eq!(rect(&a, 0).0, rect(&halves, 0).0);
        assert_eq!(rect(&a, 0).0, rect(&b, 0).0);
    }

    #[test]
    fn stacked_consoles_are_the_screen_gap_apart() {
        // 2x (835 / 392): 16 pixels between the two consoles' facing
        // screens, as between a console's own two.
        let p = Params { integer: true, gap: 8, ..params() };
        let margin = 12.0 * 1.25;
        let [a, b] = stacked(1000.0, 1700.0, p, margin, 0.0);
        assert_eq!(a.screen_scale(Screen::Bottom), Some(2.0));
        let ((a0, a1), (b0, b1)) = (span_y(&a), span_y(&b));
        assert_eq!(b0 - a1, 16.0);
        assert_eq!(rect(&a, 1).1 - rect(&a, 0).3, 16.0);
        // Centered between the margins (on a whole pixel).
        assert!(((a0 - margin) - (1700.0 - margin - b1)).abs() <= 1.0, "{a0} {b1}");
        // Rotated a quarter turn: the screens side by side, the gap
        // between the consoles still at their scale.
        let p = Params { rotation: Rotation::Deg90, ..p };
        let [a, b] = stacked(1000.0, 1400.0, p, 0.0, 0.0);
        assert_eq!(a.screen_scale(Screen::Top), Some(2.0));
        let ((_, a1), (b0, _)) = (span_y(&a), span_y(&b));
        assert_eq!(b0 - a1, 16.0);
        assert_eq!(a1 - span_y(&a).0, 512.0);
    }

    #[test]
    fn stacked_consoles_filling_their_halves_keep_the_gap() {
        // Fractional: each console fills its half, so the screens give
        // up just what the gap between the consoles needs.
        let p = Params { gap: 8, ..params() };
        let [a, b] = stacked(1000.0, 1700.0, p, 12.0, 96.0);
        let halves = setup(1000.0, 838.0, p).screen_scale(Screen::Top).unwrap();
        let s = a.screen_scale(Screen::Top).unwrap();
        // 2 * 392s + 8s = 1676.
        assert!((s - 1676.0 / 792.0).abs() < 0.001, "{s} vs {halves}");
        assert!(s < halves && s > halves * 0.98, "{s} vs {halves}");
        let ((a0, a1), (b0, b1)) = (span_y(&a), span_y(&b));
        assert!((b0 - a1 - 8.0 * s).abs() < 0.05, "{a1} {b0}");
        assert!(a0 >= 11.99 && b1 <= 1688.01, "{a0} {b1}");
        // Whole sizes: a whole step down would cost far more, so the gap
        // gives way.
        let p = Params { integer: true, ..p };
        let [a, b] = stacked(1000.0, 808.0, p, 12.0, 96.0);
        assert_eq!(a.screen_scale(Screen::Top), Some(1.0));
        assert_eq!(span_y(&b).0, span_y(&a).1);
        // Whole sizes the strip doesn't reach: as in the halves, packed.
        let [a, b] = stacked(1000.0, 1000.0, p, 12.0, 96.0);
        assert_eq!(a.screen_scale(Screen::Top), Some(1.0));
        assert_eq!(span_y(&b).0 - span_y(&a).1, 8.0);
    }

    #[test]
    fn stacked_window_aspect_turned_a_quarter_is_never_shrunk() {
        // Stretched along their height by the pane's width over its
        // height: a taller pane would draw them shorter, so the strip is
        // left alone.
        let p = Params {
            rotation: Rotation::Deg90,
            aspect_top: Aspect::Window,
            aspect_bottom: Aspect::Window,
            ..params()
        };
        let panes = stacked_panes(1000.0, 1624.0, p, 12.0, 96.0);
        assert_eq!(panes[0].1, (1000.0, 800.0));
        let [a, _] = stacked(1000.0, 1624.0, p, 12.0, 96.0);
        let halves = setup(1000.0, 800.0, p);
        let ((a0, a1), (h0, h1)) = (span_y(&a), span_y(&halves));
        assert!(((a1 - a0) - (h1 - h0)).abs() < 0.01, "{} vs {}", a1 - a0, h1 - h0);
        assert!((h1 - h0 - 625.0).abs() < 0.5, "{}", h1 - h0);
        // Both top screens as one console's two, likewise.
        assert_eq!(joint_pane(1000.0, 1624.0, p, 96.0).1, (1000.0, 1624.0));
    }

    #[test]
    fn a_game_pane_is_laid_out_for_the_sizes_asked() {
        // Whole sizes, top 3x wanted: in the pane grown for 1x screens it
        // would fit, but the pair at 3x doesn't, so it is drawn at 2x.
        let one = Params {
            integer: true,
            sizing: Sizing::Custom,
            custom: Some((1.0, 1.0)),
            ..params()
        };
        let three = Params { custom: Some((3.0, 1.0)), ..one };
        let area = GamePane::Stacked {
            area: (1000.0, 1504.0),
            margin: 12.0,
            extra: 96.0,
        };
        assert_eq!(area.size(one), (1000.0, 788.0));
        let (w, h) = area.size(three);
        assert_eq!(setup(w, h, three).screen_scale(Screen::Top), Some(2.0));
        let [drawn, _] = stacked(1000.0, 1504.0, three, 12.0, 96.0);
        assert_eq!(drawn.screen_scale(Screen::Top), Some(2.0));
        assert_eq!(setup(1000.0, 788.0, three).screen_scale(Screen::Top), Some(3.0));
        assert_eq!(GamePane::Whole((640.0, 480.0)).size(three), (640.0, 480.0));
    }

    #[test]
    fn stacked_consoles_grow_into_the_strip_where_they_still_fit() {
        // Side by side screens stretched to the pane's shape: a taller
        // pane draws them bigger, and the pair still fits the area.
        let p = Params {
            layout: LayoutType::Horizontal,
            aspect_top: Aspect::Window,
            aspect_bottom: Aspect::Window,
            ..params()
        };
        let halves = setup(1600.0, 488.0, p).screen_scale(Screen::Top).unwrap();
        let [a, b] = stacked(1600.0, 1000.0, p, 12.0, 100.0);
        let s = a.screen_scale(Screen::Top).unwrap();
        assert!(s > halves * 1.05, "{s} vs {halves}");
        assert!((s - 538.0 / 384.0).abs() < 0.001, "{s}");
        let ((a0, a1), (b0, b1)) = (span_y(&a), span_y(&b));
        assert!((a1 - b0).abs() < 0.01);
        assert!(a0 >= 12.0 && b1 <= 988.0, "{a0} {b1}");
        // Centered as if the strip were part of the area, else as low as
        // staying above it lets it.
        let pair = b1 - a0;
        let want = 12.0 + ((976.0 + 100.0 - pair) / 2.0).min(976.0 - pair);
        assert!((a0 - want).abs() < 0.01, "{a0} vs {want}");
    }

    #[test]
    fn a_moved_layout_keeps_its_touch() {
        let l = setup(256.0, 384.0, params()).translated((100.0, 50.0));
        assert_eq!(rect(&l, 1), (100.0, 242.0, 356.0, 434.0));
        assert_eq!(l.touch((110.0, 250.0), false), Some((10, 8)));
        assert_eq!(l.touch((110.0, 150.0), false), None);
        assert_eq!(l.touch(l.touch_spot((10, 8)).unwrap(), false), Some((10, 8)));
        // Hybrid's big bottom screen too.
        let h = hybrid(1080.0, 1920.0, Rotation::Deg90, 8, true, true).translated((-30.0, 70.0));
        let center = |r: (f32, f32, f32, f32)| ((r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0);
        assert_eq!(h.touch(center(rect(&h, 2)), false), Some((128, 96)));
        assert_eq!(h.touch(center(rect(&h, 1)), false), Some((128, 96)));
    }

    #[test]
    fn the_joint_pane_grows_into_the_strip_where_it_still_fits() {
        let p = Params {
            layout: LayoutType::Horizontal,
            aspect_top: Aspect::Window,
            aspect_bottom: Aspect::Window,
            ..params()
        };
        assert_eq!(joint_pane(1600.0, 600.0, p, 0.0), ((0.0, 0.0), (1600.0, 600.0)));
        let (offset, (pw, ph)) = joint_pane(1600.0, 600.0, p, 100.0);
        assert_eq!((pw, ph), (1600.0, 700.0));
        let laid = setup_joint(pw, ph, p).translated(offset);
        let before = setup_joint(1600.0, 600.0, p).screen_scale(Screen::Top).unwrap();
        assert!(laid.screen_scale(Screen::Top).unwrap() > before * 1.1);
        let (y0, y1) = span_y(&laid);
        assert!(y0 >= 0.0 && y1 <= 600.0, "{y0} {y1}");
        // Centered as if the strip were there too, else as low as it
        // can go above it.
        let centered = (700.0 - (y1 - y0)) / 2.0;
        assert!((y0 - centered.min(600.0 - (y1 - y0))).abs() < 0.01, "{y0} {y1}");
        // Content that fills the area already stays as it was.
        let over = Params { layout: LayoutType::Vertical, ..params() };
        assert_eq!(joint_pane(1600.0, 600.0, over, 100.0), ((0.0, 0.0), (1600.0, 600.0)));
        // Content with room to spare sits where it would with no bar.
        let small = Params { integer: true, ..params() };
        let (offset, (pw, ph)) = joint_pane(1600.0, 600.0, small, 100.0);
        let (y0, y1) = span_y(&setup_joint(pw, ph, small).translated(offset));
        let (n0, n1) = span_y(&setup_joint(1600.0, 700.0, small));
        assert!((y0 - n0).abs() <= 1.0 && (y1 - n1).abs() <= 1.0, "{y0} {y1} vs {n0} {n1}");
    }

    #[test]
    fn stacked_consoles_sit_where_they_would_with_no_bar() {
        // Width-bound 1x consoles (768 tall as a pair) in a 1000 area
        // with a 100 strip under it: centered on the 1100, as with no
        // bar, so not moved up at all.
        let p = Params { integer: true, ..params() };
        let [a, b] = stacked(1000.0, 1000.0, p, 12.0, 100.0);
        let ((a0, _), (_, b1)) = (span_y(&a), span_y(&b));
        assert_eq!((a0, b1), (166.0, 934.0));
        // Taller pair: only as far up as staying above the strip needs.
        let [a, b] = stacked(1000.0, 800.0, p, 12.0, 100.0);
        let ((a0, a1), (b0, b1)) = (span_y(&a), span_y(&b));
        assert_eq!(a1, b0);
        assert!(b1 <= 788.0 && a0 >= 12.0, "{a0} {b1}");
    }

    #[test]
    fn custom_draws_one_screen_for_the_one_screen_sizings() {
        let placement = Placement::new(
            ScreenPlace { x: 0.0, y: 0.0, scale: 1.0 },
            ScreenPlace { x: 1.0, y: 1.0, scale: 1.0 },
        );
        let p = Params {
            layout: LayoutType::Custom,
            placement: Some(placement),
            sizing: Sizing::TopOnly,
            ..params()
        };
        let l = setup(600.0, 600.0, p);
        assert_eq!(l.screens.len(), 1);
        assert_eq!(l.screens[0].0, Screen::Top);
        assert_eq!(l.touch((500.0, 500.0), false), None);
        let l = setup(600.0, 600.0, Params { sizing: Sizing::BottomOnly, ..p });
        assert_eq!(l.screens[0].0, Screen::Bottom);
        assert_eq!(l.touch((344.0 + 10.0, 408.0 + 8.0), false), Some((10, 8)));
    }

    #[test]
    fn the_picture_in_picture_sits_beside_the_top_screen_by_default() {
        // The owner's 1080p setup: Horizontal, Emphasize top, gap 8, whole
        // sizes. The top screen is 5x at (50, 60)-(1330, 1020), the bottom
        // one 2x at (1358, 348)-(1870, 732).
        let p = Params { layout: LayoutType::Horizontal, sizing: Sizing::EmphasizeTop, gap: 8, integer: true, ..params() };
        let area = (1920.0, 1080.0);
        // 2x would run into the bottom screen: 1x, 8 * (5 + 1) / 2 = 24
        // right of the top screen, tops lined up.
        let (r, scale) = pip_rect(area, p, None, pip_default_scale(area, p), (20.0, 75.0));
        assert_eq!((r, scale), ((1354.0, 60.0, 1610.0, 252.0), 1.0));
        // Bottom screens hidden: the top screen alone, centered.
        let top = Params { sizing: Sizing::TopOnly, ..p };
        let (r, scale) = pip_rect(area, top, None, 2.0, (20.0, 75.0));
        assert_eq!((r, scale), ((1624.0, 60.0, 1880.0, 252.0), 1.0));
        // No room beside it: the corner, as before.
        let wide = Params { layout: LayoutType::Natural, sizing: Sizing::Even, ..params() };
        let full = setup(1024.0, 768.0, Params { layout: LayoutType::Horizontal, ..wide });
        assert!(full.screens.iter().any(|(_, m)| screen_bounds(m).2 > 1000.0));
        let (r, _) = pip_rect((1024.0, 768.0), Params { layout: LayoutType::Horizontal, ..wide }, None, 1.0, (20.0, 75.0));
        assert_eq!((r.0, r.1), (1024.0 - 256.0 - 20.0, 75.0));
    }

    /// Hybrid mode with melonDS's own layouts draws exactly its Hybrid.
    #[test]
    fn hybrid_mode_lays_melonds_layouts_out_as_hybrid() {
        for layout in [LayoutType::Natural, LayoutType::Vertical, LayoutType::Horizontal] {
            for (gap, integer) in [(0, false), (8, false), (0, true), (8, true)] {
                for swap in [false, true] {
                    let p = Params { layout, gap, integer, swap, hybrid: true, ..params() };
                    let hybrid = Params { layout: LayoutType::Hybrid, hybrid: false, ..p };
                    for (w, h) in [(1920.0, 1080.0), (1000.0, 1400.0)] {
                        let laid = setup(w, h, p);
                        assert_eq!(laid, setup(w, h, hybrid), "{layout:?} gap {gap} integer {integer} swap {swap}");
                        assert_eq!(laid.screens.len(), 3);
                        assert_eq!(laid.spots().last().map(|(s, _, _)| s), Some(Spot::Large));
                    }
                }
            }
        }
        // Without it, the layout as picked.
        let natural = Params { hybrid: false, ..params() };
        assert_eq!(setup(1920.0, 1080.0, natural).screens.len(), 2);
    }

    /// Custom with Hybrid mode: the large copy at its own place, drawn
    /// last; swapped, the bottom screen's, which takes touches too.
    #[test]
    fn hybrid_mode_in_custom_draws_the_large_copy_at_its_place() {
        let placement = Placement {
            hybrid: Some(ScreenPlace { x: 0.0, y: 0.0, scale: 4.0 }),
            ..Placement::new(ScreenPlace { x: 1.0, y: 0.0, scale: 2.0 }, ScreenPlace { x: 1.0, y: 1.0, scale: 2.0 })
        };
        let p = Params {
            layout: LayoutType::Custom,
            placement: Some(placement),
            integer: true,
            hybrid: true,
            ..params()
        };
        let l = setup(1600.0, 800.0, p);
        assert_eq!(l.screens.len(), 3);
        assert_eq!(l.screens.iter().map(|(s, _)| *s).collect::<Vec<_>>(), [Screen::Top, Screen::Bottom, Screen::Top]);
        assert_eq!(rect(&l, 0), (1088.0, 0.0, 1600.0, 384.0));
        assert_eq!(rect(&l, 1), (1088.0, 416.0, 1600.0, 800.0));
        assert_eq!(rect(&l, 2), (0.0, 0.0, 1024.0, 768.0));
        assert_eq!(l.spot(Spot::Large), Some(l.screens[2].1));
        // Nothing on the copy of the top screen is a touch.
        assert_eq!(l.touch((512.0, 384.0), false), None);
        assert_eq!(l.touch((1088.0 + 20.0, 416.0 + 10.0), false), Some((10, 5)));
        // Swapped: the bottom screen's copy, and the two keep their places.
        let swapped = setup(1600.0, 800.0, Params { swap: true, ..p });
        assert_eq!(swapped.screens[2].0, Screen::Bottom);
        assert_eq!((rect(&swapped, 0), rect(&swapped, 1)), (rect(&l, 0), rect(&l, 1)));
        assert_eq!(swapped.touch((4.0 * 3.5, 4.0 * 4.5), false), Some((3, 4)));
        assert_eq!(swapped.touch((1088.0 + 20.0, 416.0 + 10.0), false), Some((10, 5)));
        assert_eq!(placement.swapped(true, false), placement);
        // Hybrid mode off: the two screens alone.
        assert_eq!(setup(1600.0, 800.0, Params { hybrid: false, ..p }).screens.len(), 2);
        // Started from Hybrid's own layout: every screen where it was.
        let hybrid = Params { layout: LayoutType::Natural, placement: None, ..p };
        let laid = setup(1600.0, 800.0, hybrid);
        let from = Placement::from_layout(&laid, 1600.0, 800.0);
        assert!(from.hybrid.is_some());
        let again = setup(1600.0, 800.0, Params { placement: Some(from), ..p });
        for ((a, b), (c, d)) in laid.screens.iter().zip(&again.screens) {
            assert_eq!(a, c);
            assert!(near(b, d), "{b:?} vs {d:?}");
        }
    }

    fn spot_rect(l: &Layout, spot: Spot) -> (f32, f32, f32, f32) {
        screen_bounds(&l.spot(spot).unwrap())
    }

    /// Hybrid mode's places made in one pane keep the large copy beside
    /// the pair, the screen gap apart, in a pane of another size.
    #[test]
    fn hybrid_mode_in_custom_keeps_the_large_copy_beside_the_pair_elsewhere() {
        for (gap, integer) in [(0, false), (8, false), (0, true), (8, true)] {
            let hybrid = Params { hybrid: true, gap, integer, ..params() };
            let made = (1280.0, 720.0);
            let laid = setup(made.0, made.1, hybrid);
            let placement = Placement {
                made_in: Some(made),
                ..Placement::from_layout(&laid, made.0, made.1)
            };
            let p = Params {
                layout: LayoutType::Custom,
                placement: Some(placement),
                ..hybrid
            };
            let pair = |l: &Layout| {
                let (t, b) = (spot_rect(l, Spot::Top), spot_rect(l, Spot::Bottom));
                (t.0.min(b.0), t.1.min(b.1), t.2.max(b.2), t.3.max(b.3))
            };
            let made_big = spot_rect(&laid, Spot::Large);
            let made_pair = pair(&laid);
            for (w, h) in [(1920.0, 1080.0), (2560.0, 1080.0), (1600.0, 1080.0), (1280.0, 900.0)] {
                let l = setup(w, h, p);
                let (big, pair) = (spot_rect(&l, Spot::Large), pair(&l));
                let s = l.screen_scale(Screen::Top).unwrap();
                let at = format!("gap {gap} integer {integer} in {w}x{h}");
                assert!((pair.0 - big.2 - gap as f32 * s).abs() < 0.01, "{at}: {big:?} {pair:?}");
                // Lined up down the pane as made.
                assert!(((pair.1 - big.1) - (made_pair.1 - made_big.1)).abs() <= 1.0, "{at}: {big:?} {pair:?}");
                assert!(big.0 >= -0.01 && pair.2 <= w + 0.01, "{at}: {big:?} {pair:?}");
            }
        }
    }

    /// Hybrid mode draws every screen 4:3, Custom's places too, so a
    /// Custom layout started from it draws it again whatever the aspects.
    #[test]
    fn hybrid_mode_in_custom_draws_every_screen_at_4_3() {
        for aspect in [Aspect::Wide16x9, Aspect::Window, Aspect::Ds3] {
            let hybrid = Params {
                hybrid: true,
                aspect_top: aspect,
                aspect_bottom: Aspect::Wide21x9,
                ..params()
            };
            for (w, h) in [(1280.0, 720.0), (1920.0, 1080.0)] {
                let laid = setup(w, h, hybrid);
                let from = Placement::from_layout(&laid, w, h);
                let custom = Params {
                    layout: LayoutType::Custom,
                    placement: Some(from),
                    ..hybrid
                };
                let again = setup(w, h, custom);
                for spot in [Spot::Top, Spot::Bottom, Spot::Large] {
                    let (a, b) = (spot_rect(&laid, spot), spot_rect(&again, spot));
                    assert!(near_rect(a, b), "{aspect:?} {spot:?}: {a:?} vs {b:?}");
                }
                // Without Hybrid mode the aspects apply again.
                let off = setup(w, h, Params { hybrid: false, ..custom });
                let top = spot_rect(&off, Spot::Top);
                assert!(top.2 - top.0 > (top.3 - top.1) * 4.0 / 3.0 + 1.0, "{aspect:?}: {top:?}");
            }
        }
    }

    /// The screen drawn last under a point takes the touch: Hybrid mode's
    /// large copy over the small bottom screen.
    #[test]
    fn a_large_copy_over_the_bottom_screen_takes_its_touches() {
        let placement = Placement {
            hybrid: Some(ScreenPlace { x: 0.0, y: 0.0, scale: 4.0 }),
            ..Placement::new(ScreenPlace { x: 1.0, y: 0.0, scale: 2.0 }, ScreenPlace { x: 0.0, y: 1.0, scale: 2.0 })
        };
        let p = Params {
            layout: LayoutType::Custom,
            placement: Some(placement),
            integer: true,
            hybrid: true,
            ..params()
        };
        // Copy 1024x768 at 0,0; the bottom screen 512x384 at 0,416 under it.
        let l = setup(1600.0, 800.0, p);
        assert_eq!(rect(&l, 1), (0.0, 416.0, 512.0, 800.0));
        assert_eq!(l.spot(Spot::Large).map(|m| screen_bounds(&m)), Some((0.0, 0.0, 1024.0, 768.0)));
        // The top screen's copy covers it there: no touch.
        assert_eq!(l.touch((100.0, 500.0), false), None);
        // Below the copy, the bottom screen.
        assert_eq!(l.touch((100.0, 790.0), false), Some((50, 187)));
        // Swapped, the copy is the bottom screen's: touched where it shows.
        let swapped = setup(1600.0, 800.0, Params { swap: true, ..p });
        assert_eq!(swapped.touch((100.0, 500.0), false), Some((25, 125)));
        assert_eq!(swapped.touch((100.0, 790.0), false), Some((50, 187)));
        // melonDS's own layouts never overlap: as before.
        let natural = setup(256.0, 384.0, params());
        assert_eq!(natural.touch((10.0, 100.0), false), None);
        assert_eq!(natural.touch((10.0, 200.0), false), Some((10, 8)));
    }

    /// A Custom layout without places, or whose places have no large
    /// copy, still draws Hybrid mode's: as melonDS's Hybrid, or the copy
    /// where Hybrid draws it.
    #[test]
    fn hybrid_mode_in_custom_without_a_copy_draws_hybrids() {
        let hybrid = Params { hybrid: true, ..params() };
        assert!(hybrid.draws_as_hybrid());
        assert!(Params { layout: LayoutType::Hybrid, ..params() }.draws_as_hybrid());
        assert!(!params().draws_as_hybrid());
        let unplaced = Params {
            layout: LayoutType::Custom,
            sizing: Sizing::TopOnly,
            ..hybrid
        };
        assert!(unplaced.draws_as_hybrid());
        assert_eq!(setup(1280.0, 720.0, unplaced).screens.len(), 3);
        let two = Placement::new(ScreenPlace { x: 1.0, y: 0.0, scale: 1.0 }, ScreenPlace { x: 1.0, y: 1.0, scale: 1.0 });
        let placed = Params {
            placement: Some(two),
            sizing: Sizing::Even,
            ..unplaced
        };
        assert!(!placed.draws_as_hybrid());
        let l = setup(1280.0, 720.0, placed);
        assert_eq!(l.screens.len(), 3);
        let laid = setup(1280.0, 720.0, hybrid);
        assert!(near(&l.spot(Spot::Large).unwrap(), &laid.spot(Spot::Large).unwrap()));
        let plain = setup(1280.0, 720.0, Params { hybrid: false, ..placed });
        assert_eq!((rect(&l, 0), rect(&l, 1)), (rect(&plain, 0), rect(&plain, 1)));
    }
}
