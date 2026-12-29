// Reduces a frame drawn at a higher resolution to the DS's own size, for the
// pixel art filters: each DS pixel's middle, with alpha 1 where the whole DS
// pixel is one flat color (2D, which is only ever magnified) and 0 where the
// higher resolution drew something finer in it (3D).

@group(0) @binding(0) var frame: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let n = i32(textureDimensions(frame).x) / 512;
    let corner = vec2<i32>(position.xy) * n;
    let middle = textureLoad(frame, corner + n / 2, 0).rgb;
    var plain = 1.0;
    for (var i = 0; i < n * n; i++) {
        let c = textureLoad(frame, corner + vec2<i32>(i % n, i / n), 0).rgb;
        // Half a step of an 8-bit color, at its finest.
        if (any(abs(c - middle) > vec3<f32>(0.0001))) {
            plain = 0.0;
            break;
        }
    }
    return vec4<f32>(middle, plain);
}
