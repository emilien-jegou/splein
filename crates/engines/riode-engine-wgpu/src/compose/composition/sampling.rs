// Responsibility: The capture sampler a pass sees: the level mapping and what a footprint reads.

/// The chain's constants and the level mapping, emitted from the host's single derivation.
///
/// Safe in every phase: it reads no binding. `CAPTURE_SIGMA` comes from
/// `riode_primitives::CAPTURE_SIGMA`, which is itself derived from the tap spacing the engine
/// injects into the downsample shader -- there is no second copy of the number to keep in step.
pub(crate) fn lod_block() -> String {
    format!(
        r#"
/// Sigma, in level-0 texels, one doubling of the capture chain realises: level `k` represents
/// `CAPTURE_SIGMA * 2^(k-1)`. Derived from the downsample kernel's tap spacing plus the
/// reader's reconstruction; see `riode_primitives::capture`.
const CAPTURE_SIGMA: f32 = {sigma};

/// The capture level that blurs by `sigma_px` (device px), for `textureSampleLevel`.
///
/// Level 0 is the *sharp* capture, so a pass states the blur it wants and gets it. Each level
/// is band-limited to its own grid, which is what makes one tap of it a Gaussian rather than a
/// piecewise-linear reconstruction that shows the level's texels.
///
/// A pass states its radius in *device* px, and the chain doubles in *capture texels*, so the
/// radius crosses over here through `geo.capture_ratio`. Without it a capture under a parent
/// that declared a resolution would land one level per doubling of that ratio away from the
/// level the pass asked for -- a `0.5x` parent doubles every level index for free, and a 20 px
/// frost would come out as a 40 px one.
fn blur_lod(sigma_px: f32) -> f32 {{
    let sigma_texels = max(sigma_px, 0.001) * max(geo.capture_ratio, 1e-6);
    // The level is chosen so the *seen* blur equals the asked one, not so the chain's own sigma
    // does. Two variances add: the chain realises `CAPTURE_SIGMA * 2^(k-1)` at level `k`, and the
    // reader's bilinear tap is a tent one texel wide -- `2^k` level-0 texels -- so it contributes
    // `2^(2k) / 6` of variance. Solving for `u = 2^k`:
    //
    //     sigma^2 = C^2 u^2 / 4 + u^2 / 6   =>   u = sigma / sqrt(C^2 / 4 + 1/6)
    //
    // Ignoring the second term is what over-blurred the widest radius by 5.7 %: the tent grows
    // with the level, so it is largest exactly where the chain is coarsest.
    let variance = CAPTURE_SIGMA * CAPTURE_SIGMA * 0.25 + (1.0 / 6.0);
    return max(0.0, log2(sigma_texels / sqrt(variance)));
}}

/// The level an *anisotropic* footprint reads at: the minor extent decides.
///
/// This was `blur_lod_jacobian`, which took `max(length(jac_x), length(jac_y))` and then
/// multiplied by `max(capture_size().x, .y)`. Both are wrong in the same direction. Collapsing
/// the two axes with a `max` treats a footprint that is thin in one direction and long in the
/// other as if it were round at its long radius, which blurs what the surface can still
/// resolve -- the whole point of an anisotropic sample -- and the second `max` mixes uv space
/// with device space: a footprint of one uv microunit was read as a full *width* of the
/// capture, so the radius came out the aspect ratio too large.
///
/// The derivative pair also cannot be trusted to exist. These passes branch (coverage, the
/// interior's early return) and `dpdx` of a value computed across a branch is undefined; at a
/// silhouette it is exactly where it is least defined. The Jacobian of this sampling map is
/// analytic -- the displacement is built from the field's own normal and tangent -- so the
/// ports hand their two singular extents in, and this only maps the minor one to a level.
fn blur_lod_minor(minor_px: f32) -> f32 {{
    return blur_lod(minor_px);
}}

/// The level for a sampler that has **no taps of its own**: the larger extent decides.
///
/// `jac_x`/`jac_y` are the derivatives of the capture uv with respect to screen x/y. The old
/// body was `max(length(jac_x), length(jac_y)) * max(capture_size().x, .y)`, and the second
/// `max` is the defect: it converts both axes with the capture's *larger* side, so on a wide
/// capture the vertical footprint was read as the horizontal one -- the aspect ratio too
/// large, which is blur the surface could still have resolved.
///
/// The axis collapse stays, and it is not a mistake: collapsing states the level a sampler can
/// read without taps. The larger extent is what the level has to satisfy, or the footprint
/// aliases along it. A pass that *does* spread taps over its major axis reads at
/// `blur_lod_minor` instead, which is what `backdrop_footprint` does.
fn blur_lod_jacobian(jac_x: vec2<f32>, jac_y: vec2<f32>) -> f32 {{
    let size = capture_size();
    let extent = max(length(jac_x * size), length(jac_y * size));
    return blur_lod(extent);
}}
"#,
        sigma = super::CAPTURE_SIGMA
    )
}

/// The one way a pass asks for a blurred backdrop.
///
/// Emitted only where the group declares a capture, because it reads `backdrop_tex`. A pass
/// states a radius and a coordinate; it never names a level, and nothing in a port has to know
/// that a pyramid exists, that levels are band-limited, or how a radius under the first level is
/// resolved. Changing the chain's representation is a change here and nowhere else.
pub(crate) fn blur_block() -> String {
    r#"
/// One backdrop read at `uv`, at `lod`, under the paint's declared boundary policy.
///
/// Every capture read in a composed module goes through this, which is what makes the policy a
/// declaration rather than a suggestion: there is no second path to forget. `boundary_uv` decides
/// where an outside read lands and `boundary_covers` decides whether it contributes at all.
fn sample_backdrop(uv_in: vec2<f32>, lod: f32) -> vec4<f32> {
    return textureSampleLevel(
        backdrop_tex, pass_sampler, boundary_uv(uv_in), lod,
    ) * boundary_covers(uv_in);
}

/// What is behind, blurred by `sigma_px` device px, premultiplied.
///
/// Below the chain's first level (`CAPTURE_SIGMA` device px) a level cannot state the radius,
/// and blending level 1 with the sharp level 0 is a mix of a sharp image and a blurred one --
/// a ghost, not a smaller blur. Those radii are four taps on the corners of a square whose
/// half-diagonal is the sigma, over the sharp level: the mean is the centre and the variance is
/// `sigma^2` per axis, which is the same Gaussian at a radius the chain cannot represent.
fn backdrop_blurred(uv_in: vec2<f32>, sigma_px: f32) -> vec4<f32> {
    if (sigma_px < 0.5) {
        return sample_backdrop(uv_in, 0.0);
    }
    let lod = blur_lod(sigma_px);
    if (lod >= 1.0) {
        return sample_backdrop(uv_in, lod);
    }
    let offset = sigma_px / capture_size();
    var sum = sample_backdrop(uv_in + offset, 0.0);
    sum += sample_backdrop(uv_in + vec2<f32>(-offset.x, offset.y), 0.0);
    sum += sample_backdrop(uv_in + vec2<f32>(offset.x, -offset.y), 0.0);
    sum += sample_backdrop(uv_in - offset, 0.0);
    return sum * 0.25;
}

/// How many taps an elliptical footprint takes along its major axis.
const EWA_TAPS: i32 = 4;

/// Under what ratio a footprint is round enough to sample once.
///
/// A frosted card is isotropic: the frost's radius dominates both extents, so the ratio sits at
/// one, the plain path is the common one, and an anisotropic sample costs nothing until a warp
/// actually stretches the footprint by more than a quarter.
const EWA_RATIO: f32 = 1.25;

/// What is behind, under an elliptical footprint: `minor_px` across, `major_px` along `axis`.
///
/// The state of the art is an elliptical weighted average, and the chain cannot do one: a level
/// of a Gaussian pyramid is an isotropic tap. What this does instead is the truncation the
/// roadmap names as an approximation — the level comes from the *minor* extent, because that is
/// the axis the footprint cannot resolve and therefore the one that has to be band-limited, and
/// the major extent is covered by `EWA_TAPS` taps along its own axis at that level, each
/// weighted by its own Gaussian distance. It is exact for a round footprint, and for a long one
/// it is a four-tap quadrature of the ellipse rather than its integral.
///
/// A round footprint takes the plain path: no taps, no cost.
fn backdrop_footprint(
    uv_in: vec2<f32>, minor_px: f32, major_px: f32, axis_in: vec2<f32>,
) -> vec4<f32> {
    if (major_px < minor_px * EWA_RATIO) {
        return backdrop_blurred(uv_in, minor_px);
    }
    let axis = normalize(axis_in + vec2<f32>(1e-6));
    let reach = max(major_px * 0.5, 1e-4);
    let step = axis * (reach / capture_size());
    var sum = vec4<f32>(0.0);
    var total = 0.0;
    for (var tap = 0; tap < EWA_TAPS; tap = tap + 1) {
        // From -1 to +1, so the outermost taps sit on the ellipse's own edge.
        let t = (f32(tap) / f32(EWA_TAPS - 1)) * 2.0 - 1.0;
        let weight = exp(-0.5 * t * t);
        // The policy is applied per tap, not once for the footprint: an elliptical footprint near
        // the capture's edge has some taps inside it and some outside, and collapsing the two to
        // one decision is what the clamp was doing wrong.
        sum += backdrop_blurred(uv_in + step * t, minor_px) * weight;
        total += weight;
    }
    return sum / max(total, 1e-6);
}
"#
    .to_owned()
}
