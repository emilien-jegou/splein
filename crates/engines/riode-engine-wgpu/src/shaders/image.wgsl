// Image sampling: premultiplied LINEAR bytes — ImageSource premultiplied
// sRGB is converted once at upload (image.rs: sRGB decode per channel,
// then premultiply), so the plain Unorm texture holds linear premultiplied
// values with no format-decode ambiguity (decode(rgb*a) != decode(rgb)*a
// cannot arise: there is no decode). Composited as-is in linear light via
// PREMULTIPLIED blending onto the linear persistent target. Full-quad UVs
// let the hardware pick the mip level from screen-space derivatives (the
// CPU uploaded a full box-filtered premultiplied-linear mip chain), so
// minified images resolve smoothly instead of shimmering. Vertex color is
// a straight-alpha tint slot: rgb modulates the premultiplied sample,
// alpha multiplies.
struct Ortho {
    w: f32,
    h: f32,
    ox: f32,
    oy: f32,
};
@group(0) @binding(0)
var<uniform> ortho: Ortho;
@group(1) @binding(0)
var image: texture_2d<f32>;
@group(1) @binding(1)
var image_sampler: sampler;

struct Vin {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    /// The corner in the node's own box, centred and untransformed.
    @location(3) local: vec2<f32>,
    /// Resolved corner radii (tl, tr, br, bl), logical px.
    @location(4) cut: vec4<f32>,
    /// Half extents of the box, the superellipse exponent, and whether there is a cut at all.
    @location(5) extent: vec4<f32>,
};
struct Vout {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) local: vec2<f32>,
    @location(3) cut: vec4<f32>,
    @location(4) extent: vec4<f32>,
};

@vertex
fn vs_main(in: Vin) -> Vout {
    var out: Vout;
    let nx = ((in.pos.x - ortho.ox) / ortho.w) * 2.0 - 1.0;
    let ny = 1.0 - ((in.pos.y - ortho.oy) / ortho.h) * 2.0;
    out.pos = vec4<f32>(nx, ny, 0.0, 1.0);
    out.uv = in.uv;
    out.color = in.color;
    out.local = in.local;
    out.cut = in.cut;
    out.extent = in.extent;
    return out;
}

/// Signed distance to the cut silhouette, in the box's own logical px: negative inside.
///
/// The same superellipse the shape passes resolve, evaluated per fragment instead of per pass:
/// `n = 2` is the rounded rect (`length`), `n = 4` the squircle, and a per-corner radius is
/// picked by the sign of the fragment's local position. Replaced content has no paint of its own
/// to shape, so this is what makes a radius mean anything on an image.
fn cut_distance(local: vec2<f32>, radii: vec4<f32>, extent: vec4<f32>) -> f32 {
    var r = radii.x;
    if (local.x > 0.0 && local.y < 0.0) {
        r = radii.y;
    } else if (local.x > 0.0 && local.y > 0.0) {
        r = radii.z;
    } else if (local.x < 0.0 && local.y > 0.0) {
        r = radii.w;
    }
    let half_dim = extent.xy;
    r = min(max(r, 0.0), min(half_dim.x, half_dim.y));
    let q = abs(local) - half_dim + vec2<f32>(r, r);
    let outside = max(q, vec2<f32>(0.0));
    let n = max(extent.z, 2.0);
    let k = pow(pow(outside.x, n) + pow(outside.y, n), 1.0 / n);
    return k + min(max(q.x, q.y), 0.0) - r;
}

@fragment
fn fs_main(in: Vout) -> @location(0) vec4<f32> {
    let s = textureSample(image, image_sampler, in.uv);
    // Tint rgb modulates the premultiplied sample; tint alpha (opacity)
    // scales both color and alpha to keep the result premultiplied.
    var px = vec4<f32>(s.rgb * in.color.rgb, s.a * in.color.a);
    if (in.extent.w > 0.5) {
        let dist = cut_distance(in.local, in.cut, in.extent);
        // One covered pixel of ramp, taken from the screen-space derivative so the edge is
        // filtered the same however the quad is scaled or rotated.
        let edge = max(fwidth(dist), 1e-5);
        let coverage = clamp(0.5 - dist / edge, 0.0, 1.0);
        px = px * coverage;
    }
    return px;
}
