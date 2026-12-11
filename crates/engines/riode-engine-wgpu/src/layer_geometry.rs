use riode_core::foundation::{LayerPaint, ResolvedRect};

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
