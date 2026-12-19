//! Where a seat's screens go in the video: a host's canvas, or the
//! screens stacked in the seat's column, and how big a display
//! renderer's picture is worth reading back for it.

use sango_match::screens::Arrangement;

/// One screen's place on a [`Canvas`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Which of the console's screens, as an index into its
    /// [`sango_match::ScreenLayout`].
    pub screen: usize,
    /// From the screen's own native pixels to canvas pixels, as
    /// [`sango_match::screens::draw_affine`] takes it.
    pub transform: [f32; 6],
}

/// A video of a fixed size with the screens placed on it by the host,
/// instead of the default frame that is exactly the screens stacked.
/// What no screen covers stays black.
#[derive(Clone, Debug, PartialEq)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    /// Each exported seat's screens, shown perspective first: one entry,
    /// or two for a two-sided render. Drawn in order.
    pub seats: Vec<SeatPlacement>,
    /// Interpolate where a screen is drawn larger than it is, instead
    /// of repeating pixels.
    pub smooth: bool,
}

/// Where one seat's screens go on a [`Canvas`].
#[derive(Clone, Debug, PartialEq)]
pub enum SeatPlacement {
    Fixed(Vec<Placement>),
    /// melonDS's "Auto" sizing: the placement follows which screen the
    /// console's main (3D) display engine has been drawing on
    /// ([`sango_match::Side::main_engine_upper`]).
    Auto {
        /// The engine alternates between the screens.
        even: Vec<Placement>,
        /// It is on the upper screen.
        upper: Vec<Placement>,
        /// It is on the lower screen.
        lower: Vec<Placement>,
    },
}

impl SeatPlacement {
    /// The most canvas pixels per native pixel any of the seat's screens
    /// is drawn at, either way and in any of Auto's variants: how big
    /// the seat's picture is worth reading back.
    pub(super) fn largest_scale(&self) -> f32 {
        let all: Vec<&Placement> = match self {
            SeatPlacement::Fixed(p) => p.iter().collect(),
            SeatPlacement::Auto { even, upper, lower } => even.iter().chain(upper).chain(lower).collect(),
        };
        all.iter()
            .map(|p| {
                let m = p.transform;
                m[0].hypot(m[1]).max(m[2].hypot(m[3]))
            })
            .fold(0.0f32, f32::max)
    }

    /// The placement for `history`, the last three frames' main-engine
    /// screen, newest first (`true` = upper).
    pub(super) fn pick(&self, history: [bool; 3]) -> (u8, &[Placement]) {
        match self {
            SeatPlacement::Fixed(p) => (0, p),
            SeatPlacement::Auto { even, upper, lower } => {
                if history[0] == history[2] && history[0] != history[1] {
                    (0, even)
                } else if history[0] {
                    (1, upper)
                } else {
                    (2, lower)
                }
            }
        }
    }
}

/// The scale a display renderer drawing at `internal` times native
/// reads its frames back at, for screens the video shows at `shown`
/// times native at most ([`sango_match::DisplayRenderer::output_scale`],
/// `0` for `internal` itself). The GPU halves the picture on the way
/// out (each pixel the average of a 2×2 block, as the render's own
/// shrinking does on the CPU), so only what the video shows crosses to
/// the CPU and gets copied. Halving only, and never below what is shown:
/// a picture shown at or above its internal resolution, or between two
/// halvings, is read back whole or at the halving above it, and the
/// render scales the rest as before.
pub(super) fn readback_scale(internal: u32, shown: f32) -> u8 {
    let internal = internal.clamp(1, 16);
    if shown <= 0.0 {
        return 0;
    }
    // One pixel past a whole scale is the next one, as the viewer rounds.
    let shown = (shown - 0.001).ceil().max(1.0) as u32;
    let mut out = internal;
    while out % 2 == 0 && out / 2 >= shown {
        out /= 2;
    }
    if out == internal {
        0
    } else {
        out as u8
    }
}

/// Copy one seat's frame onto the output frame in its column at `x`,
/// restacking the screens vertically. The seam's frame buffer is the
/// canonical composition — one row-major RGBA8 bitmap, the console's
/// screens left to right ([`sango_match::Side::frame`]) — and the
/// output lays those same screens top to bottom instead
/// ([`Arrangement::STACKED`]); a single-screen console is the one-screen
/// case of the same walk. A short buffer (a seat that hasn't drawn yet)
/// blits the rows it has and leaves the rest.
pub(super) fn blit_seat(dst: &mut [u8], dst_width: usize, x: usize, layout: &sango_match::ScreenLayout, src: &[u8]) {
    Arrangement::STACKED.blit(src, layout, dst, dst_width, x);
}
