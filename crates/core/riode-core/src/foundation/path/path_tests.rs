// Responsibility: Tests for the vector path model — parse, flatten, bounds.

use super::{PathData, PathError, PathStroke, Segment};
use crate::foundation::Color;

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

/// A cubic's point at `t`, so an arc can be measured as the curve it became.
fn cubic_at(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), t: f32) -> (f32, f32) {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    (
        a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
        a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
    )
}

#[test]
fn an_arc_becomes_cubics_that_stay_on_the_circle() {
    // Two half turns: `M 0 5` is the left of a circle of radius 5 centred at (5, 5), and the second
    // arc closes it. Every emitted point — control points excluded, endpoints and the curve between
    // them — has to sit on that circle, or a rounded rect authored as arcs comes out lumpy.
    let path = PathData::parse("M 0 5 A 5 5 0 1 1 10 5 A 5 5 0 1 1 0 5").expect("arcs parse");
    let mut here = (0.0, 5.0);
    let mut measured = 0;
    for segment in &path.segments {
        match *segment {
            Segment::CubicTo(x1, y1, x2, y2, x, y) => {
                for step in 0..=8 {
                    let t = step as f32 / 8.0;
                    let (px, py) = cubic_at(here, (x1, y1), (x2, y2), (x, y), t);
                    let radius = ((px - 5.0).powi(2) + (py - 5.0).powi(2)).sqrt();
                    assert!(
                        (radius - 5.0).abs() < 0.02,
                        "a point {t} into the arc is {radius} from the centre, not 5"
                    );
                    measured += 1;
                }
                here = (x, y);
            }
            Segment::MoveTo(x, y) => here = (x, y),
            other => panic!("an arc emitted {other:?}"),
        }
    }
    assert!(measured > 20, "the arc produced almost no curve");
    assert!(
        (here.0 - 0.0).abs() < 1e-3 && (here.1 - 5.0).abs() < 1e-3,
        "the second arc did not close the circle: {here:?}"
    );
}

#[test]
fn the_two_flags_of_an_arc_are_single_digits() {
    // `A5 5 0 015 0` is the spelling a generator emits: the flags run straight into the next number,
    // which a number scanner reads as `15`. Read as flags, this is large=0 sweep=1 to (5, 0).
    let path = PathData::parse("M0 0a5 5 0 015 0").expect("packed flags parse");
    match path.segments.last() {
        Some(Segment::CubicTo(_, _, _, _, x, y)) => assert!(
            (x - 5.0).abs() < 1e-3 && y.abs() < 1e-3,
            "the arc ended at ({x}, {y}), not at (5, 0)"
        ),
        other => panic!("expected a cubic, got {other:?}"),
    }
}

#[test]
fn a_degenerate_radius_is_the_line_the_spec_says_it_is() {
    let path = PathData::parse("M 0 0 A 0 5 0 0 1 10 10").expect("parses");
    assert_eq!(path.segments.last(), Some(&Segment::LineTo(10.0, 10.0)));
}

#[test]
fn an_empty_string_is_an_empty_path() {
    let path = PathData::parse("  ").expect("empty parses");
    assert!(path.segments.is_empty());
    assert!(path.bounds(0.1).is_none());
}

#[test]
fn a_scaled_stroke_scales_every_length_it_holds() {
    // A dashed pen at 2× is twice as wide and twice as far between marks: a pattern is a length
    // along the path, so it cannot stay while the pen grows.
    let stroke = PathStroke::new(1.5, Color::WHITE)
        .dashed(&[4.0, 2.0])
        .dash_offset(1.0)
        .scaled(2.0);
    close(stroke.width, 3.0, "width");
    assert_eq!(stroke.pattern(), &[8.0, 4.0], "dash spans scale with the pen");
    close(stroke.offset, 2.0, "phase");
}

#[test]
fn a_stroke_through_a_collapsed_scale_is_left_alone() {
    // Zero or a NaN is a degenerate transform, and multiplying by it erases the stroke instead of
    // drawing a smaller one. The value is kept so the failure is a wrong width, not a missing mark.
    let stroke = PathStroke::new(2.0, Color::WHITE).scaled(0.0);
    close(stroke.width, 2.0, "a zero scale changed the width");
}
