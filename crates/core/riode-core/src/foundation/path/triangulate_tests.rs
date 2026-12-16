// Responsibility: The tessellation contract: what fills, what strokes, what degrades.

use super::{fill_triangles, stroke_triangles, Cap, FillRule, Join, PathData, Ribbon};

fn square() -> PathData {
    PathData::parse("M 0 0 L 10 0 L 10 10 L 0 10 Z").expect("square")
}

fn triangle_count(tris: &[[f32; 2]]) -> usize {
    tris.len() / 3
}

#[test]
fn a_square_is_two_triangles_covering_it() {
    let tris = fill_triangles(&square(), 0.1, FillRule::NonZero);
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
    assert_eq!(triangle_count(&fill_triangles(&cw, 0.1, FillRule::NonZero)), 2);
}

#[test]
fn a_concave_polygon_loses_one_vertex_per_ear() {
    // An L: 6 vertices, so 4 triangles (n - 2).
    let l = PathData::parse("M 0 0 L 10 0 L 10 4 L 4 4 L 4 10 L 0 10 Z").expect("L");
    assert_eq!(triangle_count(&fill_triangles(&l, 0.1, FillRule::NonZero)), 4);
}

#[test]
fn a_degenerate_contour_produces_nothing() {
    assert!(fill_triangles(&PathData::default(), 0.1, FillRule::NonZero).is_empty());
    let line = PathData::parse("M 0 0 L 10 0 L 20 0 Z").expect("collinear");
    assert!(
        fill_triangles(&line, 0.1, FillRule::NonZero).is_empty(),
        "a zero-area contour is dropped, not a zero-extent triangle"
    );
}

#[test]
fn two_subpaths_fill_independently() {
    let two = PathData::parse("M 0 0 L 5 0 L 5 5 Z M 10 10 L 15 10 L 15 15 Z").expect("two");
    assert_eq!(triangle_count(&fill_triangles(&two, 0.1, FillRule::NonZero)), 2);
}

#[test]
fn a_stroke_ribbon_is_two_triangles_per_segment() {
    let tris = stroke_triangles(&square(), Ribbon::new(0.1, 2.0));
    // 4 segments x 2 triangles, plus 3 interior corners x 2 join triangles
    // (the polyline is open — flatten keeps the closure point, so the wrap
    // corner is an endpoint, not a joint).
    assert_eq!(triangle_count(&tris), 14);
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
    assert!(stroke_triangles(&square(), Ribbon::new(0.1, 0.0)).is_empty());
    assert!(stroke_triangles(&square(), Ribbon::new(0.1, -1.0)).is_empty());
}

#[test]
fn a_curved_path_flattens_then_fills() {
    let curve = PathData::parse("M 0 0 C 10 0 10 10 0 10 Z").expect("cubic");
    let tris = fill_triangles(&curve, 0.5, FillRule::NonZero);
    assert!(triangle_count(&tris) >= 2, "a flattened arc clips like a polygon");
    for v in &tris {
        assert!(v[0] <= 10.0, "the hull bounds the tessellation");
    }
}

fn covered(tris: &[[f32; 2]], p: [f32; 2]) -> bool {
    tris.chunks(3).any(|t| {
        let (a, b, c) = (t[0], t[1], t[2]);
        let (d1, d2, d3) = (
            (p[0] - b[0]) * (a[1] - b[1]) - (a[0] - b[0]) * (p[1] - b[1]),
            (p[0] - c[0]) * (b[1] - c[1]) - (b[0] - c[0]) * (p[1] - c[1]),
            (p[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (p[1] - a[1]),
        );
        let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
        let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
        !(has_neg && has_pos)
    })
}

fn painted_area(tris: &[[f32; 2]]) -> f32 {
    tris.chunks(3)
        .map(|t| {
            let (a, b, c) = (t[0], t[1], t[2]);
            ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() * 0.5
        })
        .sum()
}

#[test]
fn a_nested_ring_is_a_hole_under_nonzero_when_it_winds_back() {
    let donut = PathData::parse(
        "M 0 0 L 10 0 L 10 10 L 0 10 Z M 3 7 L 7 7 L 7 3 L 3 3 Z",
    )
    .expect("donut");
    let tris = fill_triangles(&donut, 0.1, FillRule::NonZero);
    assert!(!covered(&tris, [5.0, 5.0]), "the ring's interior is not painted");
    assert!(covered(&tris, [1.0, 1.0]), "the rim is painted");
    assert!((painted_area(&tris) - 84.0).abs() < 1e-3, "area is ring, not disc: {}", painted_area(&tris));
}

#[test]
fn a_nested_ring_is_a_hole_under_evenodd_whichever_way_it_winds() {
    let donut = PathData::parse(
        "M 0 0 L 10 0 L 10 10 L 0 10 Z M 3 3 L 7 3 L 7 7 L 3 7 Z",
    )
    .expect("donut");
    let tris = fill_triangles(&donut, 0.1, FillRule::EvenOdd);
    assert!(!covered(&tris, [5.0, 5.0]), "even-odd: any inner ring is a hole");
    assert!((painted_area(&tris) - 84.0).abs() < 1e-3);
    // The same contours under nonzero fill solid: the windings add.
    let solid = fill_triangles(&donut, 0.1, FillRule::NonZero);
    assert!(covered(&solid, [5.0, 5.0]), "nonzero: same-direction rings add");
}

#[test]
fn an_island_inside_a_hole_fills_again() {
    let rings = PathData::parse(
        "M 0 0 L 10 0 L 10 10 L 0 10 Z M 2 8 L 8 8 L 8 2 L 2 2 Z M 4.5 4.5 L 5.5 4.5 L 5.5 5.5 L 4.5 5.5 Z",
    )
    .expect("island in a hole");
    let tris = fill_triangles(&rings, 0.1, FillRule::NonZero);
    assert!(!covered(&tris, [3.0, 3.0]), "the hole is still a hole");
    assert!(covered(&tris, [5.0, 5.0]), "the island paints");
    assert!((painted_area(&tris) - 65.0).abs() < 1e-3, "100 - 36 + 1");
}

#[test]
fn a_corner_joint_closes_the_outer_wedge() {
    // The old ribbon left an open notch just outside a 90-degree corner.
    let tris = stroke_triangles(&square(), Ribbon::new(0.1, 2.0));
    assert!(covered(&tris, [10.4, 10.4]), "the outer wedge is filled");
    // A right angle mitres to the square's own corner (reach 1.414·half,
    // well under the limit of 4) — and stops exactly there.
    assert!(covered(&tris, [10.95, 10.95]), "the mitre tip is the square corner");
    assert!(!covered(&tris, [11.5, 11.5]), "nothing paints beyond the mitre tip");
}

/// A round join fills the corner with an arc at half the pen, so the mitre's spike is simply not
/// there — and a bevel cuts the corner off entirely.
///
/// The three are different pictures at the same vertex, which is the whole reason the style is a
/// value: `(10.5, 10.5)` is 0.71 from the corner at (10, 10), inside a pen of half-width 1; `(10.9,
/// 10.9)` is 1.27 out, where only a mitre reaches; `(10.68, 10.68)` is 0.96 out, on the arc but past
/// the chord.
#[test]
fn a_round_join_is_an_arc_where_the_mitre_is_a_spike() {
    let ribbon = |join| stroke_triangles(&square(), Ribbon::new(0.1, 2.0).joined(join));
    let (miter, round, bevel) = (ribbon(Join::Miter), ribbon(Join::Round), ribbon(Join::Bevel));

    assert!(covered(&round, [10.5, 10.5]), "the arc covers the corner");
    assert!(
        covered(&round, [10.68, 10.68]),
        "the arc bulges past the chord a bevel would cut straight across"
    );
    assert!(
        !covered(&round, [10.9, 10.9]),
        "a round join stops at half a pen past the vertex"
    );
    assert!(covered(&miter, [10.9, 10.9]), "a mitre reaches the square corner");
    assert!(covered(&bevel, [10.5, 10.5]), "a bevel still fills the wedge");
    assert!(
        !covered(&bevel, [10.68, 10.68]),
        "and stops at the chord, where the arc does not"
    );

    // Same pen, three corners: the mitre is the largest, the bevel the smallest, and the arc sits
    // between them — the circular segment a bevel replaces with a chord.
    assert!(
        painted_area(&miter) > painted_area(&round) && painted_area(&round) > painted_area(&bevel),
        "mitre {} / round {} / bevel {}",
        painted_area(&miter),
        painted_area(&round),
        painted_area(&bevel)
    );
}

#[test]
fn a_clockwise_corner_joins_the_same_way() {
    // The mirror of the square test: right turns must fill their outer
    // wedge too, or a reversed polyline sprouts notches.
    let cw = PathData::parse("M 0 10 L 10 10 L 10 0 L 0 0 Z").expect("cw square");
    let tris = stroke_triangles(&cw, Ribbon::new(0.1, 2.0));
    assert!(covered(&tris, [-0.6, 9.4]), "the outer wedge of a right turn is filled");
    assert!(!covered(&tris, [11.5, 11.5]), "nothing paints beyond the mitre tip");
}

/// One open horizontal run, so the two ends are the only thing a cap can be about.
fn line() -> PathData {
    PathData::parse("M 0 0 L 20 0").expect("line")
}

/// A butt cap stops at the endpoint, a round one reaches half a width past it, and a square one
/// reaches as far with corners.
///
/// This is the whole difference between `stroke="1 #fff"` and `stroke="1 #fff cap(round)"`, and it is
/// a pixel the eye notices on a rounded button's edge.
#[test]
fn a_cap_extends_an_open_run_by_half_a_width() {
    let butt = stroke_triangles(&line(), Ribbon::new(0.1, 4.0));
    assert!(!covered(&butt, [21.0, 0.0]), "a butt cap stops at the end");

    let round = stroke_triangles(&line(), Ribbon::new(0.1, 4.0).capped(Cap::Round));
    assert!(covered(&round, [21.0, 0.0]), "a round cap reaches past it");
    assert!(!covered(&round, [22.5, 0.0]), "and stops half a width on");
    // Both ends, so the left is symmetric.
    assert!(covered(&round, [-1.0, 0.0]));

    let square = stroke_triangles(&line(), Ribbon::new(0.1, 4.0).capped(Cap::Square));
    assert!(covered(&square, [21.0, 1.9]), "a square cap fills its corners");
    assert!(!covered(&square, [21.0, 2.5]), "and is still a width tall");
}

/// A closed contour has no ends, so every cap paints the same outline — which is what keeps a border
/// from growing a bump when the style is set on it.
#[test]
fn a_closed_contour_ignores_the_cap() {
    let butt = stroke_triangles(&square(), Ribbon::new(0.1, 2.0));
    for cap in [Cap::Round, Cap::Square] {
        assert_eq!(
            stroke_triangles(&square(), Ribbon::new(0.1, 2.0).capped(cap)),
            butt,
            "{cap:?} moved a closed contour"
        );
    }
}

/// The phase starts the pattern somewhere other than its beginning.
///
/// `dash(4 2) offset(2)` paints from two units into the first on-span, so the first painted run is
/// shorter by two — the geometry SVG calls `stroke-dashoffset`, and what a marching-ants animation
/// moves.
#[test]
fn an_offset_starts_the_pattern_further_in() {
    use super::stroke_triangles_dashed;

    let run = PathData::parse("M 0 0 L 40 0").expect("a long line");
    let aligned = stroke_triangles_dashed(&run, Ribbon::new(0.1, 1.0), &[4.0, 4.0]);
    let shifted = stroke_triangles_dashed(&run, Ribbon::new(0.1, 1.0).phased(2.0), &[4.0, 4.0]);
    // Two units in is still inside the first on-span, so the first dash is shorter, not gone.
    assert!(covered(&aligned, [0.5, 0.0]), "the aligned pattern starts painted");
    assert!(covered(&shifted, [0.5, 0.0]), "and so does the shifted one");
    // The boundary moved: the aligned pattern stops at 4, the shifted one at 2.
    assert!(covered(&aligned, [3.5, 0.0]));
    assert!(!covered(&shifted, [3.5, 0.0]), "the shifted boundary is at 2");
    // Both are painted two units apart from each other, never overlapping the whole run.
    assert!(!covered(&aligned, [4.5, 0.0]));
}
