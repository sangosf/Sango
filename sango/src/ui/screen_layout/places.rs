//! A Custom layout's places: as typed in numbers, and with Hybrid
//! mode's large copies.

use crate::config::{DsDisplay, DsLayoutKey};
use crate::platform::video::ds_layout::{self, LayoutType, Placement, Screen, ScreenPlace, Sizing, Spot};

use super::params::joint_params;
use super::scene::Scene;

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
            if field == PlaceField::X {
                new.x = ds_layout::share_of_room(value, scene.area.0 - w);
            } else {
                new.y = ds_layout::share_of_room(value, scene.area.1 - h);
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
pub(crate) fn kept_sizing(scene: &Scene) -> Sizing {
    match scene.display.sizing {
        Sizing::TopOnly | Sizing::BottomOnly if drawn_as_hybrid(scene) => Sizing::Even,
        s => s,
    }
}

/// Whether Hybrid mode does anything in a configuration: not where only
/// the top screens show.
pub fn hybrid_applies(key: DsLayoutKey) -> bool {
    !key.hidden
}

/// Where melonDS's Hybrid draws every console's three screens in
/// `scene`'s area, as Custom places set there.
pub(super) fn hybrid_places(scene: &Scene) -> Vec<Placement> {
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

/// A screen's place, for tests and callers that build one.
pub fn place(x: f32, y: f32, scale: f32) -> ScreenPlace {
    ScreenPlace { x, y, scale }
}
