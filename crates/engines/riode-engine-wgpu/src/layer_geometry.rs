use riode::foundation::{Geo, LayerPaint, ResolvedRect};

/// Backdrop sample padding in device pixels for the effect's declared reach.
pub(crate) fn effect_backdrop_margin(paint: &LayerPaint, region: &ResolvedRect, scale: f32) -> f32 {
    let Some(effect) = paint.composite.as_ref() else {
        return 0.0;
    };
    let dpr = scale.max(f32::EPSILON);
    let geo = Geo::new(region.width / dpr, region.height / dpr, [0.0; 4], 0.0);
    (effect.backdrop_outsets(&geo) * dpr).ceil()
}

/// Effects composite the whole isolated subtree; ordinary layers need only
/// cover their own paint region.
pub(crate) fn composite_output_bounds(
    paint: &LayerPaint,
    region: &ResolvedRect,
    viewport: &ResolvedRect,
) -> ResolvedRect {
    if paint.composite.is_some() {
        *viewport
    } else {
        *region
    }
}
