// Responsibility: How large a glyph bitmap is rasterized for a placement — the magnification the
// coverage has to survive, clamped to a memory bound.

use super::*;

/// The placement's scale, clamped so one huge transform cannot ask the atlas for a
/// billboard-sized raster.
///
/// It is the **largest singular value** of the linear part, which is the magnification of the most
/// magnified direction, and not the area (`sqrt|det|`) it used to be. Area is the wrong question for
/// one bitmap serving both axes: a 4:1 stretch has area 2, so an area-derived scale rasterizes at 2x
/// and stretches the 4x axis from it — the axis the glyph needs most gets half the coverage it asked
/// for. Magnification rasterizes the 4x axis at 4x and oversamples the 1x axis, which costs texels
/// and buys the edge the reader actually sees. Rotation stays at 1, a uniform 2x gives 2, and shear
/// raises it, because shear magnifies an axis too.
///
/// The clamp is a memory bound, not a quality one: above 4x the raster stops growing, so a run
/// scaled to 10x is stretched from a 4x raster rather than rasterized at 10x. It also bounds the
/// oversampling this measure buys on the other axis.
pub(crate) fn raster_scale(device: f32, t: Transform) -> f32 {
    device * magnification(t).clamp(0.25, 4.0)
}

/// The largest singular value of a placement's linear part: how much the most magnified direction is
/// magnified.
///
/// For the 2×2 matrix `[[a, b], [c, d]]` the singular values follow from the Frobenius norm
/// `sum = a² + b² + c² + d²` and the determinant `det`: `σ² = (sum ± sqrt(sum² - 4·det²)) / 2`, and
/// the pair's product is `|det|` — which is exactly why area cannot tell a 4:1 stretch from a 2:2
/// one. `sum² - 4·det²` is the discriminant and is non-negative in exact arithmetic; rounding can
/// push it just below zero for a degenerate matrix, so it is floored rather than trusted.
fn magnification(t: Transform) -> f32 {
    let sum = t.a * t.a + t.b * t.b + t.c * t.c + t.d * t.d;
    let det = t.a * t.d - t.b * t.c;
    let discriminant = (sum * sum - 4.0 * det * det).max(0.0);
    let largest = (sum + discriminant.sqrt()) / 2.0;
    if largest.is_finite() {
        largest.max(0.0).sqrt()
    } else {
        1.0
    }
}
