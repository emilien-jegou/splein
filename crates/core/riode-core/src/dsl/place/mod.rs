// Responsibility: A coordinate or an extent that follows another box instead of stating a number.

//! Two facts decide where a positioned box lands: which coordinate, and where the number comes
//! from. `Coord` and `Extent` are that number when its source is a box rather than a literal — a
//! *deferred* reading, carrying the handle it came from.
//!
//! Carrying the handle is the whole point. A prop holding a `Coord` names the box it reads, so the
//! layout pass can order the two boxes inside one pass and report a cycle instead of resolving it
//! one frame at a time. The same read written as a closure would hide the edge: `frame`'s
//! `publish_geometry` fills the snapshot at the *end* of a pass, so a closure is always one frame
//! behind and a cycle becomes an endless drift rather than an incident.
//!
//! The two types are one mechanism split by kind, because a coordinate is not a length. An inset
//! takes a `Coord`, a dimension takes an `Extent`, and swapping them is a type error at the call
//! site rather than a box forty pixels wide.
//!
//! [`Coord::value`] is the escape hatch for a caller that wants the number now. It answers `None`
//! while the box it names has not been measured — the honest answer, and the one a layout must not
//! replace with a zero: a zero is a position, and "not measured" is not.
//!
//! Where the number is *read* is the second half of the mechanism. The layout pass owns the boxes,
//! so it supplies a [`Reads`] reader — the live tree for a box's edge, the surface rectangle for the
//! window's — and a followed coordinate resolves in the pass that measures its target, with no frame
//! of lag. The published snapshot is the other reader, and it is what [`Coord::value`] answers with
//! outside a layout: the two agree, one is just asked earlier.

use super::super::foundation::{Point, ResolvedRect};
use crate::tree::NodeId;

mod insets;
pub use insets::Insets;
use super::element_ref::ElementRef;
use crate::reactive::prop::{IntoProp, Prop};

/// Which part of a box a reading names.
///
/// Eight facts, and two types read them: the six *coordinates* (`Left`…`CenterY`) are positions on
/// an axis, the two *extents* (`Width`, `Height`) are sizes along one. The split is why `Coord` and
/// `Extent` exist rather than one `f32`-shaped value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    /// The box's leading edge on the horizontal axis.
    Left,
    /// The box's trailing edge on the horizontal axis.
    Right,
    /// The box's leading edge on the vertical axis.
    Top,
    /// The box's trailing edge on the vertical axis.
    Bottom,
    /// The middle of the box horizontally.
    CenterX,
    /// The middle of the box vertically.
    CenterY,
    /// How wide the box was measured.
    Width,
    /// How tall the box was measured.
    Height,
}

impl Edge {
    /// Which component of a coordinate space's origin this edge is measured from.
    ///
    /// A horizontal edge is a distance from the origin's `x`, a vertical one from its `y`, and an
    /// extent is measured from neither — which is why this answers zero for the two sizes rather
    /// than pretending an origin applies to them.
    fn origin(self, origin: Point) -> f32 {
        match self {
            Edge::Left | Edge::Right | Edge::CenterX => origin.x,
            Edge::Top | Edge::Bottom | Edge::CenterY => origin.y,
            Edge::Width | Edge::Height => 0.0,
        }
    }

    /// The number this edge reads out of a measured box.
    fn of(self, rect: ResolvedRect) -> f32 {
        match self {
            Edge::Left => rect.x,
            Edge::Right => rect.x + rect.width,
            Edge::Top => rect.y,
            Edge::Bottom => rect.y + rect.height,
            Edge::CenterX => rect.x + rect.width * 0.5,
            Edge::CenterY => rect.y + rect.height * 0.5,
            Edge::Width => rect.width,
            Edge::Height => rect.height,
        }
    }
}

/// What a reading is measured against, both in window coordinates: the rect of a box, and the rect of
/// the surface it is all painted on.
///
/// Two answers in one value because a reading needs exactly one of them and the layout pass has both
/// at hand. The pass supplies one backed by the tree it is placing, which is what makes a coordinate
/// that follows a sibling resolve **in the same pass** as the box it names; outside a layout the same
/// question is answered by the published snapshot. Both produce a window rect, so a placement reads
/// identically either way and only the freshness differs.
#[derive(Clone, Copy)]
pub(crate) struct Reads<'a> {
    /// One box's rect, by its handle.
    pub(crate) node: &'a dyn Fn(&ElementRef) -> Option<ResolvedRect>,
    /// The window's usable rect — the surface every box is painted on, which exists once and has no
    /// handle because it has no identity of its own.
    pub(crate) surface: ResolvedRect,
}

/// Where a reading's number comes from: a literal, one edge of a box, or one edge of the surface.
#[derive(Clone)]
enum Base {
    /// A number the author wrote.
    Stated(f32),
    /// An edge of a box, read whenever the value is asked for.
    Followed { of: ElementRef, edge: Edge },
    /// An edge of the window: the one box that exists once, so it needs no handle.
    ///
    /// A source of its own rather than a magic `ElementRef`, because a handle is an *identity* — a
    /// generational node id, a listener table, an axes store — and the surface has none of that. It is
    /// geometry and nothing else, which is exactly what a reading asks for.
    Surface(Edge),
}

impl std::fmt::Debug for Base {
    /// Names the fact, not the handle: a reading's identity in a log is which edge of which node.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Base::Stated(value) => write!(f, "stated({value})"),
            Base::Followed { of, edge } => write!(f, "{edge:?} of {:?}", of.node_id()),
            Base::Surface(edge) => write!(f, "{edge:?} of the window"),
        }
    }
}

impl Base {
    /// Whether two readings name the same fact.
    ///
    /// Compared by *node identity*, not by pointer: two handles bound to one box publish the same
    /// geometry, so a style that was rebuilt with a fresh handle is not a style that changed.
    fn same_as(&self, other: &Self) -> bool {
        match (self, other) {
            (Base::Stated(left), Base::Stated(right)) => left == right,
            (
                Base::Followed { of: left_of, edge: left_edge },
                Base::Followed { of: right_of, edge: right_edge },
            ) => left_edge == right_edge && left_of.node_id() == right_of.node_id(),
            (Base::Surface(left), Base::Surface(right)) => left == right,
            _ => false,
        }
    }

    /// The box this reading follows, when it follows one.
    ///
    /// The handle itself rather than a rect: the layout pass orders boxes by this edge, and an
    /// answer already resolved would have thrown the edge away.
    fn source(&self) -> Option<NodeId> {
        match self {
            Base::Stated(_) => None,
            Base::Followed { of, .. } => of.node_id(),
            Base::Surface(_) => None,
        }
    }

    /// The number now, or `None` while the box has not been measured.
    fn value(&self) -> Option<f32> {
        match self {
            Base::Stated(value) => Some(*value),
            Base::Followed { of, edge } => of.rect().map(|rect| edge.of(rect)),
            // The window is not published into the snapshot — it is the container the snapshot's
            // coordinates are in — so outside a layout a surface reading answers "not measured",
            // which is the same honest answer an unbound handle gives.
            Base::Surface(_) => None,
        }
    }

    /// The number in a space whose origin is `origin`, read through `read`.
    ///
    /// A stated number is already in the space the author writes in — a parent-local inset — so it
    /// passes through. A followed one is read in **window** coordinates, because that is the space
    /// a measured box publishes, and is therefore the only one that needs converting. Two spaces,
    /// one rule: an inset is always parent-local, and a reading is moved into it.
    fn value_in(&self, origin: Point, read: Reads<'_>) -> Option<f32> {
        match self {
            Base::Stated(value) => Some(*value),
            Base::Followed { of, edge } => {
                let rect = (read.node)(of)?;
                Some(edge.of(rect) - edge.origin(origin))
            }
            Base::Surface(edge) => Some(edge.of(read.surface) - edge.origin(origin)),
        }
    }
}

/// Declares one reading type: a `Coord` and an `Extent` differ in nothing but which props accept
/// them, so they are one shape written once.
macro_rules! reading {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone)]
        pub struct $name {
            base: Base,
            /// Added to whatever the base reads, so `trigger.right() - 8.0` stays one edge and one
            /// number rather than becoming a new coordinate the engine cannot trace back.
            shift: f32,
        }

        impl $name {
            /// A reading of a number the author wrote: `left={40.0}` is this.
            pub fn stated(value: f32) -> Self {
                Self {
                    base: Base::Stated(value),
                    shift: 0.0,
                }
            }

            /// A reading of one edge of `of`. Called by the handle's own accessors, which is why
            /// the edge is not a caller-facing spelling.
            pub(crate) fn of(of: ElementRef, edge: Edge) -> Self {
                Self {
                    base: Base::Followed { of, edge },
                    shift: 0.0,
                }
            }

            /// A reading of one edge of the window. Called by [`crate::dsl::boundary::Boundary`],
            /// so `WINDOW.right()` is a reading in the same vocabulary as `trigger.right()`.
            pub(crate) fn on_surface(edge: Edge) -> Self {
                Self {
                    base: Base::Surface(edge),
                    shift: 0.0,
                }
            }

            /// The number this reading is worth now.
            ///
            /// `None` before the box it names has been measured this frame, and `None` again after
            /// it unmounts. A stated number is always `Some`.
            pub fn value(&self) -> Option<f32> {
                self.base.value().map(|base| base + self.shift)
            }

            /// The same reading, moved by `by`.
            ///
            /// The shift rides the reading rather than becoming a coordinate of its own: a
            /// placement that asks "eight pixels above that edge" still names that edge.
            pub fn shift(self, by: f32) -> Self {
                Self {
                    base: self.base,
                    shift: self.shift + by,
                }
            }
        }

        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}({:?} + {})", stringify!($name), self.base, self.shift)
            }
        }

        impl PartialEq for $name {
            fn eq(&self, other: &Self) -> bool {
                self.base.same_as(&other.base) && self.shift == other.shift
            }
        }

        impl From<f32> for $name {
            fn from(value: f32) -> Self {
                Self::stated(value)
            }
        }

        impl std::ops::Add<f32> for $name {
            type Output = Self;

            fn add(self, by: f32) -> Self {
                self.shift(by)
            }
        }

        impl std::ops::Sub<f32> for $name {
            type Output = Self;

            fn sub(self, by: f32) -> Self {
                self.shift(-by)
            }
        }
    };
}

reading!(
    Coord,
    "A horizontal or vertical coordinate for a positioned box — a literal, or an edge of another box.\n\n\
     An inset takes one: `left={40.0}` states the coordinate, `left={trigger.right()}` follows the\n\
     box that handle names, and `left={trigger.right() - 8.0}` does both. The handle is what lets the\n\
     layout pass order the two boxes inside one pass; see [`Coord::value`] for the plain read."
);

reading!(
    Extent,
    "A size along one axis — a literal, or the measured width or height of another box.\n\n\
     `handle.width()` and `handle.height()` answer one, and [`Extent::value`] is the number. No size\n\
     prop takes one yet: a box whose width came from another box's *measured* width would feed a\n\
     layout output back into the pass that produces it. Kept apart from [`Coord`] because a\n\
     coordinate is not a length, and a prop that took either would accept a width where a position\n\
     belongs."
);

impl Coord {
    /// The number this reading is worth in a space whose origin is `origin`.
    ///
    /// The engine's door: a placement is stated in the parent's content box, so a reading taken in
    /// window coordinates is moved into that space before it decides anything. Only a coordinate has
    /// this — a dimension is not measured from an origin. `read` is where the geometry comes from,
    /// which is what lets the layout pass answer for boxes it has already placed this pass.
    pub(crate) fn value_in(&self, origin: Point, read: Reads<'_>) -> Option<f32> {
        self.base
            .value_in(origin, read)
            .map(|base| base + self.shift_value())
    }

    /// The shift this reading carries, for the engine's own arithmetic.
    pub(crate) fn shift_value(&self) -> f32 {
        self.shift
    }

    /// The box this coordinate follows, when it follows one.
    ///
    /// What the placement order is built from: a box that reads another box is placed after it, and
    /// a read that closes a loop is a cycle rather than a one-frame lag.
    pub(crate) fn source(&self) -> Option<NodeId> {
        self.base.source()
    }
}

/// A reading is already its own prop, so a caller that built one hands it straight on.
impl IntoProp<Coord> for Coord {
    fn into_prop(self) -> Prop<Coord> {
        Prop::Static(self)
    }
}

/// A number is a stated coordinate: `left={40.0}` never needs a handle.
impl IntoProp<Extent> for Extent {
    fn into_prop(self) -> Prop<Extent> {
        Prop::Static(self)
    }
}

/// The numeric families, generated once — the same shape `Padding` and `Margin` take for `p`/`m`.
macro_rules! stated_coordinates {
    ($($number:ty),* $(,)?) => {
        $(
            impl IntoProp<Coord> for $number {
                fn into_prop(self) -> Prop<Coord> {
                    Prop::Static(Coord::stated(self as f32))
                }
            }

            impl IntoProp<Extent> for $number {
                fn into_prop(self) -> Prop<Extent> {
                    Prop::Static(Extent::stated(self as f32))
                }
            }
        )*
    };
}

stated_coordinates!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);

/// The float family, by hand: `self as f32` on an `f32` is the cast the integer arm exists for, and
/// clippy is right to refuse it.
impl IntoProp<Coord> for f32 {
    fn into_prop(self) -> Prop<Coord> {
        Prop::Static(Coord::stated(self))
    }
}

impl IntoProp<Extent> for f32 {
    fn into_prop(self) -> Prop<Extent> {
        Prop::Static(Extent::stated(self))
    }
}

#[cfg(test)]
#[path = "../place_tests.rs"]
mod place_tests;
