// Responsibility: The shape catalogue — the fifteen marks the picker offers and the board stores.

use riode::foundation::Mask;
use riode::paint::props::{fill, mask};
use riode::paint::{MaskBox, MaskEllipse, MaskInset, MaskPolygon, MaskStroke};
use riode::prelude::*;

/// The pen's weight, as a percentage of the mark's short side.
///
/// A percentage rather than a length because a mask has no size of its own: the mark is drawn from its
/// own box, so a pen stated in points would be a hairline on a 40-point picker cell and a slab on a
/// 220-unit canvas shape. 1.4% of 220 is the three units this catalogue drew before it was coverage.
const PEN: f32 = 1.4;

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
    /// The mark's silhouette, as coverage: percentages of a 100-unit box.
    ///
    /// Every mark is one masked surface — a single quad whose fragment shader holds the outline — so
    /// nothing about a shape is geometry: no `PathData` to parse, no triangles to tessellate, nothing
    /// to upload when the camera moves, and an edge that is analytic coverage rather than a triangle's.
    /// The percentages are the corner numbers the catalogue used to carry as a `d` string, and the two
    /// agree exactly: a `<vec>` painted its path in its own units and needed a scale to fit the box,
    /// while a percent corner *is* its box.
    ///
    /// What each mark costs is a stage of the mask's chain:
    ///
    /// - `polygon(…)` for the straight-sided marks, one stage whatever the corner count.
    /// - `box(30%)` and `ellipse` for the rounded ones, whose corner is a fraction of the box.
    /// - `stroke(width, …)` for the three the pen draws — and the curve is the cubic its `d` string
    ///   held, subdivided into the polyline a pen measures distance to.
    /// - `inset(…)` for the bubble's body: a rounded box that stops 18% above the box's bottom, so its
    ///   tail has somewhere to hang from.
    pub fn silhouette(self) -> Mask {
        match self {
            Self::Line => pen(&[(0.0, 100.0), (100.0, 0.0)]),
            Self::Arrow => Mask::new(MaskStroke::new(PEN, [(0.0, 100.0), (100.0, 0.0)]))
                .union(MaskStroke::new(PEN, [(58.0, 0.0), (100.0, 0.0), (100.0, 42.0)])),
            Self::Curve => pen(&bow()),
            Self::Square => corners(&[(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)]),
            // `box(30%)`, not `box(60)`: the path drew a 30-of-100 corner, and a radius that is a
            // fraction of the box is the only form that keeps that proportion through a resize.
            Self::RoundSquare => Mask::new(MaskBox::relative(30.0)),
            Self::Circle => Mask::new(MaskEllipse::new()),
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
            // A body that stops where its tail begins, then the tail: a rounded box and a triangle are
            // two shapes, and a silhouette is allowed to be a union of them.
            Self::Bubble => Mask::new(MaskInset::new([0.0, 0.0, 18.0, 0.0]).radius(15.0))
                .union(MaskPolygon::new([(50.0, 82.0), (24.0, 100.0), (24.0, 82.0)])),
            // The fold is what the fill never showed: that second subpath was an open line, and a
            // filled path has nothing to put in one.
            Self::Document => {
                corners(&[(12.0, 0.0), (68.0, 0.0), (100.0, 34.0), (100.0, 100.0), (12.0, 100.0)])
            }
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
        }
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

/// A polygonal mark from its corners, in percent of the box.
fn corners(points: &[(f32, f32)]) -> Mask {
    Mask::new(MaskPolygon::new(points.iter().copied()))
}

/// The pen along `points`.
fn pen(points: &[(f32, f32)]) -> Mask {
    Mask::new(MaskStroke::new(PEN, points.iter().copied()))
}

/// The bowed mark's cubic, as the polyline a pen measures distance to.
///
/// `M 0 100 C 0 26 100 74 100 0` — its own four control points, sampled finely enough that the chord
/// error is a thousandth of the box, well inside the coverage ramp at any zoom this canvas reaches. A
/// cubic in the mask vocabulary would be a second body for a shape the pen already draws, so the
/// subdivision belongs to the caller, and this is the caller.
fn bow() -> Vec<(f32, f32)> {
    // The stage's ceiling is a lane budget, not a quality one: 24 points is twelve uniform lanes, so
    // the curve is sampled to fit it. Twenty-three segments leave a chord error of about a fortieth of
    // a percent of the box — well under the coverage ramp, at any zoom.
    const STEPS: usize = 23;
    let controls = [(0.0, 100.0), (0.0, 26.0), (100.0, 74.0), (100.0, 0.0)];
    (0..=STEPS)
        .map(|step| {
            let t = step as f32 / STEPS as f32;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            let x = a * controls[0].0 + b * controls[1].0 + c * controls[2].0 + d * controls[3].0;
            let y = a * controls[0].1 + b * controls[1].1 + c * controls[2].1 + d * controls[3].1;
            (x, y)
        })
        .collect()
}

/// One mark at one size, in the shared shape blue.
#[component]
pub fn ShapeMark(kind: ShapeKind, w: f32, h: f32, tint: Color) -> impl IntoElement {
    MaskedMark(w, h, tint, kind.silhouette())
}

/// A silhouette, as one masked surface.
///
/// The whole of what a shape costs the renderer: a quad, its paint, and the coverage stages that are
/// its outline. There is no transform to state, because a percentage corner is already relative to the
/// box, and nothing on the CPU holds the shape's geometry at all.
#[component]
fn MaskedMark(w: f32, h: f32, ink: Color, cut: Mask) -> impl IntoElement {
    view! {
        <g w=w h=h fill=ink mask=cut />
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
