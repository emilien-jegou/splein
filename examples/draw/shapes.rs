// Responsibility: The shape catalogue — the fifteen marks the picker offers and the board stores.

use riode::foundation::path::{Cap, PathData};
use riode::foundation::Mask;
use riode::paint::props::{fill, mask};
use riode::paint::{MaskBox, MaskEllipse, MaskPolygon};
use riode::prelude::*;

use super::art;

/// A stroked mark's weight, in world units — constant as the box is dragged, like a pen.
const LINE_WEIGHT: f32 = 3.0;

/// One shape the demo can place.
///
/// The catalogue is one table because two surfaces read it: the picker draws every mark, and the
/// board draws the one a board holds. A second list would let a shape be placeable and not
/// draggable, or drawn differently in each place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    /// A straight stroke.
    Line,
    /// A stroke with a head.
    Arrow,
    /// A bowed stroke.
    Curve,
    /// A square.
    Square,
    /// A square with rounded corners.
    RoundSquare,
    /// A circle.
    Circle,
    /// An isosceles triangle.
    Triangle,
    /// A right triangle.
    RightTriangle,
    /// A filled arrow to the right.
    ArrowRight,
    /// A double-headed arrow.
    DoubleArrow,
    /// A diamond.
    Diamond,
    /// A speech bubble.
    Bubble,
    /// A page with a folded corner.
    Document,
    /// A pentagon.
    Pentagon,
    /// A five-point star.
    Star,
}

/// Every shape, in the order the picker shows them.
pub const ALL: [ShapeKind; 15] = [
    ShapeKind::Line,
    ShapeKind::Arrow,
    ShapeKind::Curve,
    ShapeKind::Square,
    ShapeKind::RoundSquare,
    ShapeKind::Circle,
    ShapeKind::Triangle,
    ShapeKind::RightTriangle,
    ShapeKind::ArrowRight,
    ShapeKind::DoubleArrow,
    ShapeKind::Diamond,
    ShapeKind::Bubble,
    ShapeKind::Document,
    ShapeKind::Pentagon,
    ShapeKind::Star,
];

impl ShapeKind {
    /// The mark, drawn in a 100 × 100 unit box.
    pub fn path(self) -> &'static str {
        match self {
            Self::Line => "M 0 100 L 100 0",
            Self::Arrow => "M 0 100 L 100 0 M 58 0 L 100 0 L 100 42",
            Self::Curve => "M 0 100 C 0 26 100 74 100 0",
            Self::Square => "M 0 0 L 100 0 L 100 100 L 0 100 Z",
            Self::RoundSquare => {
                "M 30 0 L 70 0 Q 100 0 100 30 L 100 70 Q 100 100 70 100 L 30 100 Q 0 100 0 70 L 0 30 Q 0 0 30 0 Z"
            }
            // Four cubics, not two arcs: the parser refuses `A` by name, and the 0.5523 factor is
            // the standard circle-to-cubic approximation. `draw_paths` is the gate that caught this.
            Self::Circle => {
                "M 100 50 C 100 77.6 77.6 100 50 100 C 22.4 100 0 77.6 0 50 C 0 22.4 22.4 0 50 0 C 77.6 0 100 22.4 100 50 Z"
            }
            Self::Triangle => "M 50 0 L 100 100 L 0 100 Z",
            Self::RightTriangle => "M 0 0 L 0 100 L 100 100 Z",
            Self::ArrowRight => "M 0 34 L 56 34 L 56 0 L 100 50 L 56 100 L 56 66 L 0 66 Z",
            Self::DoubleArrow => {
                "M 0 50 L 28 12 L 28 34 L 72 34 L 72 12 L 100 50 L 72 88 L 72 66 L 28 66 L 28 88 Z"
            }
            Self::Diamond => "M 50 0 L 100 50 L 50 100 L 0 50 Z",
            Self::Bubble => {
                "M 14 0 L 86 0 Q 100 0 100 16 L 100 66 Q 100 82 86 82 L 50 82 L 24 100 L 24 82 L 14 82 Q 0 82 0 66 L 0 16 Q 0 0 14 0 Z"
            }
            Self::Document => "M 12 0 L 68 0 L 100 34 L 100 100 L 12 100 Z M 68 0 L 68 34 L 100 34",
            Self::Pentagon => "M 50 0 L 100 38 L 81 100 L 19 100 L 0 38 Z",
            Self::Star => {
                "M 50 0 L 64 35 L 100 38 L 72 62 L 80 100 L 50 78 L 20 100 L 28 62 L 0 38 L 36 35 Z"
            }
        }
    }

    /// Whether the mark is a line rather than a silhouette.
    ///
    /// A stroked mark is what a pen draws; a filled one is what a shape tool fills. The two are not
    /// interchangeable, which is why the catalogue says which each mark is instead of guessing from
    /// its path.
    pub fn stroked(self) -> bool {
        matches!(self, Self::Line | Self::Arrow | Self::Curve)
    }

    /// The name a label or a diagnostic shows.
    pub fn name(self) -> &'static str {
        match self {
            Self::Line => "Line",
            Self::Arrow => "Arrow",
            Self::Curve => "Curve",
            Self::Square => "Square",
            Self::RoundSquare => "Rounded square",
            Self::Circle => "Circle",
            Self::Triangle => "Triangle",
            Self::RightTriangle => "Right triangle",
            Self::ArrowRight => "Arrow",
            Self::DoubleArrow => "Double arrow",
            Self::Diamond => "Diamond",
            Self::Bubble => "Speech bubble",
            Self::Document => "Document",
            Self::Pentagon => "Pentagon",
            Self::Star => "Star",
        }
    }

    /// The mark's silhouette as coverage, for the marks whose outline a mask can state.
    ///
    /// The corners are the same numbers as the path's, in percent of the box, and that equality is
    /// exact rather than approximate: [`art::fit`] maps an authored path's bounds corner to corner,
    /// and a percent corner is that same mapping with the box as the unit. So the mask draws the mark
    /// the path drew, and it draws it for one quad and a uniform — nothing to tessellate, nothing to
    /// upload when the camera moves, and an edge that is analytic coverage instead of a triangle's.
    ///
    /// `None` is not a gap in the catalogue: a stroked mark needs a capsule's distance rather than a
    /// polygon's, and a mark whose corners the artwork rounds (`RoundSquare`, `Bubble`, `Document`'s
    /// fold) would have its curves squared by a polygon. A proportional corner radius — `box(30%)` —
    /// is what makes the rounded ones expressible, and it is not in the vocabulary yet.
    pub fn silhouette(self) -> Option<Mask> {
        let corners = |points: &[(f32, f32)]| Mask::new(MaskPolygon::new(points.iter().copied()));
        Some(match self {
            Self::Square => corners(&[(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)]),
            Self::Circle => Mask::new(MaskEllipse::new()),
            // `box(30%)`, not `box(60)`: the path draws a 30-of-100 corner, and a radius that is a
            // fraction of the box is the only form that keeps that proportion when the shape is
            // dragged wider or the canvas zooms.
            Self::RoundSquare => Mask::new(MaskBox::relative(30.0)),
            Self::Triangle => corners(&[(50.0, 0.0), (100.0, 100.0), (0.0, 100.0)]),
            Self::RightTriangle => corners(&[(0.0, 0.0), (0.0, 100.0), (100.0, 100.0)]),
            Self::ArrowRight => corners(&[
                (0.0, 34.0),
                (56.0, 34.0),
                (56.0, 0.0),
                (100.0, 50.0),
                (56.0, 100.0),
                (56.0, 66.0),
                (0.0, 66.0),
            ]),
            Self::DoubleArrow => corners(&[
                (0.0, 50.0),
                (28.0, 12.0),
                (28.0, 34.0),
                (72.0, 34.0),
                (72.0, 12.0),
                (100.0, 50.0),
                (72.0, 88.0),
                (72.0, 66.0),
                (28.0, 66.0),
                (28.0, 88.0),
            ]),
            Self::Diamond => corners(&[(50.0, 0.0), (100.0, 50.0), (50.0, 100.0), (0.0, 50.0)]),
            Self::Pentagon => corners(&[
                (50.0, 0.0),
                (100.0, 38.0),
                (81.0, 100.0),
                (19.0, 100.0),
                (0.0, 38.0),
            ]),
            Self::Star => corners(&[
                (50.0, 0.0),
                (64.0, 35.0),
                (100.0, 38.0),
                (72.0, 62.0),
                (80.0, 100.0),
                (50.0, 78.0),
                (20.0, 100.0),
                (28.0, 62.0),
                (0.0, 38.0),
                (36.0, 35.0),
            ]),
            Self::Line | Self::Arrow | Self::Curve | Self::Bubble | Self::Document => return None,
        })
    }

    /// A placed shape's default extent, in world units.
    ///
    /// Stated per kind because a line wants to be wider than it is tall and a circle wants to stay
    /// round: placing every shape on one square is what makes a new shape look stretched.
    pub fn extent(self) -> (f64, f64) {
        match self {
            Self::Line | Self::Arrow | Self::Curve => (220.0, 220.0),
            Self::ArrowRight | Self::DoubleArrow => (240.0, 150.0),
            Self::Bubble => (240.0, 190.0),
            Self::Document => (190.0, 240.0),
            _ => (200.0, 200.0),
        }
    }
}

/// One mark at one size, in the shared shape blue.
///
/// The path is authored in a 100-unit box and *scaled* into the box it is given: a `<vec>` paints in
/// its own units, so without [`fit`] a shape would stay the size it was drawn while its box grew —
/// which is exactly what a canvas cannot have. A stroked mark states its weight in box units and
/// divides by the scale, so a line stays a line when the box is dragged wide.
#[component]
pub fn ShapeMark(kind: ShapeKind, w: f32, h: f32, tint: Color) -> impl IntoElement {
    // A silhouette is a coverage field rather than geometry: one quad whose shader holds the outline,
    // with no transform to state because a percent corner is already relative to the box the mark is
    // in — which is the whole point, since the box is the size the user drags it to. The marks a mask
    // cannot state keep their path: a stroke is a capsule's distance rather than a polygon's, and a
    // rounded corner would be squared by straight edges. What those cost is on
    // `roadmap/coverage-shapes.md`'s second item.
    match kind.silhouette() {
        Some(cut) => MaskedMark(w, h, tint, cut),
        None => PathMark(kind, w, h, tint),
    }
}

/// A silhouette, as one masked surface.
#[component]
fn MaskedMark(w: f32, h: f32, ink: Color, cut: Mask) -> impl IntoElement {
    view! {
        <g w=w h=h fill=ink mask=cut />
    }
}

/// The marks a mask cannot state, drawn as paths.
#[component]
fn PathMark(kind: ShapeKind, w: f32, h: f32, tint: Color) -> impl IntoElement {
    let path = PathData::parse(kind.path()).expect("the catalogue parses; `draw_paths` is the gate");
    let transform = art::fit(&path, w, h);
    // The scale rides on a wrapper: a `<vec>` is a leaf and has no transform of its own. The
    // wrapper's box is the vec's box, which is what `art::fit` corrects the engine's centre-based
    // scale for.
    if kind.stroked() {
        let weight = art::stroke_width(art::fit_scale(&path, w), LINE_WEIGHT);
        let ink = PathStroke::new(weight, tint).capped(Cap::Round);
        view! {
            <g w=w h=h transform=transform>
                <vec w=w h=h d={kind.path()} stroke=ink />
            </g>
        }
    } else {
        view! {
            <g w=w h=h transform=transform>
                <vec w=w h=h d={kind.path()} fill=tint />
            </g>
        }
    }
}

/// A shape on the board: what it is and where, in world units.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// What makes this shape this shape, for the keyed list that draws the board.
    ///
    /// Not the position: a drag changes that ten times a second, and a list keyed by where a shape is
    /// would rebuild the row — and its path — on every step. Not the index either: the board is a
    /// list a shape can leave from the middle, and an index-keyed row would inherit its neighbour's
    /// state when that happened.
    pub id: u64,
    /// The mark.
    pub kind: ShapeKind,
    /// Left edge, in world units.
    pub x: f64,
    /// Top edge, in world units.
    pub y: f64,
    /// Extent along the horizontal axis.
    pub w: f64,
    /// Extent along the vertical axis.
    pub h: f64,
}

impl Placed {
    /// A shape of `kind`, `id`-th of its board, centred on a world point.
    pub fn at(id: u64, kind: ShapeKind, x: f64, y: f64) -> Self {
        let (w, h) = kind.extent();
        Self {
            id,
            kind,
            x: x - w * 0.5,
            y: y - h * 0.5,
            w,
            h,
        }
    }
}
