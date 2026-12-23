struct Globals {
    transform: mat4x4<f32>,
    scale: f32,
    // Sango: how far past each of the two cuts below shadows show.
    glow: vec2<f32>,
    // Sango: the rounded rectangle quads are cut to (x, y, width,
    // height in physical pixels; a width of 0 cuts nothing) and its
    // corner radii.
    clip: vec4<f32>,
    clip_radii: vec4<f32>,
    // Sango: a second such cut (a frame inside a cut scroll area).
    clip2: vec4<f32>,
    clip2_radii: vec4<f32>,
}

@group(0) @binding(0) var<uniform> globals: Globals;

fn rounded_box_sdf(p: vec2<f32>, size: vec2<f32>, corners: vec4<f32>) -> f32 {
    var box_half = select(corners.yz, corners.xw, p.x > 0.0);
    var corner = select(box_half.y, box_half.x, p.y > 0.0);
    var q = abs(p) - size + corner;
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2(0.0))) - corner;
}

// Sango: how much of the pixel at `p` lies inside a rounded rectangle
// made larger by `past` all around (1 when its width is 0: no cut).
fn cut_coverage(p: vec2<f32>, rect: vec4<f32>, radii: vec4<f32>, past: f32) -> f32 {
    if (rect.z <= 0.0) {
        return 1.0;
    }
    let size = rect.zw;
    let dist = rounded_box_sdf(
        -(p - rect.xy - size * 0.5) * 2.0,
        size,
        radii * 2.0
    ) / 2.0;
    return clamp(0.5 - dist + past, 0.0, 1.0);
}

// Sango: how much of the pixel at `p` lies inside both rounded
// rectangles the layer cuts its quads to, made larger by `past`.
fn clip_coverage(p: vec2<f32>, past: vec2<f32>) -> f32 {
    return min(
        cut_coverage(p, globals.clip, globals.clip_radii, past.x),
        cut_coverage(p, globals.clip2, globals.clip2_radii, past.y)
    );
}
