// Composites a layer offscreen onto its parent target.
//
// The source may be region-sized: `src_origin` is the layer's device-space
// origin, while the ortho origin is the parent's. The framebuffer position is
// parent-local, so the source texel is
// `framebuffer_pos + parent_origin - src_origin` (the blit's textureLoad
// trick, no sampler).
//
// Both targets are sRGB-tagged holding premultiplied LINEAR values (scene
// content alpha-blended over a transparent clear accumulates
// premultiplied). textureLoad on an sRGB format returns decoded linear
// RGB (Vulkan/WebGPU decode on every sampled read, fetch included), so
// the composite runs in linear light; the sRGB parent target re-encodes
// on store. Vertex color is a [1,1,1,1] tint slot kept for
// attribute-consumption parity.

struct Ortho {
    w: f32,
    h: f32,
    ox: f32,
    oy: f32,
};
@group(0) @binding(0)
var<uniform> ortho: Ortho;
@group(1) @binding(0)
var src_tex: texture_2d<f32>;
/// The source's device-space origin, and the device extent it covers.
///
/// A zero extent means the source holds one texel per device pixel: the composite reads it
/// texel-for-texel, exactly as it always has. A non-zero extent means the node declared its own
/// resolution (II.7.4) and covers that extent in fewer texels, so the composite reconstructs it
/// with one bilinear tap over the source's texel centres — the filter II.7.4 owes a scaled node.
struct SrcRect {
    origin: vec2<f32>,
    size: vec2<f32>,
};
@group(1) @binding(1)
var<uniform> src_rect: SrcRect;

struct Vin {
    @location(0) pos: vec2<f32>,
    @location(1) color: vec4<f32>,
};
struct Vout {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(in: Vin) -> Vout {
    var out: Vout;
    let nx = ((in.pos.x - ortho.ox) / ortho.w) * 2.0 - 1.0;
    let ny = 1.0 - ((in.pos.y - ortho.oy) / ortho.h) * 2.0;
    out.pos = vec4<f32>(nx, ny, 0.0, 1.0);
    out.color = in.color;
    return out;
}

/// One bilinear tap of a source that covers more device pixels than it has texels.
///
/// Premultiplied colour is linear in coverage, so interpolating it is the correct reconstruction
/// for a coverage-accumulated target; the tap is taken in the source's own texel grid, so it is
/// stated here rather than left to sampler state (a 1:1 node must keep the exact read).
fn sample_scaled(d: vec2<f32>, size: vec2<i32>) -> vec4<f32> {
    let texels = vec2<f32>(size);
    let t = clamp(d / max(src_rect.size, vec2<f32>(1.0)), vec2<f32>(0.0), vec2<f32>(1.0)) * texels
        - vec2<f32>(0.5);
    let base = floor(t);
    let f = t - base;
    let lo = vec2<i32>(base);
    let hi = lo + vec2<i32>(1);
    let max_ix = size - vec2<i32>(1);
    let c00 = textureLoad(src_tex, clamp(lo, vec2<i32>(0), max_ix), 0);
    let c10 = textureLoad(src_tex, clamp(vec2<i32>(hi.x, lo.y), vec2<i32>(0), max_ix), 0);
    let c01 = textureLoad(src_tex, clamp(vec2<i32>(lo.x, hi.y), vec2<i32>(0), max_ix), 0);
    let c11 = textureLoad(src_tex, clamp(hi, vec2<i32>(0), max_ix), 0);
    return mix(mix(c00, c10, f.x), mix(c01, c11, f.x), f.y);
}

/// The coverage-weighted box for a source that holds **more** texels than the composite emits
/// (II.7.5's `Box` policy at a ratio above one, II.7.4's supersampled node).
///
/// This is not a refinement of the tap above: at a ratio of two the bilinear tap reads one texel
/// per device pixel and skips the other half of the source, which is aliasing rather than
/// supersampling. The correct read is the area average over the source texels the device pixel
/// covers. The engine refuses ratios past four, so at most five texels per axis can be touched,
/// and the loop is fixed-bound to that: a wider box would need a wider loop, and nothing asks for
/// one.
fn sample_box(d: vec2<f32>, size: vec2<i32>) -> vec4<f32> {
    let ratio = vec2<f32>(size) / max(src_rect.size, vec2<f32>(1.0));
    let lo = (d - vec2<f32>(0.5)) * ratio;
    let hi = (d + vec2<f32>(0.5)) * ratio;
    let max_ix = size - vec2<i32>(1);
    let first = vec2<i32>(floor(lo));
    var acc = vec4<f32>(0.0);
    var total = 0.0;
    for (var j = 0; j < 5; j = j + 1) {
        let iy = first.y + j;
        let cy = f32(iy);
        let wy = clamp(min(hi.y, cy + 1.0) - max(lo.y, cy), 0.0, 1.0);
        if (wy <= 0.0) {
            continue;
        }
        for (var i = 0; i < 5; i = i + 1) {
            let ix = first.x + i;
            let cx = f32(ix);
            let wx = clamp(min(hi.x, cx + 1.0) - max(lo.x, cx), 0.0, 1.0);
            if (wx <= 0.0) {
                continue;
            }
            acc = acc + textureLoad(src_tex, clamp(vec2<i32>(ix, iy), vec2<i32>(0), max_ix), 0)
                * (wx * wy);
            total = total + wx * wy;
        }
    }
    if (total <= 0.0) {
        return textureLoad(src_tex, clamp(first, vec2<i32>(0), max_ix), 0);
    }
    return acc / total;
}

@fragment
fn fs_main(in: Vout) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(src_tex, 0));
    let d = in.pos.xy + vec2<f32>(ortho.ox, ortho.oy) - src_rect.origin;
    var px: vec4<f32>;
    if (src_rect.size.x <= 0.0) {
        // One texel per device pixel: the exact read this pipeline has always done.
        px = textureLoad(src_tex, clamp(vec2<i32>(floor(d)), vec2<i32>(0), size - vec2<i32>(1)), 0);
    } else if (f32(size.x) > src_rect.size.x) {
        px = sample_box(d, size);
    } else {
        px = sample_scaled(d, size);
    }
    return vec4<f32>(px.rgb * in.color.rgb, px.a * in.color.a);
}
