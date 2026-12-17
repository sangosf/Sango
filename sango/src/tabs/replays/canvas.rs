//! Where an exported video's screens go: the export's own layout
//! settings ([`config::ReplayExportLayout`]) turned into the canvas the
//! renderer draws ([`crate::replay_render::Canvas`]).
//!
//! The same melonDS layout code the session pane uses
//! ([`ds_layout`]) places the screens, in a pane that is the whole video
//! or one player's share of it, so a video looks like the program's
//! window at that size. "Fit the screens" sizes the video to the layout
//! instead, with no black around it.

use crate::config::{self, OpponentView};
use crate::platform::video::ds_layout;
use crate::replay_render::{Canvas, Placement, SeatPlacement};

/// The export's sizing settings as [`ds_layout`] takes them, with
/// `sizing` standing in for an Auto guess.
fn params(layout: &config::ReplayExportLayout, auto: ds_layout::Sizing) -> ds_layout::Params {
    let d = layout.display;
    let sizing = if d.sizing == ds_layout::Sizing::Auto { auto } else { d.sizing };
    let (sizing, custom) = d.resolve(sizing);
    ds_layout::Params {
        custom,
        layout: d.layout,
        rotation: d.rotation,
        sizing,
        gap: d.gap,
        integer: layout.integer,
        swap: d.swap,
        aspect_top: d.aspect_top,
        aspect_bottom: d.aspect_bottom,
        // An exported replay: the replays' Custom layout.
        placement: d.placement(crate::config::DsLayoutKey::one(crate::config::DsLayoutContext::Replays), 0),
        // The export picks Hybrid as a layout of its own; a Custom layout
        // copied from the replays' keeps its large copy.
        hybrid: d.hybrid && d.layout == ds_layout::LayoutType::Custom,
    }
}

/// The layout's size with its largest screen at native height: measured
/// in a big square pane.
fn natural_size(p: ds_layout::Params) -> (f32, f32) {
    let laid = ds_layout::setup(4096.0, 4096.0, ds_layout::Params { integer: false, ..p });
    let (x0, y0, x1, y1) = ds_layout::bounds(&laid);
    // A screen's scale: the length its Y axis comes out at.
    let k = laid
        .screens
        .iter()
        .map(|(_, m)| m[2].hypot(m[3]))
        .fold(0.0f32, f32::max)
        .max(f32::EPSILON);
    ((x1 - x0) / k, (y1 - y0) / k)
}

/// A pane of the canvas: where it starts and its size.
type Pane = (f32, f32, f32, f32);

/// One seat's screens laid out in `pane`.
fn place(p: ds_layout::Params, (x, y, w, h): Pane) -> Vec<Placement> {
    ds_layout::setup(w, h, p)
        .screens
        .into_iter()
        .map(|(screen, mut m)| {
            m[4] += x;
            m[5] += y;
            Placement {
                screen: match screen {
                    ds_layout::Screen::Top => 0,
                    ds_layout::Screen::Bottom => 1,
                },
                transform: m,
            }
        })
        .collect()
}

/// A seat's placement in `pane`: fixed, or all three of Auto's.
fn seat(layout: &config::ReplayExportLayout, pane: Pane, integer: bool) -> SeatPlacement {
    let at = |sizing| {
        place(
            ds_layout::Params {
                integer,
                ..params(layout, sizing)
            },
            pane,
        )
    };
    if layout.display.sizing == ds_layout::Sizing::Auto {
        SeatPlacement::Auto {
            even: at(ds_layout::Sizing::Even),
            upper: at(ds_layout::Sizing::EmphasizeTop),
            lower: at(ds_layout::Sizing::EmphasizeBottom),
        }
    } else {
        SeatPlacement::Fixed(at(layout.display.sizing))
    }
}

/// H.264 with 4:2:0 color needs even dimensions.
fn even(v: f32) -> u32 {
    // Rounded first: the measured layout comes out a hair over whole.
    let v = (v - 0.01).ceil().max(2.0) as u32;
    v + (v & 1)
}

/// The picture-in-picture inset's margin from the top-right corner, as
/// a share of the video's height.
const PIP_MARGIN: f32 = 0.02;

/// `layout` as a video that fits its screens draws it: a "Window" shape
/// takes the pane's own, and there the pane is sized from the screens,
/// so it would be measured in a square and squeeze them. Such a video
/// draws them at the console's own 4:3 instead.
fn fit_shape(layout: &config::ReplayExportLayout) -> config::ReplayExportLayout {
    let mut l = *layout;
    if l.size.is_none() {
        let native = |a| {
            if a == ds_layout::Aspect::Window {
                ds_layout::Aspect::Native
            } else {
                a
            }
        };
        l.display.aspect_top = native(l.display.aspect_top);
        l.display.aspect_bottom = native(l.display.aspect_bottom);
    }
    l
}

/// The canvas for an export with `layout`, at `scale` times native for
/// a video that fits its screens (`0`, raw output, is `1`).
pub fn canvas(layout: &config::ReplayExportLayout, scale: u8) -> Canvas {
    let layout = &fit_shape(layout);
    // Auto's variants share a shape near enough; the emphasized one is
    // the one that needs the room.
    let shape = params(layout, ds_layout::Sizing::EmphasizeTop);
    let (nw, nh) = natural_size(shape);
    let two = match layout.opponent {
        OpponentView::StackHorizontally => (2.0, 1.0),
        OpponentView::StackVertically => (1.0, 2.0),
        OpponentView::Off | OpponentView::PictureInPicture => (1.0, 1.0),
    };
    let (width, height) = match layout.size {
        Some((w, h)) => (even(w as f32), even(h as f32)),
        None => {
            let s = scale.max(1) as f32;
            (even(nw * s * two.0), even(nh * s * two.1))
        }
    };
    let (w, h) = (width as f32, height as f32);
    let main = (0.0, 0.0, w / two.0, h / two.1);
    // A video that fits its screens is already at a whole scale; asking
    // for one again would only let rounding drop it a step.
    let integer = layout.integer && layout.size.is_some();
    let mut seats = vec![seat(layout, main, integer)];
    match layout.opponent {
        OpponentView::Off => {}
        OpponentView::StackHorizontally => seats.push(seat(layout, (w / 2.0, 0.0, w / 2.0, h), integer)),
        OpponentView::StackVertically => seats.push(seat(layout, (0.0, h / 2.0, w, h / 2.0), integer)),
        OpponentView::PictureInPicture => seats.push(pip_seat(layout, (w, h), integer)),
    }
    Canvas {
        width,
        height,
        seats,
        smooth: layout.display.filter,
    }
}

/// The other console's picture-in-picture, as the player draws it: its
/// top screen alone, where and as big as the screen editor put it in
/// the viewer (its size grown or shrunk with the video against the area
/// it was set in), else where the viewer puts it by default: right of
/// the main top screen with their tops lined up, or top right where
/// there is no room for it there, at the main bottom screen's whole
/// size. A video that fits its screens never has room beside them, so
/// there the corner inset is no more than half the video each way.
fn pip_seat(layout: &config::ReplayExportLayout, (w, h): (f32, f32), integer: bool) -> SeatPlacement {
    // Auto's sizes measured as Emphasize top, as the canvas is.
    let main = ds_layout::Params {
        integer,
        ..params(layout, ds_layout::Sizing::EmphasizeTop)
    };
    let margin = (h * PIP_MARGIN).round();
    let mut default_scale = ds_layout::pip_default_scale((w, h), main);
    if layout.size.is_none() {
        let (nw, nh) = ds_layout::pip_native(main);
        default_scale = default_scale.min((w / 2.0 / nw).min(h / 2.0 / nh).floor().max(1.0));
    }
    let ((x0, y0, x1, y1), _) = ds_layout::pip_rect(
        (w, h),
        main,
        pip_place(layout, (w, h), default_scale),
        default_scale,
        (margin, margin),
    );
    SeatPlacement::Fixed(place(ds_layout::pip_params(main), (x0, y0, x1 - x0, y1 - y0)))
}

/// The viewer's picture-in-picture place in a `w` × `h` video: the
/// same share of the room around it, and its size (physical pixels per
/// native one in the viewer) times what the video is of the viewer's
/// area, the smaller of the two ways so it keeps fitting. Placed with
/// no area known (an older copy), only where it sits is kept, at
/// `default_scale`. Whole sizes are [`ds_layout::pip_rect`]'s to keep.
fn pip_place(
    layout: &config::ReplayExportLayout,
    (w, h): (f32, f32),
    default_scale: f32,
) -> Option<ds_layout::ScreenPlace> {
    let place = layout.display.pip?;
    let scale = match layout.pip_made_in {
        Some((aw, ah)) if aw > 0.0 && ah > 0.0 => place.scale * (w / aw).min(h / ah),
        _ => default_scale,
    };
    Some(ds_layout::ScreenPlace { scale, ..place })
}

/// Whether the screens an export with `layout` draws (at `scale` for
/// a video that fits its screens) come out at other than a whole
/// multiple of the `internal` resolution an OpenGL renderer draws them
/// at, or smaller than that: their pixels then come out uneven (or the
/// detail drawn is thrown away). Measured along a screen's height,
/// which no aspect stretches.
///
/// Only each console's largest screen counts. The small one of an
/// Emphasize or Auto layout, Auto's even turn and the
/// picture-in-picture inset are shrunk on purpose and land between
/// whole sizes at any output resolution, so a warning about them could
/// never be cleared.
pub fn uneven_pixels(layout: &config::ReplayExportLayout, scale: u8, internal: u8) -> bool {
    let canvas = canvas(layout, scale);
    let internal = internal.clamp(1, 16) as f32;
    // The inset is the second seat.
    let seats = match layout.opponent {
        OpponentView::PictureInPicture => &canvas.seats[..1],
        _ => &canvas.seats[..],
    };
    seats
        .iter()
        .flat_map(|seat| match seat {
            SeatPlacement::Fixed(p) => vec![p],
            // Auto's even turn is drawn in the room the emphasized one
            // needs, so it too lands between whole sizes.
            SeatPlacement::Auto { upper, lower, .. } => vec![upper, lower],
        })
        .any(|screens| {
            let largest = screens
                .iter()
                .map(|p| p.transform[2].hypot(p.transform[3]))
                .fold(0.0f32, f32::max);
            let per_texel = largest / internal;
            per_texel < 1.0 - 1e-3 || (per_texel - per_texel.round()).abs() > 1e-3
        })
}

/// The input display's chips in a `width` × `height` video laid out
/// with `layout`, each `chip` big: their top-left corners, shown player
/// first: the shown player's in the bottom-left corner of their share of
/// the video, the other player's in the video's bottom-right corner, as
/// the player places them.
pub fn input_spots(
    layout: &config::ReplayExportLayout,
    width: u32,
    height: u32,
    chip: (f32, f32),
    scale: f32,
    // Where the viewer's pads were dragged to, shown player first.
    pads: [Option<config::PadPlace>; 2],
) -> Vec<((f32, f32), f32)> {
    let defaults = default_spots(layout, width, height, chip, scale);
    defaults
        .into_iter()
        .zip(pads)
        .map(|(spot, pad)| match pad {
            Some(p) => ((p.x * width as f32, p.y * height as f32), p.scale),
            None => (spot, 1.0),
        })
        .collect()
}

/// [`input_spots`] for pads that weren't moved.
fn default_spots(
    layout: &config::ReplayExportLayout,
    width: u32,
    height: u32,
    chip: (f32, f32),
    scale: f32,
) -> Vec<(f32, f32)> {
    let (w, h) = (width as f32, height as f32);
    // The player's 12 px margin, at the chips' scale.
    let m = 12.0 * scale;
    let corner = |(x, y, _pw, ph): (f32, f32, f32, f32)| (x + m, y + ph - m - chip.1);
    // The other player's, when shown: the video's bottom-right corner,
    // where the player puts the opponent's pad.
    let other = (w - m - chip.0, h - m - chip.1);
    match layout.opponent {
        OpponentView::Off => vec![corner((0.0, 0.0, w, h))],
        OpponentView::StackHorizontally => vec![corner((0.0, 0.0, w / 2.0, h)), other],
        OpponentView::StackVertically => vec![corner((0.0, 0.0, w, h / 2.0)), other],
        OpponentView::PictureInPicture => vec![corner((0.0, 0.0, w, h)), other],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> config::ReplayExportLayout {
        config::ReplayExportLayout::default()
    }

    /// The default export is what it always was: the two screens
    /// stacked, at the output scale.
    #[test]
    fn fitting_the_default_layout_stacks_the_screens() {
        let c = canvas(&layout(), 3);
        assert_eq!((c.width, c.height), (768, 1152));
        let SeatPlacement::Fixed(p) = &c.seats[0] else {
            panic!("fixed sizing")
        };
        assert_eq!(p.len(), 2);
        assert_eq!((p[0].screen, p[0].transform), (0, [3.0, 0.0, 0.0, 3.0, 0.0, 0.0]));
        assert_eq!((p[1].screen, p[1].transform), (1, [3.0, 0.0, 0.0, 3.0, 0.0, 576.0]));
    }

    #[test]
    fn two_players_side_by_side_double_the_width() {
        let mut l = layout();
        l.opponent = OpponentView::StackHorizontally;
        let c = canvas(&l, 2);
        assert_eq!((c.width, c.height), (1024, 768));
        assert_eq!(c.seats.len(), 2);
        let SeatPlacement::Fixed(p) = &c.seats[1] else {
            panic!("fixed sizing")
        };
        assert_eq!(p[0].transform[4], 512.0);
    }

    /// The inset is the other console's top screen alone, top right at
    /// a whole size, as the player draws it.
    #[test]
    fn the_picture_in_picture_is_the_other_top_screen() {
        let mut l = layout();
        l.opponent = OpponentView::PictureInPicture;
        for size in [None, Some((1920, 1080))] {
            l.size = size;
            let c = canvas(&l, 3);
            assert_eq!(c.seats.len(), 2);
            let SeatPlacement::Fixed(p) = &c.seats[1] else {
                panic!("fixed sizing")
            };
            assert_eq!(p.len(), 1);
            assert_eq!(p[0].screen, 0);
            let [a, b, cc, d, x, y] = p[0].transform;
            assert_eq!((b, cc), (0.0, 0.0));
            assert_eq!((a, d), (a.floor(), a));
            assert!(a >= 1.0);
            // Inside the video, at most half of it.
            let (w, h) = (c.width as f32, c.height as f32);
            assert!(256.0 * a <= w / 2.0 && 192.0 * a <= h / 2.0);
            assert!(x >= 0.0 && x + 256.0 * a <= w);
            assert!(y >= 0.0 && y + 192.0 * a <= h);
        }
    }

    fn pip_transform(c: &Canvas) -> [f32; 6] {
        let SeatPlacement::Fixed(p) = &c.seats[1] else {
            panic!("fixed sizing")
        };
        p[0].transform
    }

    /// Unmoved, the inset sits where the viewer puts it: right of the
    /// main top screen, the screen gap apart, their tops lined up.
    #[test]
    fn the_picture_in_picture_defaults_beside_the_top_screen() {
        let mut l = layout();
        l.opponent = OpponentView::PictureInPicture;
        l.size = Some((1920, 1080));
        l.display.layout = ds_layout::LayoutType::Horizontal;
        l.display.sizing = ds_layout::Sizing::EmphasizeTop;
        l.display.gap = 8;
        let c = canvas(&l, 1);
        let SeatPlacement::Fixed(main) = &c.seats[0] else {
            panic!("fixed sizing")
        };
        let top = main.iter().find(|p| p.screen == 0).unwrap().transform;
        let [a, _, _, _, x, y] = pip_transform(&c);
        assert!(x >= top[4] + 256.0 * top[0]);
        assert_eq!(y, top[5]);
        assert_eq!(a, a.floor());
    }

    /// Moved and sized in the screen editor, the inset keeps its place
    /// and grows or shrinks with the video against the viewer's area.
    #[test]
    fn the_picture_in_picture_keeps_the_viewers_place() {
        let mut l = layout();
        l.opponent = OpponentView::PictureInPicture;
        l.size = Some((960, 540));
        l.display.pip = Some(ds_layout::ScreenPlace {
            x: 0.0,
            y: 1.0,
            scale: 4.0,
        });
        l.pip_made_in = Some((1920.0, 1080.0));
        let [a, _, _, d, x, y] = pip_transform(&canvas(&l, 1));
        // Half the area: half the size, bottom left.
        assert_eq!((a, d), (2.0, 2.0));
        assert_eq!((x, y), (0.0, 540.0 - 384.0));
        // Twice the area: twice the size.
        l.size = Some((3840, 2160));
        let [a, ..] = pip_transform(&canvas(&l, 1));
        assert_eq!(a, 8.0);
        // Whole sizes still: 4 × 0.625 is drawn at 2.
        l.size = Some((1200, 675));
        let [a, ..] = pip_transform(&canvas(&l, 1));
        assert_eq!(a, 2.0);
    }

    /// "Window" takes the pane's shape, which a video that fits its
    /// screens takes from them: drawn at 4:3, not squeezed into a
    /// square and padded.
    #[test]
    fn a_window_shape_fits_as_the_consoles_own() {
        let mut l = layout();
        let native = canvas(&l, 2);
        l.display.aspect_top = ds_layout::Aspect::Window;
        l.display.aspect_bottom = ds_layout::Aspect::Window;
        assert_eq!(canvas(&l, 2), native);
        // A set size keeps the window's shape.
        l.size = Some((1920, 1080));
        let SeatPlacement::Fixed(p) = &canvas(&l, 2).seats[0] else {
            panic!("fixed sizing")
        };
        assert!(p[0].transform[0] > p[0].transform[3]);
    }

    /// Screens drawn at a whole multiple of the internal resolution
    /// are even; a part of one, or under it, isn't.
    #[test]
    fn uneven_pixels_against_the_internal_resolution() {
        let l = layout();
        assert!(!uneven_pixels(&l, 4, 1));
        assert!(!uneven_pixels(&l, 4, 2));
        assert!(!uneven_pixels(&l, 4, 4));
        assert!(!uneven_pixels(&l, 8, 4));
        assert!(uneven_pixels(&l, 5, 4));
        assert!(uneven_pixels(&l, 2, 4));
        // A set size: the screens' own scale counts, not the output
        // resolution's. 1080 / 384 at integer scaling is 2.
        let mut l = layout();
        l.size = Some((1920, 1080));
        assert!(!uneven_pixels(&l, 5, 2));
        assert!(uneven_pixels(&l, 5, 4));
        l.integer = false;
        assert!(uneven_pixels(&l, 5, 1));
    }

    /// The small screen of an Emphasize or Auto layout, and the
    /// picture-in-picture inset, are drawn under the main screen's
    /// size on purpose: only the largest screen counts, so the
    /// output resolution that matches the internal one clears it.
    #[test]
    fn uneven_pixels_only_counts_the_largest_screen() {
        for sizing in [ds_layout::Sizing::EmphasizeTop, ds_layout::Sizing::Auto] {
            let mut l = layout();
            l.display.sizing = sizing;
            for internal in [1, 4] {
                assert!(!uneven_pixels(&l, internal, internal));
                assert!(uneven_pixels(&l, internal + 1, internal));
            }
            // A screen there is truly off a whole size.
            let c = canvas(&l, 4);
            let screens: Vec<&Placement> = match &c.seats[0] {
                SeatPlacement::Fixed(p) => p.iter().collect(),
                SeatPlacement::Auto { even, upper, lower } => even.iter().chain(upper).chain(lower).collect(),
            };
            assert!(screens.iter().any(|p| p.transform[3] != p.transform[3].round()));
        }
        let mut l = layout();
        l.opponent = OpponentView::PictureInPicture;
        assert!(!uneven_pixels(&l, 4, 4));
        // The inset there is at most half the video: under 4x.
        assert!(pip_transform(&canvas(&l, 4))[0] < 4.0);
    }

    /// A fixed size keeps its size and centers the screens in it.
    #[test]
    fn a_fixed_size_leaves_black_around_the_screens() {
        let mut l = layout();
        l.size = Some((1920, 1080));
        let c = canvas(&l, 5);
        assert_eq!((c.width, c.height), (1920, 1080));
        let SeatPlacement::Fixed(p) = &c.seats[0] else {
            panic!("fixed sizing")
        };
        // Integer scaling: 1080 / 384 = 2.
        assert_eq!(p[0].transform[0], 2.0);
        assert_eq!(p[0].transform[4], (1920.0 - 512.0) / 2.0);
    }
}
