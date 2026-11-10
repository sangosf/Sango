//! Presenting a multi-screen composition in another arrangement.
//!
//! A console composes its screens side by side
//! ([`ScreenLayout::composite_size`]), the shape replays, exports and the
//! wire see. Anything that shows them otherwise — a host stacking,
//! reordering, or cutting them down to one screen at draw time, or a
//! video export stacking each seat — re-packs that frame with these
//! helpers, and a host maps the stylus through the same geometry, so the
//! picture and the touch target can't disagree about where a screen
//! ended up.

use crate::ScreenLayout;

/// How the presented screens run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stacking {
    /// One screen above the other.
    Vertical,
    /// Side by side, as the session composes them.
    Horizontal,
    /// Only the leading screen.
    PrimaryOnly,
}

/// A host's arrangement of a layout's screens: which way they run, and
/// whether the touch screen is pulled to the front.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Arrangement {
    pub stacking: Stacking,
    pub touch_first: bool,
}

impl Arrangement {
    /// The console's own composition: side by side, canonical order.
    pub const CANONICAL: Self = Self {
        stacking: Stacking::Horizontal,
        touch_first: false,
    };

    /// Canonical order, one screen under the next.
    pub const STACKED: Self = Self {
        stacking: Stacking::Vertical,
        touch_first: false,
    };

    /// Whether presenting in this arrangement needs a re-pack at all:
    /// only a horizontal pair in canonical order passes through
    /// untouched.
    pub fn rearranges(self) -> bool {
        self != Self::CANONICAL
    }

    /// The layout's screens in the order this arrangement lays them
    /// out, as indices into it: canonical, or with the touch screen
    /// pulled to the front when it leads. Shared by the placement and
    /// the re-pack below so the two can't disagree about where a screen
    /// ended up.
    pub fn order(self, layout: &ScreenLayout) -> Vec<usize> {
        let mut order: Vec<usize> = (0..layout.screens.len()).collect();
        if self.touch_first {
            if let Some(touch) = layout.touch {
                // `order` starts as the identity, so the touch screen sits
                // at its own index; the rest keep their relative order.
                order.remove(touch);
                order.insert(0, touch);
            }
        }
        order
    }

    /// The screens this arrangement actually shows, in order.
    fn shown(self, layout: &ScreenLayout) -> Vec<usize> {
        let mut order = self.order(layout);
        // Primary-only shows the leading screen and drops the rest.
        if self.stacking == Stacking::PrimaryOnly {
            order.truncate(1);
        }
        order
    }

    /// Which of `layout`'s screens this arrangement actually puts in
    /// front of the player, as a bitmask over the layout's own order.
    ///
    /// Handed to the session so the console can stop composing a screen
    /// nobody is shown - on the DS that is a whole 2D engine, and
    /// primary-only is exactly the arrangement that drops one.
    pub fn presented_mask(self, layout: &ScreenLayout) -> u8 {
        self.shown(layout).iter().fold(0u8, |m, &i| m | 1 << i)
    }

    /// The presented frame's size in native pixels.
    pub fn size(self, layout: &ScreenLayout) -> (u32, u32) {
        let shown = self.shown(layout);
        let screens = shown.iter().map(|&i| layout.screens[i]);
        match self.stacking {
            Stacking::Vertical => (
                screens.clone().map(|s| s.width).max().unwrap_or(0),
                screens.map(|s| s.height).sum(),
            ),
            Stacking::Horizontal | Stacking::PrimaryOnly => (
                screens.clone().map(|s| s.width).sum(),
                screens.map(|s| s.height).max().unwrap_or(0),
            ),
        }
    }

    /// Where the stylus target sits in the presented frame: (where it
    /// starts, its size), all in native pixels. `None` when this
    /// arrangement puts no touch screen on the pane — neither the stylus
    /// area nor a touch spot goes up without a screen to touch.
    ///
    /// The layout names which of its screens the stylus points at rather
    /// than the host inferring it from a count: a session composes
    /// whichever screens its mode uses, so the touch screen may lead the
    /// frame, trail it, or not be in it at all — as in a primary-only
    /// arrangement led by the upper screen, or a game whose link battle
    /// never leaves that screen.
    pub fn touch_screen_placement(self, layout: &ScreenLayout) -> Option<((f32, f32), crate::Screen)> {
        let touch = layout.touch?;
        let shown = self.shown(layout);
        let at = shown.iter().position(|&i| i == touch)?;
        // Everything ahead of it along the axis the stacking runs; the
        // other axis stays at the frame's edge.
        let vertical = self.stacking == Stacking::Vertical;
        let ahead: u32 = shown[..at]
            .iter()
            .map(|&i| {
                if vertical {
                    layout.screens[i].height
                } else {
                    layout.screens[i].width
                }
            })
            .sum();
        let origin = if vertical {
            (0.0, ahead as f32)
        } else {
            (ahead as f32, 0.0)
        };
        Some((origin, layout.screens[touch]))
    }

    /// Re-pack a canonical RGBA8 composition (`layout`'s screens side by
    /// side, [`ScreenLayout::composite_size`]) into this arrangement: rows
    /// re-sliced into the presented order and axis, or down to the primary
    /// screen alone. Returns the presented size and pixels; [`size`](Self::size)
    /// gives the same size up front. Screens shorter or narrower than the
    /// presented frame pad with opaque black — never hit on a DS, whose
    /// screens match.
    pub fn rearrange(self, pixels: &[u8], layout: &ScreenLayout) -> (u32, u32, Vec<u8>) {
        let (width, height) = self.size(layout);
        let mut out = [0, 0, 0, 0xff].repeat(width as usize * height as usize);
        self.blit(pixels, layout, &mut out, width as usize, 0);
        (width, height, out)
    }

    /// [`rearrange`](Self::rearrange) in place: copy the arranged screens
    /// into `dst`, a bitmap `dst_width` pixels wide, with the
    /// arrangement's left edge at column `x`. Only the screens' own pixels
    /// are written. Rows past the end of a short `pixels` — a console that
    /// hasn't drawn yet — are skipped rather than smeared, leaving what
    /// `dst` held.
    pub fn blit(self, pixels: &[u8], layout: &ScreenLayout, dst: &mut [u8], dst_width: usize, x: usize) {
        const BPP: usize = 4;
        let src_stride = layout.composite_size().0 as usize * BPP;
        // Each screen's column offset in the canonical composition.
        let mut x0 = vec![0usize; layout.screens.len()];
        for i in 1..x0.len() {
            x0[i] = x0[i - 1] + layout.screens[i - 1].width as usize;
        }
        let vertical = self.stacking == Stacking::Vertical;
        // Where the next screen starts in the presented frame.
        let (mut dx, mut dy) = (0usize, 0usize);
        for i in self.shown(layout) {
            let screen = layout.screens[i];
            let row_bytes = screen.width as usize * BPP;
            for row in 0..screen.height as usize {
                let from = row * src_stride + x0[i] * BPP;
                let Some(line) = pixels.get(from..from + row_bytes) else {
                    continue;
                };
                let at = ((dy + row) * dst_width + x + dx) * BPP;
                dst[at..at + row_bytes].copy_from_slice(line);
            }
            if vertical {
                dy += screen.height as usize;
            } else {
                dx += screen.width as usize;
            }
        }
    }
}

/// Resize an RGBA8 bitmap `src` (`sw`×`sh`) into `dst` (`dw`×`dh`).
/// Each output pixel averages the source pixels its area covers, so a
/// shrink keeps detail a point sample would alias away, while a grow
/// (where an output pixel covers less than one source pixel) comes out
/// as a nearest-neighbor copy: the same blocky upscale the rest of the
/// pipeline does. A short `src` reads as black past its end.
pub fn resample(src: &[u8], sw: usize, sh: usize, dst: &mut [u8], dw: usize, dh: usize) {
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return;
    }
    if (sw, sh) == (dw, dh) {
        let n = dst.len().min(src.len());
        dst[..n].copy_from_slice(&src[..n]);
        return;
    }
    // Source span per output column/row: [start, end), at least one.
    let span = |i: usize, s: usize, d: usize| {
        let start = i * s / d;
        let end = ((i + 1) * s).div_ceil(d).clamp(start + 1, s);
        (start, end)
    };
    let cols: Vec<(usize, usize)> = (0..dw).map(|x| span(x, sw, dw)).collect();
    for y in 0..dh {
        let (y0, y1) = span(y, sh, dh);
        for (x, &(x0, x1)) in cols.iter().enumerate() {
            let mut acc = [0u32; 4];
            for sy in y0..y1 {
                let row = sy * sw;
                for sx in x0..x1 {
                    let at = (row + sx) * 4;
                    if let Some(px) = src.get(at..at + 4) {
                        for c in 0..4 {
                            acc[c] += px[c] as u32;
                        }
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            let at = (y * dw + x) * 4;
            for c in 0..4 {
                dst[at + c] = ((acc[c] + n / 2) / n) as u8;
            }
        }
    }
}

/// A rectangle of an RGBA8 bitmap: the bitmap's row width in pixels,
/// and the rectangle's origin and size in it.
#[derive(Clone, Copy, Debug)]
pub struct SrcRect {
    pub stride: usize,
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

/// Draw the `rect` part of `src` onto `dst` (`dw`×`dh`) through the
/// affine transform `m`, which takes the rectangle's own pixels (origin
/// at its corner, X right, Y down) to `dst` pixels as
/// `(x*m[0] + y*m[2] + m[4], x*m[1] + y*m[3] + m[5])`: any scale,
/// quarter-turn rotation or flip, clipped to `dst`.
///
/// Drawn smaller than it is, the source is averaged over each output
/// pixel; otherwise it is point sampled, or interpolated when `smooth`.
/// Pixels of a short `src` are skipped.
pub fn draw_affine(src: &[u8], rect: SrcRect, dst: &mut [u8], dw: usize, dh: usize, m: &[f32; 6], smooth: bool) {
    let det = m[0] * m[3] - m[2] * m[1];
    if det == 0.0 || rect.w == 0 || rect.h == 0 || dw == 0 || dh == 0 {
        return;
    }
    // dst → src.
    let inv = [m[3] / det, -m[1] / det, -m[2] / det, m[0] / det];
    let back = |x: f32, y: f32| {
        let (dx, dy) = (x - m[4], y - m[5]);
        (dx * inv[0] + dy * inv[2], dx * inv[1] + dy * inv[3])
    };
    // The rectangle's bounding box in dst.
    let (w, h) = (rect.w as f32, rect.h as f32);
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (cx, cy) in [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)] {
        let (px, py) = (cx * m[0] + cy * m[2] + m[4], cx * m[1] + cy * m[3] + m[5]);
        (x0, y0, x1, y1) = (x0.min(px), y0.min(py), x1.max(px), y1.max(py));
    }
    let (bx0, by0) = (x0.floor().max(0.0) as usize, y0.floor().max(0.0) as usize);
    let (bx1, by1) = ((x1.ceil().max(0.0) as usize).min(dw), (y1.ceil().max(0.0) as usize).min(dh));
    // Source pixels per output pixel, each way.
    let step = (1.0 / det.abs()).sqrt();
    let taps = if step > 1.25 { (step.ceil() as usize).min(16) } else { 1 };
    let fetch = |sx: usize, sy: usize| -> Option<[u8; 4]> {
        let at = ((rect.y + sy) * rect.stride + rect.x + sx) * 4;
        src.get(at..at + 4).map(|p| [p[0], p[1], p[2], p[3]])
    };
    for y in by0..by1 {
        for x in bx0..bx1 {
            let out = if taps > 1 {
                // Average a grid of samples across the output pixel.
                let mut acc = [0u32; 4];
                let mut n = 0u32;
                for ty in 0..taps {
                    for tx in 0..taps {
                        let (u, v) = back(
                            x as f32 + (tx as f32 + 0.5) / taps as f32,
                            y as f32 + (ty as f32 + 0.5) / taps as f32,
                        );
                        if u >= 0.0 && v >= 0.0 && u < w && v < h {
                            if let Some(p) = fetch(u as usize, v as usize) {
                                for c in 0..4 {
                                    acc[c] += p[c] as u32;
                                }
                                n += 1;
                            }
                        }
                    }
                }
                // Mostly outside the rectangle: its edge, left alone.
                if n * 2 < (taps * taps) as u32 {
                    continue;
                }
                [0, 1, 2, 3].map(|c| ((acc[c] + n / 2) / n) as u8)
            } else {
                let (u, v) = back(x as f32 + 0.5, y as f32 + 0.5);
                if !(u >= 0.0 && v >= 0.0 && u < w && v < h) {
                    continue;
                }
                if smooth {
                    // Bilinear between pixel centers, clamped at the edge.
                    let (fu, fv) = ((u - 0.5).max(0.0), (v - 0.5).max(0.0));
                    let (ux, vy) = (fu as usize, fv as usize);
                    let (ax, ay) = (fu - ux as f32, fv - vy as f32);
                    let (ux1, vy1) = ((ux + 1).min(rect.w - 1), (vy + 1).min(rect.h - 1));
                    let (Some(a), Some(b), Some(c), Some(d)) =
                        (fetch(ux, vy), fetch(ux1, vy), fetch(ux, vy1), fetch(ux1, vy1))
                    else {
                        continue;
                    };
                    [0, 1, 2, 3].map(|i| {
                        let top = a[i] as f32 + (b[i] as f32 - a[i] as f32) * ax;
                        let bottom = c[i] as f32 + (d[i] as f32 - c[i] as f32) * ax;
                        (top + (bottom - top) * ay + 0.5) as u8
                    })
                } else {
                    let Some(p) = fetch(u as usize, v as usize) else {
                        continue;
                    };
                    p
                }
            };
            let at = (y * dw + x) * 4;
            dst[at..at + 4].copy_from_slice(&out);
        }
    }
}

#[cfg(test)]
mod draw_affine_tests {
    use super::{draw_affine, SrcRect};

    fn px(dst: &[u8], dw: usize, x: usize, y: usize) -> u8 {
        dst[(y * dw + x) * 4]
    }

    /// A 2×1 source, one pixel 10 and one 20, doubled and moved to (1, 1).
    #[test]
    fn a_scaled_translation_lands_where_the_transform_says() {
        let src = [10, 0, 0, 255, 20, 0, 0, 255];
        let rect = SrcRect { stride: 2, x: 0, y: 0, w: 2, h: 1 };
        let (dw, dh) = (6, 4);
        let mut dst = vec![0u8; dw * dh * 4];
        draw_affine(&src, rect, &mut dst, dw, dh, &[2.0, 0.0, 0.0, 2.0, 1.0, 1.0], false);
        assert_eq!([px(&dst, dw, 1, 1), px(&dst, dw, 2, 2), px(&dst, dw, 3, 1), px(&dst, dw, 4, 2)], [10, 10, 20, 20]);
        assert_eq!([px(&dst, dw, 0, 1), px(&dst, dw, 5, 1), px(&dst, dw, 1, 0), px(&dst, dw, 1, 3)], [0; 4]);
    }

    /// A quarter turn clockwise: the source's left pixel ends up on top.
    #[test]
    fn a_quarter_turn_rotates() {
        let src = [10, 0, 0, 255, 20, 0, 0, 255];
        let rect = SrcRect { stride: 2, x: 0, y: 0, w: 2, h: 1 };
        let mut dst = vec![0u8; 2 * 2 * 4];
        // (x, y) → (1 - y, x).
        draw_affine(&src, rect, &mut dst, 2, 2, &[0.0, 1.0, -1.0, 0.0, 1.0, 0.0], false);
        assert_eq!([px(&dst, 2, 0, 0), px(&dst, 2, 0, 1)], [10, 20]);
    }

    /// Drawn at half size, each output pixel is the average of four.
    #[test]
    fn a_shrink_averages() {
        let src = [0, 0, 0, 255, 100, 0, 0, 255, 200, 0, 0, 255, 100, 0, 0, 255];
        let rect = SrcRect { stride: 2, x: 0, y: 0, w: 2, h: 2 };
        let mut dst = vec![0u8; 4];
        draw_affine(&src, rect, &mut dst, 1, 1, &[0.5, 0.0, 0.0, 0.5, 0.0, 0.0], false);
        assert_eq!(dst[0], 100);
    }
}

#[cfg(test)]
mod resample_tests {
    use super::resample;

    #[test]
    fn a_shrink_averages_and_a_grow_repeats() {
        // 2x2 → 1x1: the average.
        let src = [0, 0, 0, 255, 100, 100, 100, 255, 200, 200, 200, 255, 100, 100, 100, 255];
        let mut dst = [0u8; 4];
        resample(&src, 2, 2, &mut dst, 1, 1);
        assert_eq!(dst, [100, 100, 100, 255]);
        // 1x2 → 3x2: each column repeats its pixel.
        let src = [1, 2, 3, 4, 5, 6, 7, 8];
        let mut dst = [0u8; 24];
        resample(&src, 1, 2, &mut dst, 3, 2);
        assert_eq!(&dst[..12], &[1, 2, 3, 4, 1, 2, 3, 4, 1, 2, 3, 4]);
        assert_eq!(&dst[12..], &[5, 6, 7, 8, 5, 6, 7, 8, 5, 6, 7, 8]);
    }
}

#[cfg(test)]
mod tests {
    use super::Stacking::{Horizontal, PrimaryOnly, Vertical};
    use super::{Arrangement, Stacking};
    use crate::ScreenLayout;

    /// The DS's two screens compose side by side, not stacked. Pinned
    /// because the stacked shape is the one that falls out for free —
    /// concatenating equal-width screens *is* a vertical stack — so a
    /// frame builder that stops interleaving rows regresses to it
    /// silently, and only the aspect ratio ever says so.
    #[test]
    fn two_screens_compose_side_by_side() {
        assert_eq!(ScreenLayout::new([screen(), screen()]).composite_size(), (512, 192));
        // One screen is unaffected either way.
        assert_eq!(ScreenLayout::single(240, 160).composite_size(), (240, 160));
    }

    fn screen() -> crate::Screen {
        crate::Screen {
            width: 256,
            height: 192,
        }
    }

    /// A DS composing its whole console: upper screen, then the touch
    /// screen it points at.
    fn both() -> ScreenLayout {
        ScreenLayout::new([screen(), screen()]).with_touch(1)
    }

    fn place(layout: &ScreenLayout, stacking: Stacking, touch_first: bool) -> Option<((f32, f32), crate::Screen)> {
        Arrangement { stacking, touch_first }.touch_screen_placement(layout)
    }

    /// The stylus area follows the touch screen through every
    /// arrangement. Pinned because a wrong origin doesn't look wrong —
    /// the pane draws fine and every press just lands somewhere else.
    #[test]
    fn the_stylus_area_follows_the_touch_screen() {
        let place = |stacking, touch_first| place(&both(), stacking, touch_first);
        // Trailing the upper screen, along whichever axis stacks.
        assert_eq!(place(Horizontal, false).unwrap().0, (256.0, 0.0));
        assert_eq!(place(Vertical, false).unwrap().0, (0.0, 192.0));
        // Leading, when it's the primary screen.
        assert_eq!(place(Horizontal, true).unwrap().0, (0.0, 0.0));
        assert_eq!(place(Vertical, true).unwrap().0, (0.0, 0.0));
        assert_eq!(place(PrimaryOnly, true).unwrap().0, (0.0, 0.0));
        // Primary-only led by the upper screen leaves it off the pane.
        assert!(place(PrimaryOnly, false).is_none());
    }

    /// A session composing without its touch screen — a game whose
    /// netbattle never leaves the upper one — has nothing to point at,
    /// so no arrangement produces a stylus area.
    #[test]
    fn a_composition_without_the_touch_screen_has_no_stylus_area() {
        let upper = ScreenLayout::new([screen()]);
        for stacking in [Horizontal, Vertical, PrimaryOnly] {
            for touch_first in [false, true] {
                assert!(place(&upper, stacking, touch_first).is_none());
            }
        }
    }

    /// The mirror case, which is the whole reason the layout names its
    /// touch screen rather than the pane assuming the second of two:
    /// a composition of the touch screen alone is all stylus.
    #[test]
    fn a_touch_only_composition_is_all_stylus() {
        let touch = ScreenLayout::new([screen()]).with_touch(0);
        for stacking in [Horizontal, Vertical, PrimaryOnly] {
            for touch_first in [false, true] {
                let (origin, size) = place(&touch, stacking, touch_first).unwrap();
                assert_eq!(origin, (0.0, 0.0));
                assert_eq!(size, screen());
            }
        }
    }

    /// The re-pack puts each screen's rows where the placement says the
    /// screen is, and reports the size it promised.
    #[test]
    fn the_repack_moves_whole_screens() {
        let small = crate::Screen { width: 2, height: 2 };
        let layout = ScreenLayout::new([small, small]).with_touch(1);
        // Upper screen all 1s, touch screen all 2s.
        let canonical: Vec<u8> = (0..2).flat_map(|_| [[1u8; 8], [2u8; 8]].concat()).collect();
        for stacking in [Horizontal, Vertical, PrimaryOnly] {
            for touch_first in [false, true] {
                let arrangement = Arrangement { stacking, touch_first };
                let (w, h, pixels) = arrangement.rearrange(&canonical, &layout);
                assert_eq!((w, h), arrangement.size(&layout));
                assert_eq!(pixels.len(), (w * h * 4) as usize);
                if let Some(((x, y), _)) = arrangement.touch_screen_placement(&layout) {
                    let at = (y as usize * w as usize + x as usize) * 4;
                    assert_eq!(pixels[at], 2);
                }
            }
        }
        let vertical = Arrangement {
            stacking: Vertical,
            touch_first: false,
        };
        assert_eq!(
            vertical.rearrange(&canonical, &layout).2,
            [[1u8; 16], [2u8; 16]].concat()
        );
    }
}
