//! The layout's tests, by topic, and the helpers they share.

use super::*;

mod custom;
mod melonds;
mod panes;
mod pip;

fn params() -> Params {
    Params {
        custom: None,
        layout: LayoutType::Natural,
        rotation: Rotation::Deg0,
        sizing: Sizing::Even,
        gap: 0,
        integer: false,
        swap: false,
        aspect_top: Aspect::Native,
        aspect_bottom: Aspect::Native,
        placement: None,
        hybrid: false,
    }
}

fn rect(layout: &Layout, i: usize) -> (f32, f32, f32, f32) {
    let m = layout.screens[i].1;
    let (x0, y0) = transform(&m, (0.0, 0.0));
    let (x1, y1) = transform(&m, (256.0, 192.0));
    (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1))
}

fn near_rect(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    [(a.0, b.0), (a.1, b.1), (a.2, b.2), (a.3, b.3)].iter().all(|(x, y)| (x - y).abs() < 0.01)
}
