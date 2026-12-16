// Responsibility: The shape catalogue — the fifteen marks the picker offers and the board stores.

use riode::prelude::*;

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
            Self::Line => "M 14 86 L 86 14",
            Self::Arrow => "M 16 84 L 84 16 L 52 16 M 84 16 L 84 48",
            Self::Curve => "M 16 84 C 16 30 60 16 84 16",
            Self::Square => "M 8 8 L 92 8 L 92 92 L 8 92 Z",
            Self::RoundSquare => {
                "M 34 8 L 66 8 Q 92 8 92 34 L 92 66 Q 92 92 66 92 L 34 92 Q 8 92 8 66 L 8 34 Q 8 8 34 8 Z"
            }
            // Four cubics, not two arcs: the parser refuses `A` by name, and the 0.5523 factor is
            // the standard circle-to-cubic approximation. `draw_paths` is the gate that caught this.
            Self::Circle => {
                "M 94 50 C 94 74.3 74.3 94 50 94 C 25.7 94 6 74.3 6 50 C 6 25.7 25.7 6 50 6 C 74.3 6 94 25.7 94 50 Z"
            }
            Self::Triangle => "M 50 8 L 94 92 L 6 92 Z",
            Self::RightTriangle => "M 10 8 L 10 92 L 92 92 Z",
            Self::ArrowRight => "M 8 38 L 58 38 L 58 16 L 92 50 L 58 84 L 58 62 L 8 62 Z",
            Self::DoubleArrow => {
                "M 6 50 L 30 22 L 30 40 L 70 40 L 70 22 L 94 50 L 70 78 L 70 60 L 30 60 L 30 78 Z"
            }
            Self::Diamond => "M 50 6 L 94 50 L 50 94 L 6 50 Z",
            Self::Bubble => {
                "M 16 10 L 84 10 Q 94 10 94 22 L 94 62 Q 94 74 84 74 L 46 74 L 26 92 L 26 74 L 16 74 Q 6 74 6 62 L 6 22 Q 6 10 16 10 Z"
            }
            Self::Document => "M 18 8 L 62 8 L 82 30 L 82 92 L 18 92 Z M 62 8 L 62 30 L 82 30",
            Self::Pentagon => "M 50 6 L 94 40 L 78 92 L 22 92 L 6 40 Z",
            Self::Star => {
                "M 50 6 L 62 38 L 96 40 L 70 62 L 78 96 L 50 76 L 22 96 L 30 62 L 4 40 L 38 38 Z"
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
#[component]
pub fn ShapeMark(kind: ShapeKind, w: f32, h: f32, tint: Color) -> impl IntoElement {
    let d = kind.path();
    if kind.stroked() {
        view! {
            <vec w=w h=h d=d stroke=(w.min(h) * 0.028, tint) />
        }
    } else {
        view! {
            <vec w=w h=h d=d fill=tint />
        }
    }
}

/// A shape on the board: what it is and where, in world units.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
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
    /// A shape of `kind` centred on a world point.
    pub fn at(kind: ShapeKind, x: f64, y: f64) -> Self {
        let (w, h) = kind.extent();
        Self {
            kind,
            x: x - w * 0.5,
            y: y - h * 0.5,
            w,
            h,
        }
    }

    /// Whether `point` falls inside this shape's box, in world units.
    pub fn holds(&self, point: WorldPoint) -> bool {
        point.x >= self.x
            && point.x <= self.x + self.w
            && point.y >= self.y
            && point.y <= self.y + self.h
    }
}

/// The board's opening composition: a small scene that shows what the surface can hold.
pub fn seed() -> Vec<Placed> {
    vec![
        Placed {
            kind: ShapeKind::Document,
            x: -330.0,
            y: -210.0,
            w: 190.0,
            h: 240.0,
        },
        Placed {
            kind: ShapeKind::RoundSquare,
            x: -60.0,
            y: -190.0,
            w: 210.0,
            h: 210.0,
        },
        Placed {
            kind: ShapeKind::Circle,
            x: 230.0,
            y: -160.0,
            w: 190.0,
            h: 190.0,
        },
        Placed {
            kind: ShapeKind::Arrow,
            x: -300.0,
            y: 90.0,
            w: 200.0,
            h: 200.0,
        },
        Placed {
            kind: ShapeKind::Star,
            x: -20.0,
            y: 60.0,
            w: 200.0,
            h: 200.0,
        },
        Placed {
            kind: ShapeKind::Bubble,
            x: 240.0,
            y: 80.0,
            w: 240.0,
            h: 190.0,
        },
    ]
}
