//! The composed frame: its size, rectangles and pixel helpers.

/// Native screen size.
pub(super) const W: usize = 256;
pub(super) const H: usize = 192;

#[derive(Clone, Copy)]
pub(super) struct Rect {
    pub(super) x: usize,
    pub(super) y: usize,
    pub(super) w: usize,
    pub(super) h: usize,
}

/// Fill `r` of the top screen, row by row, with that row's colour at
/// native x `sample_x` (so a gradient or a box keeps its colour).
pub(super) fn fill_rows(frame: &mut [u8], scale: usize, r: Rect, sample_x: usize) {
    let stride = 512 * scale * 4;
    for y in r.y * scale..(r.y + r.h) * scale {
        let sample = y * stride + sample_x * scale * 4;
        if sample + 4 > frame.len() {
            break;
        }
        let colour: [u8; 4] = frame[sample..sample + 4].try_into().unwrap();
        for x in r.x * scale..(r.x + r.w) * scale {
            let at = y * stride + x * 4;
            if at + 4 <= frame.len() {
                frame[at..at + 4].copy_from_slice(&colour);
            }
        }
    }
}

/// The composed frame's top-screen pixel at native (x, y), at `scale`'s
/// first sub-pixel.
pub(super) fn pixel(frame: &[u8], scale: usize, (x, y): (usize, usize)) -> Option<[u8; 4]> {
    let at = (y * scale * 512 * scale + x * scale) * 4;
    frame.get(at..at + 4).map(|p| p.try_into().unwrap())
}

/// How far a colour `now` has gone from its ordinary `was` toward white
/// (> 0) or black (< 0), as a fade or flash moves the whole screen; a
/// channel at that end already doesn't tell.
pub(super) fn brightness_shift(now: [u8; 4], was: [u8; 3]) -> f32 {
    let toward_white = (0..3).any(|i| now[i] > was[i]);
    let shifts: Vec<f32> = (0..3)
        .filter_map(|i| {
            let (now, was) = (now[i] as f32, was[i] as f32);
            if toward_white {
                (was < 255.0).then(|| (now - was) / (255.0 - was))
            } else {
                (was > 0.0).then(|| now / was - 1.0)
            }
        })
        .collect();
    if shifts.is_empty() { 0.0 } else { shifts.iter().sum::<f32>() / shifts.len() as f32 }
}

/// `v` moved by `shift` ([`brightness_shift`]).
pub(super) fn tint(v: u8, shift: f32) -> u8 {
    let v = v as f32;
    (if shift >= 0.0 { v + (255.0 - v) * shift } else { v * (1.0 + shift) }).round().clamp(0.0, 255.0) as u8
}
