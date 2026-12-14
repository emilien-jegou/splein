// Responsibility: The trait an application implements to arrange its own children — the room, the children, the rects.

//! A container that measures and arranges by a rule the **app** supplies.
//!
//! Every other arrangement in this tree is one the engine owns: a line, a wrap, a track list, a
//! masonry lane. Each of those is a closed rule, and between them they cover most application UI — but
//! not a radial menu, not a tree, not a diagram, not a canvas of free-positioned elements. Today the
//! only way to write one is a single big leaf that draws its children itself, which means
//! re-implementing text, hit-testing, accessibility and focus for them. That is not a workaround; it is
//! a second UI toolkit.
//!
//! So this is the missing node kind, and it is deliberately small. The app answers two questions and
//! the engine keeps everything else: the passes, the dependency order, the caching, the diagnostics,
//! pointer routing, the accessibility tree and the damage rects.
//!
//! # What the app is given
//!
//! - [`Room`] — the extents available to arrange in, with the origin at the content box's top-left.
//!   A `f32::INFINITY` axis means the container was offered an unbounded one (a row inside a window
//!   that grows, a box measured with no ceiling).
//! - [`ChildBox`] — one per child, **in authored order**: the size the child measured to, and the
//!   margins it declared. The child's own `w`/`h` are already applied, so a `fill` child reports the
//!   room it was offered rather than a wish. Absolute-positioned and `display:none` children are not
//!   in the list: they are not the arrangement's to place.
//!
//! # What the app answers
//!
//! [`Arranger::arrange`] returns one rect per child, in the same order, positioned inside the content
//! box. A short list is padded with zero-sized rects at the origin and an over-long one is ignored, so
//! a buggy arranger misplaces its own children rather than panicking the frame.
//!
//! [`Arranger::measure`] answers the size the container asks for when its author stated none. The
//! default is the union of the children's outer boxes — the bounding box of the picture — which is
//! right for anything that packs its children around an origin and wrong for anything that wants to
//! grow; an arranger with an opinion overrides it.
//!
//! # What it replaces
//!
//! A container with an arranger **ignores** `gap`, `justify`, `items`, `cols`, `rows`, `auto-*` and
//! `pack`: the arranger owns placement, and honouring both would be two rules fighting over one box. A
//! sizing prop (`w`, `h`, `min-*`, `max-*`) still applies, and so does padding, `clip`, scrolling and
//! every paint prop — those are the box's, not the flow's.
//!
//! The floor is different too: a `fill` or shrunk app-arranged container has no content floor, because
//! children may overlap. Its minimum is the widest and tallest child rather than their sum
//! (`layout/min_size.rs`).
//!
//! # Identity
//!
//! An arranger is compared **by identity**, not by value: two `Circle` values with the same radius are
//! two arrangers, and a box whose arranger changed re-lays-out. Making it `Arc`-cheap and identity-based
//! is what lets the type be stateful — a simulation, a cache, a layout that reads a file — without
//! asking every implementation to be `PartialEq`.

use std::fmt;
use std::sync::Arc;

use super::geometry::ResolvedRect;
use super::Margin;

/// Extents in logical px, with the origin at the parent content box's top-left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Room {
    pub width: f32,
    pub height: f32,
}

impl Room {
    /// A room from a width and a height.
    #[must_use]
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }

    /// Whether either axis is unbounded, which an arranger that divides space must ask before dividing.
    #[must_use]
    pub fn is_unbounded(self) -> bool {
        !self.width.is_finite() || !self.height.is_finite()
    }
}

/// One child, as the arranger sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChildBox {
    /// The size the child measured to, margins excluded.
    pub size: Room,
    /// The margins it declared, **already resolved**: an arrangement places the margin box, and a
    /// share in a margin is a fraction of a containing block the rule cannot see, so the engine
    /// turns it into points before the rule is called.
    pub margin: Margin,
}

impl ChildBox {
    /// The child's size plus its margins — what a rect for it has to accommodate.
    #[must_use]
    pub fn outer(&self) -> Room {
        Room::new(
            self.size.width + self.margin.horizontal(None),
            self.size.height + self.margin.vertical(None),
        )
    }

    /// The offset its own margins push it by, inside a rect that holds the margin box.
    ///
    /// An arranger that lays out outer boxes uses this to position the child inside the slot it
    /// computed. Ignoring it is legal and simply means margins are not honoured.
    #[must_use]
    pub fn margin_origin(&self) -> (f32, f32) {
        (self.margin.left.points().get(), self.margin.top.points().get())
    }
}

/// An arrangement rule an application owns.
///
/// Implemented by the app, called by the solver — see the module note for what each of the two
/// questions means and what the engine keeps for itself.
pub trait Arranger: 'static {
    /// The name a diagnostic, a trace and a devtools panel show.
    fn name(&self) -> &'static str;

    /// The size the container asks for when its author stated none.
    ///
    /// The default is the bounding box of the children's outer boxes, which is the honest answer for
    /// anything that packs its children around an origin.
    fn measure(&self, _room: Room, children: &[ChildBox]) -> Room {
        let mut room = Room::default();
        for child in children {
            let outer = child.outer();
            room.width = room.width.max(outer.width);
            room.height = room.height.max(outer.height);
        }
        room
    }

    /// One rect per child, in the order the children were given, inside the content box.
    ///
    /// A rect whose size a `w`/`h`/`min-*`/`max-*` already settled is clamped by the engine, so an
    /// arranger may propose any size it likes for such a child; the box's own bounds win.
    ///
    /// Returning fewer rects than children is not an error: the missing ones are placed as zero-sized
    /// boxes at the origin, which is how an arranger says "not shown".
    fn arrange(&self, room: Room, children: &[ChildBox]) -> Vec<ResolvedRect>;
}

/// A shared [arranger](Arranger), compared by identity.
///
/// `LayoutConfig` is compared on every reconcile to decide whether anything moved, and a boxed rule
/// cannot be compared by value. Identity is the right comparison anyway: a different arranger *is* a
/// different arrangement, even when the two carry equal fields.
#[derive(Clone)]
pub struct ArrangerRef(Arc<dyn Arranger>);

impl ArrangerRef {
    /// Shares `arranger` with the layout that will call it.
    #[must_use]
    pub fn new(arranger: impl Arranger) -> Self {
        Self(Arc::new(arranger))
    }

    /// Wraps a value the app already holds behind an `Arc` — a rule built once and reused by many boxes.
    #[must_use]
    pub fn shared(arranger: Arc<dyn Arranger>) -> Self {
        Self(arranger)
    }

    /// The arranger, for a caller that needs the concrete rule back.
    #[must_use]
    pub fn as_dyn(&self) -> &dyn Arranger {
        self.0.as_ref()
    }

    /// The arrangement rule's name.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.0.name()
    }

    /// The size the container asks for — [`Arranger::measure`].
    #[must_use]
    pub fn measure(&self, room: Room, children: &[ChildBox]) -> Room {
        self.0.measure(room, children)
    }

    /// One rect per child — [`Arranger::arrange`].
    #[must_use]
    pub fn arrange(&self, room: Room, children: &[ChildBox]) -> Vec<ResolvedRect> {
        self.0.arrange(room, children)
    }
}

impl PartialEq for ArrangerRef {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for ArrangerRef {
    /// The rule's name, not its fields: a debug line about a layout names the arrangement, and a rule
    /// that wanted to describe itself can do so in [`Arranger::name`].
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ArrangerRef").field(&self.0.name()).finish()
    }
}

impl<A: Arranger> From<A> for ArrangerRef {
    fn from(arranger: A) -> Self {
        Self::new(arranger)
    }
}

#[cfg(test)]
#[path = "arranger_tests.rs"]
mod arranger_tests;
