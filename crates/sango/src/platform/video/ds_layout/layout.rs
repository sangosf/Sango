//! A laid-out pane: its screens' transforms, and the touch screen's way
//! back from the pane's pixels to its own.

use super::matrix::{down_scale, largest_scale, screen_bounds, transform, translate, M23};
use super::params::{Screen, Spot};

/// A laid-out pane.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// The screens to draw, in drawing order.
    pub screens: Vec<(Screen, M23)>,
    pub(super) touch: Option<M23>,
    /// Hybrid with the bottom screen as the large one: its own way back.
    pub(super) hybrid_touch: Option<M23>,
    /// Which of [`Self::screens`] is Hybrid's large copy, if one is.
    pub(super) large: Option<usize>,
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
