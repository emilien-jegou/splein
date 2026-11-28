// Fullscreen blit: copies the persistent scene target onto the swapchain.
// Raw copy: shader vec4(r,g,b,a) addresses logical channels and the surface
// format describes memory layout, so no manual R/B swizzle is needed (or
// correct) for BGRA targets. The persistent target is sRGB-tagged holding
// straight-alpha LINEAR values, so textureLoad returns decoded linear RGB
// (Vulkan/WebGPU decode sRGB formats on every sampled read, fetch included)
// and alpha untouched.
//
// Transfer: the persistent target already holds PREMULTIPLIED linear color
// (base quads, glyphs, materials, and composites all write premultiplied).
// The shader only encodes linear -> sRGB on a plain Unorm swapchain. On an
// sRGB swapchain fallback the hardware OETF encodes on store, so SRGB_ENCODE
// stays off and the store nets the same encode.
//
// Dither: the target is linear and wide (FP16), the swapchain is 8-bit, so the last thing this
// pass does is throw away precision. On a large smooth gradient — a frost over a dark backdrop, a
// shadow falloff, a long ramp — that shows up as bands, and no amount of upstream precision helps
// because the loss is here. One ordered LSB of noise in *output-code* space breaks the bands up:
// the eye integrates it away, and the alternative is a visible contour.
override SRGB_ENCODE: bool = false;
/// 1.0 to dither the 8-bit quantization, 0.0 to write the codes straight (`RIODE_DITHER=0`).
override DITHER: f32 = 1.0;

struct Vout {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) ix: u32) -> Vout {
    var p = vec2<f32>(-1.0, 1.0);
    switch ix {
        case 1u { p = vec2<f32>(-1.0, -1.0); }
        case 2u, 4u { p = vec2<f32>(1.0, -1.0); }
        case 5u { p = vec2<f32>(1.0, 1.0); }
        default {}
    }
    var out: Vout;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    // Derived from the corner, not from either texture's size: the source target and the
    // swapchain are only the same size when `RIODE_RENDER_SCALE` is 1.
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}

@group(0) @binding(0)
var src_tex: texture_2d<f32>;
@group(0) @binding(1)
var src_sampler: sampler;

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = vec3<f32>(1.055) * pow(c, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + vec3<f32>(0.055)) / vec3<f32>(1.055), vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

/// Half an 8-bit step of ordered dither, from the 8x8 Bayer matrix, indexed by *framebuffer* pixel.
///
/// Screen-space, deliberately: the pattern must sit still on the display, so it is a function of
/// the pixel being written and not of the content that landed there — otherwise a moving element
/// would drag its own noise with it and the dither would read as texture.
///
/// The matrix is built recursively (`M(2n)` has four `M(n)` copies, weighted and offset by the
/// two-bit rank of the coordinate within them) rather than written out as 64 literals: the
/// construction is the invariant, and it keeps the pattern impossible to get subtly wrong.
fn dither_offset(p: vec2<f32>) -> vec3<f32> {
    let cell = vec2<u32>(floor(p)) & vec2<u32>(7u, 7u);
    var rank = 0u;
    for (var level = 0u; level < 3u; level = level + 1u) {
        let bx = (cell.x >> level) & 1u;
        let by = (cell.y >> level) & 1u;
        let shift = 2u * level;
        rank = rank | (by << shift) | ((bx ^ by) << (shift + 1u));
    }
    // Centred on zero so the mean is untouched: the dither moves the quantization threshold, it
    // does not brighten or darken the frame.
    let threshold = (f32(rank) + 0.5) / 64.0 - 0.5;
    return vec3<f32>(threshold / 255.0 * DITHER);
}

@fragment
fn fs_main(in: Vout) -> @location(0) vec4<f32> {
    // A filtered sample of the persistent target. At `render_scale = 1` the uv lands on
    // exact texel centres, so this is the same read `textureLoad` gave; above 1 it is the
    // resolve of the supersampled frame.
    let px = textureSample(src_tex, src_sampler, in.uv);
    // Already premultiplied by every producer into the persistent target.
    var rgb = px.rgb;
    let dither = dither_offset(in.pos.xy);
    if (SRGB_ENCODE) {
        // No hardware encode after this: dither the codes we are about to store.
        rgb = clamp(linear_to_srgb(rgb) + dither, vec3<f32>(0.0), vec3<f32>(1.0));
    } else {
        // The store applies the OETF, so the dither has to be added where it will land: encode,
        // offset, decode, and let the hardware put it back. Adding it in linear space instead
        // would scale it by the local slope and stop being half an LSB where banding is worst.
        let encoded = clamp(linear_to_srgb(rgb) + dither, vec3<f32>(0.0), vec3<f32>(1.0));
        rgb = srgb_to_linear(encoded);
    }
    return vec4<f32>(rgb, px.a);
}
