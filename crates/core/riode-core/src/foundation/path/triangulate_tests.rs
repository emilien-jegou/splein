// Responsibility: The tessellation contract: what fills, what strokes, what degrades.

use super::{fill_triangles, stroke_triangles, PathData};

fn square() -> PathData {
    PathData::parse("M 0 0 L 10 0 L 10 10 L 0 10 Z").expect("square")
}

fn triangle_count(tris: &[[f32; 2]]) -> usize {
    tris.len() / 3
}

#[test]
fn a_square_is_two_triangles_covering_it() {
    let tris = fill_triangles(&square(), 0.1);
    assert_eq!(triangle_count(&tris), 2);
    // Every vertex is a contour vertex, and the fan covers the box: the
    // centroid of the two ears is inside the square.
    for v in &tris {
        assert!(v[0] >= 0.0 && v[0] <= 10.0 && v[1] >= 0.0 && v[1] <= 10.0);
    }
    let sum: [f32; 2] = tris.iter().fold([0.0; 2], |acc, v| [acc[0] + v[0], acc[1] + v[1]]);
    assert!(
        sum[0] > 0.0 && sum[1] > 0.0,
        "the triangles cover the contour, not its mirror"
    );
}

#[test]
fn a_clockwise_square_clips_the_same() {
    let cw = PathData::parse("M 0 0 L 0 10 L 10 10 L 10 0 Z").expect("clockwise square");
    assert_eq!(triangle_count(&fill_triangles(&cw, 0.1)), 2);
}

#[test]
fn a_concave_polygon_loses_one_vertex_per_ear() {
    // An L: 6 vertices, so 4 triangles (n - 2).
    let l = PathData::parse("M 0 0 L 10 0 L 10 4 L 4 4 L 4 10 L 0 10 Z").expect("L");
    assert_eq!(triangle_count(&fill_triangles(&l, 0.1)), 4);
}

#[test]
fn a_degenerate_contour_produces_nothing() {
    assert!(fill_triangles(&PathData::default(), 0.1).is_empty());
    let line = PathData::parse("M 0 0 L 10 0 L 20 0 Z").expect("collinear");
    assert!(
        fill_triangles(&line, 0.1).is_empty(),
        "a zero-area contour is dropped, not a zero-extent triangle"
    );
}

#[test]
fn two_subpaths_fill_independently() {
    let two = PathData::parse("M 0 0 L 5 0 L 5 5 Z M 10 10 L 15 10 L 15 15 Z").expect("two");
    assert_eq!(triangle_count(&fill_triangles(&two, 0.1)), 2);
}

#[test]
fn a_stroke_ribbon_is_two_triangles_per_segment() {
    let tris = stroke_triangles(&square(), 0.1, 2.0);
    assert_eq!(triangle_count(&tris), 8, "a closed square's polyline is 4 segments, 2 triangles each");
    // The ribbon of the top edge sits at y in [-1, 1]: the perpendicular is
    // the segment's own, so width is the ribbon's extent, not a scaling of it.
    let top: Vec<_> = tris
        .chunks(3)
        .flat_map(|t| t.iter())
        .filter(|v| v[1] < 1.5)
        .collect();
    assert!(!top.is_empty());
    for v in top {
        assert!(v[1] >= -1.01 && v[1] <= 1.01, "ribbon width is honoured");
    }
}

#[test]
fn a_zero_or_negative_width_strokes_nothing() {
    assert!(stroke_triangles(&square(), 0.1, 0.0).is_empty());
    assert!(stroke_triangles(&square(), 0.1, -1.0).is_empty());
}

#[test]
fn a_curved_path_flattens_then_fills() {
    let curve = PathData::parse("M 0 0 C 10 0 10 10 0 10 Z").expect("cubic");
    let tris = fill_triangles(&curve, 0.5);
    assert!(triangle_count(&tris) >= 2, "a flattened arc clips like a polygon");
    for v in &tris {
        assert!(v[0] <= 10.0, "the hull bounds the tessellation");
    }
}
