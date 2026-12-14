// Responsibility: Where a popup goes on its output, as margins a layer surface can state.

//! A layer surface cannot learn where it is on its output.
//!
//! That is the fact this file exists for. `PopupRequest::anchor` is in the *parent's* coordinates, and
//! a `zwlr_layer_surface_v1` is positioned by anchors and margins from the output's edges — never by
//! asking where it ended up. So the parent's origin on that output has to be derived from the policy
//! the app declared, and there are exactly two cases:
//!
//! - A **fullscreen** surface is pinned to all four edges, so its content origin *is* the output's
//!   origin. The anchor rect passes through unchanged.
//! - A **bottom-anchored** surface is `height` tall at the bottom, so its origin is
//!   `output_height - height` down the screen. One subtraction.
//!
//! Both are exact, and neither needs a round trip. What is *not* here is arithmetic for a surface the
//! compositor placed freely: there is no such policy, and inventing one would produce a menu pointing
//! at whatever the guess was.

use super::config::SurfacePolicy;
use super::px::{scalar, whole, Edge};
use riode_core::app::popup::{PopupAnchor, PopupSide};

/// Where a popup's surface is anchored, and the margins that put it there.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Placement {
    /// The edges the surface is pinned to, as layer-shell's four bits.
    pub(crate) anchor: u32,
    /// Top, right, bottom, left, in logical px.
    pub(crate) margin: (i32, i32, i32, i32),
    /// The size the surface asks for, in logical px.
    pub(crate) size: (u32, u32),
}

/// The layer-shell anchor bits this crate uses, mirrored so the geometry stays testable.
pub(crate) mod edge {
    /// The top edge of the output.
    pub(crate) const TOP: u32 = 1;
    /// The bottom edge of the output.
    pub(crate) const BOTTOM: u32 = 2;
    /// The left edge of the output.
    pub(crate) const LEFT: u32 = 4;
    /// The right edge of the output.
    pub(crate) const RIGHT: u32 = 8;
}

/// What the popup is placed against, already resolved into output coordinates.
///
/// The four numbers are logical px from the *output's* top-left, which is the space a margin is in.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct Anchor {
    /// Left edge.
    pub(crate) x: f32,
    /// Top edge.
    pub(crate) y: f32,
    /// Width; zero for a point, which is what a context menu names.
    pub(crate) w: f32,
    /// Height; zero for a point.
    pub(crate) h: f32,
}

impl Anchor {
    /// The anchor a request names, moved from the parent's coordinates into the output's.
    ///
    /// `origin` is where the parent's content starts on that output. A fullscreen parent starts at
    /// the top-left; a bottom-anchored one starts as far down as the output is tall minus its own
    /// height. A centred anchor is the middle of the parent's own content.
    #[must_use]
    pub(crate) fn resolve(
        anchor: PopupAnchor,
        origin: (f32, f32),
        parent: (f32, f32),
    ) -> Self {
        let (ox, oy) = origin;
        match anchor {
            PopupAnchor::Rect { x, y, w, h } => Self {
                x: ox + x,
                y: oy + y,
                w,
                h,
            },
            PopupAnchor::Point { x, y } => Self {
                x: ox + x,
                y: oy + y,
                w: 0.0,
                h: 0.0,
            },
            PopupAnchor::Centered => Self {
                x: ox + parent.0 / 2.0,
                y: oy + parent.1 / 2.0,
                w: 0.0,
                h: 0.0,
            },
        }
    }

    /// The origin a parent surface has on its output, given the policy it was created under.
    #[must_use]
    pub(crate) fn origin(
        policy: SurfacePolicy,
        output: (f32, f32),
        parent: (f32, f32),
    ) -> (f32, f32) {
        match policy {
            SurfacePolicy::Fullscreen => (0.0, 0.0),
            SurfacePolicy::BottomFixed { .. } => (0.0, (output.1 - parent.1).max(0.0)),
        }
    }
}

/// Where a popup of `size` sits against `anchor`, on a `side`, with `offset` between them.
///
/// One edge is anchored and both margins are stated, so the compositor is told *exactly* where the
/// surface goes rather than being left to pick a corner. A popup that would run off the output is not
/// slid back here: that is the compositor's job, and it is the only one that knows about struts,
/// other panels and the screen the surface actually landed on.
#[must_use]
pub(crate) fn place(anchor: Anchor, side: PopupSide, offset: (f32, f32), size: (u32, u32)) -> Placement {
    let (w, h) = (scalar(f64::from(size.0)), scalar(f64::from(size.1)));
    let (gap_x, gap_y) = offset;
    match side {
        PopupSide::Below => Placement {
            anchor: edge::TOP | edge::LEFT,
            margin: (
                whole(anchor.y + anchor.h + gap_y, Edge::Near),
                0,
                0,
                whole(anchor.x + gap_x, Edge::Near),
            ),
            size,
        },
        PopupSide::Above => Placement {
            anchor: edge::TOP | edge::LEFT,
            margin: (
                whole(anchor.y - gap_y - h, Edge::Near),
                0,
                0,
                whole(anchor.x + gap_x, Edge::Near),
            ),
            size,
        },
        PopupSide::Right => Placement {
            anchor: edge::TOP | edge::LEFT,
            margin: (
                whole(anchor.y + gap_y, Edge::Near),
                0,
                0,
                whole(anchor.x + anchor.w + gap_x, Edge::Near),
            ),
            size,
        },
        PopupSide::Left => Placement {
            anchor: edge::TOP | edge::LEFT,
            margin: (
                whole(anchor.y + gap_y, Edge::Near),
                0,
                0,
                whole(anchor.x - gap_x - w, Edge::Near),
            ),
            size,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{place, Anchor};
    use crate::config::SurfacePolicy;
    use riode_core::app::popup::{PopupAnchor, PopupSide};

    /// A fullscreen parent starts at the output's origin, so its own coordinates pass through.
    #[test]
    fn a_fullscreen_parent_anchors_in_output_coordinates() {
        let origin = Anchor::origin(SurfacePolicy::Fullscreen, (1920.0, 1080.0), (1920.0, 1080.0));
        assert_eq!(origin, (0.0, 0.0));
        let anchor = Anchor::resolve(
            PopupAnchor::Rect {
                x: 40.0,
                y: 24.0,
                w: 96.0,
                h: 32.0,
            },
            origin,
            (1920.0, 1080.0),
        );
        assert_eq!((anchor.x, anchor.y), (40.0, 24.0));
    }

    /// A bottom-anchored parent is as far down as the output is tall minus its own height, which is
    /// the one subtraction that makes a dock's menu point at the dock's item.
    #[test]
    fn a_bottom_parent_is_offset_by_its_own_height() {
        let origin = Anchor::origin(
            SurfacePolicy::BottomFixed {
                reserve: crate::config::ExclusiveZone::SelfSize,
            },
            (1920.0, 1080.0),
            (1920.0, 48.0),
        );
        assert_eq!(origin, (0.0, 1032.0));
        let menu = PopupAnchor::Point { x: 300.0, y: 20.0 };
        let anchor = Anchor::resolve(menu, origin, (1920.0, 48.0));
        assert_eq!((anchor.x, anchor.y), (300.0, 1052.0));
    }

    /// Below its anchor: the top edge is pinned, at the anchor's bottom plus the gap, and the left
    /// edge is pinned at the anchor's own left.
    #[test]
    fn below_places_the_popup_under_the_anchor() {
        let anchor = Anchor {
            x: 40.0,
            y: 24.0,
            w: 96.0,
            h: 32.0,
        };
        let placed = place(anchor, PopupSide::Below, (0.0, 8.0), (240, 120));
        assert_eq!(placed.margin.0, 64, "24 + 32 + 8");
        assert_eq!(placed.margin.3, 40);
        assert_eq!(placed.size, (240, 120));
    }

    /// Above it: the same left edge, and the top is the anchor's top minus the gap minus the popup's
    /// own height — the popup hangs off the anchor rather than overlapping it.
    #[test]
    fn above_hangs_the_popup_over_the_anchor() {
        let anchor = Anchor {
            x: 10.0,
            y: 400.0,
            w: 20.0,
            h: 20.0,
        };
        let placed = place(anchor, PopupSide::Above, (0.0, 4.0), (100, 60));
        assert_eq!(placed.margin.0, 336, "400 - 4 - 60");
    }

    /// Right and left are the same rule on the other axis: the popup clears the anchor's far edge.
    #[test]
    fn right_and_left_clear_the_anchor_sideways() {
        let anchor = Anchor {
            x: 200.0,
            y: 50.0,
            w: 40.0,
            h: 20.0,
        };
        let right = place(anchor, PopupSide::Right, (6.0, 0.0), (80, 40));
        assert_eq!(right.margin.3, 246, "200 + 40 + 6");
        let left = place(anchor, PopupSide::Left, (6.0, 0.0), (80, 40));
        assert_eq!(left.margin.3, 114, "200 - 6 - 80");
    }

    /// A centred anchor is the middle of the parent's content, which is where a modal-style menu
    /// belongs and what `PopupAnchor::Centered` names.
    #[test]
    fn a_centred_anchor_is_the_middle_of_the_parent() {
        let anchor = Anchor::resolve(PopupAnchor::Centered, (0.0, 100.0), (800.0, 600.0));
        assert_eq!((anchor.x, anchor.y), (400.0, 400.0));
        assert_eq!((anchor.w, anchor.h), (0.0, 0.0));
    }
}
