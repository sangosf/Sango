//! The 2×3 affine transforms the screens are laid out with: their
//! scales, the steps that build them, and the boxes they cover.

use super::layout::Layout;

pub type M23 = [f32; 6];

/// A screen's scale down the screen (pane pixels per native pixel,
/// which no aspect stretches): the length of its transform's second
/// column.
pub fn down_scale(m: &M23) -> f32 {
    m[2].hypot(m[3])
}

/// A screen's scale across the screen (an aspect can stretch it): the
/// length of its transform's first column.
pub fn across_scale(m: &M23) -> f32 {
    m[0].hypot(m[1])
}

/// The most pane pixels a screen spreads one of its own over, along
/// either side.
pub fn largest_scale(m: &M23) -> f32 {
    across_scale(m).max(down_scale(m))
}

/// Where a screen sits in the room beside it, as a share of that room
/// (0 at its start, 1 at its end); one that fills the room (`free`, the
/// room left beside it, under half a pixel) keeps the middle.
pub fn share_of_room(at: f32, free: f32) -> f32 {
    if free > 0.5 {
        (at / free).clamp(0.0, 1.0)
    } else {
        0.5
    }
}

pub(super) const IDENTITY: M23 = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

pub(super) fn scale(m: &mut M23, s: f32) {
    m.iter_mut().for_each(|v| *v *= s);
}

pub(super) fn scale_xy(m: &mut M23, x: f32, y: f32) {
    m[0] *= x;
    m[1] *= y;
    m[2] *= x;
    m[3] *= y;
    m[4] *= x;
    m[5] *= y;
}

pub(super) fn rotate_fast(m: &mut M23, angle: i32) {
    let t = [m[0], m[1], m[2], m[3]];
    match angle {
        1 => {
            m[0] = t[2];
            m[1] = t[3];
            m[2] = -t[0];
            m[3] = -t[1];
        }
        2 => {
            m[0] = -t[0];
            m[1] = -t[1];
            m[2] = -t[2];
            m[3] = -t[3];
        }
        3 => {
            m[0] = -t[2];
            m[1] = -t[3];
            m[2] = t[0];
            m[3] = t[1];
        }
        _ => {}
    }
}

pub(super) fn translate(m: &mut M23, tx: f32, ty: f32) {
    m[4] += tx;
    m[5] += ty;
}

pub(super) fn multiply(a: &M23, b: &M23) -> M23 {
    [
        a[0] * b[0] + a[2] * b[1],
        a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3],
        a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4],
        a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}

/// `m` applied to a point.
pub fn transform(m: &M23, (x, y): (f32, f32)) -> (f32, f32) {
    (x * m[0] + y * m[2] + m[4], x * m[1] + y * m[3] + m[5])
}

/// The box one screen's transform covers in the pane.
pub fn screen_bounds(m: &M23) -> (f32, f32, f32, f32) {
    let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for c in [(0.0, 0.0), (256.0, 0.0), (0.0, 192.0), (256.0, 192.0)] {
        let (x, y) = transform(m, c);
        b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
    }
    b
}

/// The bounding box of a layout's screens, for sizing a box around it.
pub fn bounds(layout: &Layout) -> (f32, f32, f32, f32) {
    let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (_, m) in &layout.screens {
        for c in [(0.0, 0.0), (256.0, 0.0), (0.0, 192.0), (256.0, 192.0)] {
            let (x, y) = transform(m, c);
            b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
        }
    }
    b
}
