// Responsibility: The six placement coordinates and the region a box is kept inside, with the setters that record them.

//! An inset is the one placement vocabulary that names *which of the box's own edges* moves:
//! `left={40}` puts the leading edge at 40, `bottom={trigger.top()}` puts the trailing vertical edge
//! at the top edge of the box that handle names. That is why there is no `origin` prop anywhere —
//! the prop name is the origin.
//!
//! Two of the six are the middle of the box rather than one of its edges (`center-x`, `center-y`),
//! and they exist because a box whose width only the allocator knows (`w="fill"`) cannot compute its
//! own centre. They are the point-anchor case without a second prop to say which point.
//!
//! `anchor` is untouched by any of this: it stays the *parent-frame* default per axis, and an inset
//! wins on its own axis. Specific beats default, the same way `self-align` beats `items`.
//!
//! Every value is a [`Coord`], not an `f32`, so a reading keeps the handle it came from — the layout
//! pass needs to know whom to order against, and a resolved number would have thrown that away.

use riode_core::dsl::boundary::Boundary;
use riode_core::dsl::place::{Coord, Insets};
use riode_core::reactive::prop::{IntoProp, Prop};

use super::GroupElement;

/// The six coordinates, as the builder holds them.
///
/// Each is a prop, so a signal is accepted wherever a number is; the layout resolves them once per
/// placement, which is what keeps `left={@progress * 40.0}` honest.
#[derive(Clone, Default)]
pub struct InsetProps {
    pub(crate) left: Option<Prop<Coord>>,
    pub(crate) right: Option<Prop<Coord>>,
    pub(crate) top: Option<Prop<Coord>>,
    pub(crate) bottom: Option<Prop<Coord>>,
    pub(crate) center_x: Option<Prop<Coord>>,
    pub(crate) center_y: Option<Prop<Coord>>,
    /// The region the box is kept inside — see [`InsetProps::resolve_within`].
    pub(crate) within: Option<Prop<Boundary>>,
}

impl InsetProps {
    /// The region the box was told to stay inside, if it named one.
    ///
    /// Separate from [`InsetProps::resolve`] because it is not a coordinate: a boundary is a region, and
    /// the placement reads it after the coordinates have decided where the box would go.
    pub(crate) fn resolve_within(&self) -> Option<Boundary> {
        self.within.as_ref().map(Prop::evaluate)
    }

    /// The coordinates as the box states them now, for the style it is about to become.
    pub(crate) fn resolve(&self) -> Insets {
        Insets {
            left: read(&self.left),
            right: read(&self.right),
            top: read(&self.top),
            bottom: read(&self.bottom),
            center_x: read(&self.center_x),
            center_y: read(&self.center_y),
        }
    }
}

/// One slot, evaluated — the builder's own answer for a value that may be live.
fn read(slot: &Option<Prop<Coord>>) -> Option<Coord> {
    slot.as_ref().map(Prop::evaluate)
}

/// One setter per coordinate. The doc comment per field is passed in, because a generated public
/// setter still owes the reader what it does.
macro_rules! inset_setters {
    ($($field:ident => $setter:ident, $doc:literal;)*) => {
        impl GroupElement {
            $(
                #[doc = $doc]
                pub fn $setter(mut self, value: impl IntoProp<Coord>) -> Self {
                    self.insets.$field = Some(value.into_prop());
                    self
                }
            )*
        }
    };
}

impl GroupElement {
    /// The region this box is kept inside — `within={WINDOW}`, or `within={panel}`.
    ///
    /// A region, not an action. The box is placed by its coordinates and then moved back inside the
    /// region if it hangs out, because keeping a box inside something needs its measured size, which no
    /// coordinate states. A box too big for the region keeps its leading edge and files one incident.
    pub fn within(mut self, region: impl Into<Boundary>) -> Self {
        // `Into` rather than `IntoProp`: a region is a fact about layout, not a value that moves, so
        // there is nothing for a signal to drive — and taking `Into` is what lets the handle itself be
        // the prop value (`within={panel}`) without a wrapper at the call site.
        self.insets.within = Some(Prop::Static(region.into()));
        self
    }
}

inset_setters! {
    left => left,
        "This box's leading edge, horizontally — `left={40}` states it, `left={trigger.right()}` \
         follows another box.";
    right => right,
        "This box's trailing edge, horizontally. Stated with `left` it derives the width, so the \
         pair reads as \"stretch between these two edges\".";
    top => top,
        "This box's leading edge, vertically.";
    bottom => bottom,
        "This box's trailing edge, vertically. With `top` it derives the height.";
    center_x => center_x,
        "The middle of this box, horizontally — for centring a box whose own width the allocator \
         decides, where `left` would need a number the author does not have.";
    center_y => center_y,
        "The middle of this box, vertically.";
}
