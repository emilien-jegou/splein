// Single responsibility: Tag-namespace entry for the `<svg>` view! tag.
//
// SVGs ship as build-time rasterized pixels (`include_svg!`), so the tag rides
// the same retained image leaf as `<img>` — no separate element type, no
// runtime SVG parsing. Default fit is `Contain`, the right semantics for icons.

use std::sync::Arc;

use crate::image::ImageElement;
use riode_core::foundation::path::PathData;
use riode_core::foundation::{
    Color, Constraints, ImageFit, IntrinsicSize, Point, Px, ResolvedRect, Transform,
};
use riode_core::scene::command::SceneCommand;
use riode_core::scene::context::PaintContext;

/// `<svg>` lowers to `svg::build()`; `src=` fills it through `.src(...)`.
pub fn build() -> ImageElement {
    ImageElement {
        props: riode_core::dsl::primitive::PrimitiveProps::default(),
        source: None,
        fit: ImageFit::Contain,
        tint: Color::WHITE,
        writes: Vec::new(),
    }
}

/// A document, painted as the paths it is.
///
/// The tag still lowers to an image today (`build()` returns the raster leaf); this is the vector half,
/// reachable from code as `<svg>` becomes the same element. It is one leaf for the whole document
/// because the document is one *thing*: its shapes share a viewBox, a paint order and — as the parse
/// learns them — masks and clips, and splitting that across child nodes would make each of those a
/// layout fact.
///
/// The sink draws a path **in its own units** through the node's transform and never stretches it onto
/// the box (`command/sink.rs::path` reads `PlacedPath::path`, not `rect`), so the mapping from the
/// document's coordinates to the box is this element's work: the shapes are transformed once per paint
/// pass, which is the pass that re-stamps them anyway.
#[derive(Clone)]
pub struct SvgConfig {
    /// The parsed document. `None` until a document is stated, and after a parse that failed — the
    /// element then paints nothing, which is what an author's typo deserves at the picture level while
    /// the parse error has already been reported to them.
    pub tree: Option<Arc<riode_svg::SvgTree>>,
    /// The colour a `currentColor` in the document resolves to.
    pub tint: Color,
    /// How the document's box lands in this box.
    pub fit: ImageFit,
}

impl SvgConfig {
    /// The intrinsic size: the document's own box, so a `<svg>` with no `w`/`h` asks for the size the
    /// file says it is.
    fn measure(&self, _constraints: Constraints) -> IntrinsicSize {
        match &self.tree {
            Some(tree) => IntrinsicSize::of(Px::from(tree.width), Px::from(tree.height)),
            None => IntrinsicSize::default(),
        }
    }

    fn paint(&self, ctx: &mut PaintContext<'_>, bounds: ResolvedRect) {
        let Some(tree) = &self.tree else {
            return;
        };
        if tree.shapes.is_empty() || bounds.width <= 0.0 || bounds.height <= 0.0 {
            return;
        }
        let transform = self.placement(tree, bounds);
        for shape in &tree.shapes {
            ctx.command(SceneCommand::DrawPath {
                rect: bounds,
                path: Arc::new(transformed(&shape.path, transform)),
                // A missing fill is stated as transparent rather than skipped: the command's fill is a
                // colour, not an option, so "no fill" is the sink's business until it takes one.
                fill: shape.fill.unwrap_or(Color::TRANSPARENT),
                stroke: shape.stroke,
            });
        }
    }

    /// The document's coordinates into this node's, honouring `fit`.
    fn placement(&self, tree: &riode_svg::SvgTree, bounds: ResolvedRect) -> Transform {
        let (doc_w, doc_h) = (tree.width.max(f32::EPSILON), tree.height.max(f32::EPSILON));
        let (sx, sy) = match self.fit {
            // `Fill`: the document stretches, which is what a `preserveAspectRatio="none"` file means.
            ImageFit::Fill => (bounds.width / doc_w, bounds.height / doc_h),
            // `Contain` and `Cover` agree on the scale and differ on what they do with the leftover,
            // and an icon is `Contain`: the largest whole copy, centred.
            ImageFit::Contain => {
                let s = (bounds.width / doc_w).min(bounds.height / doc_h);
                (s, s)
            }
            // `Cover` and `CenterCrop` are one scale and two crop anchors; an SVG has nothing to crop,
            // so both are the cover scale and the difference is the box's clip.
            ImageFit::Cover | ImageFit::CenterCrop => {
                let s = (bounds.width / doc_w).max(bounds.height / doc_h);
                (s, s)
            }
            // `None` is 1:1 — the document's own units, cropped by the box like a bitmap's pixels.
            ImageFit::None => (1.0, 1.0),
        };
        // Centred on the box: `preserveAspectRatio`'s `xMidYMid` default, which is the one every icon
        // file assumes and the only one this element states.
        let dx = bounds.x + (bounds.width - doc_w * sx) * 0.5;
        let dy = bounds.y + (bounds.height - doc_h * sy) * 0.5;
        Transform {
            a: sx,
            b: 0.0,
            c: 0.0,
            d: sy,
            tx: dx,
            ty: dy,
        }
    }
}

/// A path through `transform`, as a value the scene can hold.
fn transformed(
    path: &riode_core::foundation::path::PathData,
    transform: Transform,
) -> riode_core::foundation::path::PathData {
    use riode_core::foundation::path::Segment;
    if transform == Transform::IDENTITY {
        return path.clone();
    }
    let map = |x: f32, y: f32| transform.transform_point(Point::new(x, y));
    let segments = path
        .segments
        .iter()
        .map(|segment| match *segment {
            Segment::MoveTo(x, y) => {
                let p = map(x, y);
                Segment::MoveTo(p.x, p.y)
            }
            Segment::LineTo(x, y) => {
                let p = map(x, y);
                Segment::LineTo(p.x, p.y)
            }
            Segment::QuadTo(x1, y1, x, y) => {
                let a = map(x1, y1);
                let b = map(x, y);
                Segment::QuadTo(a.x, a.y, b.x, b.y)
            }
            Segment::CubicTo(x1, y1, x2, y2, x, y) => {
                let a = map(x1, y1);
                let b = map(x2, y2);
                let c = map(x, y);
                Segment::CubicTo(a.x, a.y, b.x, b.y, c.x, c.y)
            }
            Segment::Close => Segment::Close,
        })
        .collect();
    riode_core::foundation::path::PathData { segments }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riode_core::scene::SceneChunk;

    /// A stroke-only icon beside a filled one: the two shapes a real file mixes, and the two cases the
    /// paint has to tell apart.
    const DOC: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
        <rect x="0" y="0" width="24" height="24" fill="#3366ff"/>
        <path d="M2 2L22 22" stroke="#000" stroke-width="1.5" fill="none"/>
    </svg>"##;

    fn painted(fit: ImageFit, bounds: ResolvedRect) -> Vec<(Color, Option<f32>, f32)> {
        let config = SvgConfig {
            tree: Some(Arc::new(riode_svg::SvgTree::parse(DOC).expect("parses"))),
            tint: Color::WHITE,
            fit,
        };
        let mut chunk = SceneChunk::new(Default::default(), Point::ZERO);
        let mut ctx = PaintContext::new(&mut chunk);
        config.paint(&mut ctx, bounds);
        chunk
            .commands
            .as_ref()
            .iter()
            .map(|command| match command {
                SceneCommand::DrawPath {
                    path, fill, stroke, ..
                } => (
                    *fill,
                    stroke.as_ref().map(|s| s.width),
                    path.bounds(0.01).map_or(0.0, |b| b.width),
                ),
                other => panic!("expected DrawPath, got {other:?}"),
            })
            .collect()
    }

    #[test]
    fn a_document_paints_one_op_per_shape_in_the_boxs_own_units() {
        // 24 units of viewBox into 48 points of box: every coordinate doubles, which is the whole
        // resolution-independence claim — the geometry is scaled, not a baked bitmap of it.
        let ops = painted(
            ImageFit::Fill,
            ResolvedRect {
                x: 0.0,
                y: 0.0,
                width: 48.0,
                height: 24.0,
            },
        );
        assert_eq!(ops.len(), 2, "two shapes, two ops: {ops:?}");
        assert!(
            (ops[0].2 - 48.0).abs() < 0.01,
            "the filled rect is {} wide in a 48-point box",
            ops[0].2
        );
    }

    #[test]
    fn a_stroke_only_shape_keeps_its_stroke_and_no_fill() {
        let ops = painted(
            ImageFit::Fill,
            ResolvedRect {
                x: 0.0,
                y: 0.0,
                width: 24.0,
                height: 24.0,
            },
        );
        let stroke_only = &ops[1];
        assert_eq!(stroke_only.1, Some(1.5), "the file's stroke width survives");
        assert_eq!(
            stroke_only.0,
            Color::TRANSPARENT,
            "`fill=\"none\"` painted a colour"
        );
    }

    #[test]
    fn contain_keeps_the_documents_aspect_and_centres_it() {
        // A 24×24 document in a 48×24 box: `contain` is the 1:1 copy, so the geometry stays 24 wide and
        // the leftover 24 points sit outside it rather than stretching the icon.
        let ops = painted(
            ImageFit::Contain,
            ResolvedRect {
                x: 0.0,
                y: 0.0,
                width: 48.0,
                height: 24.0,
            },
        );
        assert!((ops[0].2 - 24.0).abs() < 0.01, "contain stretched the icon");
    }

    #[test]
    fn a_document_that_failed_to_parse_paints_nothing() {
        let config = SvgConfig {
            tree: None,
            tint: Color::WHITE,
            fit: ImageFit::Contain,
        };
        assert_eq!(config.measure(Constraints::UNCONSTRAINED).width.get(), 0.0);
        let mut chunk = SceneChunk::new(Default::default(), Point::ZERO);
        let mut ctx = PaintContext::new(&mut chunk);
        config.paint(
            &mut ctx,
            ResolvedRect {
                x: 0.0,
                y: 0.0,
                width: 24.0,
                height: 24.0,
            },
        );
        assert!(chunk.commands.as_ref().is_empty(), "a typo drew ink");
    }
}
