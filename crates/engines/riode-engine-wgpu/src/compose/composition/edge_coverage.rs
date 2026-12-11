// Responsibility: The one edge decision in the shader library: distance to coverage.

/// The one edge decision in this library: signed distance to anti-aliased coverage.
///
/// Every primitive used to carry its own `clamp(0.5 - dist, 0.0, 1.0)`. That is a one-*device*-
/// pixel ramp, and it is correct exactly while `dist` is measured in device pixels and the ramp
/// width never has to change — which stops being true the moment a node is rendered at another
/// scale, transformed, or sampled through an anisotropic lens (II.7.4). The fix is not a bigger
/// constant: it is to ask the rasterizer how fast the field changes here.
///
/// `sdf_footprint` is the device-space length of that gradient. Dividing by it makes the ramp
/// exactly one device pixel wide whatever the transform does, and it degenerates safely: a field
/// that is constant across the quad has no gradient, so the fragment is uniformly inside or
/// outside and the coverage collapses to a step with no ramp to draw.
///
/// `sdf_coverage` is that ramp: `0.5 - dist/footprint`, clamped. At the silhouette (`dist == 0`)
/// coverage is 0.5, one footprint inside it is 1.0, one footprint outside it is 0. A straight
/// edge crossing a pixel therefore lands with coverage equal to the area it covers — a one-
/// dimensional box filter, which is exact for a straight edge and an approximation at a corner
/// (the corner is rounded by up to a pixel; the exact area is not computed, and pretending
/// otherwise is how a second edge rule gets invented).
///
/// A *thin* feature — a stroke narrower than a pixel — has its two edges inside one footprint, so
/// the ramps overlap and coverage saturates below 1: it fades instead of aliasing, which is the
/// honest answer for something the pixel cannot resolve.
///
/// `sdf_coverage_at` is for a caller that knows the width in device pixels (a penumbra ramp, a
/// kernel's support) rather than wanting the rasterizer's footprint.
pub(crate) const COVERAGE: &str = r#"
fn sdf_footprint(dist: f32) -> f32 {
    // The gradient's *length*, not `fwidth`, which sums the two axes and so overstates a diagonal
    // edge by sqrt(2) — a softer edge on exactly the diagonal the eye notices.
    return max(length(vec2<f32>(dpdx(dist), dpdy(dist))), 1e-5);
}

fn sdf_coverage(dist: f32) -> f32 {
    return clamp(0.5 - dist / sdf_footprint(dist), 0.0, 1.0);
}

fn sdf_coverage_at(dist: f32, device_width: f32) -> f32 {
    return clamp(0.5 - dist / max(device_width, 1e-5), 0.0, 1.0);
}
"#;
