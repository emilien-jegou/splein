// Responsibility: The capture chain's constants, derived from the kernel that builds the chain.
//
// A level of the capture pyramid is read with *one* bilinear tap (`blur_lod` picks the level, a
// pass takes one sample), and that is only the same thing as a Gaussian when the level is
// band-limited to its own grid. These numbers are what decide that, so they are derived here
// once instead of being stated in the shader, in the prelude and in the engine.

/// Source texels between adjacent taps of the downsample kernel (`mip_downsample.wgsl`), which
/// the engine injects into that shader. Odd, so every tap lands on the boundary between two
/// source texels and the sampler's bilinear reconstruction supplies the 2x2 average.
///
/// It is at least 3 for a reason: at one texel a doubling added sigma 0.56 of the destination
/// texel and a level held 0.8 of it, so a single tap reconstructed the backdrop piecewise
/// linearly and `frost 20` in `examples/liquid_glass` drew an 8-16 px grid instead of a frost.
pub const TAP_SPACING: f32 = 3.0;

/// Sigma one doubling adds, in level-0 texels, before the reader's reconstruction:
/// `1.118` source texels per tap step, summed geometrically over the levels below, is
/// `1.29 * TAP_SPACING`.
const CONTENT_PER_DOUBLING: f32 = 1.29 * TAP_SPACING;

/// The reader's bilinear reconstruction, in level-0 texels: a tent one texel wide adds
/// `1/sqrt(6)` of the level's texel, which is `0.82` per doubling of level-0 texels.
const TENT_SIGMA: f32 = 0.82;

/// Sigma, in level-0 texels, that one doubling of the chain realises: level `k` represents
/// `CAPTURE_SIGMA * 2^(k-1)`, and `blur_lod` maps a requested radius onto it. The two
/// contributions are independent, so they add in quadrature.
///
/// At the spacing above this is ~3.95, i.e. a level holds sigma two of its *own* texels. That
/// ratio -- `CAPTURE_SIGMA / 2` -- is the invariant [`assert_band_limited`] states.
pub const CAPTURE_SIGMA: f32 = sqrt(
    CONTENT_PER_DOUBLING * CONTENT_PER_DOUBLING + TENT_SIGMA * TENT_SIGMA,
);

const _: () = assert!(TAP_SPACING >= 3.0, "a level under sigma 1.5 texels is not band-limited");
const _: () = assert!(
    (TAP_SPACING as u32) % 2 == 1,
    "an even tap spacing skips every other source texel"
);

/// `sqrt` for the const above: `f32::sqrt` is not usable in a const expression.
const fn sqrt(value: f32) -> f32 {
    if value <= 0.0 {
        return 0.0;
    }
    let mut guess = value;
    let mut step = 0;
    while step < 32 {
        guess = 0.5 * (guess + value / guess);
        step += 1;
    }
    guess
}

/// Sigma a level holds in its own texels, which is what makes one tap of it a Gaussian.
#[must_use]
pub fn level_sigma_in_texels() -> f32 {
    CAPTURE_SIGMA * 0.5
}

/// Fails in a development build when the chain stops being band-limited.
///
/// The symptom is subtle in code and loud on screen: every blur radius still maps to a level,
/// the level still holds the right sigma, and the panel draws the level's grid. There is no
/// other place where the contract can be checked without rendering.
pub fn assert_band_limited() {
    debug_assert!(
        level_sigma_in_texels() >= 1.5,
        "a capture level holds sigma {} of its own texels: a single-tap read will draw the \
         level's grid instead of a blur",
        level_sigma_in_texels()
    );
}
