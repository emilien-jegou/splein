// Responsibility: The capture chain's constants, derived from the kernel that builds the chain.
//
// A level of the capture pyramid is read with *one* bilinear tap (`blur_lod` picks the level, a
// pass takes one sample), and that is only the same thing as a Gaussian when the level is
// band-limited to its own grid. These numbers are what decide that, so they are derived here
// once instead of being stated in the shader, in the prelude and in the engine.

/// Source texels between adjacent taps of the downsample kernel
/// (`primitives/downsample/downsample.wgsl`), which the kernel substitutes into its own module.
/// Odd, so every tap lands on the boundary between two source texels and the sampler's bilinear
/// reconstruction supplies the 2x2 average.
///
/// It is at least 3 for a reason: at one texel a doubling added sigma 0.56 of the destination
/// texel and a level held 0.8 of it, so a single tap reconstructed the backdrop piecewise
/// linearly and `frost 20` in `examples/liquid_glass` drew an 8-16 px grid instead of a frost.
pub const TAP_SPACING: f32 = 3.0;

/// Sigma one doubling adds, in level-0 texels — the **chain's** share, not the sharp end of what a
/// reader sees.
///
/// The kernel is a 5-tap `[1,4,6,4,1]/16` Gaussian -- unit variance in tap units -- whose taps
/// sit `TAP_SPACING` texels apart and land between two source texels, so each tap is itself a
/// 2-tap average of variance `1/4`. One doubling therefore adds `sqrt(s^2 + 1/4)` source texels,
/// and the geometric sum over the levels below amplifies that by `2/sqrt(3)` in the limit.
///
/// Checked against the chain, not against the algebra: `capture_probe` reads a step edge through
/// the composed path. Two readings, both on a real device, and the difference between them is why
/// this constant is *not* where the reader's tap belongs:
///
/// - with the level chosen from this constant alone (`1 + log2(sigma / CAPTURE_SIGMA)`), the probe
///   delivered 3.94 / 8.33 / 16.46 / 33.83 device px for 4 / 8 / 16 / 32 asked — 5.7 % wide at 32,
///   outside the tolerance, and the error grew with the radius;
/// - the tent of the reader's own bilinear tap is one texel *of the level read*, so its variance
///   grows with the level and is largest exactly where the chain is coarsest. `blur_lod` now sums
///   that variance with the chain's before picking a level, and the same probe delivers 3.82 / 8.04
///   / 16.17 / 32.88 — every radius inside 5 %.
///
/// So the correction belongs in the level mapping, not here: adding a constant term to this number
/// would blunt every small radius to fix the widest one.
pub const CAPTURE_SIGMA: f32 = 1.154_700_5 * sqrt(TAP_SPACING * TAP_SPACING + 0.25);

const _: () = assert!(
    TAP_SPACING >= 3.0,
    "a level under sigma 1.5 texels is not band-limited"
);
const _: () = assert!(
    TAP_SPACING % 2.0 == 1.0,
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

/// The bind group a surface or overlay group's capture lives in.
///
/// The material path always binds group 0 (geo) and then the uniform buffer when the group
/// declares uniforms, so the capture takes the group after them. One rule, shared with the
/// pipeline that builds the layout, because a mismatch is a pipeline-layout error at first
/// draw rather than anything the type system sees.
#[must_use]
pub fn capture_group(uniform_size: usize) -> u32 {
    if uniform_size > 0 {
        2
    } else {
        1
    }
}

/// The bind group a group's accumulated colour lives in, when it reads one.
///
/// It follows the capture: a group that begins from the previous group's output samples it in
/// the group after whatever the capture took. `needs_capture` is the same flag that decided
/// [`capture_group`], so the two cannot disagree about the layout.
#[must_use]
pub fn accumulated_group(uniform_size: usize, needs_capture: bool) -> u32 {
    capture_group(uniform_size) + u32::from(needs_capture)
}
