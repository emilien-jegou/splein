// Responsibility: A region a placed box can be kept inside, with the geometry every reading uses.

//! Two boundaries exist: the window, and another box's rect.
//!
//! The window is not a handle. A handle is an *identity* — a generational node id, a listener table,
//! an axes store — and the surface has none of those; it is geometry and nothing else. Making it an
//! `ElementRef` would have made every method on that type answer "unless this is the window", which is
//! how a good type stops being one.
//!
//! So the generalisation is here instead: **a boundary is a rect, and it exposes the same readings a
//! box does.** `Boundary::WINDOW.right()` is a `Coord`; `panel.right()` is a `Coord`; a placement that
//! takes one takes the other, and `within` is one word with one meaning rather than a `"window"` mode.

use super::place::{Coord, Edge, Extent};
use super::ElementRef;

/// A region a placed box can be kept inside.
#[derive(Clone)]
pub enum Boundary {
    /// The window's usable rect: the surface everything is painted on.
    Window,
    /// Another box's rect, read through the handle that names it.
    Box(ElementRef),
}

impl Boundary {
    /// The window, the one boundary that exists exactly once.
    pub const WINDOW: Boundary = Boundary::Window;

    /// The box a reading here would have to be ordered against.
    ///
    /// `None` for the window, which is measured by the frame rather than by a box — so a placement
    /// inside it has no dependency to order and cannot be part of a cycle.
    pub(crate) fn source(&self) -> Option<crate::tree::NodeId> {
        match self {
            Boundary::Window => None,
            Boundary::Box(of) => of.node_id(),
        }
    }

    /// The boundary's leading horizontal edge.
    pub fn left(&self) -> Coord {
        self.coordinate(Edge::Left)
    }

    /// The boundary's trailing horizontal edge.
    pub fn right(&self) -> Coord {
        self.coordinate(Edge::Right)
    }

    /// The boundary's leading vertical edge.
    pub fn top(&self) -> Coord {
        self.coordinate(Edge::Top)
    }

    /// The boundary's trailing vertical edge.
    pub fn bottom(&self) -> Coord {
        self.coordinate(Edge::Bottom)
    }

    /// The middle of the boundary, horizontally.
    pub fn center_x(&self) -> Coord {
        self.coordinate(Edge::CenterX)
    }

    /// The middle of the boundary, vertically.
    pub fn center_y(&self) -> Coord {
        self.coordinate(Edge::CenterY)
    }

    /// How wide the boundary is.
    pub fn width(&self) -> Extent {
        match self {
            Boundary::Window => Extent::on_surface(Edge::Width),
            Boundary::Box(of) => Extent::of(of.clone(), Edge::Width),
        }
    }

    /// How tall the boundary is.
    pub fn height(&self) -> Extent {
        match self {
            Boundary::Window => Extent::on_surface(Edge::Height),
            Boundary::Box(of) => Extent::of(of.clone(), Edge::Height),
        }
    }

    /// One of the six coordinates, from whichever source this boundary is.
    fn coordinate(&self, edge: Edge) -> Coord {
        match self {
            Boundary::Window => Coord::on_surface(edge),
            Boundary::Box(of) => Coord::of(of.clone(), edge),
        }
    }
}

/// A boundary in a log is which region it names, not which pointer holds it.
impl std::fmt::Debug for Boundary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Boundary::Window => f.write_str("window"),
            Boundary::Box(of) => write!(f, "box {:?}", of.node_id()),
        }
    }
}

/// Two boundaries are the same region when they name the same box — compared by *node identity*, the
/// rule a reading already follows: two handles bound to one box are one region.
impl PartialEq for Boundary {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Boundary::Window, Boundary::Window) => true,
            (Boundary::Box(left), Boundary::Box(right)) => left.node_id() == right.node_id(),
            _ => false,
        }
    }
}

/// A handle is a boundary: "keep this inside that box" needs no wrapper at the call site.
impl From<ElementRef> for Boundary {
    fn from(of: ElementRef) -> Self {
        Boundary::Box(of)
    }
}
