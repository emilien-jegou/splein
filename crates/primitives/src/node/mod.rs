// Responsibility: The `<node>` tag — a box placed in world units, in the widest coordinate the tree holds.

//! A `<node>` is a `<g>` whose `x`/`y` are **placement**, in `f64`, instead of pose in `f32`.
//!
//! The distinction is not cosmetic. `left`/`top` are `Coord`s — an `f32` reading, often a *pointer* at
//! another box — and pose (`x=`) is a translation inside the slot layout already gave the box. Neither
//! can carry a world coordinate: at world 10⁸ the spacing of an `f32` is eight units, which is the
//! difference between a document and a picture of one. A `<node>` states the placement in `f64` and
//! the plane it sits in spends it: the camera's rebase is subtracted while both sides are still `f64`,
//! so the box the layout stores is a viewport-sized number and not a document-sized one.
//!
//! Outside a plane a `<node>` still works — free placement is not a canvas privilege — but there is no
//! camera to rebase against, and the `f64` keeps only what the `f32` box holds.
//!
//! The tag is one row in the tag table plus two setters on the container ([`GroupElement::world_x`],
//! [`GroupElement::world_y`]): every other attribute a `<node>` takes, it takes as a `<g>`, because it
//! *is* one. `w`/`h` size it, handlers fire on it, `clip` cuts it.
//!
//! ```rust
//! # use riode_primitives::node;
//! // the row of a document: where it is, in world units
//! let mark = node::build().world_x(120.0).world_y(-40.0).world_x(0.0);
//! # let _ = mark;
//! ```

use riode_core::foundation::Position;
use riode_core::reactive::prop::Prop;

/// Builds a `<node>`: a container placed out of its parent's flow, by its own world coordinates.
///
/// Out of flow is not a default the author can forget: a box that states where in the document it is
/// has already answered the question the flow would ask, so the position is `Absolute` here and
/// stating `left`/`top` as well would be a second, narrower answer.
pub fn build() -> super::GroupElement {
    let mut element = super::group();
    element.placement.position = Some(Prop::Static(Position::Absolute));
    element
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::group::GroupElement;
    use riode_core::dsl::placement::WorldPlacement;
    use riode_core::foundation::WorldPoint;

    /// The tag builds a box that is out of flow, so a `<node>` never needs `absolute` written twice.
    #[test]
    fn a_node_is_an_absolute_group() {
        let plain: GroupElement = build();
        assert_eq!(
            plain.placement.position.as_ref().map(Prop::evaluate),
            Some(Position::Absolute)
        );
        assert_eq!(plain.world, None);
    }

    /// `x=` and `y=` are two halves of one point: stating one leaves the other where it was, so the
    /// order the author wrote them in cannot change the placement.
    #[test]
    fn the_two_axes_compose_into_one_placement() {
        let forward = build().world_x(120.0).world_y(-40.0);
        let backward = build().world_y(-40.0).world_x(120.0);
        let want = Some(WorldPlacement::of(WorldPoint::new(120.0, -40.0)));
        assert_eq!(forward.world, want);
        assert_eq!(backward.world, want);
    }

    /// The placement reaches the box the engine builds — the field is not decoration.
    #[test]
    fn the_placement_reaches_the_element() {
        let world = build()
            .world_x(1e8)
            .world_y(-2.5)
            .into_def()
            .placement
            .world;
        assert_eq!(world, Some(WorldPlacement::of(WorldPoint::new(1e8, -2.5))));
    }
}
