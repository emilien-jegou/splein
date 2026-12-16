// Responsibility: Proof that `<svg>` draws a document as paths — through the built leaf, not the
// config it holds.

//! Every test here goes through `SvgElement::build().src(…)` and the `Primitive` the tag lowers to, so
//! what is proven is what a `<svg>` in a view does. Three claims carry the feature:
//!
//! - a document is **geometry**, so a bigger box draws the same picture bigger, pen included; a baked
//!   bitmap could not answer this test at all;
//! - `fill="none"` is an absence, not a transparent paint that still tessellates and still covers;
//! - a document that was never stated paints nothing rather than failing.

use riode_core::foundation::path::PathStroke;
use riode_core::foundation::{Color, ImageFit, Point, ResolvedRect};
use riode_core::scene::SceneChunk;
use riode_core::scene::command::SceneCommand;
use riode_core::scene::context::PaintContext;
use riode_core::tree::{MeasureCtx, NodeState, NodeStyle};

use crate::svg::SvgElement;

/// Two shapes a real file mixes: a filled one and a stroke-only one.
const DOC: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
        <rect x="0" y="0" width="24" height="24" fill="#3366ff"/>
        <path d="M2 2L22 22" stroke="#000" stroke-width="1.5" fill="none"/>
    </svg>"##;

/// One painted op: its fill, its pen, and how wide the geometry came out.
type Op = (Option<Color>, Option<PathStroke>, f32);

/// The pen's width, for the tests that only care about the line.
fn pen(op: &Op) -> Option<f32> {
    op.1.map(|stroke| stroke.width)
}

fn painted(markup: &'static str, fit: ImageFit, tint: Color, bounds: ResolvedRect) -> Vec<Op> {
    let def = SvgElement::build().src(markup).fit(fit).tint(tint).into_leaf();
    let style = NodeStyle::default();
    let mut state = NodeState::default();
    let mut chunk = SceneChunk::new(Default::default(), Point::ZERO);
    let mut ctx = PaintContext::new(&mut chunk);
    def.primitive
        .paint(&style, &mut state, &mut ctx, bounds);
    chunk
        .commands
        .as_ref()
        .iter()
        .map(|command| match command {
            SceneCommand::DrawPath {
                path, fill, stroke, ..
            } => (
                *fill,
                *stroke,
                path.bounds(0.01).map_or(0.0, |b| b.width),
            ),
            other => panic!("expected DrawPath, got {other:?}"),
        })
        .collect()
}

fn boxed(width: f32, height: f32) -> ResolvedRect {
    ResolvedRect {
        x: 0.0,
        y: 0.0,
        width,
        height,
    }
}

#[test]
fn the_tag_measures_the_documents_own_box() {
    // No `w`/`h` in the view and none on the file's root: the size the leaf asks for is the viewBox's,
    // which is what "the icon is 24 pt" means for a file that says 24.
    let def = SvgElement::build().src(DOC).into_leaf();
    let size = def.primitive.measure(
        &NodeStyle::default(),
        &mut NodeState::default(),
        &MeasureCtx {
            constraints: riode_core::foundation::Constraints::UNCONSTRAINED,
            for_height: false,
            resize_window: false,
        },
    );
    assert!((size.width.get() - 24.0).abs() < 0.01, "{size:?}");
    assert!((size.height.get() - 24.0).abs() < 0.01, "{size:?}");
}

#[test]
fn a_document_paints_one_op_per_shape_in_the_boxs_own_units() {
    // 24 units of viewBox into 48 points of box: every coordinate doubles, which is the whole
    // resolution-independence claim — the geometry is scaled, not a baked bitmap of it.
    let ops = painted(DOC, ImageFit::Fill, Color::WHITE, boxed(48.0, 24.0));
    assert_eq!(ops.len(), 2, "two shapes, two ops: {ops:?}");
    assert_eq!(ops[0].0, Some(Color::hex(0x3366FF)), "the filled rect keeps its colour");
    assert!(
        (ops[0].2 - 48.0).abs() < 0.01,
        "the filled rect is {} wide in a 48-point box",
        ops[0].2
    );
}

#[test]
fn a_stroke_only_shape_keeps_its_stroke_and_no_fill() {
    let ops = painted(DOC, ImageFit::Fill, Color::WHITE, boxed(24.0, 24.0));
    let stroke_only = &ops[1];
    assert_eq!(pen(stroke_only), Some(1.5), "the file's stroke width survives");
    assert_eq!(
        stroke_only.0, None,
        "`fill=\"none\"` is an absence, not a transparent paint that still tessellates"
    );
}

#[test]
fn a_bigger_box_draws_the_same_picture_bigger() {
    // The gate the whole plan exists for: the same document in a 24-pt box and in a 96-pt one. The
    // geometry is four times as wide *and* the pen is four times as thick, so the picture is identical
    // and only its resolution changed. A bitmap baked at one of the two sizes could not say this.
    let small = painted(DOC, ImageFit::Contain, Color::WHITE, boxed(24.0, 24.0));
    let large = painted(DOC, ImageFit::Contain, Color::WHITE, boxed(96.0, 96.0));
    assert!(
        (large[0].2 / small[0].2 - 4.0).abs() < 0.01,
        "geometry {} vs {}",
        large[0].2,
        small[0].2
    );
    let (near, far) = (pen(&small[1]).expect("pen"), pen(&large[1]).expect("pen"));
    assert!(
        (far / near - 4.0).abs() < 0.01,
        "the pen scaled {near} → {far}: a heavier shape with a thinner outline is not the same icon"
    );
}

#[test]
fn contain_keeps_the_documents_aspect_and_centres_it() {
    // A 24×24 document in a 48×24 box: `contain` is the 1:1 copy, so the geometry stays 24 wide and
    // the leftover 24 points sit outside it rather than stretching the icon.
    let ops = painted(DOC, ImageFit::Contain, Color::WHITE, boxed(48.0, 24.0));
    assert!((ops[0].2 - 24.0).abs() < 0.01, "contain stretched the icon");
}

#[test]
fn a_document_that_was_never_stated_paints_nothing() {
    // A `<svg>` with no `src` and no body. It must be an empty box, not a panic and not a stray op.
    let ops = painted("", ImageFit::Contain, Color::WHITE, boxed(24.0, 24.0));
    assert!(ops.is_empty(), "an empty document drew {ops:?}");
}

#[test]
fn the_tint_is_what_a_current_colour_resolves_to() {
    // The vendor spelling: a file that says `currentColor` takes the app's ink. This is the one line
    // that makes a monochrome icon set usable in a theme.
    let doc = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
            <path d="M4 12h16" fill="none" stroke="currentColor" stroke-width="2"/>
        </svg>"##;
    let ops = painted(doc, ImageFit::Contain, Color::hex(0xFF0000), boxed(24.0, 24.0));
    assert_eq!(ops.len(), 1, "one path, one op");
    let stroke = ops[0].1.expect("the stroke survives");
    assert!(
        (stroke.color.r - 1.0).abs() < 0.01 && stroke.color.g < 0.01,
        "`currentColor` painted {:?}, not the tint",
        stroke.color
    );
}
