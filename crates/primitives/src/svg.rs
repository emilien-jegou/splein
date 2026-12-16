// Responsibility: Tag-namespace entry for the `<svg>` view! tag, and the document it paints.

//! A document is drawn, not rasterized.
//!
//! The markup ships as text — a file's bytes straight from `include_svg!`, or the body of an inline
//! `<svg>`, wrapped in the document root a raw-text body cannot write itself — and one parse turns it
//! into the paths the scene paints
//! ([`riode_svg::SvgTree`]). An icon is therefore resolution-independent and takes the app's ink:
//! a bitmap would be wrong at every size but the baked one and would need a re-bake per tint.
//!
//! The parse happens **once per build, at run time**, not at expansion: the document is validated
//! while compiling (so a malformed file is a build error on the author's own `src=`), but the tree
//! read from a *hand-written* `.src(…)` string still has to be parsed somewhere, and one parse per
//! element is cheaper than emitting the paths as generated code — an icon's `d` strings are kilobytes
//! of tokens apiece.

use std::sync::Arc;

use riode_core::dsl::primitive::PrimitiveProps;
use riode_core::foundation::path::{PathData, Segment};
use riode_core::foundation::{
    Color, Constraints, ImageFit, IntrinsicSize, Point, Px, ResolvedRect, Transform,
};
use riode_core::scene::command::SceneCommand;
use riode_core::scene::context::PaintContext;
use riode_core::tree::{
    MeasureCtx, NodeState, NodeStyle, PaintCall, PrimitiveAdapter, PrimitiveShape,
};
use riode_primitives_macros::LeafElement;

/// The parse itself, for a caller that holds markup and needs to know whether it will draw.
///
/// `SvgElement::src` takes a `&'static str`, so markup can come from anywhere — a plugin, a theme, a
/// table in the app — and a document that fails to parse paints nothing by design. This is how such a
/// caller checks before it shows a blank box (`examples/draw/paths.rs` is the shipped one).
pub use riode_svg::SvgTree;

/// Literal syntax for the `fit` and `tint` properties under this tag's own name — the image
/// vocabulary's one parser each, re-exported rather than written again.
#[doc(hidden)]
pub mod fit {
    pub use crate::image::fit::__prop;
}

/// The colour half of [`fit`]'s pair.
#[doc(hidden)]
pub mod tint {
    pub use crate::image::tint::__prop;
}

/// A document as a leaf: the markup, and how its box lands in this one.
///
/// `Contain` is the default fit because an icon is drawn at its own aspect and centred — the semantics
/// of `preserveAspectRatio`'s `xMidYMid` default, which every generated icon file assumes.
#[derive(Clone, LeafElement)]
#[leaf_element(core = riode_core, tag)]
pub struct SvgElement {
    pub props: PrimitiveProps,
    /// The document's own text, straight from `include_svg!` or from the tag's body. `None` is an
    /// element with no document yet.
    #[prop(default = None)]
    pub markup: Option<&'static str>,
    #[prop(default = ImageFit::Contain)]
    pub fit: ImageFit,
    /// The colour a `currentColor` in the document resolves to. White is the identity for a document
    /// that states its own colours.
    #[prop(default = Color::WHITE)]
    pub tint: Color,
}

impl SvgElement {
    /// States the document this box draws: a file's markup, or the body of an inline `<svg>`.
    ///
    /// The lowering supplies this from `src="…"` and from raw children alike, which is why it takes the
    /// markup itself and not a path: by the time a leaf is built the file has been read.
    pub fn src(mut self, markup: &'static str) -> Self {
        self.markup = Some(markup);
        self
    }

    /// How the document meets its box.
    ///
    /// A value, not a live prop: a fit is a fact about the document this leaf was built for, and a
    /// signal of one would have to rebuild the leaf anyway.
    pub fn fit(mut self, fit: impl Into<ImageFit>) -> Self {
        self.fit = fit.into();
        self
    }

    /// The colour a `currentColor` in the document resolves to.
    pub fn tint(mut self, tint: impl Into<Color>) -> Self {
        self.tint = tint.into();
        self
    }

    /// Binds a `ref={...}` handle to this leaf: its rect, and its typed event channel.
    pub fn bind_ref(mut self, handle: impl Into<riode_core::dsl::RefTarget>) -> Self {
        self.props.set_ref(handle);
        self
    }

    /// The document parsed and ready to paint.
    ///
    /// The size the leaf asks for is the document's own box, so `<svg>` with no `w`/`h` takes the
    /// dimensions the file states. A `src` that fails to parse paints nothing and reports nothing: the
    /// compiler has already validated every file the macros emitted, so this arm is reachable only by a
    /// hand-written `.src(…)` string, and a picture-level blank is the right answer for it.
    pub fn into_leaf(self) -> riode_core::dsl::primitive_def::PrimitiveDef {
        let tree = self
            .markup
            .and_then(|markup| riode_svg::SvgTree::parse_tinted(markup, self.tint).ok())
            .map(Arc::new);
        let config = SvgConfig {
            tree,
            tint: self.tint,
            fit: self.fit,
        };
        let mut def = riode_core::dsl::primitive_def::PrimitiveDef::new(PrimitiveAdapter::new(
            SvgLeafShape,
            config,
        ));
        def.props = self.props;
        def
    }
}

/// A document, painted as the paths it is.
///
/// One leaf for the whole document because the document is one *thing*: its shapes share a viewBox, a
/// paint order and — as the parse learns them — masks and clips, and splitting that across child nodes
/// would make each of those a layout fact.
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

/// Two documents are the same document when they are the *same* parse.
///
/// A tree is immutable, so identity is the honest comparison and it is free: re-parsing the same file
/// yields a different `Arc`, and saying so is exactly right, because the values could differ.
impl PartialEq for SvgConfig {
    fn eq(&self, other: &Self) -> bool {
        let same_tree = match (&self.tree, &other.tree) {
            (Some(ours), Some(theirs)) => Arc::ptr_eq(ours, theirs),
            (None, None) => true,
            _ => false,
        };
        same_tree && self.tint == other.tint && self.fit == other.fit
    }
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

    pub(crate) fn paint(&self, ctx: &mut PaintContext<'_>, bounds: ResolvedRect) {
        let Some(tree) = &self.tree else {
            return;
        };
        if tree.shapes.is_empty() || bounds.width <= 0.0 || bounds.height <= 0.0 {
            return;
        }
        let transform = self.placement(tree, bounds);
        // A stroke's width, dash spans and phase are lengths in the document's units, so the same
        // scale that moves the geometry moves the pen with it — at a 96-pt box an icon drawn at 24 is
        // four times the size *and* four times the outline, which is what makes it the same picture.
        let pen = transform.extent();
        for shape in &tree.shapes {
            ctx.command(SceneCommand::DrawPath {
                rect: bounds,
                path: Arc::new(transformed(&shape.path, transform)),
                // `fill="none"` is the command's `None`: the shape tessellates its stroke only, which
                // is what an icon set mostly is.
                fill: shape.fill,
                stroke: shape.stroke.map(|stroke| stroke.scaled(pen)),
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

/// The scene half: a config that measures and paints itself.
struct SvgLeafShape;

impl PrimitiveShape for SvgLeafShape {
    type Config = SvgConfig;

    fn measure(
        &self,
        config: &Self::Config,
        _style: &NodeStyle,
        _state: &mut NodeState,
        ctx: &MeasureCtx,
    ) -> IntrinsicSize {
        config.measure(ctx.constraints)
    }

    fn paint(&self, config: &Self::Config, input: PaintCall<'_, '_, '_, '_>) {
        config.paint(input.ctx, input.bounds);
    }
}

/// A path through `transform`, as a value the scene can hold.
fn transformed(path: &PathData, transform: Transform) -> PathData {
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
    PathData { segments }
}
