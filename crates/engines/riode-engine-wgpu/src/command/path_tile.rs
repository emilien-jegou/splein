// Responsibility: Exact area coverage of one small tessellated path, as bytes an atlas can hold.

//! The geometry lane paints triangles, and a triangle is a binary decision per sample: a pixel is in
//! or it is out. At the sizes icons live at that is the whole picture — a 1.5 px pen has no interior
//! to speak of — so the frame laid a stroke down as one or two whole pixels, picked by the pen's
//! subphase, and every edge staircased. Measured, before this module: 143.7% of a 1.5 px stroke's area
//! and a worst pixel 0.47 away from the truth (`tests/geometry_coverage.rs`).
//!
//! This module answers the same triangles the way text is answered: **the exact covered area of every
//! pixel**, from [`analytic`]'s rasterizer — the one every glyph on screen already goes through.
//!
//! # Union, not sum
//!
//! A stroke's triangles overlap: the ribbons of two segments meet at a join, a round cap's fan
//! overlaps the quad it caps. Summing their areas would paint those overlaps twice, which is a
//! *heavier* pen and no sampling scheme can undo it. The rasterizer integrates with a **non-zero
//! winding** rule, so the union is what is counted — one orientation for every contour, which this
//! module establishes by reversing any triangle that comes in wound the other way.
//!
//! # Where the tile sits
//!
//! Device pixels, once. The caller hands over triangles already transformed to device space and this
//! module floors their bounds to a whole-pixel origin, shifts the geometry onto it, and returns a
//! bitmap whose grid *is* that origin — so the quad drawn from it maps one texel onto one device
//! pixel, and no resample stands between the coverage and the screen. There are no phase bins: the
//! rasterizer takes the true fractional position, which is what makes the answer exact rather than
//! eight-eighths exact.

use swash::zeno::{Point, Verb};

use crate::glyph::analytic;

/// The largest box a path is baked into a tile for, in device pixels per side.
///
/// Beyond this the frame's triangles are the better trade: the pen is thick enough that the sampling
/// error is a fraction of its width, and a tile would cost memory for a mark nobody draws twice.
pub(crate) const TILE_MAX: f32 = 96.0;

/// The flattening tolerance a tile is tessellated at, in device pixels.
///
/// A tile is baked once and drawn as coverage, so the *geometry's* error is the only error left: at the
/// frame's half-pixel tolerance a 0.75 px cap radius becomes a polygon that overshoots its own circle
/// by ~2% of the stroke's area (`path_tile_tests` measured 102.5%). A sixteenth of a pixel puts the
/// approximation two orders below what the pen is worth, and costs a few more segments in a shape
/// nobody tessellates twice.
pub(crate) const TILE_FLATTEN: f32 = 0.0625;

/// The path-space tolerance for a bake at `scale` device pixels per point.
pub(crate) fn flatten_tolerance(scale: f32) -> f32 {
    TILE_FLATTEN / scale.max(f32::EPSILON)
}

/// One path's coverage, and where on the frame its first texel sits.
pub(crate) struct Tile {
    /// Device pixel of the tile's left edge.
    pub x: i32,
    /// Device pixel of the tile's top edge.
    pub y: i32,
    /// Texels across.
    pub w: u32,
    /// Texels down.
    pub h: u32,
    /// `w * h` bytes of coverage, row-major, no gutter.
    pub data: Vec<u8>,
}

/// The identity of a bake: the geometry that produced it, hashed.
///
/// Deliberately content, not the path's address: two documents that draw the same triangles get one
/// tile, and a path that is rebuilt at another position in memory cannot inherit a stale one. The
/// colour is *not* in the key — a mask is colourless and the tint rides the vertex — but which paint
/// it is, is: a fill's triangles and its stroke's are different geometry and hash differently.
pub(crate) fn key(triangles: &[[f32; 2]]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = rustc_hash::FxHasher::default();
    (triangles.len() as u64).hash(&mut hasher);
    for vertex in triangles {
        vertex[0].to_bits().hash(&mut hasher);
        vertex[1].to_bits().hash(&mut hasher);
    }
    hasher.finish()
}

/// Whether a device-space box is one a tile should be baked for.
pub(crate) fn tileable(box_w: f32, box_h: f32) -> bool {
    box_w > 0.0 && box_h > 0.0 && box_w <= TILE_MAX && box_h <= TILE_MAX
}

/// Coverage of the union of `triangles`, in device pixels.
///
/// `triangles` is a flat list of positions, three per triangle, already in device space — the shape
/// the tessellator produces. Returns `None` for geometry that covers nothing, so a caller never gets
/// an empty cell to upload.
pub(crate) fn tile(triangles: &[[f32; 2]]) -> Option<Tile> {
    let (mut min_x, mut min_y) = (f32::INFINITY, f32::INFINITY);
    for vertex in triangles {
        min_x = min_x.min(vertex[0]);
        min_y = min_y.min(vertex[1]);
    }
    if !min_x.is_finite() || !min_y.is_finite() {
        return None;
    }
    let (origin_x, origin_y) = (min_x.floor(), min_y.floor());
    // Font space is y-up and the rasterizer flips into the bitmap's y-down, so the geometry is fed
    // negated and the flip lands it back where it belongs. Only the *relative* position matters:
    // shifting by the tile origin first is what makes the returned grid the tile's own grid.
    // Every triangle in *one* call: the integrator sums the area of the contours it is handed, which is
    // what a triangulation needs — two adjacent triangles each cover a fraction of the pixels along the
    // edge they share, and those fractions have to add up. (Combining per-triangle bitmaps by `max`
    // instead *loses* exactly that: it measured 88.4% of the same stroke, because a pixel straddling an
    // interior edge gets the largest part rather than the sum.)
    //
    // What sum cannot do is see an overlap: where a cap's fan lands on the quad it caps, or two segments'
    // ribbons meet, the union counts that area once and a sum counts it twice. The tessellator produces
    // exactly those overlaps, and `path_tile_tests` measures the residue at 2.6% of the pen — the
    // geometry's, not the coverage's, and next to the 43.7% the frame laid down before it.
    let mut points: Vec<Point> = Vec::with_capacity(triangles.len());
    let mut verbs: Vec<Verb> = Vec::with_capacity(triangles.len() / 3 * 4);
    for triangle in triangles.chunks_exact(3) {
        let mut contour = [
            Point::new(triangle[0][0] - origin_x, -(triangle[0][1] - origin_y)),
            Point::new(triangle[1][0] - origin_x, -(triangle[1][1] - origin_y)),
            Point::new(triangle[2][0] - origin_x, -(triangle[2][1] - origin_y)),
        ];
        // A contour wound the other way contributes a negative area, which the integrator clamps away,
        // so every triangle is stated with the same orientation.
        if signed_area(&contour) < 0.0 {
            contour.swap(1, 2);
        }
        verbs.push(Verb::MoveTo);
        points.push(contour[0]);
        verbs.push(Verb::LineTo);
        points.push(contour[1]);
        verbs.push(Verb::LineTo);
        points.push(contour[2]);
        verbs.push(Verb::Close);
    }
    if verbs.is_empty() {
        return None;
    }
    // Scale 1.0: the geometry is already in final pixel space, so the flattening tolerance is the
    // rasterizer's own 0.1 px floor and no coordinate is coarsened on the way in.
    let bitmap = analytic::rasterize_layer(&points, &verbs, 0.0, 0.0, 1.0);
    if bitmap.is_empty() {
        return None;
    }
    Some(Tile {
        x: origin_x as i32 + bitmap.left,
        y: origin_y as i32 + bitmap.top,
        w: bitmap.width,
        h: bitmap.height,
        data: bitmap.data,
    })
}

/// Twice the signed area of a triangle: the sign is its winding.
fn signed_area(t: &[Point; 3]) -> f32 {
    (t[1].x - t[0].x) * (t[2].y - t[0].y) - (t[2].x - t[0].x) * (t[1].y - t[0].y)
}
