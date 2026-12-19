//! Where each console's pane goes in a game area: one console, two
//! consoles one over the other, or two consoles' top screens laid out
//! as one console's two.

use super::layout::Layout;
use super::matrix::{down_scale, screen_bounds};
use super::melonds::{setup, setup_joint};
use super::params::{Aspect, LayoutType, Params, Rotation};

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
