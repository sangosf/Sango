// Places a DS's screens in the pane (see `ds_layout`): one quad per screen,
// each a 2x3 affine transform from the screen's own 256x192 pixels to the
// pane's physical pixels, sampling that screen's half of the filtered
// composite (top screen on the left, touch screen on the right).

struct Quad {
    // The transform's linear part (m0 m1 m2 m3, melonDS's order).
    lin: vec4<f32>,
    // Its translation, then the screen's u range in the composite.
    tr_u: vec4<f32>,
};

struct Uniforms {
    quads: array<Quad, 3>,
    // Pane size in physical pixels, then 1.0 to sample smoothly, then 1.0
    // for the LCD filter's pixel grid.
    target_size: vec4<f32>,
};

@group(0) @binding(0) var composite: texture_2d<f32>;
@group(0) @binding(1) var nearest: sampler;
@group(0) @binding(2) var smooth_sampler: sampler;
@group(0) @binding(3) var<uniform> u: Uniforms;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VsOut {
    // Two triangles over the screen's corners.
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
    );
    let c = corners[vi];
    let q = u.quads[ii];
    let p = c * vec2<f32>(256.0, 192.0);
    let pane = vec2<f32>(
        p.x * q.lin.x + p.y * q.lin.z + q.tr_u.x,
        p.x * q.lin.y + p.y * q.lin.w + q.tr_u.y,
    );
    var out: VsOut;
    out.position = vec4<f32>(
        pane.x / u.target_size.x * 2.0 - 1.0,
        1.0 - pane.y / u.target_size.y * 2.0,
        0.0,
        1.0,
    );
    out.uv = vec2<f32>(mix(q.tr_u.z, q.tr_u.w, c.x), c.y);
    return out;
}

// The LCD filter's shade over `coord`, in DS pixels: a dark line along
// every pixel's edge. The grid is drawn here, not in the filter's own pass
// (`effects/lcd`, still used for one-screen consoles), because that pass
// draws a DS frame at its own size, before it is magnified: every pixel is
// all edge there, and the whole picture only comes out darker.
fn lcd_shade(coord: vec2<f32>) -> f32 {
    // Physical pixels per DS pixel, along each of the DS's axes.
    let size = 1.0 / max(fwidth(coord), vec2<f32>(1e-6));
    // `effects/lcd`'s line, over the physical pixel on each side of the edge.
    let edge = abs(fract(coord - 0.5) - 0.5) * size;
    let both = mix(vec2<f32>(0.6), vec2<f32>(1.0), smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), edge));
    // Under 3x that would leave no pixel lit: one physical pixel, on one
    // side, as dark as each of the two at a whole scale.
    let one = select(vec2<f32>(0.8), vec2<f32>(1.0), fract(coord) * size >= vec2<f32>(1.0));
    // Under 2x there is no room for a grid.
    var shade = select(one, both, size > vec2<f32>(2.99));
    shade = select(vec2<f32>(1.0), shade, size > vec2<f32>(1.99));
    return min(shade.x, shade.y);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let n = textureSample(composite, nearest, in.uv);
    let s = textureSample(composite, smooth_sampler, in.uv);
    let grid = lcd_shade(in.uv * vec2<f32>(512.0, 192.0));
    let rgb = select(n.rgb, s.rgb, u.target_size.z > 0.5);
    return vec4<f32>(rgb * select(1.0, grid, u.target_size.w > 0.5), 1.0);
}

// A frame drawn at a higher resolution (an OpenGL renderer's), with a pixel
// art filter: `composite` is that frame, `filtered` the filter's picture of
// it reduced to the DS's own size, `native` the reduced frame itself (see
// `ds_reduce.wgsl`), its alpha 1 where the DS pixel is one flat color.
@group(0) @binding(4) var filtered: texture_2d<f32>;
@group(0) @binding(5) var native: texture_2d<f32>;

@fragment
fn fs_mixed(in: VsOut) -> @location(0) vec4<f32> {
    let n = textureSample(composite, nearest, in.uv).rgb;
    let s = textureSample(composite, smooth_sampler, in.uv).rgb;
    let fn_ = textureSample(filtered, nearest, in.uv).rgb;
    let fs_ = textureSample(filtered, smooth_sampler, in.uv).rgb;
    // The filter's picture where this DS pixel and those around it are all
    // plain pixels (the 2D: menus, text, sprites). Anywhere else there is
    // 3D detail the reduced frame lost, and the frame is shown as it is.
    let p = vec2<i32>(floor(in.uv * vec2<f32>(512.0, 192.0)));
    // Each screen by itself: the other one's edge isn't around this one's.
    let left = select(0, 256, in.uv.x >= 0.5);
    var plain = true;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let at = clamp(p + vec2<i32>(x, y), vec2<i32>(left, 0), vec2<i32>(left + 255, 191));
            plain = plain && textureLoad(native, at, 0).a > 0.5;
        }
    }
    let smooth_ = u.target_size.z > 0.5;
    return vec4<f32>(select(select(n, s, smooth_), select(fn_, fs_, smooth_), plain), 1.0);
}
