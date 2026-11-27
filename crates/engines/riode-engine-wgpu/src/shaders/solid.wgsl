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
override SRGB_ENCODE: bool = false;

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

@fragment
fn fs_main(in: Vout) -> @location(0) vec4<f32> {
    // A filtered sample of the persistent target. At `render_scale = 1` the uv lands on
    // exact texel centres, so this is the same read `textureLoad` gave; above 1 it is the
    // resolve of the supersampled frame.
    let px = textureSample(src_tex, src_sampler, in.uv);
    // Already premultiplied by every producer into the persistent target.
    var rgb = px.rgb;
    if (SRGB_ENCODE) {
        rgb = linear_to_srgb(rgb);
    }
    return vec4<f32>(rgb, px.a);
}
