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
        placement: d.placements.get(crate::config::DsLayoutKey::one(crate::config::DsLayoutContext::Replays), 0),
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

/// The picture-in-picture inset's share of the video's height, and its
/// margin from the top-right corner as a share of the same.
const PIP_HEIGHT: f32 = 0.3;
const PIP_MARGIN: f32 = 0.02;

/// The canvas for an export with `layout`, at `scale` times native for
/// a video that fits its screens (`0`, raw output, is `1`).
pub fn canvas(layout: &config::ReplayExportLayout, scale: u8) -> Canvas {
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
        OpponentView::PictureInPicture => {
            // The layout's own shape, inset at the top right.
            let ph = (h * PIP_HEIGHT).round();
            let pw = (ph * nw / nh).round();
            let margin = (h * PIP_MARGIN).round();
            seats.push(seat(layout, (w - margin - pw, margin, pw, ph), false));
        }
    }
    Canvas {
        width,
        height,
        seats,
        smooth: layout.display.filter,
    }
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
