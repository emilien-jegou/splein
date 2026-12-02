// Text-shadow blur stage shaders.
//
// Three entry points over one Params uniform:
// - `vs_glyph`/`fs_glyph`: draws the run's sharp glyph quads (already in device
//   space, UVs into the glyph atlas) into an R8Unorm coverage target. Max
//   blending unions overlapping glyphs — the silhouette is the union of the
//   coverage, never the sum (letters merge as one shape).
// - `vs_full`/`fs_filter`: fullscreen separable passes. Mode 1 is the spread
//   dilate (exact square structuring element as two max passes, H then V);
//   mode 0 is the Gaussian blur (two weighted passes, H then V). Only the
//   final pass runs with PREMULT per-compile override on: it converts straight
//   coverage to the premultiplied linear RGBA8 the image pipeline composites
//   (rgb = tint * coverage, a = coverage).
struct Params {
    // Coverage pass viewport: target origin (ox, oy) and size (w, h), device px.
    ortho: vec4<f32>,
    // Shadow tint (rgb premultiplies the coverage on the final pass).
    tint: vec4<f32>,
    // Filter direction in texels (one axis set per pass).
    dir: vec2<f32>,
    // The kernel array needs a 16-aligned offset.
    _pad: vec2<u32>,
    // Gaussian kernel, centre at index half_width (row-major vec4s because a
    // uniform array's element stride must be 16).
    weights: array<vec4<f32>, 32>,
    half_width: u32,
    // 0 = Gaussian sum, 1 = spread dilate (max).
    mode: u32,
    // 1 on the final pass: rgb = tint * coverage.
    premult: u32,
};
@group(0) @binding(0)
var<uniform> params: Params;
@group(0) @binding(1)
var src: texture_2d<f32>;
@group(0) @binding(2)
var src_sampler: sampler;

struct Vin {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};

struct Vout {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_glyph(in: Vin) -> Vout {
    var out: Vout;
    let nx = ((in.pos.x - params.ortho.x) / params.ortho.z) * 2.0 - 1.0;
    let ny = 1.0 - ((in.pos.y - params.ortho.y) / params.ortho.w) * 2.0;
    out.pos = vec4<f32>(nx, ny, 0.0, 1.0);
    out.uv = in.uv;
    return out;
}

struct Fout {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> Vout {
    // Fullscreen triangle: (0,0), (2,0), (0,2) in NDC.
    let x = f32((vi << 1u) & 2u);
    let y = f32(vi & 2u);
    var out: Vout;
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

@fragment
fn fs_glyph(in: Vout) -> @location(0) vec4<f32> {
    let cov = textureSample(src, src_sampler, in.uv).r;
    return vec4<f32>(cov, 0.0, 0.0, 1.0);
}

fn tap(uv: vec2<f32>, texel: vec2<f32>, off: i32) -> f32 {
    let s = textureSampleLevel(src, src_sampler, uv + params.dir * f32(off) * texel, 0.0);
    return s.r;
}

@fragment
fn fs_filter(in: Vout) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(src, 0));
    let uv = in.uv;
    if params.mode == 1u {
        // Spread dilate: max over the axis window (square SE via two passes).
        var m = tap(uv, texel, 0);
        for (var i = 1; i <= i32(params.half_width); i++) {
            m = max(m, tap(uv, texel, i));
            m = max(m, tap(uv, texel, -i));
        }
        return vec4<f32>(m, 0.0, 0.0, 1.0);
    }
    var acc = 0.0;
    for (var i = -i32(params.half_width); i <= i32(params.half_width); i++) {
        let k = u32(i + i32(params.half_width));
        let row = params.weights[k / 4u];
        acc = acc + tap(uv, texel, i) * row[k % 4u];
    }
    let v = clamp(acc, 0.0, 1.0);
    if params.premult == 1u {
        return vec4<f32>(params.tint.rgb * v, v);
    }
    return vec4<f32>(v, 0.0, 0.0, 1.0);
}
