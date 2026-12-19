//! The other console's picture-in-picture inset: its screens' layout,
//! its size, and where it goes in the game area.

use super::matrix::{bounds, down_scale, largest_scale, screen_bounds};
use super::melonds::setup;
use super::panes::gap_between;
use super::params::{LayoutType, Params, Screen, ScreenPlace, Sizing};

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
