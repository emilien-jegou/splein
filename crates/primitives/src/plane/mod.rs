// Responsibility: The `<plane>` tag — a group that projects its subtree through a camera.

//! A plane is a coordinate-space boundary, not a widget. Everything inside it is projected, so a
//! child's `left`/`top` are world units; everything outside it keeps ordinary layout, which is why
//! screen-space chrome is a *sibling* of the plane rather than a privileged descendant.
//!
//! It owns a camera and nothing else: no items, no document, no mount policy. Mounting only what is
//! visible is `WorldWindow` (`roadmap/canvas-window.md`), and it composes the plane rather than
//! living inside it.
//!
//! The projection is resolved by the engine, not by this element: a camera's matrix depends on the
//! box, because the engine applies a node's scale about the box centre. Stating the transform here
//! would be a matrix computed before the box exists — the mistake every hand-written canvas makes.

/// Builds a `<plane>`: a group with a camera.
///
/// `camera=` takes a `Camera`, a `Signal<Camera>` or a `Computed<Camera>`. Everything a group accepts
/// the plane accepts — `w`, `h`, `clip`, `p`, handlers — because a plane *is* a group; the one thing
/// it adds is the projection.
pub fn build() -> super::GroupElement {
    super::group()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::group::GroupElement;
    use riode_core::foundation::Camera;

    /// The tag lowers to the group it is, and `camera=` is what makes it a plane: a group with no
    /// camera states `None`, so a plain `<g>` can never accidentally project.
    #[test]
    fn a_plane_is_a_group_with_a_camera() {
        let plain: GroupElement = build();
        let projected = build().camera(Camera::IDENTITY);
        assert!(
            projected.camera.is_some(),
            "camera= did not reach the builder's slot"
        );
        assert!(
            plain.camera.is_none(),
            "a group with no camera= must project nothing"
        );
    }
}
