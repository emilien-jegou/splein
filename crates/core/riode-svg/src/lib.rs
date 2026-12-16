// Responsibility: An SVG document resolved to the flat list of painted paths the engine draws.

//! What a `<svg>` becomes: paths, not pixels.
//!
//! The scene already knows how to paint this — `<vec>` stamps one `SceneCommand::DrawPath` per path —
//! so the only thing a document needs is someone to flatten its element tree into that list. That is
//! this crate, and it is deliberately **not** a renderer: no rasterizer, no canvas, no font database.
//!
//! # Why a flattening and not a tree
//!
//! A document SVG is a tree: `<g>` composes transforms and inherits presentation, `<use>` refers to
//! `<defs>`, `<symbol>` substitutes. Every one of those is a *parse-time* concern, and resolving them
//! here means the picture the element draws is `Vec<SvgShape>` in paint order — no walk per frame, and
//! no second implementation of inheritance in the paint pass.
//!
//! The flattening uses `abs_transform`, the parser's own accumulated transform, rather than composing
//! groups by hand: `<use>` and `<symbol>` carry transforms no element states, and a second composition
//! would be a second answer.
//!
//! # What is not here yet, and why each is a paint capability rather than a parse gap
//!
//! Gradients, clip paths, masks and filters parse fine — they are in the tree this walks. The scene has
//! one solid fill and one solid stroke per path, so painting them is `roadmap/svg.md`'s later items, not
//! a hole in this one.

use std::sync::Arc;

use riode_core::foundation::path::{PathData, PathStroke, Segment};
use riode_core::foundation::{Color, Transform};
use usvg::Node;

/// One painted path: its outline, in the document's own coordinates, and how to paint it.
#[derive(Clone, Debug, PartialEq)]
pub struct SvgShape {
    /// The outline, already through the document's transforms.
    pub path: Arc<PathData>,
    /// The fill, with the shape's own opacity folded in. `None` is `fill="none"` — an absence, not a
    /// transparent paint: a transparent fill would still tessellate and still cover what is under it.
    pub fill: Option<Color>,
    /// The stroke, with its own opacity folded in and every length already through the document's
    /// transforms.
    ///
    /// A scalar width cannot state an *anisotropic* stroke — a non-uniform `scale` turns a round pen
    /// into an ellipse — so that case is approximated by the square root of the area scale rather than
    /// refused: a slightly wrong pen beats no mark at all, and the case is named in `roadmap/svg.md`.
    pub stroke: Option<PathStroke>,
}

/// A parsed document: the box it says it is, and the paths to paint, in paint order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SvgTree {
    /// The document's own coordinate box — `viewBox`, or the root's `width`/`height` when it has
    /// none. This is the intrinsic size the element reports before its own `w`/`h` stretch it.
    pub width: f32,
    /// The vertical half of [`SvgTree::width`].
    pub height: f32,
    /// Every painted path, back to front.
    pub shapes: Vec<SvgShape>,
}

impl SvgTree {
    /// Parses `markup` — a whole `<svg>…</svg>` document, as a file holds it.
    ///
    /// A parse failure is reported by the parser's own message, because that message names the element
    /// and the attribute; rewording it here would lose the one thing the author needs.
    pub fn parse(markup: &str) -> Result<Self, String> {
        let options = usvg::Options::default();
        let tree = usvg::Tree::from_str(markup, &options).map_err(|err| err.to_string())?;
        Ok(Self::from_usvg(&tree))
    }

    /// Parses `markup` with `currentColor` resolved to `tint`.
    ///
    /// The rewrite happens on the *text*, and it is the one place that does it. `usvg 0.42` has no
    /// option for a current colour, and every vendored icon set writes `currentColor` — so without this
    /// a `<svg tint=…>` would paint the file's placeholder black and the app's colour would go nowhere.
    ///
    /// A text rewrite is also the reason this is one function and not a pre-pass with options: a
    /// `currentColor` can only appear as an attribute value in a document anyone paints, so replacing
    /// the word is the whole rule. A document that names it inside a comment or an id gets the same
    /// substitution, which changes nothing that is drawn.
    pub fn parse_tinted(markup: &str, tint: Color) -> Result<Self, String> {
        Self::parse(&resolve_current_color(markup, tint))
    }

    /// The same, from a document already parsed.
    fn from_usvg(tree: &usvg::Tree) -> Self {
        let size = tree.size();
        let mut shapes = Vec::new();
        walk(tree.root(), &mut shapes);
        Self {
            width: size.width(),
            height: size.height(),
            shapes,
        }
    }

    /// Whether this document is empty — nothing a box can show.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty()
    }
}

/// `currentColor` written as the tint, so the parse yields the colour the app asked for.
fn resolve_current_color(markup: &str, tint: Color) -> String {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    let hex = format!(
        "#{:02x}{:02x}{:02x}",
        channel(tint.r),
        channel(tint.g),
        channel(tint.b)
    );
    // Both spellings: SVG's CSS colours are case-insensitive, and a generator's output is not
    // consistent about which one it writes.
    markup
        .replace("currentColor", &hex)
        .replace("currentcolor", &hex)
}

/// Every path under `group`, in paint order.
fn walk(group: &usvg::Group, out: &mut Vec<SvgShape>) {
    for node in group.children() {
        match node {
            Node::Group(inner) => walk(inner, out),
            Node::Path(path) => {
                if let Some(shape) = shape_of(path) {
                    out.push(shape);
                }
            }
            // A `<text>` node needs a text engine and a font database; an image node is a bitmap, and
            // this crate exists so a document is *not* one. Both are named in `roadmap/svg.md`.
            Node::Text(_) | Node::Image(_) => {}
        }
    }
}

/// One path node as the scene's shape, or `None` when it paints nothing.
fn shape_of(path: &usvg::Path) -> Option<SvgShape> {
    if !path.is_visible() {
        return None;
    }
    let transform = affine(path.abs_transform());
    let fill = path.fill().and_then(paint_of);
    let stroke = path.stroke().and_then(|stroke| stroke_of(stroke, transform));
    if fill.is_none() && stroke.is_none() {
        return None;
    }
    Some(SvgShape {
        path: Arc::new(outline(path.data(), transform)),
        fill,
        stroke,
    })
}

/// The path as our own segments, with the node's absolute transform baked in.
///
/// Baked rather than carried because the scene draws a path in its node's space: there is no per-op
/// transform to hold one, and an affine map of béziers is exact — the curve stays the same curve. The
/// stroke is scaled by the same transform ([`stroke_of`]), which is what "shapes scale, strokes with
/// them" means; an *anisotropic* transform (a non-uniform `scale`, a skew) is the one case a single
/// width cannot express, and it is named in `roadmap/svg.md` rather than approximated in silence.
fn outline(data: &tiny_skia_path::Path, transform: Transform) -> PathData {
    PathData {
        segments: data
            .segments()
            .map(|segment| match segment {
                tiny_skia_path::PathSegment::MoveTo(p) => {
                    let p = transform.transform_point(riode_core::foundation::Point::new(p.x, p.y));
                    Segment::MoveTo(p.x, p.y)
                }
                tiny_skia_path::PathSegment::LineTo(p) => {
                    let p = transform.transform_point(riode_core::foundation::Point::new(p.x, p.y));
                    Segment::LineTo(p.x, p.y)
                }
                tiny_skia_path::PathSegment::QuadTo(a, b) => {
                    let a = transform.transform_point(riode_core::foundation::Point::new(a.x, a.y));
                    let b = transform.transform_point(riode_core::foundation::Point::new(b.x, b.y));
                    Segment::QuadTo(a.x, a.y, b.x, b.y)
                }
                tiny_skia_path::PathSegment::CubicTo(a, b, c) => {
                    let a = transform.transform_point(riode_core::foundation::Point::new(a.x, a.y));
                    let b = transform.transform_point(riode_core::foundation::Point::new(b.x, b.y));
                    let c = transform.transform_point(riode_core::foundation::Point::new(c.x, c.y));
                    Segment::CubicTo(a.x, a.y, b.x, b.y, c.x, c.y)
                }
                tiny_skia_path::PathSegment::Close => Segment::Close,
            })
            .collect(),
    }
}

/// `usvg`'s matrix as ours. SVG states `a b c d e f`; tiny-skia names the same six `sx kx ky sy tx ty`,
/// so the two off-diagonals cross over here and nowhere else.
fn affine(transform: usvg::Transform) -> Transform {
    Transform {
        a: transform.sx,
        b: transform.ky,
        c: transform.kx,
        d: transform.sy,
        tx: transform.tx,
        ty: transform.ty,
    }
}

/// A fill as a colour, folding the paint order the two halves disagree about: `opacity` multiplies the
/// colour's own alpha, and a gradient or pattern is not a colour at all.
fn paint_of(fill: &usvg::Fill) -> Option<Color> {
    let colour = colour_of(fill.paint())?;
    Some(with_alpha(colour, fill.opacity().get()))
}

/// The stroke, its every length scaled by the transform it was drawn through.
///
/// A stroke width is a length *in the path's own units*, and the geometry has just been multiplied by
/// the node's transform — so the pen is multiplied with it, or a `<g transform="scale(2)">` would draw
/// a shape twice the size with a pen half as thick relative to it.
fn stroke_of(stroke: &usvg::Stroke, transform: Transform) -> Option<PathStroke> {
    let colour = with_alpha(colour_of(stroke.paint())?, stroke.opacity().get());
    let mut ours = PathStroke::new(stroke.width().get(), colour);
    ours.cap = cap_of(stroke.linecap());
    ours.join = join_of(stroke.linejoin());
    if let Some(dash) = stroke.dasharray() {
        ours.dash_from(dash);
        ours = ours.dash_offset(stroke.dashoffset());
    }
    Some(ours.scaled(transform.extent()))
}

/// A paint that is a colour. A gradient or a pattern answers `None` — see the crate docs: it is a scene
/// capability this crate does not have, not a parse failure.
fn colour_of(paint: &usvg::Paint) -> Option<Color> {
    match paint {
        // A `usvg` colour is opaque; its alpha lives on the fill's or stroke's own opacity, which the
        // caller folds in. Stating it here would be the same number in two places.
        usvg::Paint::Color(c) => Some(Color {
            r: f32::from(c.red) / 255.0,
            g: f32::from(c.green) / 255.0,
            b: f32::from(c.blue) / 255.0,
            a: 1.0,
        }),
        usvg::Paint::LinearGradient(_)
        | usvg::Paint::RadialGradient(_)
        | usvg::Paint::Pattern(_) => None,
    }
}

fn with_alpha(colour: Color, opacity: f32) -> Color {
    Color {
        a: colour.a * opacity.clamp(0.0, 1.0),
        ..colour
    }
}

fn cap_of(cap: usvg::LineCap) -> riode_core::foundation::path::Cap {
    match cap {
        usvg::LineCap::Butt => riode_core::foundation::path::Cap::Butt,
        usvg::LineCap::Round => riode_core::foundation::path::Cap::Round,
        usvg::LineCap::Square => riode_core::foundation::path::Cap::Square,
    }
}

/// `stroke-linejoin` as the ribbon's join. The whole of a vendored icon set says `round`, and a mitred
/// corner is the visible difference between the vendor's mark and a copy of it.
fn join_of(join: usvg::LineJoin) -> riode_core::foundation::path::Join {
    match join {
        usvg::LineJoin::Miter | usvg::LineJoin::MiterClip => riode_core::foundation::path::Join::Miter,
        usvg::LineJoin::Round => riode_core::foundation::path::Join::Round,
        usvg::LineJoin::Bevel => riode_core::foundation::path::Join::Bevel,
    }
}

#[cfg(test)]
#[path = "parse_tests.rs"]
mod parse_tests;
