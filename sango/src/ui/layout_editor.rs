//! The DS screen editor (Settings > Graphics, Interactive mode): the
//! whole window shows the game area of one kind of session, its screens
//! live when that session is running and as labeled boxes when not, with
//! the settings that resizing leaves alone along the top.
//!
//! - In melonDS's own layouts (Natural, Vertical, Horizontal), the line
//!   between a console's screens drags: one screen grows as the other
//!   shrinks, and the sizes land in the Custom sizing's two multipliers.
//! - Dragging a screen itself moves it, in Sango's Custom layout (a
//!   screen dragged in another layout switches to Custom, every screen
//!   staying where it was). Each screen also resizes from its corner.
//!   Edges are pulled onto the area's edges and middle and onto the other
//!   screens' edges (the screen gap apart when side by side) and middles.
//! - Replays and live spectating can show both consoles: their Custom
//!   layout for both places all four screens over the whole game area.
//! - Hybrid mode adds melonDS's Hybrid third screen, a large copy of one
//!   screen: the Custom layout places it like the others.
//!
//! Whole sizes unless Fractional scaling is on. Every change is a new
//! [`DsDisplay`], applied and saved at once. The same places can be typed
//! in Manual mode ([`effective_places`], [`with_position`]).

use iced::mouse;
use iced::widget::canvas::{self, Path, Stroke};
use iced::{Color, Point, Rectangle, Size};

use crate::config::{DsDisplay, DsLayoutContext, DsLayoutKey, OpponentView};
use crate::platform::video::ds_layout::{
    self, gap_between, LayoutType, Placement, Screen, ScreenPlace, Sizing, Spot, M23,
};
use crate::platform::video::framebuffer::AreaOf;

/// How far (in logical pixels) a dragged screen's edge is pulled onto an
/// edge or a middle.
pub const SNAP: f32 = 8.0;
/// How near (in logical pixels) the cursor must be to grab a line or a
/// corner handle.
const GRAB: f32 = 8.0;
/// The corner handle's side, in logical pixels.
const HANDLE: f32 = 14.0;
/// The smallest size a screen can be dragged to with Fractional scaling.
const MIN_FRACTIONAL: f32 = 0.25;

/// The layout settings a screen editor or the settings' pixel positions
/// lay the screens out with: the display settings, Auto's guess as Even.
pub fn base_params(display: DsDisplay, fractional_scaling: bool) -> ds_layout::Params {
    let (sizing, custom) = display.resolve(match display.sizing {
        Sizing::Auto => Sizing::Even,
        s => s,
    });
    ds_layout::Params {
        custom,
        layout: display.layout,
        rotation: display.rotation,
        sizing,
        gap: display.gap,
        integer: !fractional_scaling,
        swap: display.swap,
        aspect_top: display.aspect_top,
        aspect_bottom: display.aspect_bottom,
        placement: None,
        hybrid: display.hybrid,
    }
}

/// [`base_params`] for two consoles' top screens laid out as one
/// console's two (see [`DsLayoutKey::joint`]): console 1's as the top
/// screen, console 2's as the bottom one, both with the top screens'
/// aspect; Natural (and Custom before it has places) follows the
/// stacking (`view`), side by side or one over the other.
pub fn joint_params(display: DsDisplay, view: OpponentView, fractional_scaling: bool) -> ds_layout::Params {
    let display = DsDisplay {
        sizing: crate::config::joint_sizing(display.sizing),
        ..display
    };
    let mut params = base_params(display, fractional_scaling);
    params.aspect_bottom = params.aspect_top;
    // No bottom screens to copy.
    params.hybrid = false;
    let unplaced = params.layout == LayoutType::Custom && display.placements.joint().is_none();
    // Natural, Horizontal and Vertical all follow the stacking (the
    // window's shape, while the view is picked for the viewer): two top
    // screens side by side or one over the other is the stacking itself.
    let follows = matches!(params.layout, LayoutType::Natural | LayoutType::Horizontal | LayoutType::Vertical);
    if follows || unplaced {
        params.layout = if view == OpponentView::StackHorizontally {
            LayoutType::Horizontal
        } else {
            LayoutType::Vertical
        };
    }
    params
}

/// [`base_params`] for a configuration: with both bottom screens hidden
/// (live spectating), one console's top screen alone, or both consoles'
/// as one console's two ([`joint_params`], stacked as `view` says).
pub fn key_params(
    display: DsDisplay,
    key: DsLayoutKey,
    view: OpponentView,
    fractional_scaling: bool,
) -> ds_layout::Params {
    if key.joint() {
        return joint_params(display, view, fractional_scaling);
    }
    let mut params = base_params(display, fractional_scaling);
    if key.hidden {
        params.sizing = Sizing::TopOnly;
        params.custom = None;
        // Hybrid lays out both screens whatever the sizing.
        if params.layout == LayoutType::Hybrid {
            params.layout = LayoutType::Natural;
        }
        params.hybrid = false;
    }
    params
}

/// A configuration's screens laid out in a pane of `w` × `h`: both top
/// screens as one console's two as [`ds_layout::setup_joint`] does
/// (both kept where whole scales leave one no room), any other as
/// [`ds_layout::setup`].
pub fn lay_out(key: DsLayoutKey, w: f32, h: f32, params: ds_layout::Params) -> ds_layout::Layout {
    if key.joint() {
        ds_layout::setup_joint(w, h, params)
    } else {
        ds_layout::setup(w, h, params)
    }
}

/// Both consoles one over the other, the second under the first, so the
/// bar's strip under them is kept free: stacked vertically, or both top
/// screens as one console's two laid out one over the other (`layout`:
/// theirs as [`joint_params`] gives it; one placed by hand stays in the
/// area the stacking left it).
pub fn stacks_vertically(key: DsLayoutKey, layout: LayoutType, view: OpponentView) -> bool {
    if key.joint() {
        match layout {
            LayoutType::Vertical => return true,
            LayoutType::Horizontal | LayoutType::Hybrid => return false,
            LayoutType::Natural | LayoutType::Custom => {}
        }
    }
    view == OpponentView::StackVertically
}

/// How both consoles share the game area when shown side by side or
/// stacked (and their Custom layout has no places yet).
pub fn split_of(view: OpponentView) -> AreaOf {
    match view {
        OpponentView::StackVertically => AreaOf::TopOfTwo,
        _ => AreaOf::LeftOfTwo,
    }
}

/// One Custom layout's game area, laid out: what the screen editor shows
/// and edits, all in the area's physical pixels.
#[derive(Clone, Copy, Debug)]
pub struct Scene {
    pub display: DsDisplay,
    /// The configuration's settings with the bottom screens shown (the
    /// same as [`Self::display`] unless they are hidden): what the
    /// picture-in-picture's default size is measured against.
    pub shown: DsDisplay,
    pub key: DsLayoutKey,
    /// [`base_params`].
    pub params: ds_layout::Params,
    /// The game area, physical pixels.
    pub area: (f32, f32),
    /// Physical pixels per logical one.
    pub scale: f32,
    /// How two consoles share the area before their screens are placed.
    pub split: AreaOf,
    /// The other console shows as a picture-in-picture over the area.
    pub pip: bool,
    /// How the session shows the other console (which way a Natural
    /// layout stacks both top screens, see [`joint_params`]).
    pub view: OpponentView,
    /// The one-console configuration's places, which each console's
    /// pane takes when both share the area without four-screen places of
    /// their own, as the session draws them ([`split_placement`]).
    pub split_placement: Option<Placement>,
    /// The area is an exported video's frame, not the window's game
    /// area: no margins between two consoles and no bar strip under
    /// them, and the picture-in-picture keeps a margin of a share of
    /// the video's height ([`VIDEO_PIP_MARGIN`]).
    pub video: bool,
}

/// The picture-in-picture inset's margin from the video's edges, as a
/// share of its height (see [`Scene::video`]).
pub const VIDEO_PIP_MARGIN: f32 = 0.02;

/// The strip (physical pixels, at `scale` per logical one) under a
/// configuration's game area that both its consoles one over the other
/// may size their panes into: the bar's ([`crate::session::view::bar_rest`]),
/// none when they aren't one over the other.
pub fn scene_extra(key: DsLayoutKey, layout: LayoutType, view: OpponentView, scale: f32) -> f32 {
    if key.both && stacks_vertically(key, layout, view) {
        crate::session::view::bar_rest(key.context) * scale
    } else {
        0.0
    }
}

/// The places each console's pane takes when both consoles share the
/// game area without four-screen places of their own: the one-console
/// configuration's, as the session draws them.
pub fn split_placement(config: &crate::config::Config, key: DsLayoutKey) -> Option<Placement> {
    let one = DsLayoutKey::one(key.context).with_hidden(key.hidden);
    config.display(one).placement(one, 0)
}

/// One console's pane in a [`Scene`].
#[derive(Clone, Copy, Debug)]
pub struct ScenePane {
    pub offset: (f32, f32),
    pub size: (f32, f32),
    pub params: ds_layout::Params,
}

/// One screen in a [`Scene`]: its console, which screen, its spot (Hybrid
/// mode's large copy is its own), its transform (into the area, offset
/// included) and box.
#[derive(Clone, Copy, Debug)]
pub struct SceneScreen {
    pub console: usize,
    pub screen: Screen,
    pub spot: Spot,
    pub m: M23,
    pub rect: (f32, f32, f32, f32),
}

/// A laid-out pane's screens as a [`Scene`]'s, moved by the pane's
/// `offset`.
fn scene_screens(laid: &ds_layout::Layout, console: usize, offset: (f32, f32)) -> Vec<SceneScreen> {
    laid.spots()
        .map(|(spot, screen, mut m)| {
            m[4] += offset.0;
            m[5] += offset.1;
            SceneScreen {
                console,
                screen,
                spot,
                m,
                rect: ds_layout::screen_bounds(&m),
            }
        })
        .collect()
}

impl Scene {
    /// The picture-in-picture's box and scale, when it shows.
    pub fn pip_rect(&self, scale: f32) -> Option<((f32, f32, f32, f32), f32)> {
        self.pip.then(|| {
            let params = self.panes()[0].params;
            // With the bottom screens hidden, the default size is still
            // the one the bottom screen has with them shown, Custom
            // places included.
            let basis = if self.key.hidden {
                let shown = self.key.with_hidden(false);
                ds_layout::Params {
                    placement: self.shown.placement(shown, 0),
                    ..base_params(self.shown, !self.params.integer)
                }
            } else {
                params
            };
            let margin = if self.video {
                let m = (self.area.1 * VIDEO_PIP_MARGIN).round();
                (m, m)
            } else {
                (
                    crate::session::view::PIP_MARGIN.0 * scale,
                    crate::session::view::PIP_MARGIN.1 * scale,
                )
            };
            ds_layout::pip_rect(
                self.area,
                params,
                self.display.pip,
                ds_layout::pip_default_scale(self.area, basis),
                margin,
            )
        })
    }

    /// Both consoles' four screens are placed over the whole area.
    pub fn four_screens(&self) -> bool {
        self.key.both
            && !self.key.hidden
            && self.display.layout == LayoutType::Custom
            && self.display.placements_of(self.key).is_some()
    }

    /// Two consoles one over the other, packed over the whole area
    /// ([`ds_layout::stacked_panes`]).
    pub fn packed(&self) -> bool {
        self.key.both && !self.key.joint() && !self.four_screens() && self.split == AreaOf::TopOfTwo
    }

    /// The bar's strip under the area (physical pixels) both consoles
    /// one over the other may size their panes into: by the split the
    /// area was drawn with (a live viewer stacks by the window's shape,
    /// whatever the setting says), and for both top screens as one
    /// console's two, by the stacking they were drawn in.
    pub fn extra(&self) -> f32 {
        let stacked = if self.key.joint() {
            stacks_vertically(self.key, self.params.layout, self.view)
        } else {
            self.key.both && self.split == AreaOf::TopOfTwo
        };
        if stacked && !self.video {
            crate::session::view::bar_rest(self.key.context) * self.scale
        } else {
            0.0
        }
    }

    /// Each console's pane, the main one first. Both top screens laid out
    /// as one console's two are one pane. Two consoles one over the
    /// other are packed as the session draws them
    /// ([`ds_layout::stacked_panes`]).
    pub fn panes(&self) -> Vec<ScenePane> {
        let d = self.display;
        if !self.key.both || self.key.joint() {
            let params = ds_layout::Params {
                placement: d.placement(self.key, 0),
                ..self.params
            };
            let (offset, size) = if self.key.joint() {
                ds_layout::joint_pane(self.area.0, self.area.1, params, self.extra())
            } else {
                ((0.0, 0.0), self.area)
            };
            return vec![ScenePane { offset, size, params }];
        }
        if self.four_screens() {
            return (0..2)
                .map(|i| ScenePane {
                    offset: (0.0, 0.0),
                    size: self.area,
                    params: ds_layout::Params {
                        placement: d.placement(self.key, i),
                        ..self.params
                    },
                })
                .collect();
        }
        // Each pane with the one-console configuration's places, as the
        // session draws it.
        let params = ds_layout::Params {
            placement: self.split_placement,
            ..self.params
        };
        self.split
            // A video keeps no margins around the split.
            .panes(self.area, if self.video { 0.0 } else { self.scale }, params, self.extra())
            .into_iter()
            .map(|(offset, size)| ScenePane { offset, size, params })
            .collect()
    }

    /// Every screen, in drawing order.
    pub fn screens(&self) -> Vec<SceneScreen> {
        let mut out = Vec::new();
        for (console, pane) in self.panes().into_iter().enumerate() {
            let laid = lay_out(self.key, pane.size.0, pane.size.1, pane.params);
            out.extend(scene_screens(&laid, console, pane.offset));
        }
        out
    }

    /// The screen `spot` shows (Hybrid mode's large copy: the top one,
    /// the bottom one with "Swap screens").
    pub fn spot_screen(&self, spot: Spot) -> Screen {
        spot.screen(self.params.swap)
    }

    /// The places every screen has now, as a Custom layout for this key:
    /// its own when it has them, else where the screens are drawn. Own
    /// places set in another area size are taken where they are drawn in
    /// this one (sizes kept), as if set here.
    pub fn places(&self) -> Vec<Placement> {
        if self.display.layout == LayoutType::Custom {
            if let Some(mut places) = self.display.placements_of(self.key) {
                for p in &mut places {
                    if p.made_in.is_none_or(|a| a == self.area) {
                        continue;
                    }
                    // Both screens, a hidden one too, as drawn here.
                    let laid = ds_layout::setup(
                        self.area.0,
                        self.area.1,
                        ds_layout::Params {
                            layout: LayoutType::Custom,
                            sizing: Sizing::Even,
                            placement: Some(*p),
                            ..self.params
                        },
                    );
                    for (spot, _, m) in laid.spots() {
                        let (x0, y0, x1, y1) = ds_layout::screen_bounds(&m);
                        let Some(place) = p.place_mut(spot) else {
                            continue;
                        };
                        // A screen filling the room keeps its share.
                        let (free_x, free_y) = (self.area.0 - (x1 - x0), self.area.1 - (y1 - y0));
                        if free_x > 0.5 {
                            place.x = share(x0, free_x);
                        }
                        if free_y > 0.5 {
                            place.y = share(y0, free_y);
                        }
                    }
                    p.made_in = Some(self.area);
                }
                // Hybrid mode on and places without a large copy (Custom
                // picked after Hybrid mode was ticked in another layout):
                // each console's copy where melonDS's Hybrid draws it here,
                // as the layout draws it until then.
                if self.params.hybrid && places.iter().any(|p| p.hybrid.is_none()) {
                    for (p, seed) in places.iter_mut().zip(hybrid_places(self)) {
                        p.hybrid = p.hybrid.or(seed.hybrid);
                    }
                }
                return places;
            }
        }
        self.panes()
            .into_iter()
            .map(|pane| {
                let laid = lay_out(self.key, pane.size.0, pane.size.1, pane.params);
                let mut p = Placement::from_layout_at(&laid, pane.offset, self.area.0, self.area.1);
                if self.key.both && !self.key.joint() {
                    // Placed over the whole area, a screen can draw wider
                    // than in its pane (a "Window" aspect follows the
                    // area's shape): keep its corner where it was seen.
                    for (spot, screen, m) in laid.spots() {
                        let (x0, y0, _, _) = ds_layout::screen_bounds(&m);
                        let Some(place) = p.place(spot) else {
                            continue;
                        };
                        let (a0, b0, a1, b1) = place_rect(self, screen, place);
                        let Some(place) = p.place_mut(spot) else {
                            continue;
                        };
                        place.x = share(x0 + pane.offset.0, self.area.0 - (a1 - a0));
                        place.y = share(y0 + pane.offset.1, self.area.1 - (b1 - b0));
                    }
                }
                p
            })
            .collect()
    }
}

/// Physical pixels per logical one now.
pub fn pixel_scale() -> f32 {
    let s = sango_ui::widgets::pixel_scale();
    if s.is_finite() && s > 0.0 {
        s
    } else {
        ds_layout::pixel_scale().unwrap_or(1.0)
    }
}

/// The game area a Custom layout was last drawn in and how two consoles
/// split it there, else the window (physical pixels) split as `view`
/// asks.
pub fn area_for(key: DsLayoutKey, display: DsDisplay, view: OpponentView) -> ((f32, f32), AreaOf) {
    match ds_layout::game_area(key.index()) {
        Some((area, split)) => (area, AreaOf::from_code(split)),
        None => {
            let s = pixel_scale();
            let window = sango_ui::widgets::window_size()
                .map(|(w, h)| (w * s, h * s))
                .unwrap_or((1280.0, 720.0));
            (fallback_area(window, key, display, view, s), split_of(view))
        }
    }
}

/// The game area before one is drawn: the window (physical pixels at
/// `scale` per logical one), less the strip consoles one over the other
/// keep for the bar under them (`display`: the configuration's settings).
pub fn fallback_area(
    window: (f32, f32),
    key: DsLayoutKey,
    display: DsDisplay,
    view: OpponentView,
    scale: f32,
) -> (f32, f32) {
    let layout = key_params(display, key, view, true).layout;
    let reserve = scene_extra(key, layout, view, scale);
    (window.0, (window.1 - reserve).max(1.0))
}

/// How a configuration's session shows the other console, as Settings
/// lays its screens out: the opponent view setting, but both top screens
/// as one console's two follow the stacking a live viewer's window picks
/// (see [`crate::session::view::joint_view`]).
pub fn settings_view(config: &crate::config::Config, key: DsLayoutKey) -> OpponentView {
    let view = match key.context {
        DsLayoutContext::Replays => config.opponent_view,
        DsLayoutContext::Spectating => config.live_opponent_view,
        DsLayoutContext::Matches => OpponentView::Off,
    };
    if key.joint() {
        crate::session::view::joint_view(view, config.display(key))
    } else {
        view
    }
}

/// A Custom layout's game area as the settings measure it: as last
/// drawn, else the window's size.
pub fn scene_for(config: &crate::config::Config, key: DsLayoutKey) -> Scene {
    let view = settings_view(config, key);
    let (area, split) = area_for(key, config.display(key), view);
    let params = key_params(config.display(key), key, view, config.fractional_scaling);
    let scale = pixel_scale();
    Scene {
        display: config.display(key),
        shown: config.display(key.with_hidden(false)),
        key,
        params,
        area,
        scale,
        split: match split {
            AreaOf::Whole => split_of(view),
            s => s,
        },
        pip: !key.both && key.context != DsLayoutContext::Matches && view == OpponentView::PictureInPicture,
        view,
        split_placement: split_placement(config, key),
        video: false,
    }
}

/// The places a Custom layout has (or would start with) in an area: for
/// the settings' pixel positions.
pub fn effective_places(scene: &Scene) -> Vec<Placement> {
    let display = DsDisplay {
        layout: LayoutType::Custom,
        ..scene.display
    };
    // Both top screens as one console's start from the stacking's layout.
    let layout = if scene.key.joint() {
        joint_params(display, scene.view, !scene.params.integer).layout
    } else {
        LayoutType::Custom
    };
    let custom = Scene {
        display,
        params: ds_layout::Params { layout, ..scene.params },
        ..*scene
    };
    custom.places()
}

/// A screen's box in the area for `place`, as the Custom layout draws it
/// (see `ds_layout::setup_custom`).
pub fn place_rect(scene: &Scene, screen: Screen, place: ScreenPlace) -> (f32, f32, f32, f32) {
    let one = Placement::new(place, place);
    let laid = ds_layout::setup(
        scene.area.0,
        scene.area.1,
        ds_layout::Params {
            layout: LayoutType::Custom,
            sizing: Sizing::Even,
            placement: Some(one),
            ..scene.params
        },
    );
    laid.screens
        .iter()
        .find(|(s, _)| *s == screen)
        .map(|(_, m)| ds_layout::screen_bounds(m))
        .unwrap_or((0.0, 0.0, 0.0, 0.0))
}

/// Which number of a screen's place is typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlaceField {
    /// Its left edge, pixels from the area's left.
    X,
    /// Its top edge, pixels from the area's top.
    Y,
    /// Its size multiplier.
    Size,
}

/// Where a console's screen is among a scene's places: both top screens
/// laid out as one console's two are its top (console 1's) and bottom
/// (console 2's) screens.
fn placed_as(scene: &Scene, console: usize, spot: Spot) -> (usize, Spot) {
    if scene.key.joint() {
        (0, if console == 0 { Spot::Top } else { Spot::Bottom })
    } else {
        (console, spot)
    }
}

/// A screen's place as numbers: left and top edges in the area's pixels,
/// and its size.
pub fn position(scene: &Scene, places: &[Placement], console: usize, spot: impl Into<Spot>) -> (f32, f32, f32) {
    let (console, spot) = placed_as(scene, console, spot.into());
    let Some(place) = places.get(console).and_then(|p| p.place(spot)) else {
        return (0.0, 0.0, 1.0);
    };
    let (x0, y0, _, _) = place_rect(scene, scene.spot_screen(spot), place);
    (x0, y0, place.scale)
}

/// The display with one screen's typed number applied to its Custom
/// layout (the layout switching to Custom, other screens staying put).
pub fn with_position(
    scene: &Scene,
    console: usize,
    spot: impl Into<Spot>,
    field: PlaceField,
    value: f32,
) -> DsDisplay {
    let (console, spot) = placed_as(scene, console, spot.into());
    let screen = scene.spot_screen(spot);
    let mut places = effective_places(scene);
    let Some(p) = places.get_mut(console) else {
        return scene.display;
    };
    let Some(place) = p.place(spot) else {
        return scene.display;
    };
    let mut new = place;
    match field {
        PlaceField::Size => new.scale = value,
        PlaceField::X | PlaceField::Y => {
            let (x0, y0, x1, y1) = place_rect(scene, screen, place);
            let (w, h) = (x1 - x0, y1 - y0);
            let share = |at: f32, free: f32| if free > 0.5 { (at / free).clamp(0.0, 1.0) } else { 0.5 };
            if field == PlaceField::X {
                new.x = share(value, scene.area.0 - w);
            } else {
                new.y = share(value, scene.area.1 - h);
            }
        }
    }
    if let Some(place) = p.place_mut(spot) {
        *place = new;
    }
    for p in &mut places {
        p.made_in = Some(scene.area);
    }
    let mut out = scene.display;
    out.layout = LayoutType::Custom;
    out.sizing = kept_sizing(scene);
    out.set_placements(scene.key, Some(&places));
    out
}

/// Whether `scene`'s screens are laid out as melonDS's Hybrid (Hybrid
/// mode with its own layouts, or Custom without places), which draws
/// both screens and the large copy whatever the sizing.
fn drawn_as_hybrid(scene: &Scene) -> bool {
    scene.panes().first().is_some_and(|pane| pane.params.draws_as_hybrid())
}

/// The sizing a Custom layout made from what `scene` draws keeps every
/// drawn screen with: a one-screen sizing is Even when Hybrid drew all
/// three (as Hybrid itself sizes them).
fn kept_sizing(scene: &Scene) -> Sizing {
    match scene.display.sizing {
        Sizing::TopOnly | Sizing::BottomOnly if drawn_as_hybrid(scene) => Sizing::Even,
        s => s,
    }
}

/// What a press grabbed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grab {
    /// A screen's body: it moves.
    Move(usize, Spot),
    /// A screen's corner handle: it resizes.
    Resize(usize, Spot),
    /// The line between a console's screens (melonDS's layouts).
    Line(usize, Line),
    /// The other console's picture-in-picture: it moves.
    PipMove,
    /// The picture-in-picture's corner handle: it resizes.
    PipResize,
}

/// The line between two stacked screens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    /// The screens stack down (else across).
    pub vertical: bool,
    /// The screen before the line along the stack.
    pub first: Screen,
    /// Where the line is along the stack, physical.
    pub at: f32,
    /// Its span across the stack, physical.
    pub span: (f32, f32),
}

/// A console's screen at `spot` (Hybrid's large copy is its own).
fn find(screens: &[SceneScreen], console: usize, spot: impl Into<Spot>) -> Option<&SceneScreen> {
    let spot = spot.into();
    screens.iter().find(|s| s.console == console && s.spot == spot)
}

/// A screen's scale (area pixels per native one, down the screen).
fn scale_of(m: &M23) -> f32 {
    m[2].hypot(m[3])
}

/// Whether the line between the screens can be dragged in `params`
/// (Hybrid mode sizes its screens itself).
fn has_line(params: &ds_layout::Params) -> bool {
    matches!(params.layout, LayoutType::Natural | LayoutType::Vertical | LayoutType::Horizontal)
        && !params.hybrid
        && !matches!(params.sizing, Sizing::TopOnly | Sizing::BottomOnly)
}

/// The line between a console's two screens.
pub fn line(screens: &[SceneScreen], console: usize) -> Option<Line> {
    let a = find(screens, console, Screen::Top)?.rect;
    let b = find(screens, console, Screen::Bottom)?.rect;
    let center = |r: (f32, f32, f32, f32)| ((r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0);
    let (ca, cb) = (center(a), center(b));
    let vertical = (cb.1 - ca.1).abs() >= (cb.0 - ca.0).abs();
    let (first, f, s) = if (vertical && ca.1 <= cb.1) || (!vertical && ca.0 <= cb.0) {
        (Screen::Top, a, b)
    } else {
        (Screen::Bottom, b, a)
    };
    Some(if vertical {
        Line {
            vertical,
            first,
            at: (f.3 + s.1) / 2.0,
            span: (f.0.min(s.0), f.2.max(s.2)),
        }
    } else {
        Line {
            vertical,
            first,
            at: (f.2 + s.0) / 2.0,
            span: (f.1.min(s.1), f.3.max(s.3)),
        }
    })
}

/// What the cursor at `q` (physical, in the area) would grab: a line
/// first (it sits between screens), then a corner handle, then a screen.
pub fn hit(scene: &Scene, screens: &[SceneScreen], q: (f32, f32), grab: f32, handle: f32) -> Option<Grab> {
    // The picture-in-picture is drawn over everything.
    if let Some(((x0, y0, x1, y1), _)) = scene.pip_rect(scene.scale) {
        if (x1 - handle - grab..=x1 + grab).contains(&q.0) && (y1 - handle - grab..=y1 + grab).contains(&q.1) {
            return Some(Grab::PipResize);
        }
        if (x0..=x1).contains(&q.0) && (y0..=y1).contains(&q.1) {
            return Some(Grab::PipMove);
        }
    }
    if has_line(&scene.params) && !scene.four_screens() && scene.display.layout != LayoutType::Custom {
        let consoles = screens.iter().map(|s| s.console + 1).max().unwrap_or(0);
        for console in 0..consoles {
            if let Some(l) = line(screens, console) {
                let (along, across) = if l.vertical { (q.1, q.0) } else { (q.0, q.1) };
                if (along - l.at).abs() <= grab && (l.span.0..=l.span.1).contains(&across) {
                    return Some(Grab::Line(console, l));
                }
            }
        }
    }
    // Last drawn is on top: its corner handle, then its body. Hybrid's
    // large copy is a screen of its own.
    for s in screens.iter().rev() {
        let (x0, y0, x1, y1) = s.rect;
        if (x1 - handle - grab..=x1 + grab).contains(&q.0) && (y1 - handle - grab..=y1 + grab).contains(&q.1) {
            return Some(Grab::Resize(s.console, s.spot));
        }
        if (x0..=x1).contains(&q.0) && (y0..=y1).contains(&q.1) {
            return Some(Grab::Move(s.console, s.spot));
        }
    }
    None
}

/// A size as dragged: whole (at least 1) without Fractional scaling,
/// else to the hundredth (at least [`MIN_FRACTIONAL`]).
fn snap_size(s: f32, integer: bool) -> f32 {
    if integer {
        s.round().max(1.0)
    } else {
        ((s * 100.0).round() / 100.0).max(MIN_FRACTIONAL)
    }
}

/// Where a box `size` long whose near edge was dragged to `lo` goes along
/// one axis of a room `room` long: pulled onto the room's edges and
/// middle, onto each other box `(start, end, gap)`'s far edge plus its
/// gap and near edge minus it (side by side, the gap apart), and onto
/// their edges and middles (lined up), when one is within `snap`; always
/// inside the room.
fn pull(lo: f32, size: f32, room: f32, others: &[(f32, f32, f32)], snap: f32) -> f32 {
    let mut best: Option<(f32, f32)> = None;
    let mut offer = |edge: f32, target: f32, at: f32| {
        let d = (edge - target).abs();
        if d <= snap && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, at));
        }
    };
    let (hi, mid) = (lo + size, lo + size / 2.0);
    offer(lo, 0.0, 0.0);
    offer(hi, room, room - size);
    offer(mid, room / 2.0, room / 2.0 - size / 2.0);
    for &(o0, o1, gap) in others {
        // Side by side.
        offer(lo, o1 + gap, o1 + gap);
        offer(hi, o0 - gap, o0 - gap - size);
        // Lined up.
        offer(lo, o0, o0);
        offer(hi, o1, o1 - size);
        offer(mid, (o0 + o1) / 2.0, (o0 + o1) / 2.0 - size / 2.0);
    }
    best.map(|(_, at)| at).unwrap_or(lo).clamp(0.0, (room - size).max(0.0))
}

fn share(at: f32, free: f32) -> f32 {
    if free > 0.5 {
        (at / free).clamp(0.0, 1.0)
    } else {
        0.5
    }
}

/// `start`'s places, one screen moved by `delta` (physical) from where
/// it was in `screens`, pulled onto an edge or middle within `snap`
/// physical pixels; side by side with another screen, the `gap` apart
/// that melonDS would put between the two at their sizes.
pub fn moved(
    start: &[Placement],
    screens: &[SceneScreen],
    area: (f32, f32),
    which: (usize, impl Into<Spot>),
    delta: (f32, f32),
    snap: f32,
    gap: u32,
) -> Vec<Placement> {
    let which = (which.0, which.1.into());
    let mut out = start.to_vec();
    let Some(s) = find(screens, which.0, which.1) else {
        return out;
    };
    let (x0, y0, x1, y1) = s.rect;
    let (w, h) = (x1 - x0, y1 - y0);
    let own = scale_of(&s.m);
    let others: Vec<_> = screens
        .iter()
        .filter(|o| (o.console, o.spot) != which)
        .map(|o| (o.rect, gap_between(gap, own, scale_of(&o.m))))
        .collect();
    let xs: Vec<_> = others.iter().map(|(r, g)| (r.0, r.2, *g)).collect();
    let ys: Vec<_> = others.iter().map(|(r, g)| (r.1, r.3, *g)).collect();
    let left = pull(x0 + delta.0, w, area.0, &xs, snap);
    let top = pull(y0 + delta.1, h, area.1, &ys, snap);
    if let Some(place) = out.get_mut(which.0).and_then(|p| p.place_mut(which.1)) {
        place.x = share(left, area.0 - w);
        place.y = share(top, area.1 - h);
    }
    out
}

/// `start`'s places, one screen resized by dragging its corner `delta`
/// (physical) from where it was in `screens`, its top-left corner kept
/// where the area allows. With Fractional scaling, the dragged edges are
/// pulled onto the area's edges and middle and the other screens' edges
/// (short of a screen beside it by the `gap` melonDS would put between
/// the two) within `snap`.
#[allow(clippy::too_many_arguments)]
pub fn resized(
    start: &[Placement],
    screens: &[SceneScreen],
    area: (f32, f32),
    which: (usize, impl Into<Spot>),
    delta: (f32, f32),
    integer: bool,
    snap: f32,
    gap: u32,
) -> Vec<Placement> {
    let which = (which.0, which.1.into());
    let mut out = start.to_vec();
    let Some(s) = find(screens, which.0, which.1) else {
        return out;
    };
    let (x0, y0, x1, y1) = s.rect;
    let scale = scale_of(&s.m);
    let (w, h) = (x1 - x0, y1 - y0);
    // The corner follows whichever way the cursor went further.
    let mut grow = ((w + delta.0) / w).max((h + delta.1) / h);
    if !integer {
        // The gap at the size the screen is growing to: the edge's
        // targets are found for the current size, close enough within
        // `snap`.
        let others: Vec<_> = screens
            .iter()
            .filter(|o| (o.console, o.spot) != which)
            .map(|o| (o.rect, gap_between(gap, scale * grow, scale_of(&o.m))))
            .collect();
        // The far edge (at `lo + len`) pulled onto a target within
        // `snap`: the growth that puts it there, and how far it moved.
        let edge = |lo: f32, len: f32, room: f32, targets: &mut dyn Iterator<Item = f32>| {
            let hi = lo + len * grow;
            let mut best: Option<(f32, f32)> = None;
            for t in std::iter::once(room).chain(std::iter::once(room / 2.0)).chain(targets) {
                let d = (hi - t).abs();
                if t > lo && d <= snap && best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, (t - lo) / len));
                }
            }
            best
        };
        let xs = edge(x0, w, area.0, &mut others.iter().flat_map(|(r, g)| [r.0 - g, r.0, r.2]));
        let ys = edge(y0, h, area.1, &mut others.iter().flat_map(|(r, g)| [r.1 - g, r.1, r.3]));
        if let Some((_, g)) = [xs, ys].into_iter().flatten().min_by(|a, b| a.0.total_cmp(&b.0)) {
            grow = g;
        }
    }
    let mut size = snap_size(scale * grow, integer);
    // At most what the area holds (the kept corner gives way if needed).
    let most = scale * (area.0 / w).min(area.1 / h);
    if size > most {
        size = if integer { most.floor().max(1.0) } else { most };
    }
    let (nw, nh) = (w * size / scale, h * size / scale);
    if let Some(place) = out.get_mut(which.0).and_then(|p| p.place_mut(which.1)) {
        place.scale = size;
        place.x = share(x0.min((area.0 - nw).max(0.0)), area.0 - nw);
        place.y = share(y0.min((area.1 - nh).max(0.0)), area.1 - nh);
    }
    out
}

/// `display` with Custom sizing at these drawn sizes of the top and
/// bottom screens ("Swap screen emphasis" swaps Custom's two sizes as it
/// draws them).
fn with_custom_sizes(display: DsDisplay, top: f32, bottom: f32) -> DsDisplay {
    let mut out = display;
    out.sizing = Sizing::Custom;
    if display.swap_emphasis {
        out.custom_top = bottom;
        out.custom_bottom = top;
    } else {
        out.custom_top = top;
        out.custom_bottom = bottom;
    }
    out
}

/// The biggest sizes the screens on either side of a console's line
/// can have with the line nearest `target` (physical, along the stack):
/// for each size of the first screen, the biggest second screen that
/// still fits (kept when the first can't grow beside it either), and of
/// those the pair whose line lands nearest (the bigger pair on a tie). Every pair that fills the room can be reached
/// this way, back and forth. Whole sizes, else hundredths.
pub fn line_dragged(scene: &Scene, console: usize, l: Line, target: f32, integer: bool) -> DsDisplay {
    if scene.panes().len() <= console {
        return scene.display;
    }
    let second = match l.first {
        Screen::Top => Screen::Bottom,
        Screen::Bottom => Screen::Top,
    };
    let at = |first: f32, other: f32| -> Option<(DsDisplay, f32)> {
        let (top, bottom) = match l.first {
            Screen::Top => (first, other),
            Screen::Bottom => (other, first),
        };
        let display = with_custom_sizes(scene.display, top, bottom);
        let (sizing, custom) = display.resolve(Sizing::Custom);
        // The pane at these sizes: consoles packed one over the other
        // move as their screens grow.
        let sized = Scene {
            params: ds_layout::Params {
                sizing,
                custom,
                ..scene.params
            },
            ..*scene
        };
        let pane = sized.panes().into_iter().nth(console)?;
        let laid = lay_out(scene.key, pane.size.0, pane.size.1, pane.params);
        let screens = scene_screens(&laid, console, pane.offset);
        // Drawn at the sizes asked (not shrunk to fit), stacked the same
        // way.
        let fits = |screen: Screen, want: f32| find(&screens, console, screen).is_some_and(|s| (scale_of(&s.m) - want).abs() < 0.001);
        if !fits(l.first, first) || !fits(second, other) {
            return None;
        }
        let now = line(&screens, console).filter(|n| n.vertical == l.vertical && n.first == l.first)?;
        Some((display, now.at))
    };
    // (A screen under half size is dropped by the layout.)
    let (lowest, step, most) = if integer { (1.0, 1.0, 16.0) } else { (0.5, 0.02, 16.0) };
    let mut best: Option<(f32, f32, DsDisplay)> = None;
    let mut first = lowest;
    while first <= most + 0.0001 {
        if at(first, lowest).is_none() {
            break;
        }
        // The biggest second size that still fits beside it.
        let other = if integer {
            let mut b = most;
            while b > lowest && at(first, b).is_none() {
                b -= 1.0;
            }
            b
        } else {
            let (mut lo, mut hi) = (lowest, most);
            for _ in 0..16 {
                let mid = (lo + hi) / 2.0;
                if at(first, mid).is_some() {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            (lo * 100.0).floor() / 100.0
        };
        // Only pairs where neither screen could grow: the same ends both
        // ways (a first screen that could still grow beside this second
        // one is the mirror of a second that could, which is never kept).
        let grows = at(((first + step) * 100.0).round() / 100.0, other).is_some();
        if let Some((display, line_at)) = at(first, other).filter(|_| !grows) {
            let d = (line_at - target).abs();
            let total = first + other;
            if best.is_none_or(|(bd, bt, _)| d < bd - 0.5 || ((d - bd).abs() <= 0.5 && total > bt)) {
                best = Some((d, total, display));
            }
        }
        first = ((first + step) * 100.0).round() / 100.0;
    }
    best.map(|(_, _, d)| d).unwrap_or(scene.display)
}

/// A drag in progress.
#[derive(Clone, Debug)]
struct Drag {
    grab: Grab,
    /// Where the press was, logical, in the widget.
    from: Point,
    /// The scene when it started.
    scene: Scene,
    screens: Vec<SceneScreen>,
    places: Vec<Placement>,
}

#[derive(Default)]
pub struct State {
    drag: Option<Drag>,
    hover: Option<Grab>,
}

/// The editor's canvas, sized to the game area.
pub struct Editor<M> {
    pub scene: Scene,
    /// Fill the screens and label them (no game under them).
    pub stand_in: bool,
    /// "Top screen", "Bottom screen", the consoles' names, and Hybrid
    /// mode's large copies of the top and bottom screens.
    pub labels: [String; 6],
    /// Each console's colour for its outlines, handles and lines (the
    /// Export page's: the players' DS colours), else the theme's accent.
    pub accents: Option<[Color; 2]>,
    pub on_change: Box<dyn Fn(DsDisplay) -> M>,
}

/// The picture-in-picture box's label from the editor's `labels`:
/// "Console 2 - Top screen", like the four-screen boxes'.
fn pip_label(labels: &[String; 6]) -> String {
    format!("{} - {}", labels[3], labels[0])
}

/// The built-in layout that draws every screen of `scene` (a Custom
/// layout) exactly where it is, the one it was made from (`before`)
/// first; `None` when none does. Hybrid mode's large copies have no
/// built-in match.
pub fn matching_layout(scene: &Scene, before: Option<LayoutType>) -> Option<LayoutType> {
    if scene.params.hybrid {
        return None;
    }
    let screens = scene.screens();
    let same = |a: &SceneScreen, b: &SceneScreen| {
        a.console == b.console
            && a.spot == b.spot
            && [a.rect.0 - b.rect.0, a.rect.1 - b.rect.1, a.rect.2 - b.rect.2, a.rect.3 - b.rect.3]
                .iter()
                .all(|d| d.abs() < 0.5)
    };
    let candidates = before
        .filter(|&l| l != LayoutType::Custom)
        .into_iter()
        .chain([LayoutType::Natural, LayoutType::Vertical, LayoutType::Horizontal]);
    for layout in candidates {
        let mut named = *scene;
        named.display.layout = layout;
        named.params = key_params(named.display, scene.key, scene.view, !scene.params.integer);
        let theirs = named.screens();
        if theirs.len() == screens.len() && screens.iter().zip(&theirs).all(|(a, b)| same(a, b)) {
            return Some(layout);
        }
    }
    None
}

impl<M> Editor<M> {
    /// Physical pixels per logical one in this widget.
    fn scale(&self, bounds: Rectangle) -> f32 {
        self.scene.area.0 / bounds.width.max(1.0)
    }

    /// The display after a drag from `drag` to `to` (logical).
    fn dragged(&self, drag: &Drag, to: Point, scale: f32) -> DsDisplay {
        let delta = ((to.x - drag.from.x) * scale, (to.y - drag.from.y) * scale);
        let scene = drag.scene;
        let integer = scene.params.integer;
        match drag.grab {
            Grab::Line(console, l) => line_dragged(
                &scene,
                console,
                l,
                l.at + if l.vertical { delta.1 } else { delta.0 },
                integer,
            ),
            Grab::Move(console, spot) | Grab::Resize(console, spot) => {
                let places = match drag.grab {
                    Grab::Move(..) => moved(
                        &drag.places,
                        &drag.screens,
                        scene.area,
                        (console, spot),
                        delta,
                        SNAP * scale,
                        scene.display.gap,
                    ),
                    _ => resized(
                        &drag.places,
                        &drag.screens,
                        scene.area,
                        (console, spot),
                        delta,
                        integer,
                        SNAP * scale,
                        scene.display.gap,
                    ),
                };
                // Set in this area (each Custom pane is the whole area).
                let places: Vec<_> = places
                    .into_iter()
                    .map(|p| Placement {
                        made_in: Some(scene.area),
                        ..p
                    })
                    .collect();
                // Hybrid mode stays on: its large copy keeps the place
                // it was drawn at, and every screen Hybrid drew stays.
                let mut out = scene.display;
                out.layout = LayoutType::Custom;
                out.sizing = kept_sizing(&scene);
                // A screen resized: the sizing is Custom's from here (its
                // sizes the main console's), one screen alone staying so.
                if matches!(drag.grab, Grab::Resize(..)) && !matches!(out.sizing, Sizing::TopOnly | Sizing::BottomOnly) {
                    if let Some(p) = places.first() {
                        out = with_custom_sizes(out, p.top.scale, p.bottom.scale);
                    }
                }
                out.set_placements(scene.key, Some(&places));
                out
            }
            Grab::PipMove | Grab::PipResize => {
                let mut out = scene.display;
                out.pip = pip_dragged(&scene, &drag.screens, drag.grab == Grab::PipResize, delta, scale);
                out
            }
        }
    }
}

/// The picture-in-picture's place after its body (`resize` false) or
/// corner was dragged `delta` (physical): moved, its edges pulled onto
/// the area's and the screens'; or resized from its corner, in whole
/// steps without Fractional scaling, never bigger than the area.
fn pip_dragged(scene: &Scene, screens: &[SceneScreen], resize: bool, delta: (f32, f32), scale: f32) -> Option<ScreenPlace> {
    let ((x0, y0, x1, y1), s) = scene.pip_rect(scene.scale)?;
    let (w, h) = (x1 - x0, y1 - y0);
    let (aw, ah) = scene.area;
    if resize {
        let (nw, nh) = (w / s, h / s);
        let grow = ((w + delta.0) / w).max((h + delta.1) / h);
        // Whole sizes only, as it is drawn.
        let mut size = snap_size(s * grow, true);
        let fit = (aw / nw).min(ah / nh);
        if size > fit {
            size = if fit >= 1.0 { fit.floor() } else { fit };
        }
        let (w, h) = (nw * size, nh * size);
        return Some(ScreenPlace {
            x: share(x0.min((aw - w).max(0.0)), aw - w),
            y: share(y0.min((ah - h).max(0.0)), ah - h),
            scale: size,
        });
    }
    // Beside a screen, the screen gap apart, as melonDS would put it
    // between the two at their sizes.
    let gaps: Vec<_> = screens.iter().map(|o| gap_between(scene.display.gap, s, scale_of(&o.m))).collect();
    let xs: Vec<_> = screens.iter().zip(&gaps).map(|(o, g)| (o.rect.0, o.rect.2, *g)).collect();
    let ys: Vec<_> = screens.iter().zip(&gaps).map(|(o, g)| (o.rect.1, o.rect.3, *g)).collect();
    let left = pull(x0 + delta.0, w, aw, &xs, SNAP * scale);
    let top = pull(y0 + delta.1, h, ah, &ys, SNAP * scale);
    Some(ScreenPlace {
        x: share(left, aw - w),
        y: share(top, ah - h),
        scale: s,
    })
}

/// A screen's (or the picture-in-picture's) box from `a` to `b`
/// (logical): its outline just outside it, so a screen at the area's
/// edge shows none there; filled and labeled as a stand-in, lit while
/// grabbed or hovered; its corner handle inside.
#[allow(clippy::too_many_arguments)]
fn draw_box(
    frame: &mut canvas::Frame,
    a: Point,
    b: Point,
    label: Option<String>,
    lit: bool,
    lit_handle: bool,
    accent: Color,
    text_color: Color,
) {
    let size = Size::new(b.x - a.x, b.y - a.y);
    if let Some(label) = label {
        frame.fill_rectangle(a, size, Color { a: 0.14, ..accent });
        frame.fill_text(canvas::Text {
            content: label,
            position: Point::new(a.x + size.width / 2.0, a.y + size.height / 2.0),
            color: text_color,
            size: iced::Pixels(15.0),
            align_x: iced::alignment::Horizontal::Center.into(),
            align_y: iced::alignment::Vertical::Center,
            ..canvas::Text::default()
        });
    } else if lit {
        frame.fill_rectangle(a, size, Color { a: 0.12, ..accent });
    }
    const WIDTH: f32 = 2.0;
    frame.stroke(
        &Path::rectangle(
            Point::new(a.x - WIDTH / 2.0, a.y - WIDTH / 2.0),
            Size::new(size.width + WIDTH, size.height + WIDTH),
        ),
        Stroke::default()
            .with_color(Color {
                a: if lit { 1.0 } else { 0.75 },
                ..accent
            })
            .with_width(WIDTH),
    );
    frame.fill_rectangle(
        Point::new(b.x - HANDLE, b.y - HANDLE),
        Size::new(HANDLE, HANDLE),
        Color {
            a: if lit_handle { 1.0 } else { 0.8 },
            ..accent
        },
    );
}

impl<M> canvas::Program<M> for Editor<M> {
    type State = State;

    fn update(
        &self,
        state: &mut State,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<iced::widget::Action<M>> {
        use iced::widget::Action;
        let iced::Event::Mouse(event) = event else {
            return None;
        };
        let scale = self.scale(bounds);
        let at = cursor.position_in(bounds);
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                let p = at?;
                let screens = self.scene.screens();
                let q = (p.x * scale, p.y * scale);
                state.drag = hit(&self.scene, &screens, q, GRAB * scale, HANDLE * scale).map(|grab| Drag {
                    grab,
                    from: p,
                    scene: self.scene,
                    places: self.scene.places(),
                    screens,
                });
                Some(Action::capture())
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) if state.drag.is_some() => {
                let before = state.drag.take().map(|d| d.scene.display.layout);
                // Screens dropped exactly where a built-in layout draws
                // them are that layout again, with what it does (sizing,
                // swaps) rather than places that only look like it.
                if self.scene.display.layout == LayoutType::Custom {
                    if let Some(named) = matching_layout(&self.scene, before) {
                        let mut display = self.scene.display;
                        display.layout = named;
                        return Some(Action::publish((self.on_change)(display)).and_capture());
                    }
                }
                Some(Action::request_redraw().and_capture())
            }
            mouse::Event::CursorMoved { .. } => {
                if let Some(drag) = state.drag.as_ref() {
                    // Over the options bar too.
                    let raw = cursor.land().position()?;
                    let to = Point::new(raw.x - bounds.x, raw.y - bounds.y);
                    let display = self.dragged(drag, to, scale);
                    if display == self.scene.display {
                        return Some(Action::capture());
                    }
                    return Some(Action::publish((self.on_change)(display)).and_capture());
                }
                let hover = at.and_then(|p| {
                    let screens = self.scene.screens();
                    hit(&self.scene, &screens, (p.x * scale, p.y * scale), GRAB * scale, HANDLE * scale)
                });
                if hover != state.hover {
                    state.hover = hover;
                    return Some(Action::request_redraw());
                }
                None
            }
            _ => at.map(|_| Action::capture()),
        }
    }

    fn draw(
        &self,
        state: &State,
        renderer: &iced::Renderer,
        theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let scale = self.scale(bounds);
        let to_widget = |(x, y): (f32, f32)| Point::new(x / scale, y / scale);
        let theme_accent = theme.extended_palette().primary.base.color;
        let accent_of = |console: usize| self.accents.map_or(theme_accent, |a| a[console.min(1)]);
        let text_color = theme.palette().text;
        let screens = self.scene.screens();
        let active = state.drag.as_ref().map(|d| d.grab).or(state.hover);
        let consoles = screens.iter().map(|s| s.console + 1).max().unwrap_or(0);
        for s in &screens {
            let (x0, y0, x1, y1) = s.rect;
            let mut label = match (s.spot, s.screen) {
                (Spot::Large, Screen::Top) => self.labels[4].clone(),
                (Spot::Large, Screen::Bottom) => self.labels[5].clone(),
                (_, Screen::Top) => self.labels[0].clone(),
                (_, Screen::Bottom) => self.labels[1].clone(),
            };
            if self.scene.key.joint() {
                // Each console's top screen, laid out as one console's.
                label = format!("{} - {}", self.labels[2 + usize::from(s.screen == Screen::Bottom)], self.labels[0]);
            } else if consoles > 1 {
                label = format!("{} - {label}", self.labels[2 + s.console.min(1)]);
            }
            draw_box(
                &mut frame,
                to_widget((x0, y0)),
                to_widget((x1, y1)),
                self.stand_in.then_some(label),
                matches!(active, Some(Grab::Move(c, sc) | Grab::Resize(c, sc)) if (c, sc) == (s.console, s.spot)),
                matches!(active, Some(Grab::Resize(c, sc)) if (c, sc) == (s.console, s.spot)),
                accent_of(s.console),
                text_color,
            );
        }
        // The other console's picture-in-picture, over the screens.
        if let Some(((x0, y0, x1, y1), _)) = self.scene.pip_rect(self.scene.scale) {
            draw_box(
                &mut frame,
                to_widget((x0, y0)),
                to_widget((x1, y1)),
                // Only the other console's top screen shows there.
                self.stand_in.then(|| pip_label(&self.labels)),
                matches!(active, Some(Grab::PipMove | Grab::PipResize)),
                matches!(active, Some(Grab::PipResize)),
                // The other console's screen.
                accent_of(1),
                text_color,
            );
        }
        if has_line(&self.scene.params) && self.scene.display.layout != LayoutType::Custom {
            for console in 0..consoles {
                let Some(l) = line(&screens, console) else {
                    continue;
                };
                let lit = matches!(active, Some(Grab::Line(c, _)) if c == console);
                let accent = accent_of(console);
                let (a, b) = if l.vertical {
                    (to_widget((l.span.0, l.at)), to_widget((l.span.1, l.at)))
                } else {
                    (to_widget((l.at, l.span.0)), to_widget((l.at, l.span.1)))
                };
                frame.stroke(
                    &Path::line(a, b),
                    Stroke::default()
                        .with_color(Color {
                            a: if lit { 1.0 } else { 0.85 },
                            ..accent
                        })
                        .with_width(if lit { 6.0 } else { 4.0 }),
                );
                // A grip in the middle.
                let mid = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
                let grip = if l.vertical { Size::new(40.0, 10.0) } else { Size::new(10.0, 40.0) };
                frame.fill_rectangle(Point::new(mid.x - grip.width / 2.0, mid.y - grip.height / 2.0), grip, accent);
            }
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &State, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.drag.is_none() && !cursor.is_over(bounds) {
            return mouse::Interaction::default();
        }
        match state.drag.as_ref().map(|d| d.grab).or(state.hover) {
            Some(Grab::Move(..) | Grab::PipMove) if state.drag.is_some() => mouse::Interaction::Grabbing,
            Some(Grab::Move(..) | Grab::PipMove) => mouse::Interaction::Grab,
            Some(Grab::Resize(..) | Grab::PipResize) => mouse::Interaction::ResizingDiagonallyDown,
            Some(Grab::Line(_, l)) if l.vertical => mouse::Interaction::ResizingVertically,
            Some(Grab::Line(..)) => mouse::Interaction::ResizingHorizontally,
            None => mouse::Interaction::default(),
        }
    }
}

/// The configuration's settings back to a new setup's (`default`, from
/// [`crate::config::Config::default_display`]): its layout, sizing, gap,
/// swaps, aspects, its Custom places and the picture-in-picture's. The
/// screen filter and the other configurations' places stay.
pub fn reset(display: DsDisplay, key: DsLayoutKey, default: DsDisplay) -> DsDisplay {
    let mut out = DsDisplay {
        filter: display.filter,
        placements: display.placements,
        pip: None,
        ..default
    };
    out.set_placements(key, None);
    out
}

/// `scene`'s settings with a Screen sizing picked: laid out as it lays
/// them out. In the Custom layout, each screen takes the size it would
/// have in Natural with that sizing, staying centered where it is.
pub fn sized(scene: &Scene, sizing: Sizing) -> DsDisplay {
    let mut out = scene.display;
    out.sizing = sizing;
    if scene.display.layout != LayoutType::Custom
        || matches!(sizing, Sizing::TopOnly | Sizing::BottomOnly | Sizing::Custom)
    {
        return out;
    }
    let mut places = scene.places();
    // The two screens take the sizing's sizes (Hybrid mode's large copy
    // keeps its own).
    let natural = DsDisplay {
        layout: LayoutType::Natural,
        sizing: if sizing == Sizing::Auto { Sizing::Even } else { sizing },
        hybrid: false,
        ..scene.display
    };
    let params = key_params(natural, scene.key, scene.view, !scene.params.integer);
    // The panes Natural would lay each console out in.
    let panes: Vec<(f32, f32)> = Scene {
        display: natural,
        params,
        ..*scene
    }
    .panes()
    .iter()
    .map(|pane| pane.size)
    .collect();
    for (console, p) in places.iter_mut().enumerate() {
        let pane = panes.get(console).or(panes.first()).copied().unwrap_or(scene.area);
        let laid = lay_out(scene.key, pane.0, pane.1, params);
        for screen in [Screen::Top, Screen::Bottom] {
            let Some(want) = laid.screen_scale(screen) else {
                continue;
            };
            let (x0, y0, x1, y1) = place_rect(scene, screen, p.get(screen));
            let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
            let mut new = p.get(screen);
            new.scale = want;
            let (a0, b0, a1, b1) = place_rect(scene, screen, new);
            let (w, h) = (a1 - a0, b1 - b0);
            new.x = share((cx - w / 2.0).clamp(0.0, (scene.area.0 - w).max(0.0)), scene.area.0 - w);
            new.y = share((cy - h / 2.0).clamp(0.0, (scene.area.1 - h).max(0.0)), scene.area.1 - h);
            *p.get_mut(screen) = new;
        }
    }
    out.set_placements(scene.key, Some(&places));
    out
}

/// Whether Hybrid mode does anything in a configuration: not where only
/// the top screens show.
pub fn hybrid_applies(key: DsLayoutKey) -> bool {
    !key.hidden
}

/// Where melonDS's Hybrid draws every console's three screens in
/// `scene`'s area, as Custom places set there.
fn hybrid_places(scene: &Scene) -> Vec<Placement> {
    let hybrid = Scene {
        display: DsDisplay {
            layout: LayoutType::Natural,
            hybrid: true,
            ..scene.display
        },
        params: ds_layout::Params {
            layout: LayoutType::Natural,
            hybrid: true,
            ..scene.params
        },
        ..*scene
    };
    hybrid
        .places()
        .into_iter()
        .map(|p| Placement {
            made_in: Some(scene.area),
            ..p
        })
        .collect()
}

/// `scene`'s settings with Hybrid mode ticked (`on`) or cleared. In the
/// Custom layout, ticking it places every console's three screens where
/// melonDS's Hybrid draws them in this area, to start from (a one-screen
/// sizing Even, so all three show). Clearing it drops the large copy's
/// place in any layout (a later Custom draws two screens), the other
/// screens staying where they are.
pub fn with_hybrid(scene: &Scene, on: bool) -> DsDisplay {
    let mut out = scene.display;
    out.hybrid = on;
    if !hybrid_applies(scene.key) {
        return out;
    }
    if !on {
        if let Some(places) = scene.display.placements_of(scene.key) {
            let places: Vec<Placement> = places.into_iter().map(|p| Placement { hybrid: None, ..p }).collect();
            out.set_placements(scene.key, Some(&places));
        }
        return out;
    }
    if scene.display.layout != LayoutType::Custom {
        return out;
    }
    if matches!(out.sizing, Sizing::TopOnly | Sizing::BottomOnly) {
        out.sizing = Sizing::Even;
    }
    out.set_placements(scene.key, Some(&hybrid_places(scene)));
    out
}

/// `scene`'s settings with each console's large copy given a place, when
/// Hybrid mode is on in the Custom layout and the places have none (Custom
/// picked after Hybrid mode was ticked in another layout, or an older
/// build's Hybrid layout): where melonDS's Hybrid draws it in this area,
/// as the layout draws it until then. The other screens stay where they
/// are; any other settings are returned as they are.
pub fn with_large_places(scene: &Scene) -> DsDisplay {
    let d = scene.display;
    let lacking = d.layout == LayoutType::Custom
        && scene.params.hybrid
        && !scene.key.joint()
        && d.placements_of(scene.key).is_some_and(|v| v.iter().any(|p| p.hybrid.is_none()));
    if !lacking {
        return d;
    }
    let mut out = d;
    out.set_placements(scene.key, Some(&scene.places()));
    out
}

/// The Screen sizing picker's choices, each with the settings it gives.
pub fn sizing_choices(lang: &unic_langid::LanguageIdentifier, scene: &Scene) -> Vec<(Sizing, String, DsDisplay)> {
    use crate::i18n::t;
    // Both top screens laid out as one console's two: either console's
    // emphasized, or Custom's sizes.
    if scene.key.joint() {
        return [
            (Sizing::Even, "settings-ds-sizing-even"),
            (Sizing::EmphasizeTop, "settings-ds-sizing-emphasize-console-1"),
            (Sizing::EmphasizeBottom, "settings-ds-sizing-emphasize-console-2"),
            (Sizing::Custom, "settings-ds-sizing-custom"),
        ]
        .into_iter()
        .map(|(s, label)| (s, t(lang, label), sized(scene, s)))
        .collect();
    }
    // One console's top screen alone.
    if scene.key.hidden {
        return vec![(Sizing::TopOnly, t(lang, "settings-ds-sizing-top-only"), scene.display)];
    }
    [
        (Sizing::Even, "settings-ds-sizing-even"),
        (Sizing::EmphasizeTop, "settings-ds-sizing-emphasize-top"),
        (Sizing::EmphasizeBottom, "settings-ds-sizing-emphasize-bottom"),
        (Sizing::Auto, "settings-ds-sizing-auto"),
        (Sizing::TopOnly, "settings-ds-sizing-top-only"),
        (Sizing::BottomOnly, "settings-ds-sizing-bottom-only"),
        (Sizing::Custom, "settings-ds-sizing-custom"),
    ]
    .into_iter()
    .map(|(s, label)| (s, t(lang, label), sized(scene, s)))
    .collect()
}

/// The Layout picker's choices (Hybrid is Hybrid mode's tick).
pub fn layout_options(lang: &unic_langid::LanguageIdentifier) -> Vec<(LayoutType, String)> {
    use crate::i18n::t;
    vec![
        (LayoutType::Natural, t(lang, "settings-ds-layout-natural")),
        (LayoutType::Vertical, t(lang, "settings-ds-layout-vertical")),
        (LayoutType::Horizontal, t(lang, "settings-ds-layout-horizontal")),
        (LayoutType::Custom, t(lang, "settings-ds-layout-custom")),
    ]
}

/// The Layout picker's choices for a configuration: one console's top
/// screen alone is centered or placed (Custom); both top screens laid
/// out as one console's have Natural follow the stacking.
pub fn layout_options_for(lang: &unic_langid::LanguageIdentifier, key: DsLayoutKey) -> Vec<(LayoutType, String)> {
    use crate::i18n::t;
    if key.hidden && !key.both {
        return vec![
            (LayoutType::Natural, t(lang, "settings-ds-layout-centered")),
            (LayoutType::Custom, t(lang, "settings-ds-layout-custom")),
        ];
    }
    let mut options = layout_options(lang);
    if key.joint() {
        options[0].1 = t(lang, "settings-ds-layout-natural-stacking");
    }
    options
}

/// The layout a configuration's picker shows: one console's top screen
/// alone is centered (Natural) in every layout but Custom.
pub fn shown_layout(key: DsLayoutKey, layout: LayoutType) -> LayoutType {
    if key.hidden && !key.both && layout != LayoutType::Custom {
        LayoutType::Natural
    } else {
        layout
    }
}

/// The swap ticks' names for a configuration: both top screens laid out
/// as one console's trade the consoles.
pub fn swap_labels(lang: &unic_langid::LanguageIdentifier, key: DsLayoutKey) -> (String, String) {
    use crate::i18n::t;
    if key.joint() {
        (t(lang, "settings-ds-swap-consoles"), t(lang, "settings-ds-swap-console-emphasis"))
    } else {
        (t(lang, "settings-ds-swap"), t(lang, "settings-ds-swap-emphasis"))
    }
}

/// The Rotation picker's choices.
pub fn rotation_options() -> Vec<(ds_layout::Rotation, String)> {
    use ds_layout::Rotation;
    vec![
        (Rotation::Deg0, "0°".into()),
        (Rotation::Deg90, "90°".into()),
        (Rotation::Deg180, "180°".into()),
        (Rotation::Deg270, "270°".into()),
    ]
}

/// The aspect pickers' choices.
pub fn aspect_options(lang: &unic_langid::LanguageIdentifier) -> Vec<(ds_layout::Aspect, String)> {
    use crate::i18n::t;
    use ds_layout::Aspect;
    vec![
        (Aspect::Native, t(lang, "settings-ds-aspect-native")),
        (Aspect::Ds3, t(lang, "settings-ds-aspect-3ds")),
        (Aspect::Wide16x9, "16:9".into()),
        (Aspect::Wide21x9, "21:9".into()),
        (Aspect::Window, t(lang, "settings-ds-aspect-window")),
    ]
}

/// The name a Custom layout goes by in the settings.
pub fn key_label(lang: &unic_langid::LanguageIdentifier, key: DsLayoutKey) -> String {
    use crate::i18n::t;
    let context = match key.context {
        DsLayoutContext::Matches => t(lang, "layout-editor-matches"),
        DsLayoutContext::Replays => t(lang, "layout-editor-replays"),
        DsLayoutContext::Spectating => t(lang, "layout-editor-spectating"),
    };
    let label = if key.both {
        crate::t!(lang, "layout-editor-both-consoles-of", context = context)
    } else {
        context
    };
    if key.hidden {
        crate::t!(lang, "layout-editor-hidden-of", context = label)
    } else {
        label
    }
}

/// The screen editor's own UI state.
#[derive(Clone, Copy, Debug)]
pub struct EditorUi {
    /// The kind of session whose layout is shown (outside a session; a
    /// running session shows its own).
    pub context: DsLayoutContext,
    /// Live spectating's configuration with both bottom screens hidden.
    pub hidden: bool,
    /// The options folded away, leaving the screens in full view.
    pub collapsed: bool,
}

/// What the screen editor asks of the app.
#[derive(Clone, Debug)]
pub enum Message {
    /// New screen settings (dragged, picked or ticked).
    Display(DsDisplay),
    /// The shown configuration's screen settings back to a new setup's
    /// (see [`reset`]).
    Reset,
    /// Show another kind of session's layout.
    Context(DsLayoutContext),
    /// Live spectating's configuration with both bottom screens hidden,
    /// or the usual one.
    Hidden(bool),
    /// How a replay or live match shows the other console (the opponent
    /// view setting of [`EditorUi::context`]).
    Consoles(OpponentView),
    /// Fractional scaling on or off.
    Fractional(bool),
    /// The video filter (`config.video_filter`).
    VideoFilter(String),
    /// Fold the options away, or back.
    Collapse(bool),
    Done,
}

/// The editor's options along the top of the window: what to do, which
/// kind of session (outside one) and how its consoles show, the settings
/// that resizing the screens leaves alone, Reset and Done.
pub fn options_bar<'a>(
    lang: &unic_langid::LanguageIdentifier,
    display: DsDisplay,
    fractional_scaling: bool,
    video_filter: &str,
    // The Screen sizing picker's choices (see [`sizing_choices`]).
    sizings: Vec<(Sizing, String, DsDisplay)>,
    key: DsLayoutKey,
    // Outside a session: the kinds of session to pick from, and how the
    // picked one shows its consoles.
    pick: Option<OpponentView>,
    collapsed: bool,
    // The settings with Hybrid mode flipped ([`with_hybrid`]); `None`
    // where it does nothing ([`hybrid_applies`]).
    hybrid: Option<DsDisplay>,
) -> iced::Element<'a, Message> {
    use crate::i18n::t;
    use crate::ui::style::{TEXT_BODY, TEXT_CAPTION};
    use crate::ui::widgets::{self, Choice};
    use iced::widget::{button, checkbox, column, container, row, text, Row};
    use iced::Alignment;

    let chip = |label: String, lit: bool, message: Message| {
        button(text(label).size(TEXT_BODY))
            .padding([5, 12])
            .style(widgets::pill_tab_style(lit))
            .on_press(message)
    };
    let done = button(text(t(lang, "layout-editor-done")).size(TEXT_BODY))
        .padding([5, 14])
        .style(widgets::primary_button)
        .on_press(Message::Done);
    if collapsed {
        let unfold = button(text(t(lang, "layout-editor-show-options")).size(TEXT_BODY))
            .padding([5, 12])
            .style(widgets::neutral)
            .on_press(Message::Collapse(false));
        return container(row![unfold, done].spacing(8).align_y(Alignment::Center))
            .padding([6, 10])
            .style(widgets::hud_bar)
            .into();
    }

    // Top line: whose layout, then Reset, Fold and Done on the right.
    let mut top = Row::new().spacing(6).align_y(Alignment::Center);
    top = top.push(text(t(lang, "layout-editor-title")).size(TEXT_BODY));
    top = top.push(iced::widget::Space::new().width(8));
    if let Some(view) = pick {
        for c in [DsLayoutContext::Matches, DsLayoutContext::Replays, DsLayoutContext::Spectating] {
            top = top.push(chip(key_label(lang, DsLayoutKey::one(c)), c == key.context, Message::Context(c)));
        }
        if key.context == DsLayoutContext::Spectating {
            top = top.push(iced::widget::Space::new().width(12));
            top = top.push(chip(t(lang, "layout-editor-hidden"), key.hidden, Message::Hidden(!key.hidden)));
        }
        if key.context != DsLayoutContext::Matches {
            top = top.push(iced::widget::Space::new().width(12));
            top = top.push(text(t(lang, "layout-editor-other-console")).size(TEXT_CAPTION));
            for v in OpponentView::ORDER {
                let label = crate::session::view::opponent_view_label(lang, v);
                top = top.push(chip(label, v == view, Message::Consoles(v)));
            }
        }
    } else {
        top = top.push(text(key_label(lang, key)).size(TEXT_CAPTION).style(widgets::muted_text_style));
    }
    let right = row![]
        .spacing(6)
        .align_y(Alignment::Center)
        .push(
            button(text(t(lang, "layout-editor-reset")).size(TEXT_BODY))
                .padding([5, 12])
                .style(widgets::neutral)
                .on_press(Message::Reset),
        )
        .push(
            button(text(t(lang, "layout-editor-hide-options")).size(TEXT_BODY))
                .padding([5, 12])
                .style(widgets::neutral)
                .on_press(Message::Collapse(true)),
        )
        .push(done);

    // The settings resizing leaves alone.
    fn pick_one<'a, T: Copy + PartialEq + std::fmt::Debug + 'static>(
        caption: String,
        display: DsDisplay,
        current: T,
        options: Vec<(T, String)>,
        set: fn(&mut DsDisplay, T),
    ) -> iced::Element<'a, Message> {
        let options: Vec<Choice<T>> = options.into_iter().map(|(v, l)| Choice::new(v, l)).collect();
        let selected = options.iter().find(|c| c.value == current).cloned();
        column![
            text(caption).size(TEXT_CAPTION).style(widgets::muted_text_style),
            widgets::picker(options, selected, move |c: Choice<T>| {
                let mut d = display;
                set(&mut d, c.value);
                Message::Display(d)
            }),
        ]
        .spacing(2)
        .into()
    }
    let tick = |label: String, checked: bool, message: fn(bool) -> Message| -> iced::Element<'a, Message> {
        row![
            checkbox(checked)
                .on_toggle(message)
                .size(crate::ui::style::TEXT_HEADING)
                .style(widgets::chunky_checkbox),
            text(label).size(TEXT_BODY),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
    };
    let flip = move |set: fn(&mut DsDisplay, bool)| {
        move |b: bool| {
            let mut d = display;
            set(&mut d, b);
            Message::Display(d)
        }
    };
    let filters: Vec<Choice<String>> = crate::platform::video::effects::EFFECTS
        .iter()
        .map(|effect| Choice::new(effect.id.into(), effect.name))
        .collect();
    let filter = filters.iter().find(|c| c.value == video_filter).cloned();
    // One console's top screen alone: no second screen to swap with,
    // put a gap beside or shape.
    let one_alone = key.hidden && !key.both;
    let (swap_label, swap_emphasis_label) = swap_labels(lang, key);
    let mut settings = Row::new()
        .spacing(14)
        .align_y(Alignment::End)
        .push(pick_one(
            t(lang, "settings-ds-layout"),
            display,
            shown_layout(key, display.layout),
            layout_options_for(lang, key),
            |d, v| d.layout = v,
        ))
        .push({
            let options: Vec<Choice<usize>> =
                sizings.iter().enumerate().map(|(i, (_, label, _))| Choice::new(i, label.clone())).collect();
            let selected = sizings
                .iter()
                .position(|(s, _, _)| *s == display.sizing)
                .or((sizings.len() == 1).then_some(0))
                .and_then(|i| options.get(i).cloned());
            let results: Vec<DsDisplay> = sizings.into_iter().map(|(_, _, d)| d).collect();
            column![
                text(t(lang, "settings-ds-sizing")).size(TEXT_CAPTION).style(widgets::muted_text_style),
                widgets::picker(options, selected, move |c: Choice<usize>| {
                    Message::Display(results.get(c.value).copied().unwrap_or(display))
                }),
            ]
            .spacing(2)
        })
        .push(pick_one(
            t(lang, "settings-ds-rotation"),
            display,
            display.rotation,
            rotation_options(),
            |d, v| d.rotation = v,
        ));
    if !one_alone {
        settings = settings.push(
            column![
                text(t(lang, "settings-ds-gap")).size(TEXT_CAPTION).style(widgets::muted_text_style),
                widgets::screen_gap_field(display.gap, move |g| Message::Display(DsDisplay { gap: g, ..display })),
            ]
            .spacing(2),
        );
    }
    settings = settings.push(pick_one(
        t(lang, "settings-ds-aspect-top"),
        display,
        display.aspect_top,
        aspect_options(lang),
        |d, v| d.aspect_top = v,
    ));
    // Both bottom screens hidden: no bottom screen's shape (both top
    // screens laid out as one console's take the top screens' one).
    if !key.hidden {
        settings = settings.push(pick_one(
            t(lang, "settings-ds-aspect-bottom"),
            display,
            display.aspect_bottom,
            aspect_options(lang),
            |d, v| d.aspect_bottom = v,
        ));
    }
    if !one_alone {
        settings = settings.push(
            column![
                row![
                    checkbox(display.swap)
                        .on_toggle(flip(|d, b| d.swap = b))
                        .size(crate::ui::style::TEXT_HEADING)
                        .style(widgets::chunky_checkbox),
                    text(swap_label).size(TEXT_BODY),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                row![
                    checkbox(display.swap_emphasis)
                        .on_toggle(flip(|d, b| d.swap_emphasis = b))
                        .size(crate::ui::style::TEXT_HEADING)
                        .style(widgets::chunky_checkbox),
                    text(swap_emphasis_label).size(TEXT_BODY),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            ]
            .spacing(4),
        );
    }
    if let Some(flipped) = hybrid {
        settings = settings.push(
            row![
                checkbox(display.hybrid)
                    .on_toggle(move |_| Message::Display(flipped))
                    .size(crate::ui::style::TEXT_HEADING)
                    .style(widgets::chunky_checkbox),
                text(t(lang, "settings-ds-hybrid")).size(TEXT_BODY),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    let settings = settings
        .push(
            column![
                row![
                    checkbox(display.filter)
                        .on_toggle(flip(|d, b| d.filter = b))
                        .size(crate::ui::style::TEXT_HEADING)
                        .style(widgets::chunky_checkbox),
                    text(t(lang, "settings-ds-filter")).size(TEXT_BODY),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                tick(
                    t(lang, "settings-fractional-scaling"),
                    fractional_scaling,
                    Message::Fractional
                ),
            ]
            .spacing(4),
        )
        .push(
            column![
                text(t(lang, "settings-video-filter"))
                    .size(TEXT_CAPTION)
                    .style(widgets::muted_text_style),
                widgets::picker(filters, filter, |c: Choice<String>| Message::VideoFilter(c.value)),
            ]
            .spacing(2),
        )
        .wrap()
        .vertical_spacing(8);

    let hint = if display.layout == LayoutType::Custom {
        t(lang, "layout-editor-hint-custom")
    } else if !has_line(&key_params(display, key, pick.unwrap_or(OpponentView::StackVertically), fractional_scaling)) {
        t(lang, "layout-editor-hint-hybrid")
    } else {
        t(lang, "layout-editor-hint-line")
    };
    container(
        column![
            row![container(top.wrap().vertical_spacing(6)).width(iced::Fill), right]
                .spacing(12)
                .align_y(Alignment::Center),
            settings,
            text(hint).size(TEXT_CAPTION).style(widgets::muted_text_style),
        ]
        .spacing(10),
    )
    .width(iced::Fill)
    .padding([10, 14])
    .style(widgets::hud_bar)
    .into()
}

/// A screen's place, for tests and callers that build one.
pub fn place(x: f32, y: f32, scale: f32) -> ScreenPlace {
    ScreenPlace { x, y, scale }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(layout: LayoutType, area: (f32, f32), key: DsLayoutKey) -> Scene {
        let display = DsDisplay {
            layout,
            ..DsDisplay::default()
        };
        Scene {
            display,
            shown: display,
            key,
            params: base_params(display, false),
            area,
            scale: 1.0,
            split: AreaOf::LeftOfTwo,
            pip: false,
            view: OpponentView::StackHorizontally,
            split_placement: None,
            video: false,
        }
    }

    const MATCHES: DsLayoutKey = DsLayoutKey::one(DsLayoutContext::Matches);
    const REPLAYS_BOTH: DsLayoutKey = DsLayoutKey::both(DsLayoutContext::Replays);

    #[test]
    fn the_fallback_area_leaves_out_the_bar_under_a_vertical_stack() {
        let window = (2400.0, 1500.0);
        let d = DsDisplay::default();
        assert_eq!(
            fallback_area(window, REPLAYS_BOTH, d, OpponentView::StackVertically, 1.25),
            (2400.0, 1500.0 - 96.0 * 1.25)
        );
        let live = DsLayoutKey::both(DsLayoutContext::Spectating);
        assert_eq!(
            fallback_area(window, live, d, OpponentView::StackVertically, 2.0),
            (2400.0, 1500.0 - 62.0 * 2.0)
        );
        assert_eq!(fallback_area(window, REPLAYS_BOTH, d, OpponentView::StackHorizontally, 1.25), window);
        let one = DsLayoutKey::one(DsLayoutContext::Replays);
        assert_eq!(fallback_area(window, one, d, OpponentView::StackVertically, 1.25), window);
        assert_eq!(fallback_area(window, MATCHES, d, OpponentView::Off, 1.0), window);
        // Both top screens as one console's two: as the opponent view
        // stacks them (Natural, Horizontal and Vertical alike).
        let joint = live.with_hidden(true);
        let at = |layout| DsDisplay { layout, ..d };
        let less = (2400.0, 1500.0 - 62.0);
        let area = |layout, view| fallback_area(window, joint, at(layout), view, 1.0);
        assert_eq!(area(LayoutType::Vertical, OpponentView::StackHorizontally), window);
        assert_eq!(area(LayoutType::Horizontal, OpponentView::StackVertically), less);
        assert_eq!(area(LayoutType::Natural, OpponentView::StackVertically), less);
        assert_eq!(area(LayoutType::Natural, OpponentView::StackHorizontally), window);
    }

    #[test]
    fn the_line_sits_between_stacked_screens() {
        let s = scene(LayoutType::Natural, (512.0, 768.0), MATCHES);
        let screens = s.screens();
        let l = line(&screens, 0).unwrap();
        assert!(l.vertical);
        assert_eq!(l.first, Screen::Top);
        assert_eq!(l.at, 384.0);
        assert_eq!(hit(&s, &screens, (100.0, 388.0), 8.0, 12.0), Some(Grab::Line(0, l)));
        assert_eq!(hit(&s, &screens, (100.0, 300.0), 8.0, 12.0), Some(Grab::Move(0, Spot::Top)));
        let across = scene(LayoutType::Horizontal, (1024.0, 384.0), MATCHES);
        let l = line(&across.screens(), 0).unwrap();
        assert!(!l.vertical);
        assert_eq!(l.at, 512.0);
    }

    #[test]
    fn dragging_the_line_trades_size_between_the_screens() {
        let s = scene(LayoutType::Natural, (1024.0, 1152.0), MATCHES);
        let screens = s.screens();
        // Even: both 3x (1152 / 384), the line at 576.
        let l = line(&screens, 0).unwrap();
        assert_eq!(l.at, 576.0);
        let d = line_dragged(&s, 0, l, 768.0, true);
        assert_eq!(d.sizing, Sizing::Custom);
        assert_eq!((d.custom_top, d.custom_bottom), (4.0, 2.0));
        // And back again, to every pair that fills the room.
        let after = Scene { display: d, params: base_params(d, false), ..s };
        let l2 = line(&after.screens(), 0).unwrap();
        let back = line_dragged(&after, 0, l2, 576.0, true);
        assert_eq!((back.custom_top, back.custom_bottom), (3.0, 3.0));
        let up = line_dragged(&after, 0, l2, 384.0, true);
        assert_eq!((up.custom_top, up.custom_bottom), (2.0, 4.0));
        let mut swapped = s;
        swapped.display.swap_emphasis = true;
        let d = line_dragged(&swapped, 0, l, 768.0, true);
        assert_eq!((d.custom_top, d.custom_bottom), (2.0, 4.0));
        // As far as the room goes (4x is the widest that fits).
        let d = line_dragged(&s, 0, l, 2000.0, true);
        assert_eq!((d.custom_top, d.custom_bottom), (4.0, 2.0));
        // Fractional: to the hundredth.
        let mut f = s;
        f.params.integer = false;
        let d = line_dragged(&f, 0, l, 672.0, false);
        assert_eq!((d.custom_top, d.custom_bottom), (3.5, 2.5));
    }

    fn custom(places: &[Placement], area: (f32, f32), key: DsLayoutKey) -> Scene {
        let mut s = scene(LayoutType::Custom, area, key);
        s.display.set_placements(key, Some(places));
        s
    }

    #[test]
    fn a_moved_screen_snaps_to_edges_and_stays_inside() {
        let start = [Placement::new(place(0.0, 0.0, 2.0), place(1.0, 1.0, 1.0))];
        let area = (1000.0, 800.0);
        let s = custom(&start, area, MATCHES);
        let screens = s.screens();
        // Top (512x384 at 0,0) dragged near the right edge: pulled on.
        let p = moved(&start, &screens, area, (0, Screen::Top), (480.0, 3.0), 8.0, 0);
        assert_eq!((p[0].top.x, p[0].top.y), (1.0, 0.0));
        // Dragged way off: kept inside.
        let p = moved(&start, &screens, area, (0, Screen::Top), (-500.0, 5000.0), 8.0, 0);
        assert_eq!((p[0].top.x, p[0].top.y), (0.0, 1.0));
        // Bottom (256x192 at 744,608) dragged so its right edge nears the
        // top screen's right edge (512): lined up with it.
        let p = moved(&start, &screens, area, (0, Screen::Bottom), (-491.0, -200.0), 8.0, 0);
        let after = custom(&p, area, MATCHES).screens();
        assert_eq!(find(&after, 0, Screen::Bottom).unwrap().rect.2, 512.0);
        assert_eq!(p[0].top, start[0].top);
    }

    #[test]
    fn side_by_side_screens_keep_the_screen_gap() {
        let start = [Placement::new(place(0.0, 0.0, 2.0), place(1.0, 1.0, 2.0))];
        let area = (1200.0, 800.0);
        let mut s = custom(&start, area, MATCHES);
        s.display.gap = 8;
        let screens = s.screens();
        // Bottom (512x384 at 688,416) dragged up and left so its top edge
        // nears the top screen's bottom edge (384): 8 native pixels at 2x
        // below it.
        let p = moved(&start, &screens, area, (0, Screen::Bottom), (-300.0, -20.0), 8.0, 8);
        let mut after = custom(&p, area, MATCHES);
        after.display.gap = 8;
        let r = find(&after.screens(), 0, Screen::Bottom).unwrap().rect;
        assert_eq!(r.1, 384.0 + 16.0);
    }

    #[test]
    fn the_snap_gap_scales_with_both_screens_as_in_melonds() {
        // Top at 3x, bottom at 1x: 8 DS pixels is 4 x 3 + 4 x 1 = 16
        // pixels between them, as melonDS draws it.
        let start = [Placement::new(place(0.0, 0.0, 3.0), place(1.0, 1.0, 1.0))];
        let area = (1200.0, 800.0);
        let mut s = custom(&start, area, MATCHES);
        s.display.gap = 8;
        let screens = s.screens();
        // Bottom (256x192 at 944,608) dragged up so its top edge is at
        // 596, 4 below the gap's 592 (and 12 below 584, 8 at its size).
        let p = moved(&start, &screens, area, (0, Screen::Bottom), (-300.0, -12.0), 8.0, 8);
        let r = find(&custom(&p, area, MATCHES).screens(), 0, Screen::Bottom).unwrap().rect;
        assert_eq!(r.1, 576.0 + 16.0);
    }

    #[test]
    fn the_corner_handle_resizes_in_whole_steps() {
        let start = [Placement::new(place(0.0, 0.0, 2.0), place(1.0, 1.0, 1.0))];
        let area = (1000.0, 800.0);
        let s = custom(&start, area, MATCHES);
        let screens = s.screens();
        assert_eq!(hit(&s, &screens, (510.0, 380.0), 8.0, 12.0), Some(Grab::Resize(0, Spot::Top)));
        assert_eq!(hit(&s, &screens, (100.0, 100.0), 8.0, 12.0), Some(Grab::Move(0, Spot::Top)));
        let r = resized(&start, &screens, area, (0, Screen::Top), (200.0, 0.0), true, 0.0, 0);
        assert_eq!(r[0].top.scale, 3.0);
        assert_eq!((r[0].top.x, r[0].top.y), (0.0, 0.0));
        // Huge: the most whole size the area holds (4x is 1024 wide: 3x).
        let r = resized(&start, &screens, area, (0, Screen::Top), (5000.0, 5000.0), true, 0.0, 0);
        assert_eq!(r[0].top.scale, 3.0);
        // Shrinking never goes below 1x.
        let r = resized(&start, &screens, area, (0, Screen::Top), (-5000.0, -5000.0), true, 0.0, 0);
        assert_eq!(r[0].top.scale, 1.0);
    }

    #[test]
    fn both_consoles_split_then_place_all_four_screens() {
        // Side by side: two panes of 500x800 (no margin at scale 0).
        let mut s = scene(LayoutType::Natural, (1000.0, 800.0), REPLAYS_BOTH);
        s.scale = 0.0;
        let screens = s.screens();
        assert_eq!(screens.len(), 4);
        let right = find(&screens, 1, Screen::Top).unwrap().rect;
        assert!(right.0 >= 500.0, "{right:?}");
        // Dragging the other console's top screen switches to Custom with
        // every screen where it was.
        let places = s.places();
        assert_eq!(places.len(), 2);
        let p = moved(&places, &screens, s.area, (1, Screen::Top), (0.0, 0.0), 0.0, 0);
        let mut d = s.display;
        d.layout = LayoutType::Custom;
        d.set_placements(REPLAYS_BOTH, Some(&p));
        let after = Scene { display: d, params: base_params(d, false), ..s };
        assert!(after.four_screens());
        for (a, b) in screens.iter().zip(after.screens()) {
            for (x, y) in [(a.rect.0, b.rect.0), (a.rect.1, b.rect.1), (a.rect.2, b.rect.2), (a.rect.3, b.rect.3)] {
                assert!((x - y).abs() < 0.01, "{a:?} vs {b:?}");
            }
        }
    }

    /// Consoles one over the other in a replay: the editor shows them
    /// where the session draws them, packed the screen gap apart, and
    /// placing them by hand starts from there.
    #[test]
    fn packed_consoles_are_where_the_session_draws_them() {
        use crate::platform::video::framebuffer::{present_layout, DsPresent};
        let scale = 1.25;
        let display = DsDisplay {
            gap: 8,
            layout: LayoutType::Horizontal,
            sizing: Sizing::EmphasizeTop,
            ..DsDisplay::default()
        };
        let view = OpponentView::StackVertically;
        let params = key_params(display, REPLAYS_BOTH, view, false);
        let s = Scene {
            display,
            shown: display,
            key: REPLAYS_BOTH,
            params,
            area: (2400.0, 1230.0),
            scale,
            split: split_of(view),
            pip: false,
            view,
            split_placement: None,
            video: false,
        };
        assert_eq!(s.extra(), 96.0 * 1.25);
        assert!(s.packed());
        let screens = s.screens();
        for console in 0..2 {
            let ds = DsPresent {
                params: s.panes()[console].params,
                smooth: false,
                published: Default::default(),
                game_view: false,
                area: None,
                joint: None,
                stacked: Some(console),
                extra: 96.0,
            };
            let (laid, _) = present_layout(&ds, s.area.0, s.area.1, scale);
            let ours: Vec<_> = screens.iter().filter(|sc| sc.console == console).map(|sc| (sc.screen, sc.m)).collect();
            assert_eq!(ours, laid.screens, "console {console}");
        }
        // 3x screens: 8 DS pixels at 3x between the consoles.
        let upper = screens.iter().filter(|sc| sc.console == 0).map(|sc| sc.rect.3).fold(f32::MIN, f32::max);
        let lower = screens.iter().filter(|sc| sc.console == 1).map(|sc| sc.rect.1).fold(f32::MAX, f32::min);
        assert_eq!(lower - upper, 24.0);
        // Dragged into a Custom layout: every screen stays where it was.
        let places = s.places();
        let p = moved(&places, &screens, s.area, (1, Screen::Top), (0.0, 0.0), 0.0, 0);
        let mut d = s.display;
        d.layout = LayoutType::Custom;
        d.set_placements(REPLAYS_BOTH, Some(&p));
        let after = Scene { display: d, params: key_params(d, REPLAYS_BOTH, view, false), ..s };
        assert!(after.four_screens() && !after.packed());
        for (a, b) in screens.iter().zip(after.screens()) {
            for (x, y) in [(a.rect.0, b.rect.0), (a.rect.1, b.rect.1), (a.rect.2, b.rect.2), (a.rect.3, b.rect.3)] {
                assert!((x - y).abs() < 0.01, "{a:?} vs {b:?}");
            }
        }
    }

    /// The strip the panes may size into goes by the split the area was
    /// drawn with: a live viewer stacks by the window's shape, whatever
    /// the setting says.
    #[test]
    fn the_strip_follows_the_split_drawn() {
        let key = DsLayoutKey::both(DsLayoutContext::Spectating);
        let strip = crate::session::view::bar_rest(DsLayoutContext::Spectating);
        let mut s = scene(LayoutType::Natural, (1000.0, 1600.0), key);
        // Set side by side, drawn one over the other.
        s.split = AreaOf::TopOfTwo;
        assert!(s.packed());
        assert_eq!(s.extra(), strip);
        let margin = crate::platform::video::framebuffer::SPLIT_MARGIN;
        let packed = ds_layout::stacked_panes(1000.0, 1600.0, s.params, margin, strip);
        assert_eq!(s.panes().iter().map(|p| (p.offset, p.size)).collect::<Vec<_>>(), packed.to_vec());
        // Set one over the other, drawn side by side.
        s.split = AreaOf::LeftOfTwo;
        s.view = OpponentView::StackVertically;
        assert_eq!(s.extra(), 0.0);
    }

    /// Both consoles sharing the area without four-screen places each
    /// take the one-console configuration's, as the session draws them.
    #[test]
    fn split_panes_take_the_one_console_places() {
        use crate::platform::video::framebuffer::{present_layout, DsPresent, SPLIT_MARGIN};
        let place = Placement::new(
            ScreenPlace { x: 0.0, y: 0.0, scale: 1.0 },
            ScreenPlace { x: 1.0, y: 1.0, scale: 1.0 },
        );
        let mut s = scene(LayoutType::Custom, (1000.0, 1600.0), REPLAYS_BOTH);
        s.split = AreaOf::TopOfTwo;
        s.view = OpponentView::StackVertically;
        s.split_placement = Some(place);
        assert!(!s.four_screens() && s.packed());
        let panes = s.panes();
        let half = (1600.0 - 2.0 * SPLIT_MARGIN) / 2.0;
        assert_eq!(panes[0].params.placement, Some(place));
        assert_eq!((panes[0].offset, panes[0].size), ((0.0, SPLIT_MARGIN), (1000.0, half)));
        assert_eq!((panes[1].offset, panes[1].size), ((0.0, SPLIT_MARGIN + half), (1000.0, half)));
        let screens = s.screens();
        for console in 0..2 {
            let ds = DsPresent {
                params: ds_layout::Params {
                    placement: Some(place),
                    ..s.params
                },
                smooth: false,
                published: Default::default(),
                game_view: false,
                area: None,
                joint: None,
                stacked: Some(console),
                extra: crate::session::view::bar_rest(DsLayoutContext::Replays),
            };
            let (laid, _) = present_layout(&ds, 1000.0, 1600.0, 1.0);
            let ours: Vec<_> = screens.iter().filter(|sc| sc.console == console).map(|sc| (sc.screen, sc.m)).collect();
            assert_eq!(ours, laid.screens, "console {console}");
        }
    }

    #[test]
    fn typed_positions_and_sizes_land_where_typed() {
        let s = scene(LayoutType::Natural, (1000.0, 800.0), MATCHES);
        let d = with_position(&s, 0, Screen::Bottom, PlaceField::X, 100.0);
        assert_eq!(d.layout, LayoutType::Custom);
        let after = Scene { display: d, params: base_params(d, false), ..s };
        let places = effective_places(&after);
        assert_eq!(position(&after, &places, 0, Screen::Bottom).0, 100.0);
        let d = with_position(&after, 0, Screen::Top, PlaceField::Size, 1.0);
        let after = Scene { display: d, params: base_params(d, false), ..s };
        let places = effective_places(&after);
        assert_eq!(position(&after, &places, 0, Screen::Top).2, 1.0);
        // The bottom screen kept its place.
        assert_eq!(position(&after, &places, 0, Screen::Bottom).0, 100.0);
    }

    #[test]
    fn a_window_aspect_keeps_its_corner_when_four_screens_are_placed() {
        let mut s = scene(LayoutType::Natural, (1600.0, 800.0), REPLAYS_BOTH);
        s.scale = 0.0;
        s.display.aspect_top = ds_layout::Aspect::Window;
        s.params = base_params(s.display, false);
        let screens = s.screens();
        let p = moved(&s.places(), &screens, s.area, (1, Screen::Bottom), (0.0, 0.0), 0.0, 0);
        let mut d = s.display;
        d.layout = LayoutType::Custom;
        d.set_placements(REPLAYS_BOTH, Some(&p));
        let after = Scene { display: d, params: base_params(d, false), ..s };
        // Twice as wide over the whole area: every screen keeps its top
        // edge, and its left one where it still fits.
        for (a, b) in screens.iter().zip(after.screens()) {
            assert!((a.rect.1 - b.rect.1).abs() < 0.01, "{a:?} vs {b:?}");
            if a.rect.0 + (b.rect.2 - b.rect.0) <= s.area.0 {
                assert!((a.rect.0 - b.rect.0).abs() < 0.01, "{a:?} vs {b:?}");
            }
        }
    }

    fn near_rects(a: &[SceneScreen], b: &[SceneScreen]) {
        assert_eq!(a.len(), b.len(), "{a:?} vs {b:?}");
        for (a, b) in a.iter().zip(b) {
            assert_eq!((a.console, a.spot, a.screen), (b.console, b.spot, b.screen));
            for (x, y) in [(a.rect.0, b.rect.0), (a.rect.1, b.rect.1), (a.rect.2, b.rect.2), (a.rect.3, b.rect.3)] {
                assert!((x - y).abs() < 0.01, "{a:?} vs {b:?}");
            }
        }
    }

    fn hybrid_scene(area: (f32, f32), key: DsLayoutKey, swap: bool) -> Scene {
        let mut s = scene(LayoutType::Natural, area, key);
        s.display.hybrid = true;
        s.display.swap = swap;
        s.params = base_params(s.display, false);
        s
    }

    /// The display after dragging `grab` by `delta`, as the editor does.
    fn drag(s: &Scene, grab: Grab, delta: (f32, f32)) -> DsDisplay {
        let editor = Editor {
            scene: *s,
            stand_in: true,
            labels: Default::default(),
            accents: None,
            on_change: Box::new(|d: DsDisplay| d),
        };
        let screens = s.screens();
        let drag = Drag {
            grab,
            from: Point::ORIGIN,
            scene: *s,
            places: s.places(),
            screens,
        };
        editor.dragged(&drag, Point::new(delta.0, delta.1), 1.0)
    }

    #[test]
    fn hybrid_mode_grabs_each_screen_and_a_drag_keeps_all_three() {
        // Hybrid draws 4:3 whatever the aspects, and so does Custom with
        // Hybrid mode.
        let aspects = [ds_layout::Aspect::Native, ds_layout::Aspect::Wide16x9, ds_layout::Aspect::Window];
        for (swap, aspect) in [false, true].into_iter().flat_map(|swap| aspects.map(|a| (swap, a))) {
            let mut s = hybrid_scene((1280.0, 720.0), MATCHES, swap);
            s.display.aspect_top = aspect;
            s.display.aspect_bottom = aspect;
            s.params = base_params(s.display, false);
            let screens = s.screens();
            assert_eq!(screens.len(), 3);
            let big = screens[2];
            assert_eq!((big.spot, big.screen), (Spot::Large, if swap { Screen::Bottom } else { Screen::Top }));
            let center = |r: (f32, f32, f32, f32)| ((r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0);
            assert_eq!(hit(&s, &screens, center(big.rect), GRAB, HANDLE), Some(Grab::Move(0, Spot::Large)));
            assert_eq!(hit(&s, &screens, center(screens[0].rect), GRAB, HANDLE), Some(Grab::Move(0, Spot::Top)));
            // No line to drag: Hybrid sizes its screens itself.
            assert!(!has_line(&s.params));
            // Grabbed, not moved yet: Custom with Hybrid mode, every
            // screen where it was drawn.
            for spot in [Spot::Top, Spot::Bottom, Spot::Large] {
                let d = drag(&s, Grab::Move(0, spot), (0.0, 0.0));
                assert_eq!((d.layout, d.hybrid), (LayoutType::Custom, true));
                let after = Scene { display: d, params: base_params(d, false), ..s };
                near_rects(&screens, &after.screens());
            }
            // The large copy moves alone.
            let d = drag(&s, Grab::Move(0, Spot::Large), (0.0, 100.0));
            let after = Scene { display: d, params: base_params(d, false), ..s }.screens();
            near_rects(&screens[..2], &after[..2]);
            assert!(after[2].rect.1 > big.rect.1, "{:?} vs {:?}", after[2], big);
        }
    }

    #[test]
    fn hybrid_mode_ticked_in_custom_starts_from_hybrids_places() {
        let area = (1280.0, 720.0);
        for swap in [false, true] {
            let start = [Placement::new(place(0.0, 0.0, 1.0), place(1.0, 1.0, 1.0))];
            let mut s = custom(&start, area, MATCHES);
            s.display.swap = swap;
            s.params = base_params(s.display, false);
            let on = with_hybrid(&s, true);
            assert_eq!((on.layout, on.hybrid), (LayoutType::Custom, true));
            let places = on.placement(MATCHES, 0).unwrap();
            assert_eq!(places.made_in, Some(area));
            let after = Scene { display: on, params: base_params(on, false), ..s };
            let drawn = after.screens();
            near_rects(&hybrid_scene(area, MATCHES, swap).screens(), &drawn);
            // The large copy's place, as typed numbers too.
            let big = drawn[2].rect;
            let (x, y, size) = position(&after, &effective_places(&after), 0, Spot::Large);
            assert_eq!((x, y, size), (big.0, big.1, scale_of(&drawn[2].m)));
            let typed = with_position(&after, 0, Spot::Large, PlaceField::X, 0.0);
            let moved = Scene { display: typed, params: base_params(typed, false), ..s }.screens();
            assert_eq!(moved[2].rect.0, 0.0);
            // Cleared: the copy goes, the other two stay where they are.
            let off = with_hybrid(&after, false);
            assert!(!off.hybrid);
            assert_eq!(off.placement(MATCHES, 0).unwrap().hybrid, None);
            let cleared = Scene { display: off, params: base_params(off, false), ..s }.screens();
            near_rects(&drawn[..2], &cleared);
        }
        // Not Custom: only the tick.
        let s = scene(LayoutType::Vertical, area, MATCHES);
        let on = with_hybrid(&s, true);
        assert_eq!((on.layout, on.hybrid, on.placements), (LayoutType::Vertical, true, s.display.placements));
        // The bottom screens hidden: it does nothing there.
        assert!(!hybrid_applies(DsLayoutKey::one(DsLayoutContext::Spectating).with_hidden(true)));
        assert!(!hybrid_applies(JOINT));
        let mut hidden = s;
        hidden.key = DsLayoutKey::one(DsLayoutContext::Spectating).with_hidden(true);
        hidden.display.hybrid = true;
        assert!(!key_params(hidden.display, hidden.key, OpponentView::Off, false).hybrid);
        assert!(!key_params(hidden.display, JOINT, OpponentView::StackVertically, false).hybrid);
    }

    #[test]
    fn hybrid_mode_for_both_consoles_places_six_screens() {
        let mut s = hybrid_scene((1600.0, 800.0), REPLAYS_BOTH, false);
        s.scale = 0.0;
        let screens = s.screens();
        assert_eq!(screens.len(), 6);
        assert_eq!(screens.iter().filter(|sc| sc.spot == Spot::Large).count(), 2);
        // Dragged: four-screen Custom, each console with its own copy,
        // every screen where it was.
        let d = drag(&s, Grab::Move(1, Spot::Large), (0.0, 0.0));
        assert!(d.placements_of(REPLAYS_BOTH).unwrap().iter().all(|p| p.hybrid.is_some()));
        let after = Scene { display: d, params: base_params(d, false), ..s };
        assert!(after.four_screens());
        near_rects(&screens, &after.screens());
        // Cleared and ticked again: back to Hybrid's six places.
        let off = with_hybrid(&after, false);
        let cleared = Scene { display: off, params: base_params(off, false), ..s };
        assert_eq!(cleared.screens().len(), 4);
        let on = with_hybrid(&cleared, true);
        let again = Scene { display: on, params: base_params(on, false), ..s };
        assert!(again.four_screens());
        near_rects(&screens, &again.screens());
    }

    #[test]
    fn a_fractional_resize_snaps_its_edge_to_the_area() {
        let mut s = scene(LayoutType::Custom, (1000.0, 800.0), MATCHES);
        s.params = base_params(s.display, true);
        let screens = s.screens();
        let top = find(&screens, 0, Screen::Top).unwrap().rect;
        // Drag the corner to within a few pixels of the right edge.
        let dx = 1000.0 - top.2 - 3.0;
        let r = resized(&s.places(), &screens, s.area, (0, Screen::Top), (dx, 0.0), false, 8.0, 0);
        let mut d = s.display;
        d.set_placements(MATCHES, Some(&r));
        let after = Scene { display: d, params: base_params(d, true), ..s };
        let now = find(&after.screens(), 0, Screen::Top).unwrap().rect;
        assert!((now.2 - 1000.0).abs() < 3.0, "{now:?}");
    }

    #[test]
    fn swaps_trade_custom_positions_and_sizes() {
        let p = Placement::new(place(0.0, 0.0, 3.0), place(1.0, 1.0, 1.0));
        let s = p.swapped(true, false);
        assert_eq!((s.top, s.bottom), (place(1.0, 1.0, 3.0), place(0.0, 0.0, 1.0)));
        let e = p.swapped(false, true);
        assert_eq!((e.top.x, e.top.scale, e.bottom.scale), (0.0, 1.0, 3.0));
        assert_eq!(p.swapped(true, true).swapped(true, true), p);
        // Stored as drawn: what is set comes back.
        let mut d = DsDisplay { swap: true, swap_emphasis: true, ..DsDisplay::default() };
        d.set_placements(MATCHES, Some(&[p]));
        assert_eq!(d.placement(MATCHES, 0), Some(p));
        assert_ne!(d.placements.get(MATCHES, 0), Some(p));
    }

    #[test]
    fn a_sizing_preset_resizes_custom_screens_in_place() {
        let places = [Placement::new(place(0.0, 0.0, 1.0), place(1.0, 1.0, 1.0))];
        let s = custom(&places, (1024.0, 1152.0), MATCHES);
        let d = sized(&s, Sizing::Even);
        assert_eq!(d.sizing, Sizing::Even);
        let after = Scene { display: d, params: base_params(d, false), ..s };
        let screens = after.screens();
        assert_eq!(scale_of(&find(&screens, 0, Screen::Top).unwrap().m), 3.0);
        assert_eq!(scale_of(&find(&screens, 0, Screen::Bottom).unwrap().m), 3.0);
    }

    #[test]
    fn the_picture_in_picture_starts_whole_and_moves() {
        let mut s = scene(LayoutType::Natural, (1920.0, 1080.0), DsLayoutKey::one(DsLayoutContext::Replays));
        s.pip = true;
        let ((x0, y0, x1, y1), scale) = s.pip_rect(1.0).unwrap();
        assert_eq!(scale, scale.floor());
        assert!(x1 <= 1920.0 && y0 >= 0.0 && x0 < x1 && y0 < y1);
        let p = pip_dragged(&s, &s.screens(), false, (-100.0, 50.0), 0.0).unwrap();
        let moved = Scene { display: DsDisplay { pip: Some(p), ..s.display }, ..s };
        let ((a0, b0, _, _), _) = moved.pip_rect(1.0).unwrap();
        assert!((a0 - (x0 - 100.0)).abs() < 0.01 && (b0 - (y0 + 50.0)).abs() < 0.01);
    }

    /// With the bottom screens hidden, the inset starts as big as with
    /// them shown, not at 1x.
    #[test]
    fn the_picture_in_picture_keeps_its_size_with_the_bottom_screens_hidden() {
        let shown_key = DsLayoutKey::one(DsLayoutContext::Spectating);
        // Playing's default: side by side, Emphasize top.
        let display = DsDisplay {
            layout: LayoutType::Horizontal,
            sizing: Sizing::EmphasizeTop,
            ..DsDisplay::default()
        };
        let at = |key: DsLayoutKey| {
            let s = Scene {
                display,
                shown: display,
                key,
                params: key_params(display, key, OpponentView::PictureInPicture, false),
                area: (1920.0, 1080.0),
                scale: 1.0,
                split: AreaOf::LeftOfTwo,
                pip: true,
                view: OpponentView::PictureInPicture,
                split_placement: None,
                video: false,
            };
            s.pip_rect(1.0).unwrap().1
        };
        // Beside the top screen, 1x fits either way (2x would run into
        // the bottom screen, or off the right edge).
        let shown = at(shown_key);
        assert_eq!(shown, 1.0);
        assert_eq!(at(shown_key.with_hidden(true)), shown);
    }

    /// A Custom layout's bottom place sets the inset's default size with
    /// the bottom screens hidden too.
    #[test]
    fn the_picture_in_picture_keeps_a_custom_size_with_the_bottom_screens_hidden() {
        let shown_key = DsLayoutKey::one(DsLayoutContext::Spectating);
        let mut display = DsDisplay {
            layout: LayoutType::Custom,
            ..DsDisplay::default()
        };
        display.set_placements(shown_key, Some(&[Placement::new(place(0.0, 0.0, 2.0), place(1.0, 1.0, 3.0))]));
        let at = |key: DsLayoutKey| {
            let s = Scene {
                display,
                shown: display,
                key,
                params: key_params(display, key, OpponentView::PictureInPicture, false),
                area: (1920.0, 1080.0),
                scale: 1.0,
                split: AreaOf::LeftOfTwo,
                pip: true,
                view: OpponentView::PictureInPicture,
                split_placement: None,
                video: false,
            };
            s.pip_rect(1.0).unwrap().1
        };
        // 3x beside the 2x top screen would cover the bottom one.
        assert_eq!(at(shown_key), 2.0);
        // Hidden: up to the shown layout's 3x, as much as fits beside
        // the top screen there.
        let hidden = shown_key.with_hidden(true);
        let params = key_params(display, hidden, OpponentView::PictureInPicture, false);
        let margin = (crate::session::view::PIP_MARGIN.0, crate::session::view::PIP_MARGIN.1);
        assert_eq!(at(hidden), ds_layout::pip_rect((1920.0, 1080.0), params, None, 3.0, margin).1);
    }

    /// Where whole scales leave one of both top screens no room, the
    /// places start where both are drawn (both kept, smaller), not with
    /// console 2's missing.
    #[test]
    fn joint_places_match_the_drawn_screens_in_a_short_area() {
        let s = joint_scene(DsDisplay::default(), (600.0, 380.0), OpponentView::StackVertically);
        let screens = s.screens();
        assert_eq!(screens.len(), 2);
        let places = s.places();
        let bottom = find(&screens, 0, Screen::Bottom).unwrap();
        assert_eq!(places[0].bottom.scale, scale_of(&bottom.m));
        assert!(places[0].bottom.y > places[0].top.y, "{places:?}");
        // A sizing picked keeps both too.
        let custom = joint_scene(
            DsDisplay {
                layout: LayoutType::Custom,
                ..DsDisplay::default()
            },
            (600.0, 380.0),
            OpponentView::StackVertically,
        );
        let d = sized(&custom, Sizing::EmphasizeTop);
        let p = d.placement(JOINT, 0).unwrap();
        assert!(p.top.scale > 0.5 && p.bottom.scale > 0.5, "{p:?}");
    }

    /// Hybrid mode cleared in another layout drops the large copy's place
    /// too: back in Custom, "Swap screens" trades the two screens again.
    #[test]
    fn hybrid_mode_cleared_in_another_layout_drops_the_large_copy() {
        let area = (1280.0, 720.0);
        let start = [Placement::new(place(0.0, 0.0, 1.0), place(1.0, 1.0, 1.0))];
        let s = custom(&start, area, MATCHES);
        let on = with_hybrid(&s, true);
        assert!(on.placements.get(MATCHES, 0).unwrap().hybrid.is_some());
        let at = |d: DsDisplay| Scene { display: d, params: base_params(d, false), ..s };
        let natural = DsDisplay { layout: LayoutType::Natural, ..on };
        let off = with_hybrid(&at(natural), false);
        assert!(!off.hybrid);
        assert_eq!(off.placements.get(MATCHES, 0).unwrap().hybrid, None);
        let custom = DsDisplay { layout: LayoutType::Custom, ..off };
        let plain = at(custom).screens();
        assert_eq!(plain.len(), 2);
        // Where they were drawn with the copy.
        near_rects(&at(on).screens()[..2], &plain);
        let swapped = at(DsDisplay { swap: true, ..custom }).screens();
        assert_eq!(swapped.len(), 2);
        for (a, b) in [(swapped[0].rect, plain[1].rect), (swapped[1].rect, plain[0].rect)] {
            assert!((a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01, "{a:?} vs {b:?}");
        }
    }

    /// Custom picked with Hybrid mode on, its places kept from before
    /// without a large copy: the copy shows where melonDS's Hybrid draws
    /// it, and that is the place it gets, the others staying put.
    #[test]
    fn custom_picked_with_hybrid_mode_on_places_the_large_copy() {
        let area = (1600.0, 800.0);
        for key in [MATCHES, REPLAYS_BOTH] {
            let start = [
                Placement::new(place(1.0, 0.0, 1.0), place(1.0, 1.0, 1.0)),
                Placement::new(place(0.0, 0.0, 1.0), place(0.0, 1.0, 1.0)),
            ];
            let mut s = custom(&start[..key.consoles()], area, key);
            s.scale = 0.0;
            s.display.hybrid = true;
            s.params = base_params(s.display, false);
            let drawn = s.screens();
            assert_eq!(drawn.iter().filter(|sc| sc.spot == Spot::Large).count(), key.consoles());
            // Typed places include the copy.
            assert!(effective_places(&s).iter().all(|p| p.hybrid.is_some()));
            let seeded = with_large_places(&s);
            let places = seeded.placements_of(key).unwrap();
            assert!(places.iter().all(|p| p.hybrid.is_some()), "{places:?}");
            let after = Scene { display: seeded, params: base_params(seeded, false), ..s };
            assert_eq!(with_large_places(&after), seeded);
            let now = after.screens();
            // The two screens where they were.
            let pair = |v: &[SceneScreen]| v.iter().filter(|sc| sc.spot != Spot::Large).copied().collect::<Vec<_>>();
            near_rects(&pair(&drawn), &pair(&now));
            if key == MATCHES {
                // One console: the copy where it showed.
                near_rects(&drawn, &now);
                assert!(near_rect_of(&now, Spot::Large, &hybrid_scene(area, MATCHES, false).screens()));
            }
            // Hybrid mode off: nothing to place.
            let mut off = s;
            off.display.hybrid = false;
            off.params = base_params(off.display, false);
            assert_eq!(with_large_places(&off), off.display);
        }
    }

    fn near_rect_of(a: &[SceneScreen], spot: Spot, b: &[SceneScreen]) -> bool {
        let (Some(a), Some(b)) = (a.iter().find(|s| s.spot == spot), b.iter().find(|s| s.spot == spot)) else {
            return false;
        };
        [(a.rect.0, b.rect.0), (a.rect.1, b.rect.1), (a.rect.2, b.rect.2), (a.rect.3, b.rect.3)]
            .iter()
            .all(|(x, y)| (x - y).abs() < 0.01)
    }

    /// Hybrid draws all three screens whatever the sizing: made Custom by
    /// a drag, a typed place or the tick, a one-screen sizing is Even so
    /// none of them goes.
    #[test]
    fn hybrid_mode_made_custom_keeps_every_screen_with_a_one_screen_sizing() {
        let area = (1280.0, 720.0);
        for sizing in [Sizing::TopOnly, Sizing::BottomOnly] {
            let mut s = hybrid_scene(area, MATCHES, false);
            s.display.sizing = sizing;
            s.params = base_params(s.display, false);
            let screens = s.screens();
            assert_eq!(screens.len(), 3);
            let at = |d: DsDisplay| Scene { display: d, params: base_params(d, false), ..s };
            for spot in [Spot::Top, Spot::Bottom, Spot::Large] {
                let d = drag(&s, Grab::Move(0, spot), (0.0, 0.0));
                assert_eq!((d.layout, d.sizing), (LayoutType::Custom, Sizing::Even));
                near_rects(&screens, &at(d).screens());
            }
            let big = screens[2].rect;
            let typed = with_position(&s, 0, Spot::Large, PlaceField::X, big.0);
            assert_eq!((typed.layout, typed.sizing), (LayoutType::Custom, Sizing::Even));
            near_rects(&screens, &at(typed).screens());
            // Ticked in Custom: Hybrid's three screens, all shown.
            let start = [Placement::new(place(0.0, 0.0, 1.0), place(1.0, 1.0, 1.0))];
            let mut c = custom(&start, area, MATCHES);
            c.display.sizing = sizing;
            c.params = base_params(c.display, false);
            let on = with_hybrid(&c, true);
            assert_eq!(on.sizing, Sizing::Even);
            near_rects(&screens, &at(on).screens());
            // Custom with places, not Hybrid's: the sizing as it was.
            let moved = with_position(&at(on), 0, Spot::Top, PlaceField::X, 0.0);
            assert_eq!(moved.sizing, Sizing::Even);
            let one = DsDisplay { sizing, ..on };
            assert_eq!(with_position(&at(one), 0, Spot::Top, PlaceField::X, 0.0).sizing, sizing);
        }
    }

    #[test]
    fn the_picture_in_picture_box_names_the_top_screen() {
        let labels = [
            "Top screen",
            "Bottom screen",
            "Console 1",
            "Console 2",
            "Top screen (large)",
            "Bottom screen (large)",
        ]
        .map(String::from);
        assert_eq!(pip_label(&labels), "Console 2 - Top screen");
    }

    #[test]
    fn each_configuration_keeps_its_own_settings() {
        let mut c = crate::config::Config::default();
        let replays = DsLayoutKey::one(DsLayoutContext::Replays);
        let mut d = c.display(replays);
        d.rotation = ds_layout::Rotation::Deg90;
        c.set_display(replays, d);
        assert_eq!(c.display(replays).rotation, ds_layout::Rotation::Deg90);
        assert_eq!(c.display(MATCHES).rotation, ds_layout::Rotation::Deg0);
        let mut m = c.display(MATCHES);
        m.gap = 16;
        c.set_display(MATCHES, m);
        assert_ne!(c.display(DsLayoutKey::one(DsLayoutContext::Spectating)).gap, 16);
    }

    #[test]
    fn the_line_ends_mirror_each_other() {
        let s = scene(LayoutType::Horizontal, (2400.0, 1290.0), MATCHES);
        let l = line(&s.screens(), 0).unwrap();
        let left = line_dragged(&s, 0, l, -10000.0, true);
        let right = line_dragged(&s, 0, l, 10000.0, true);
        assert_eq!((left.custom_top, left.custom_bottom), (right.custom_bottom, right.custom_top));
    }

    const JOINT: DsLayoutKey = DsLayoutKey::both(DsLayoutContext::Spectating).with_hidden(true);

    fn joint_scene(display: DsDisplay, area: (f32, f32), view: OpponentView) -> Scene {
        Scene {
            display,
            shown: display,
            key: JOINT,
            params: key_params(display, JOINT, view, false),
            area,
            scale: 1.0,
            split: split_of(view),
            pip: false,
            view,
            split_placement: None,
            video: false,
        }
    }

    #[test]
    fn joint_natural_follows_the_stacking() {
        let d = DsDisplay::default();
        let side = key_params(d, JOINT, OpponentView::StackHorizontally, false);
        assert_eq!(side.layout, LayoutType::Horizontal);
        let over = key_params(d, JOINT, OpponentView::StackVertically, false);
        assert_eq!(over.layout, LayoutType::Vertical);
        // Others as set; one aspect for both; a one-screen sizing is even;
        // no Hybrid mode.
        let d = DsDisplay {
            hybrid: true,
            sizing: Sizing::TopOnly,
            aspect_top: ds_layout::Aspect::Ds3,
            ..d
        };
        let p = key_params(d, JOINT, OpponentView::StackVertically, false);
        assert_eq!((p.layout, p.sizing, p.hybrid), (LayoutType::Vertical, Sizing::Even, false));
        assert_eq!(p.aspect_bottom, ds_layout::Aspect::Ds3);
        // One console's top screen alone stays so (no Hybrid mode).
        let one = DsLayoutKey::one(DsLayoutContext::Spectating).with_hidden(true);
        let p = key_params(d, one, OpponentView::Off, false);
        assert_eq!((p.layout, p.sizing, p.hybrid), (LayoutType::Natural, Sizing::TopOnly, false));
        // Custom follows the stacking until it has places.
        let mut d = DsDisplay {
            layout: LayoutType::Custom,
            ..d
        };
        let p = key_params(d, JOINT, OpponentView::StackHorizontally, false);
        assert_eq!(p.layout, LayoutType::Horizontal);
        d.set_placements(JOINT, Some(&[Placement::new(place(0.0, 0.5, 2.0), place(1.0, 0.5, 2.0))]));
        let p = key_params(d, JOINT, OpponentView::StackHorizontally, false);
        assert_eq!(p.layout, LayoutType::Custom);
    }

    #[test]
    fn joint_line_drag_sets_console_sizes() {
        let display = DsDisplay {
            gap: 8,
            ..DsDisplay::default()
        };
        let s = joint_scene(display, (1920.0, 1080.0), OpponentView::StackHorizontally);
        assert_eq!(s.panes().len(), 1);
        let screens = s.screens();
        // Side by side, both 3x, 8 DS pixels apart.
        let (a, b) = (find(&screens, 0, Screen::Top).unwrap(), find(&screens, 0, Screen::Bottom).unwrap());
        assert_eq!((scale_of(&a.m), scale_of(&b.m)), (3.0, 3.0));
        assert_eq!(b.rect.0 - a.rect.2, 24.0);
        let l = line(&screens, 0).unwrap();
        assert!(!l.vertical);
        assert_eq!(hit(&s, &screens, (l.at, 540.0), 8.0, 12.0), Some(Grab::Line(0, l)));
        let d = line_dragged(&s, 0, l, l.at + 400.0, true);
        assert_eq!(d.sizing, Sizing::Custom);
        assert!(d.custom_top > d.custom_bottom, "{d:?}");
        let lang: unic_langid::LanguageIdentifier = "en-US".parse().unwrap();
        let choices = sizing_choices(&lang, &s);
        assert_eq!(
            choices.iter().map(|c| c.0).collect::<Vec<_>>(),
            [Sizing::Even, Sizing::EmphasizeTop, Sizing::EmphasizeBottom, Sizing::Custom]
        );
    }

    #[test]
    fn joint_place_rows_map_console_2_to_bottom() {
        // Side by side, the places start where the screens are drawn.
        let side = joint_scene(DsDisplay::default(), (1920.0, 1080.0), OpponentView::StackHorizontally);
        let places = effective_places(&side);
        let (left, right) = (position(&side, &places, 0, Screen::Top), position(&side, &places, 1, Screen::Top));
        let drawn = side.screens();
        assert_eq!((left.0, right.0), (drawn[0].rect.0, drawn[1].rect.0));
        let s = joint_scene(DsDisplay::default(), (1920.0, 1080.0), OpponentView::StackVertically);
        let places = effective_places(&s);
        assert_eq!(places.len(), 1);
        // Console 2's top screen is the joint layout's bottom one.
        let before = position(&s, &places, 1, Screen::Top);
        let first = position(&s, &places, 0, Screen::Top);
        // Stacked one over the other: console 2's under console 1's.
        assert_eq!(before.0, first.0);
        assert!(before.1 > first.1, "{before:?} {first:?}");
        assert_eq!(before.2, places[0].bottom.scale);
        let d = with_position(&s, 1, Screen::Top, PlaceField::X, 100.0);
        assert_eq!(d.layout, LayoutType::Custom);
        let after = Scene { display: d, params: key_params(d, JOINT, s.view, false), ..s };
        let places = effective_places(&after);
        assert_eq!(position(&after, &places, 1, Screen::Top).0, 100.0);
        // Console 1's stayed put.
        assert_eq!(position(&after, &places, 0, Screen::Top), position(&s, &effective_places(&s), 0, Screen::Top));
        // Stored as each console's top screen.
        let [a, b] = d.placements.spectating_both_hidden.unwrap();
        assert_eq!((a.top, b.top), (places[0].top, places[0].bottom));
    }

    #[test]
    fn hidden_bottom_screens_have_their_own_configuration() {
        use crate::config::Config;
        let live = DsLayoutKey::one(DsLayoutContext::Spectating);
        let both = DsLayoutKey::both(DsLayoutContext::Spectating);
        let (live_hidden, both_hidden) = (live.with_hidden(true), both.with_hidden(true));
        assert_eq!(DsLayoutKey::ALL.len(), crate::config::DS_CONFIGURATIONS);
        assert!(!DsLayoutKey::one(DsLayoutContext::Replays).with_hidden(true).hidden);
        let mut c = Config::default();
        // Until changed, each follows the one without hidden screens.
        let mut d = c.display(both);
        d.gap = 16;
        c.set_display(both, d);
        assert_eq!(c.display(both_hidden).gap, 16);
        // Then its own: places included.
        let mut h = c.display(both_hidden);
        h.layout = LayoutType::Custom;
        let places = [Placement::new(place(0.0, 0.0, 2.0), place(1.0, 1.0, 2.0)); 2];
        h.set_placements(both_hidden, Some(&places));
        c.set_display(both_hidden, h);
        // Both top screens as one console's two: one place, the joint one.
        assert_eq!(c.display(both_hidden).placements_of(both_hidden).map(|p| p.len()), Some(1));
        assert_eq!(c.display(both).placements_of(both), None);
        assert_ne!(c.display(both).layout, LayoutType::Custom);
        assert_eq!(c.display(live_hidden).gap, c.display(live).gap);
        // Its editor shows them as one console's two screens.
        let s = scene_for(&c, both_hidden);
        assert_ne!(s.params.sizing, Sizing::TopOnly);
        let screens = s.screens();
        let shown: Vec<_> = screens.iter().map(|sc| (sc.console, sc.screen)).collect();
        assert_eq!(shown, [(0, Screen::Top), (0, Screen::Bottom)]);
        // One console's alone: its top screen.
        let s = scene_for(&c, live_hidden);
        assert_eq!(s.params.sizing, Sizing::TopOnly);
        assert!(s.screens().iter().all(|sc| sc.screen == Screen::Top));
        // Saved and read back, older configs (four slots) too.
        let json = serde_json::to_value(&c).unwrap();
        let back: Config = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(back.ds_displays(), c.ds_displays());
        let mut old = json;
        // Older builds read exactly four slots.
        assert_eq!(old["ds_display_for"].as_array().map(|a| a.len()), Some(4));
        old.as_object_mut().unwrap().remove("ds_display_hidden");
        let older: Config = serde_json::from_value(old).unwrap();
        assert_eq!(older.ds_display_hidden, [None; 2]);
    }

    #[test]
    fn a_typed_screen_gap_takes_its_digits() {
        use crate::ui::widgets::parse_screen_gap;
        assert_eq!(parse_screen_gap("8"), 8);
        assert_eq!(parse_screen_gap(""), 0);
        assert_eq!(parse_screen_gap("012"), 12);
        assert_eq!(parse_screen_gap("1a5 px"), 15);
        assert_eq!(parse_screen_gap("123456"), 999);
    }

    #[test]
    fn snapped_screens_stay_the_gap_apart_in_a_shorter_area() {
        // Snapped stacked in a 1200x1000 area: a 3x top, a 1x bottom 16
        // below it (gap 8), and side by side in another configuration.
        let area = (1200.0, 1000.0);
        let start = [Placement::new(place(0.0, 0.0, 3.0), place(0.0, 1.0, 1.0))];
        let mut s = custom(&start, area, MATCHES);
        s.display.gap = 8;
        s.params.gap = 8;
        let screens = s.screens();
        let p = moved(&s.places(), &screens, area, (0, Screen::Bottom), (0.0, -212.0), 8.0, 8);
        let mut p = p;
        p[0].made_in = Some(area);
        let mut d = s.display;
        d.set_placements(MATCHES, Some(&p));
        // Drawn in a match whose netgraph takes 120 of the height.
        for (w, h) in [(1200.0, 880.0), (1200.0, 1000.0), (1000.0, 1200.0)] {
            let mut short = s;
            short.area = (w, h);
            short.display = d;
            let sc = short.screens();
            let t = find(&sc, 0, Screen::Top).unwrap().rect;
            let b = find(&sc, 0, Screen::Bottom).unwrap().rect;
            assert_eq!(b.1 - t.3, 16.0, "in {w}x{h}");
            // Lined up on the left all the same.
            assert_eq!((t.0, b.0), (0.0, 0.0));
            // Editing there starts from what is drawn.
            let again = short.places();
            assert_eq!(again[0].made_in, Some((w, h)));
            let mut redrawn = short;
            redrawn.display.set_placements(MATCHES, Some(&again));
            let sc2 = redrawn.screens();
            assert_eq!(find(&sc2, 0, Screen::Bottom).unwrap().rect, b);
        }
        // Screens far apart still go by their own shares.
        let far = [Placement { made_in: Some(area), ..Placement::new(place(0.0, 0.0, 1.0), place(1.0, 1.0, 1.0)) }];
        let mut f = custom(&far, (1200.0, 880.0), MATCHES);
        f.display.gap = 8;
        f.params.gap = 8;
        let b = find(&f.screens(), 0, Screen::Bottom).unwrap().rect;
        assert_eq!(b.3, 880.0);
    }

    #[test]
    fn joined_screens_stay_joined_when_one_shrinks_or_lines_up() {
        let made = (2000.0, 1080.0);
        let draw = |places: Placement, area: (f32, f32), integer: bool| {
            let mut s = custom(&[places], area, MATCHES);
            s.display.gap = 8;
            s.params.gap = 8;
            s.params.integer = integer;
            let sc = s.screens();
            (find(&sc, 0, Screen::Top).unwrap().rect, find(&sc, 0, Screen::Bottom).unwrap().rect)
        };
        // Fractional: a 5.625x top filling the height, a 1.875x bottom
        // touching its right side. The top shrinks to fit 960: still
        // touching.
        let p = Placement {
            made_in: Some(made),
            ..Placement::new(place(0.0, 0.0, 5.625), place(1440.0 / 1520.0, 0.0, 1.875))
        };
        let (t, b) = draw(p, made, false);
        assert_eq!(b.0, t.2);
        let (t, b) = draw(p, (2000.0, 960.0), false);
        assert_eq!(t.3, 960.0);
        assert_eq!(b.0, t.2);
        // Filling the width there: the top screen stays at the left edge.
        let p = Placement {
            made_in: Some(made),
            ..Placement::new(place(0.0, 0.0, 5.625), place(1.0, 0.0, 2.1875))
        };
        let (t, b) = draw(p, (2000.0, 960.0), false);
        assert_eq!((t.0, b.0), (0.0, t.2));
        // Lined up on their top edges, the top screen in the middle.
        let area = (1200.0, 1000.0);
        let p = Placement {
            made_in: Some(area),
            ..Placement::new(place(0.0, 0.5, 3.0), place(1.0, 212.0 / 808.0, 1.0))
        };
        let (t, b) = draw(p, area, true);
        assert_eq!(t.1, b.1);
        let (t, b) = draw(p, (1200.0, 880.0), true);
        assert_eq!(t.1, b.1);
        assert_eq!(t.1, 152.0);
    }

    #[test]
    fn a_hidden_screen_keeps_its_place_through_an_edit_elsewhere() {
        // Snapped stacked in 1200x1000, edited in 1200x880 with the bottom
        // screen hidden, then shown there again: still 16 below the top.
        let made = (1200.0, 1000.0);
        let p = Placement {
            made_in: Some(made),
            ..Placement::new(place(0.0, 0.0, 3.0), place(0.0, 592.0 / 808.0, 1.0))
        };
        let mut s = custom(&[p], (1200.0, 880.0), MATCHES);
        s.display.gap = 8;
        s.params.gap = 8;
        s.params.sizing = Sizing::TopOnly;
        let places = s.places();
        assert_eq!(places[0].made_in, Some((1200.0, 880.0)));
        let mut shown = custom(&places, (1200.0, 880.0), MATCHES);
        shown.params.gap = 8;
        let sc = shown.screens();
        let (t, b) = (find(&sc, 0, Screen::Top).unwrap().rect, find(&sc, 0, Screen::Bottom).unwrap().rect);
        assert_eq!(b.1 - t.3, 16.0);
        // The top screen alone is drawn where places() says it is.
        let top_alone = find(&s.screens(), 0, Screen::Top).unwrap().rect;
        assert_eq!(top_alone, t);
    }

    #[test]
    fn reset_goes_back_to_each_configurations_new_setup_settings() {
        use crate::config::Config;
        let both = DsLayoutKey::both(DsLayoutContext::Replays);
        let joint = DsLayoutKey::both(DsLayoutContext::Spectating).with_hidden(true);
        let mut c = Config::default();
        let mut odd = c.display(both);
        odd.layout = LayoutType::Vertical;
        odd.sizing = Sizing::Even;
        odd.gap = 40;
        odd.swap = true;
        odd.filter = true;
        c.set_display(both, odd);
        // 1080p: Playing's Emphasize top, both consoles Emphasize top too.
        let d = reset(c.display(both), both, Config::default_display(both, Some((1920, 1080))));
        assert_eq!((d.layout, d.sizing, d.gap, d.swap), (LayoutType::Horizontal, Sizing::EmphasizeTop, 8, false));
        assert!(d.filter);
        // 1440p: Playing's sizes for the monitor; both consoles still
        // Emphasize top; two consoles' top screens alone Even.
        let playing = Config::default_display(DsLayoutKey::one(DsLayoutContext::Matches), Some((2560, 1440)));
        assert_eq!((playing.sizing, playing.custom_top, playing.custom_bottom), (Sizing::Custom, 6.0, 3.0));
        assert_eq!(Config::default_display(both, Some((2560, 1440))).sizing, Sizing::EmphasizeTop);
        assert_eq!(Config::default_display(joint, Some((2560, 1440))).sizing, Sizing::Even);
        // Only this configuration's places go.
        let mut placed = c.display(both);
        placed.layout = LayoutType::Custom;
        placed.set_placements(MATCHES, Some(&[Placement::new(place(0.0, 0.0, 2.0), place(1.0, 1.0, 1.0))]));
        placed.set_placements(both, Some(&[Placement::new(place(0.0, 0.0, 2.0), place(1.0, 1.0, 1.0)); 2]));
        let d = reset(placed, both, Config::default_display(both, None));
        assert!(d.placements_of(both).is_none());
        assert!(d.placements_of(MATCHES).is_some());
    }

    /// Screens dragged away and back where a built-in layout puts them
    /// are that layout, not Custom.
    #[test]
    fn custom_places_on_a_built_in_layout_are_that_layout() {
        let key = DsLayoutKey::one(DsLayoutContext::Replays);
        let mut s = scene(LayoutType::Horizontal, (1920.0, 1080.0), key);
        let places = s.places();
        s.display.layout = LayoutType::Custom;
        s.display.set_placements(key, Some(&places));
        s.params = key_params(s.display, key, s.view, !s.params.integer);
        assert_eq!(matching_layout(&s, Some(LayoutType::Horizontal)), Some(LayoutType::Horizontal));
        let mut moved = places.clone();
        moved[0].top.x = (moved[0].top.x - 0.1).max(0.0);
        s.display.set_placements(key, Some(&moved));
        s.params = key_params(s.display, key, s.view, !s.params.integer);
        assert_eq!(matching_layout(&s, Some(LayoutType::Horizontal)), None);
    }
}
