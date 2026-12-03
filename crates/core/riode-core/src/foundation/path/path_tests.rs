// Responsibility: Tests for the vector path model — parse, flatten, bounds.

use super::{PathData, Segment, PathError};

const EPS: f32 = 1e-3;

fn close(a: f32, b: f32, what: &str) {
    assert!((a - b).abs() < EPS, "{what}: {a} vs {b}");
}

#[test]
fn a_plain_polyline_parses() {
    let path = PathData::parse("M 10 20 L 30 40 L 50 0 Z").expect("parses");
    assert_eq!(
        path.segments,
        vec![
            Segment::MoveTo(10.0, 20.0),
            Segment::LineTo(30.0, 40.0),
            Segment::LineTo(50.0, 0.0),
            Segment::Close,
        ]
    );
}

#[test]
fn relative_commands_and_separators_parse() {
    let path = PathData::parse("m10,20l-5-5 10,0").expect("parses");
    assert_eq!(
        path.segments,
        vec![
            Segment::MoveTo(10.0, 20.0),
            Segment::LineTo(5.0, 15.0),
            // The implicit repeat of `l` is an absolute repeat rule on
            // the relative command: relative to the previous point.
            Segment::LineTo(15.0, 15.0),
        ]
    );
}

#[test]
fn horizontal_and_vertical_shorthands_parse() {
    let path = PathData::parse("M 0 0 H 10 V 10 h -5 Z").expect("parses");
    assert_eq!(
        path.segments,
        vec![
            Segment::MoveTo(0.0, 0.0),
            Segment::LineTo(10.0, 0.0),
            Segment::LineTo(10.0, 10.0),
            Segment::LineTo(5.0, 10.0),
            Segment::Close,
        ]
    );
}

#[test]
fn a_quadratic_flattens_within_tolerance_of_its_control() {
    let path = PathData::parse("M 0 0 Q 50 100 100 0").expect("parses");
    let subpaths = path.flatten(0.1);
    assert_eq!(subpaths.len(), 1);
    let top = subpaths[0].iter().map(|&(_, y)| y).fold(f32::MIN, f32::max);
    // The curve's true apex is y = 50; the polyline is within tolerance.
    assert!((top - 50.0).abs() <= 0.2, "apex {top} near 50");
}

#[test]
fn bounds_of_a_curve_are_the_sampled_extent() {
    let path = PathData::parse("M 0 0 Q 50 100 100 0").expect("parses");
    let b = path.bounds(0.1).expect("bounds");
    close(b.width, 100.0, "width");
    assert!((b.height - 50.0).abs() <= 0.2, "height {}", b.height);
}

#[test]
fn smooth_forms_mirror_the_previous_control() {
    let path = PathData::parse("M 0 0 C 10 10 20 10 30 0 S 50 -10 60 0").expect("parses");
    match path.segments[2] {
        // S's first control mirrors (20,10) about (30,0) = (40,-10).
        Segment::CubicTo(40.0, -10.0, 50.0, -10.0, 60.0, 0.0) => {}
        other => panic!("smooth cubic wrong: {other:?}"),
    }
}

#[test]
fn an_arc_is_refused_by_name() {
    let err = PathData::parse("M 0 0 A 10 10 0 0 1 10 10").expect_err("refused");
    assert!(err.message.contains("arc"), "{}", err.message);
}

#[test]
fn an_empty_string_is_an_empty_path() {
    let path = PathData::parse("  ").expect("empty parses");
    assert!(path.segments.is_empty());
    assert!(path.bounds(0.1).is_none());
}
