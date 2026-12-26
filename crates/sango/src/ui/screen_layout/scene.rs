//! One game area laid out: its consoles' panes and every screen in
//! them, as the session draws them.

use crate::config::{DsDisplay, DsLayoutKey, OpponentView};
use crate::platform::video::ds_layout::{self, LayoutType, Placement, Screen, Sizing, Spot, M23};
use crate::platform::video::framebuffer::AreaOf;

use super::params::{base_params, lay_out, stacks_vertically};
use super::places::{hybrid_places, place_rect};

/// One Custom layout's game area, laid out: what the screens editor shows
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
    /// layout stacks both top screens, see [`joint_params`](super::joint_params)).
    pub view: OpponentView,
    /// The one-console configuration's places, which each console's
    /// pane takes when both share the area without four-screen places of
    /// their own, as the session draws them ([`split_placement`](super::split_placement)).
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
pub(crate) fn scene_screens(laid: &ds_layout::Layout, console: usize, offset: (f32, f32)) -> Vec<SceneScreen> {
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
                            place.x = ds_layout::share_of_room(x0, free_x);
                        }
                        if free_y > 0.5 {
                            place.y = ds_layout::share_of_room(y0, free_y);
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
                        place.x = ds_layout::share_of_room(x0 + pane.offset.0, self.area.0 - (a1 - a0));
                        place.y = ds_layout::share_of_room(y0 + pane.offset.1, self.area.1 - (b1 - b0));
                    }
                }
                p
            })
            .collect()
    }
}

/// A console's screen at `spot` (Hybrid's large copy is its own).
pub(crate) fn find(screens: &[SceneScreen], console: usize, spot: impl Into<Spot>) -> Option<&SceneScreen> {
    let spot = spot.into();
    screens.iter().find(|s| s.console == console && s.spot == spot)
}
