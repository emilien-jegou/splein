// Responsibility: The mask grammars' tests — the four shapes and their arities, the optional
// feathers, the three combinators, and the refusals that name the word to write.

use super::{parse, Op, Spec, Term};

fn term(input: &str) -> Term {
    parse(input).expect("a term parses").first
}

fn chain(input: &str) -> Spec {
    parse(input).expect("a chain parses")
}

#[test]
fn each_shape_parses_with_and_without_its_feather() {
    assert_eq!(
        term("box(24)"),
        Term::Box {
            radius: 24.0,
            relative: false,
            feather: None
        }
    );
    assert_eq!(
        term("box(24, 8)"),
        Term::Box {
            radius: 24.0,
            relative: false,
            feather: Some(8.0)
        }
    );
    // A percentage radius follows the box; the feather stays a length.
    assert_eq!(
        term("box(30%, 8)"),
        Term::Box {
            radius: 30.0,
            relative: true,
            feather: Some(8.0)
        }
    );
    assert_eq!(term("ellipse"), Term::Ellipse { feather: None });
    assert_eq!(
        term("ellipse(6)"),
        Term::Ellipse { feather: Some(6.0) }
    );
    assert_eq!(
        term("band(45, 40)"),
        Term::Band {
            angle: 45.0,
            width: 40.0,
            feather: None
        }
    );
    assert_eq!(
        term("band(45, 40, 2)"),
        Term::Band {
            angle: 45.0,
            width: 40.0,
            feather: Some(2.0)
        }
    );
}

#[test]
fn every_combinator_has_a_word_and_the_chain_keeps_its_order() {
    let spec = chain("box(4) minus band(45, 40) and ellipse plus box(2)");
    assert_eq!(
        spec.first,
        Term::Box {
            radius: 4.0,
            relative: false,
            feather: None
        }
    );
    assert_eq!(
        spec.rest
            .iter()
            .map(|(op, _)| *op)
            .collect::<Vec<_>>(),
        vec![Op::Subtract, Op::Intersect, Op::Union]
    );
    // The long spellings are the same three combinators.
    assert_eq!(chain("box(4) subtract ellipse").rest[0].0, Op::Subtract);
    assert_eq!(chain("box(4) intersect ellipse").rest[0].0, Op::Intersect);
    assert_eq!(chain("box(4) union ellipse").rest[0].0, Op::Union);
}

/// The arity is the grammar's, not a renderer's: `band` needs two numbers, `box` at least one.
#[test]
fn a_shape_refuses_an_arity_it_does_not_have() {
    let error = parse("band(45)").expect_err("band needs two numbers");
    assert!(error.message().contains("`band` takes 2 or 3 numbers"), "{error}");
    let error = parse("box()").expect_err("box needs a radius");
    assert!(
        error.message().contains("`box` takes a radius"),
        "{error}"
    );
    // A feather that scaled with the box would be a different edge, so it is refused by name.
    let error = parse("box(4, 8%)").expect_err("a percentage feather");
    assert!(error.message().contains("feather is a length"), "{error}");
    let error = parse("ellipse(1, 2)").expect_err("ellipse takes at most one");
    assert!(error.message().contains("`ellipse` takes 0 or 1"), "{error}");
    let error = parse("box(1, 2, 3)").expect_err("too many");
    assert!(
        error.message().contains("a radius and an optional feather"),
        "{error}"
    );
}

#[test]
fn a_polygon_reads_its_corners_as_percentages() {
    // CSS's own spelling, commas between points and whitespace inside one.
    assert_eq!(
        term("polygon(50% 0%, 100% 38%, 19% 100%)"),
        Term::Polygon {
            points: vec![
                super::Point { x: 50.0, y: 0.0 },
                super::Point { x: 100.0, y: 38.0 },
                super::Point { x: 19.0, y: 100.0 },
            ]
        }
    );
    // A bare number is a percentage: a mask corner has nothing else to be relative to.
    assert_eq!(
        term("polygon(0 0, 100 0, 100 100)"),
        term("polygon(0% 0%, 100% 0%, 100% 100%)")
    );
    // And a polygon folds into a chain like any other term.
    let spec = chain("ellipse minus polygon(0 0, 100 0, 50 100)");
    assert!(matches!(spec.rest[0].1, Term::Polygon { .. }));
}

#[test]
fn a_polygon_refuses_what_is_not_an_outline() {
    let error = parse("polygon(0 0, 100 0)").expect_err("two points are not an area");
    assert!(error.message().contains("3 to 24 points"), "{error}");
    let error = parse("polygon(0 0 0, 100 0, 50 100)").expect_err("three numbers in a point");
    assert!(error.message().contains("pair `x y`"), "{error}");
    let error = parse("polygon(0 0, 100 0, 50 wide)").expect_err("not a number");
    assert!(error.message().contains("`wide` is not a number"), "{error}");
    let error = parse("polygon(0 0, 100 0, 50 100").expect_err("unclosed list");
    assert!(error.message().contains("not closed"), "{error}");
}

#[test]
fn a_stroke_is_a_width_then_its_points() {
    assert_eq!(
        term("stroke(1.5%, 0% 100%, 100% 0%)"),
        Term::Stroke {
            width: 1.5,
            points: vec![
                super::Point { x: 0.0, y: 100.0 },
                super::Point { x: 100.0, y: 0.0 },
            ]
        }
    );
    // A pen can turn: more points are a polyline, and the width is still the first group.
    let turned = chain("stroke(2, 0 0, 100 0, 100 100)");
    assert!(matches!(turned.first, Term::Stroke { ref points, .. } if points.len() == 3));
}

#[test]
fn an_inset_is_four_edges_and_an_optional_radius() {
    assert_eq!(
        term("inset(0% 0% 18% 0%)"),
        Term::Inset {
            edges: [0.0, 0.0, 18.0, 0.0],
            radius: None
        }
    );
    assert_eq!(
        term("inset(0 0 18 0, 15)"),
        Term::Inset {
            edges: [0.0, 0.0, 18.0, 0.0],
            radius: Some(15.0)
        }
    );
    // A silhouette uses it as one shape among others: a body, then a tail hung from it.
    let bubble = chain("inset(0 0 18 0, 15) plus polygon(50 82, 24 100, 24 82)");
    assert!(matches!(bubble.first, Term::Inset { .. }));
    assert!(matches!(bubble.rest[0].1, Term::Polygon { .. }));
}

#[test]
fn a_stroke_and_an_inset_refuse_what_they_cannot_draw() {
    let error = parse("stroke(1.5%, 0 0)").expect_err("one point is not a path");
    assert!(error.message().contains("2 to 24 points"), "{error}");
    let error = parse("stroke(0 0, 100 0)").expect_err("no width");
    assert!(error.message().contains("one width"), "{error}");
    let error = parse("stroke(1, 0 0, 100 0 0)").expect_err("three numbers in a point");
    assert!(error.message().contains("pair `x y`"), "{error}");

    let error = parse("inset(0 0 18)").expect_err("three edges");
    assert!(error.message().contains("`inset` takes 4 or 5 numbers"), "{error}");
}

/// A lattice is a pitch and a radius, and a phase when one is written: the only term in px.
///
/// Every other number in this grammar is a fraction of the box. These three are not, because a dot
/// grid is what a camera projects, so the test pins both the parse and the refusal of a `%` on it.
#[test]
fn a_lattice_takes_a_pitch_and_a_radius() {
    assert_eq!(
        term("dots(8, 1)"),
        Term::Dots {
            pitch: 8.0,
            radius: 1.0,
            offset: None
        }
    );
    assert_eq!(
        term("dots(26, 1.1, -13, 7.5)"),
        Term::Dots {
            pitch: 26.0,
            radius: 1.1,
            offset: Some((-13.0, 7.5))
        }
    );
    // A grid is the fill of a board's first layer, so it composes with everything else.
    let board = chain("dots(26, 1.1) plus box(40%)");
    assert!(matches!(board.first, Term::Dots { .. }));
    assert!(matches!(board.rest[0].1, Term::Box { .. }));

    let error = parse("dots(8%, 1)").expect_err("a pitch is not a fraction of the box");
    assert!(error.message().contains("screen distance"), "{error}");
    let error = parse("dots(8)").expect_err("no radius");
    assert!(error.message().contains("a pitch and a radius"), "{error}");
    let error = parse("dots(8, 1, 2)").expect_err("half a phase");
    assert!(error.message().contains("a pitch and a radius"), "{error}");
}

#[test]
fn a_refusal_names_the_word_to_write() {
    let error = parse("blob(4)").expect_err("not a shape");
    assert!(
        error
            .message()
            .contains("`box`, `ellipse`, `band`, `polygon`, `stroke`, `inset`, or `dots`"),
        "{error}"
    );
    let error = parse("box(4) xor ellipse").expect_err("not a combinator");
    assert!(error.message().contains("`plus`, `minus`, or `and`"), "{error}");
    let error = parse("box(4").expect_err("unclosed list");
    assert!(error.message().contains("not closed"), "{error}");
    let error = parse("box(wide)").expect_err("not a number");
    assert!(error.message().contains("`wide` is not a number"), "{error}");
    assert!(parse("").is_err());
}
