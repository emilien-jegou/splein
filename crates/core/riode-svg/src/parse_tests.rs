// Responsibility: Proof that a document flattens to the paths it draws — one test per thing a file can
// say that a flat list could get wrong.

//! Each test is a claim a picture depends on rather than a parser detail:
//!
//! - a stroke-only icon paints **no fill** (an absent fill is not a transparent one);
//! - the box is the document's own (`viewBox`), which is the intrinsic size the element reports;
//! - a transform on a `<g>` reaches its children — the flattening is the parse's, not a re-composition;
//! - an arc in `d` is a curve, so a file can be used as written.

use super::*;

/// A Hugeicons-shaped document: a 24-unit box, `fill="none"`, a 1.5 stroke, `linejoin="round"`.
const ROUNDED_SQUARE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"
     width="24" height="24" fill="none">
  <path d="M2.5 12a9.5 9.5 0 0 1 9.5-9.5h0a9.5 9.5 0 0 1 9.5 9.5h0a9.5 9.5 0 0 1-9.5 9.5h0A9.5 9.5 0 0 1 2.5 12Z"
        stroke="#0F172A" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

#[test]
fn a_stroke_only_icon_paints_no_fill() {
    let tree = SvgTree::parse(ROUNDED_SQUARE).expect("the document parses");
    assert_eq!(tree.shapes.len(), 1, "one path in, one shape out");
    let shape = &tree.shapes[0];
    assert!(
        shape.fill.is_none(),
        "`fill=\"none\"` became a fill: a transparent one still tessellates and still covers"
    );
    let stroke = shape.stroke.as_ref().expect("the stroke survives");
    assert!((stroke.width - 1.5).abs() < 1e-4, "width {}", stroke.width);
    assert_eq!(stroke.cap, riode_core::foundation::path::Cap::Round);
    // `stroke-linejoin="round"` is what every vendored mark says, and a corner drawn as a mitre is
    // the difference between the vendor's icon and a copy of it.
    assert_eq!(stroke.join, riode_core::foundation::path::Join::Round);
}

#[test]
fn the_box_is_the_documents_own() {
    let tree = SvgTree::parse(ROUNDED_SQUARE).expect("parses");
    assert!((tree.width - 24.0).abs() < 1e-4 && (tree.height - 24.0).abs() < 1e-4);
    // And it is what the paths are drawn in: an arc from x=2.5 spanning 19 units across.
    let bounds = tree.shapes[0].path.bounds(0.05).expect("the path has ink");
    assert!(
        (bounds.x - 2.5).abs() < 0.2 && (bounds.width - 19.0).abs() < 0.4,
        "the path covers {bounds:?} in a 24-unit box"
    );
}

#[test]
fn a_group_transform_reaches_its_children() {
    // The flattening takes the parser's accumulated transform. Composing groups by hand here would be
    // a second answer to a question `<use>` and `<symbol>` have already answered once.
    let moved = SvgTree::parse(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
             <g transform="translate(10 4)"><rect x="0" y="0" width="6" height="6" fill="#fff"/></g>
           </svg>"##,
    )
    .expect("parses");
    let at = SvgTree::parse(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
             <rect x="0" y="0" width="6" height="6" fill="#fff"/>
           </svg>"##,
    )
    .expect("parses");
    let (moved, still) = (
        moved.shapes[0].path.bounds(0.05).expect("ink"),
        at.shapes[0].path.bounds(0.05).expect("ink"),
    );
    assert!(
        (moved.x - still.x - 10.0).abs() < 0.01,
        "x {moved:?} {still:?}"
    );
    assert!(
        (moved.y - still.y - 4.0).abs() < 0.01,
        "y {moved:?} {still:?}"
    );
    assert!(
        (moved.width - 6.0).abs() < 0.01,
        "the transform scaled the box"
    );
}

#[test]
fn a_scaled_group_scales_the_pen_with_the_shape() {
    // A stroke width is a length in the path's own units, so the transform that doubles the geometry
    // doubles the pen. Leaving the width alone draws a shape twice the size with half the outline,
    // which is the visible difference between a vendor icon and a copy of it.
    let big = SvgTree::parse(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
             <g transform="scale(2)"><path d="M2 2L10 10" fill="none" stroke="#fff" stroke-width="1.5"/></g>
           </svg>"##,
    )
    .expect("parses");
    let width = big.shapes[0].stroke.as_ref().expect("stroke").width;
    assert!((width - 3.0).abs() < 1e-4, "pen came out {width}");
}

#[test]
fn a_filled_shape_keeps_its_colour_and_drops_its_stroke() {
    let tree = SvgTree::parse(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10">
             <circle cx="5" cy="5" r="5" fill="#7FB3D5"/>
           </svg>"##,
    )
    .expect("a circle parses");
    let shape = &tree.shapes[0];
    let fill = shape.fill.expect("the fill survives");
    assert!((fill.r - 0x7f as f32 / 255.0).abs() < 1e-3, "r {}", fill.r);
    assert_eq!(fill.a, 1.0);
    assert!(shape.stroke.is_none(), "no stroke in the file, none out");
    // A `<circle>` is not a `<path>` in the source and is one here — the parse is what makes the
    // element uniform, which is why the element can paint every shape the same way.
    let bounds = shape.path.bounds(0.02).expect("ink");
    assert!(
        (bounds.width - 10.0).abs() < 0.05 && (bounds.height - 10.0).abs() < 0.05,
        "the circle is {bounds:?}, not a 10-unit disc"
    );
}

#[test]
fn an_arc_in_a_file_is_a_curve() {
    // The point of teaching the parser arcs: this `d` is a file's own text, and the two half turns are
    // the whole circle. A refusal here is what forced every icon in the demo to be hand-converted.
    let tree = SvgTree::parse(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10">
             <path d="M0 5A5 5 0 1 1 10 5A5 5 0 1 1 0 5Z" fill="#000"/>
           </svg>"##,
    )
    .expect("an arc-bearing path parses");
    let bounds = tree.shapes[0].path.bounds(0.02).expect("ink");
    assert!(
        (bounds.x).abs() < 0.1 && (bounds.width - 10.0).abs() < 0.1,
        "the arc did not sweep a 10-unit circle: {bounds:?}"
    );
}

#[test]
fn a_document_with_no_paint_is_empty_rather_than_a_failure() {
    let tree =
        SvgTree::parse(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8"></svg>"#)
            .expect("an empty document parses");
    assert!(tree.is_empty(), "an empty document drew something");
    assert!(SvgTree::parse("not xml").is_err(), "garbage is an error");
}

#[test]
fn current_color_is_the_tint_the_element_states() {
    // Every vendored icon set writes `currentColor`; a parse that left it alone would paint the file's
    // placeholder and the app's colour would go nowhere.
    let markup = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
        <path d="M4 12h16" stroke="currentColor" stroke-width="2"/>
    </svg>"##;
    let tint = Color {
        r: 1.0,
        g: 0.0,
        b: 0.5,
        a: 1.0,
    };
    let tree = SvgTree::parse_tinted(markup, tint).expect("parses");
    let stroke = tree.shapes[0].stroke.expect("the stroke survives");
    assert!(
        (stroke.color.r - 1.0).abs() < 0.01
            && stroke.color.g < 0.01
            && (stroke.color.b - 0.5).abs() < 0.02,
        "`currentColor` resolved to {:?}, not the tint",
        stroke.color
    );
}
