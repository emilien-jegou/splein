// Responsibility: The motion/morph contract: what a track samples, what a morph pairs.

use super::PathStroke;
use super::{morph, sample, same_shape, PathData};

#[test]
fn a_track_samples_its_endpoints_and_its_midpoint() {
    let line = PathData::parse("M 0 0 L 10 0").expect("line");
    let a = sample(&line, 0.1, 0.0);
    assert_eq!((a.x, a.y), (0.0, 0.0));
    assert_eq!(a.tangent, (1.0, 0.0));
    let b = sample(&line, 0.1, 1.0);
    assert_eq!((b.x, b.y), (10.0, 0.0));
    let m = sample(&line, 0.1, 0.5);
    assert_eq!((m.x, m.y), (5.0, 0.0));
}

#[test]
fn a_track_walks_by_arc_length_not_by_parameter() {
    // A path whose second half is twice as long: the half-length fraction
    // lands a third of the way, not halfway.
    let path = PathData::parse("M 0 0 L 10 0 L 40 0").expect("two spans");
    let half = sample(&path, 0.1, 0.5);
    assert_eq!((half.x, half.y), (20.0, 0.0));
}

#[test]
fn a_tight_curve_samples_inside_the_flattened_hull() {
    let arc = PathData::parse("M 0 0 C 10 0 10 10 0 10").expect("arc");
    let mid = sample(&arc, 0.1, 0.5);
    assert!(
        mid.x > 0.0,
        "the cubic bulges right of its chord; the sample follows the curve"
    );
    // The tangent at the halfway point points downward-ish (travel is +y).
    assert!(mid.tangent.1 > 0.5, "travel at the bulge is downward");
}

#[test]
fn an_empty_path_samples_to_the_origin_without_panicking() {
    let s = sample(&PathData::default(), 0.1, 0.5);
    assert_eq!((s.x, s.y), (0.0, 0.0));
}

#[test]
fn t_clamps_to_the_track() {
    let line = PathData::parse("M 0 0 L 10 0").expect("line");
    assert_eq!(sample(&line, 0.1, -1.0).x, 0.0);
    assert_eq!(sample(&line, 0.1, 2.0).x, 10.0);
}

#[test]
fn a_morph_pair_interpolates_segment_by_segment() {
    let from = PathData::parse("M 0 0 L 10 0").expect("from");
    let to = PathData::parse("M 10 10 L 30 10").expect("to");
    let mid = morph(&from, &to, 0.5);
    assert_eq!(
        mid.segments,
        PathData::parse("M 5 5 L 20 5").expect("mid").segments
    );
    assert_eq!(morph(&from, &to, 0.0), from);
    assert_eq!(morph(&from, &to, 1.0), to);
}

#[test]
fn a_cubic_morphs_as_a_curve() {
    let from = PathData::parse("M 0 0 C 10 0 20 10 30 10").expect("from");
    let to = PathData::parse("M 0 0 C 30 30 40 40 50 50").expect("to");
    let mid = morph(&from, &to, 0.5);
    // Control points lerp: the first control is halfway between (10,0) and (30,30).
    assert_eq!(
        mid.segments,
        PathData::parse("M 0 0 C 20 15 30 25 40 30").expect("mid").segments
    );
}

#[test]
fn a_shape_mismatch_holds_an_endpoint() {
    let from = PathData::parse("M 0 0 L 10 0").expect("one line");
    let to = PathData::parse("M 0 0 L 10 0 L 10 10").expect("two lines");
    assert_eq!(morph(&from, &to, 0.25), from);
    assert_eq!(morph(&from, &to, 0.75), to);
    assert!(!same_shape(&from, &to));
    assert!(same_shape(&from, &from));
}

#[test]
fn a_dash_pattern_cuts_the_ribbon_by_length() {
    use super::{stroke_triangles_dashed, Ribbon};
    // A 40-unit line, dashed on 4 / off 4: five on-spans, ten triangles.
    let line = PathData::parse("M 0 0 L 40 0").expect("line");
    let tris = stroke_triangles_dashed(&line, Ribbon::new(0.1, 2.0), &[4.0, 4.0]);
    assert_eq!(tris.len(), 10 * 3, "five dashes, two triangles each");
    // The first dash spans x in [0, 4]: a vertex at 0 and one at 4, none inside (0, 4).
    let xs: Vec<f32> = tris.iter().map(|v| v[0]).collect();
    assert!(xs.iter().any(|x| (*x - 0.0).abs() < 1e-4));
    assert!(xs.iter().any(|x| (*x - 4.0).abs() < 1e-4));
    // No triangle covers the off-span's interior (x in (4, 8)): every triangle
    // that reaches into it has an edge exactly on 8.
    for tri in tris.chunks(3) {
        let mut span = [f32::INFINITY, f32::NEG_INFINITY];
        for v in tri {
            span[0] = span[0].min(v[0]);
            span[1] = span[1].max(v[0]);
        }
        assert!(
            span[1] <= 4.0 + 1e-4 || span[0] >= 8.0 - 1e-4,
            "a triangle straddles the gap: {span:?}"
        );
    }
}

#[test]
fn an_odd_pattern_continues_from_its_start() {
    use super::{stroke_triangles_dashed, Ribbon};
    // on 4, off 2, on 4 — the SVG rule: an odd pattern wraps.
    let line = PathData::parse("M 0 0 L 30 0").expect("line");
    let tris = stroke_triangles_dashed(&line, Ribbon::new(0.1, 1.0), &[4.0, 2.0, 4.0]);
    // Period 10: on [0,4], off [4,6], on [6,10] — so [0,30) is all painted
    // except two 2-unit gaps at [4,6) and [14,16) and [24,26): 30 - 6 = 24
    // units of paint over period boundaries.
    assert!(!tris.is_empty());
    for tri in tris.chunks(3) {
        let mut span = [f32::INFINITY, f32::NEG_INFINITY];
        for v in tri {
            span[0] = span[0].min(v[0]);
            span[1] = span[1].max(v[0]);
        }
        // No triangle may sit strictly inside a gap.
        for gap in [[4.0, 6.0], [14.0, 16.0], [24.0, 26.0]] {
            assert!(
                span[1] <= gap[0] + 1e-4 || span[0] >= gap[1] - 1e-4,
                "a triangle sits inside the gap {gap:?}: {span:?}"
            );
        }
    }
}

#[test]
fn a_dash_phase_boundary_mid_segment_is_honoured() {
    use super::{stroke_triangles_dashed, Ribbon};
    // on 3 / off 3, period 6, over one 10-unit polyline segment: the dashes
    // paint [0,3) and [6,9) — both boundaries are mid-segment, which is what
    // the phase walk must honour inside a single segment's quad.
    let line = PathData::parse("M 0 0 L 10 0").expect("line");
    let tris = stroke_triangles_dashed(&line, Ribbon::new(0.1, 1.0), &[3.0, 3.0]);
    let xs: Vec<f32> = tris.iter().map(|v| v[0]).collect();
    for boundary in [0.0, 3.0, 6.0, 9.0] {
        assert!(
            xs.iter().any(|x| (x - boundary).abs() < 1e-4),
            "no dash boundary at {boundary}: vertices are {xs:?}"
        );
    }
    for tri in tris.chunks(3) {
        let mut span = [f32::INFINITY, f32::NEG_INFINITY];
        for v in tri {
            span[0] = span[0].min(v[0]);
            span[1] = span[1].max(v[0]);
        }
        assert!(
            span[1] <= 3.0 + 1e-4 || span[0] >= 6.0 - 1e-4,
            "a triangle sits inside the gap [3,6): {span:?}"
        );
    }
}

#[test]
fn a_path_stroke_reports_its_pattern() {
    let stroke = super::super::super::foundation::path::PathStroke::new(2.0, crate::foundation::color::Color::BLACK)
        .dashed(&[4.0, 2.0, 8.0, 1.0, 99.0]);
    // Four spans are the inline cap: the fifth is authoring noise.
    assert_eq!(stroke.pattern(), &[4.0, 2.0, 8.0, 1.0]);
    assert!(PathStroke::new(1.0, crate::foundation::color::Color::BLACK).pattern().is_empty());
}
