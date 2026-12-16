// Responsibility: How a path lands in a box — the one place authored path units become points.

//! A `<vec>` paints its path in **its own units**: the sink tessellates in path coordinates and
//! applies the node's transform, so the element's `w`/`h` size the box the path reports its ink
//! against, not the box it is drawn into. (The vector leaf's own header says "stretch"; the wgpu sink
//! does not do it, and the difference is invisible until a path is asked to be something other than
//! its authored size — which is every shape on this canvas, since a shape is whatever size the user
//! drags it to.)
//!
//! So scaling is the transform's job, and that transform has one wrinkle: the engine applies a node's
//! linear part about the node's **box centre** (`LayoutNode::effective_transform`), not its origin. A
//! matrix that maps `[bounds]` onto `[0, w] × [0, h]` therefore needs the centred case undone, which
//! is the `± centre` term below. Getting this wrong is a path that scales correctly at its authored
//! size and drifts as soon as the box changes, so it lives in one function with tests.

use riode::foundation::path::PathData;
use riode::paint::Transform;

/// The transform that lands `path`'s own bounds inside a `w × h` box, corner to corner.
///
/// Returns the identity for a path with no extent — a degenerate path has no box to fit, and a
/// `NaN` scale would take the whole frame with it.
pub fn fit(path: &PathData, w: f32, h: f32) -> Transform {
    let Some(bounds) = path.bounds(0.5) else {
        return Transform::IDENTITY;
    };
    let (sx, sy) = (safe_ratio(w, bounds.width), safe_ratio(h, bounds.height));
    // Wanted: `p ↦ (p − bounds.origin) · s`. The node applies `p ↦ s·p + tx + centre·(1 − s)`, so
    // `tx` has to carry the negation of the origin *and* the centre term the engine adds back.
    let (cx, cy) = (w * 0.5, h * 0.5);
    Transform {
        a: sx,
        b: 0.0,
        c: 0.0,
        d: sy,
        tx: sx * (cx - bounds.x) - cx,
        ty: sy * (cy - bounds.y) - cy,
    }
}

/// A stroke width, in the path's units, that paints `points` wide after the fit above.
///
/// The sink strokes in path units and the transform scales the ribbon with it, so a width that is
/// meant to be *constant on screen* has to be divided by the horizontal scale. A stroke that is
/// pinned to the artwork instead (a line's own weight) uses the second function.
pub fn stroke_width(sx: f32, points: f32) -> f32 {
    points / sx.max(f32::EPSILON)
}

/// The horizontal scale of [`fit`], for callers that need to undo it.
pub fn fit_scale(path: &PathData, w: f32) -> f32 {
    path.bounds(0.5)
        .map_or(1.0, |bounds| safe_ratio(w, bounds.width))
}

/// A ratio that is `1.0` rather than infinite or `NaN` when the source has no extent.
fn safe_ratio(target: f32, source: f32) -> f32 {
    if source.abs() <= f32::EPSILON || !source.is_finite() {
        1.0
    } else {
        target / source
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The mapping the engine really applies to a node's own box: linear part about its centre.
    fn engine_applies(tx: &Transform, w: f32, h: f32, p: (f32, f32)) -> (f32, f32) {
        let (cx, cy) = (w * 0.5, h * 0.5);
        let tx_eff = tx.tx + cx - tx.a * cx;
        let ty_eff = tx.ty + cy - tx.d * cy;
        (tx.a * p.0 + tx_eff, tx.d * p.1 + ty_eff)
    }

    #[test]
    fn a_path_lands_corner_to_corner_in_its_box() {
        let path = PathData::parse("M 10 20 L 60 20 L 60 70 L 10 70 Z").expect("a square");
        let fitted = fit(&path, 100.0, 50.0);
        // The path's own top-left corners land on the box's top-left, its far corner on the far one.
        assert_eq!(
            engine_applies(&fitted, 100.0, 50.0, (10.0, 20.0)),
            (0.0, 0.0)
        );
        assert_eq!(
            engine_applies(&fitted, 100.0, 50.0, (60.0, 70.0)),
            (100.0, 50.0)
        );
    }

    #[test]
    fn a_diagonal_stretches_to_the_box_and_keeps_its_ends() {
        // The line's own bounds are 100 × 100, so a 200 × 100 box doubles x and leaves y alone: the
        // ends must land on that box's own corners, not on a square.
        let path = PathData::parse("M 0 100 L 100 0").expect("a diagonal");
        let fitted = fit(&path, 200.0, 100.0);
        assert_eq!(
            engine_applies(&fitted, 200.0, 100.0, (0.0, 100.0)),
            (0.0, 100.0)
        );
        assert_eq!(
            engine_applies(&fitted, 200.0, 100.0, (100.0, 0.0)),
            (200.0, 0.0)
        );
    }

    #[test]
    fn a_stroke_expressed_in_points_survives_a_scaled_box() {
        let path = PathData::parse("M 0 0 L 100 100").expect("a diagonal");
        let sx = fit_scale(&path, 400.0);
        assert!((sx - 4.0).abs() < 1e-6);
        assert!((stroke_width(sx, 2.0) * sx - 2.0).abs() < 1e-6);
    }
}
