struct Globals {
    transform: mat4x4<f32>,
    scale: f32,
    // Sango: the rounded rectangle quads are cut to (x, y, width,
    // height in physical pixels; a width of 0 cuts nothing) and its
    // corner radii.
    clip: vec4<f32>,
    clip_radii: vec4<f32>,
}

@group(0) @binding(0) var<uniform> globals: Globals;

fn rounded_box_sdf(p: vec2<f32>, size: vec2<f32>, corners: vec4<f32>) -> f32 {
    var box_half = select(corners.yz, corners.xw, p.x > 0.0);
    var corner = select(box_half.y, box_half.x, p.y > 0.0);
    var q = abs(p) - size + corner;
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2(0.0))) - corner;
}

// Sango: how much of the pixel at `p` lies inside the rounded rectangle
// the layer cuts its quads to (1 when it cuts nothing).
fn clip_coverage(p: vec2<f32>) -> f32 {
    if (globals.clip.z <= 0.0) {
        return 1.0;
    }
    let size = globals.clip.zw;
    let dist = rounded_box_sdf(
        -(p - globals.clip.xy - size * 0.5) * 2.0,
        size,
        globals.clip_radii * 2.0
    ) / 2.0;
    return clamp(0.5 - dist, 0.0, 1.0);
}
