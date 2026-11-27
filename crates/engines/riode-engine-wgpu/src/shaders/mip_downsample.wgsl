// Responsibility: One Gaussian-tap downsample per draw, which is how a capture's level chain is
// built from the sharp level 0.
//
// The weights are the ones every glass reference uses: a 5-tap separable Gaussian of unit
// variance in source texels, applied as a 5x5 product kernel. Together with the bilinear
// reconstruction the sampler applies when a shader reads a level, one doubling realises
// `CAPTURE_SIGMA` level-0 texels of blur (`capture_probe` measures it per level). A bilinear tap at a destination
// texel centre averages exactly the 2x2 block of source texels it covers, so the two diagonal
// arms of the kernel need no separate taps: the sampler performs them.
//
// This replaces a 2x2 box average, which is *not* a Gaussian: it has a flat frequency
// response and a visible 16px period on smooth backdrops, which reads as pixelation rather
// than as frost.

@group(0) @binding(0)
var src_tex: texture_2d<f32>;
@group(0) @binding(1)
var src_sampler: sampler;

@vertex
fn vs_main(@builtin(vertex_index) ix: u32) -> @builtin(position) vec4<f32> {
    // Fullscreen triangle: (0,0) (2,0) (0,2) in [0,2] clip-extended space.
    let x = f32((ix << 1u) & 2u);
    let y = f32(ix & 2u);
    return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}

/// [1/16, 4/16, 6/16, 4/16, 1/16] as a function of the tap's distance from the centre: a
/// const array cannot be indexed by a loop variable in WGSL.
fn gauss_weight(k: i32) -> f32 {
    switch k {
        case 0: { return 0.375; }
        case 1, -1: { return 0.25; }
        default: { return 0.0625; }
    }
}

@fragment
fn fs_main(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let src = vec2<f32>(textureDimensions(src_tex, 0));
    // wgpu halves each level with a floor and a one-texel minimum; the destination extent is
    // then exactly this, so `pos` normalises to the destination's own texel centres.
    let dst = max(vec2<f32>(1.0), floor(src * 0.5));
    let uv = pos.xy / dst;
    let texel = 1.0 / src;

    var accum = vec4<f32>(0.0);
    var weight = 0.0;
    for (var y = -2; y <= 2; y++) {
        let wy = gauss_weight(y);
        for (var x = -2; x <= 2; x++) {
            let w = gauss_weight(x) * wy;
            accum += textureSampleLevel(
                src_tex,
                src_sampler,
                uv + vec2<f32>(f32(x), f32(y)) * texel,
                0.0,
            ) * w;
            weight += w;
        }
    }
    return accum / weight;
}
