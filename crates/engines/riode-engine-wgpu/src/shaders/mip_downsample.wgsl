// Responsibility: One Gaussian-tap downsample per draw, which is how a capture's level chain is
// built from the sharp level 0.
//
// INVARIANT -- TAP_SPACING is >= 3 and odd, and `CAPTURE_SIGMA` is derived from it. Every
// reader of this chain takes *one* bilinear tap of the level `blur_lod` picks, which is only
// the same thing as a Gaussian when each level is band-limited to its own grid, i.e. holds
// sigma of about two of its own texels. At one texel of spacing a doubling added sigma 0.56 of
// the destination texel and a level held 0.8 of it; interpolating that is a piecewise-linear
// reconstruction of a signal sharper than its grid, and its kinks land on every level texel.
// That is not a subtle difference: `frost 20` in `examples/liquid_glass` drew an 8-16 px grid
// instead of a frost. The 5x5 box average these weights replaced failed in exactly the same
// way, so it is the *spacing* that matters, not the weights -- do not widen it back to one.
// The value is not written here: it is injected below from `CAPTURE_TAP_SPACING`, and
// `CAPTURE_SIGMA` is derived from that same constant, so changing it in one place is enough.
//
// The weights are the ones every glass reference uses: a 5-tap separable Gaussian, applied as
// a 5x5 product kernel. A bilinear tap at a destination texel centre averages exactly the 2x2
// block of source texels it covers, so the two diagonal arms of the kernel need no separate
// taps: the sampler performs them.
//
// The taps are spaced `TAP_SPACING` source texels apart, not one, and that spacing is what
// makes a level *readable with a single tap*. A stage states a blur radius and reads the level
// that represents it (`blur_lod`) once, which is only equivalent to a Gaussian if the level is
// band-limited to its own grid. At one texel spacing a doubling adds sigma 1.118 source texels,
// i.e. 0.56 of the *destination* texel, and the geometric sum converges to ~0.65 of it: the
// level then holds a signal sharper than its own grid, interpolating it reconstructs the
// backdrop as a piecewise-linear surface, and the kinks land on every level texel. That is
// visible, and it reads as an 8-16 px grid rather than as frost -- a 5x5 box average had the
// same failure for the same reason. Spacing the taps three texels apart adds sigma 3.35 source
// texels, i.e. 1.68 of the destination texel and ~1.9 after the geometric sum, which is
// band-limited: the level is smooth at its own resolution and one bilinear tap of it is a
// Gaussian. `CAPTURE_SIGMA` carries the resulting per-doubling sigma in level-0 texels, which
// is what `blur_lod` divides a requested radius by.

/// Source texels between adjacent kernel taps, injected from
/// `riode_primitives::CAPTURE_TAP_SPACING` at pipeline creation: the value the host derives
/// `CAPTURE_SIGMA` from is the value this kernel actually runs with, so the two cannot drift.
/// Odd, so every tap lands on the boundary between two source texels and the sampler's bilinear
/// reconstruction supplies the 2x2 average the diagonal arms of the kernel need.
const TAP_SPACING: f32 = __TAP_SPACING__;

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
                uv + vec2<f32>(f32(x), f32(y)) * texel * TAP_SPACING,
                0.0,
            ) * w;
            weight += w;
        }
    }
    return accum / weight;
}
