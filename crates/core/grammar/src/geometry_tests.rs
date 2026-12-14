// Responsibility: The geometry grammars' tests — the three shapes, the transform fold's inputs, the
// `pt` suffix, and the two refusals that used to be a panic and a silent zero.

use super::{parse_shape, parse_transform, Shape, TransformOp, SQUIRCLE_EXPONENT};

#[test]
fn every_shape_word_parses() {
    assert_eq!(parse_shape("rect").expect("rect"), Shape::Rect);
    assert_eq!(
        parse_shape("rounded 8pt").expect("one radius"),
        Shape::Rounded([8.0; 4])
    );
    assert_eq!(
        parse_shape("rounded 4pt 8pt 16pt 8pt").expect("four radii"),
        Shape::Rounded([4.0, 8.0, 16.0, 8.0])
    );
    assert_eq!(
        parse_shape("squircle 12pt").expect("the default exponent"),
        Shape::Squircle {
            radius: 12.0,
            exponent: SQUIRCLE_EXPONENT
        }
    );
    assert_eq!(
        parse_shape("squircle 12pt 5").expect("an exponent"),
        Shape::Squircle {
            radius: 12.0,
            exponent: 5.0
        }
    );
}

/// A radius and an offset are laid out, so `pt` is the only suffix and a written one states its unit —
/// and a device unit is refused rather than converted, which is the one rule no grammar words
/// differently.
#[test]
fn a_pt_suffix_reads_and_a_px_is_refused() {
    assert_eq!(
        parse_shape("rounded 8pt").expect("a stated radius"),
        Shape::Rounded([8.0; 4])
    );
    assert_eq!(
        parse_transform("translate 4pt 8pt").expect("stated offsets"),
        vec![TransformOp::Translate { x: 4.0, y: 8.0 }]
    );
    let radius = parse_shape("rounded 8").expect_err("a written radius states its unit");
    assert!(radius.message().contains("states no unit"), "{radius}");
    let radius = parse_shape("rounded 8px").expect_err("a radius is laid out");
    assert!(radius.message().contains("device unit"), "{radius}");
    let offset = parse_transform("translate 4ptpx 8px").expect_err("an offset is laid out");
    assert!(offset.message().contains("device unit"), "{offset}");
}

/// `transform="translate 4pt"` used to index a second number that was not there and panic the proc
/// macro. CSS's `translate(tx)` means a zero y, and that is what the grammar fills.
#[test]
fn a_one_number_translate_has_a_zero_y() {
    assert_eq!(
        parse_transform("translate 4pt").expect("one number"),
        vec![TransformOp::Translate { x: 4.0, y: 0.0 }]
    );
}

#[test]
fn a_one_number_scale_is_uniform() {
    assert_eq!(
        parse_transform("scale 1.2").expect("uniform"),
        vec![TransformOp::Scale { sx: 1.2, sy: 1.2 }]
    );
    assert_eq!(
        parse_transform("scale 1.2 0.8").expect("per axis"),
        vec![TransformOp::Scale { sx: 1.2, sy: 0.8 }]
    );
}

#[test]
fn the_ops_keep_the_order_they_were_written_in() {
    // The list is the grammar's answer; folding it is the consumer's, and both fold left to right.
    assert_eq!(
        parse_transform("translate 4pt 8pt scale 1.2 rotate 12").expect("three ops"),
        vec![
            TransformOp::Translate { x: 4.0, y: 8.0 },
            TransformOp::Scale { sx: 1.2, sy: 1.2 },
            TransformOp::Rotate { degrees: 12.0 },
        ]
    );
}

#[test]
fn a_refusal_names_the_word_to_write() {
    let error = parse_transform("skew 4").expect_err("skew has no matrix");
    assert!(error.message().contains("matrix has none yet"), "{error}");
    let error = parse_transform("spin 4").expect_err("not an op");
    assert!(error.message().contains("`translate`"), "{error}");
    let error = parse_shape("blob").expect_err("not a shape");
    assert!(error.message().contains("`squircle r [exponent]`"), "{error}");
    let error = parse_shape("").expect_err("empty");
    assert!(error.message().contains("expected a shape"), "{error}");
    let error = parse_transform("").expect_err("empty");
    assert!(error.message().contains("expected a transform"), "{error}");
    // A shape's words are matched after normalization, so the CSS-spelled `_` works too.
    assert_eq!(parse_shape("SQUIRCLE 12pt").expect("any case"), Shape::Squircle {
        radius: 12.0,
        exponent: SQUIRCLE_EXPONENT
    });
}
