// Responsibility: What a popup asks of a host — where it is placed, against what, and whether it holds the seat.

use super::window::WindowId;

/// What a popup is placed against, in the parent's logical coordinates.
///
/// A menu names its trigger's box, a tooltip usually the same box from the other side, and a context
/// menu names the pointer. All three are one shape: an anchor rect the host hands to its positioner.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum PopupAnchor {
    /// A box in the parent, in logical points from the parent's content origin.
    Rect {
        /// Left edge.
        x: f32,
        /// Top edge.
        y: f32,
        /// Width.
        w: f32,
        /// Height.
        h: f32,
    },
    /// A single point: the pointer, for a context menu.
    Point {
        /// Horizontal position.
        x: f32,
        /// Vertical position.
        y: f32,
    },
    /// Nowhere in particular — centred in the parent's region.
    Centered,
}

impl PopupAnchor {
    /// The anchor as the host's positioner wants it: a rect, and a point is a rect with no area.
    ///
    /// One accessor rather than a match at every call site, because "a point is a degenerate rect" is
    /// the whole of the difference between a context menu and a tooltip at the seam.
    #[must_use]
    pub fn rect(self) -> Option<(f32, f32, f32, f32)> {
        match self {
            Self::Rect { x, y, w, h } => Some((x, y, w, h)),
            Self::Point { x, y } => Some((x, y, 0.0, 0.0)),
            Self::Centered => None,
        }
    }
}

/// Which edge of the anchor the popup sits against.
///
/// States the intent and not the outcome: a host whose positioner knows the available region flips
/// and slides the popup itself, which is why no fallback list is carried here.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum PopupSide {
    /// Under the anchor — a dropdown, a context menu.
    #[default]
    Below,
    /// Over the anchor — a tooltip above its trigger.
    Above,
    /// To the right of the anchor.
    Right,
    /// To the left of the anchor.
    Left,
}

/// One popup, as core asks a host for it.
///
/// Everything a host cannot decide is here and everything it alone can decide is not: the size the
/// content wants is stated, the placement it settles on is not.
#[derive(Clone, Debug)]
pub struct PopupRequest {
    /// The window it belongs to. A popup whose parent closes is gone with it.
    pub parent: WindowId,
    /// What it is placed against.
    pub anchor: PopupAnchor,
    /// Which edge of the anchor it sits against.
    pub side: PopupSide,
    /// A gap between the anchor and the popup, in logical points.
    pub offset: (f32, f32),
    /// The size the content asks for. A host may shrink it to the region it must stay inside.
    pub size: (u32, u32),
    /// Whether the seat is grabbed: `true` for a menu, which dismisses on a click outside, `false` for
    /// a tooltip, which does not steal the pointer it is describing.
    pub grab: bool,
}

impl PopupRequest {
    /// A popup against one anchor box, which is what a dropdown, a menu and a tooltip all are.
    #[must_use]
    pub fn against(parent: WindowId, anchor: PopupAnchor, size: (u32, u32)) -> Self {
        Self {
            parent,
            anchor,
            side: PopupSide::default(),
            offset: (0.0, 0.0),
            size,
            grab: true,
        }
    }

    /// The same popup with no grab, which is what makes it a tooltip rather than a menu.
    #[must_use]
    pub fn passive(mut self) -> Self {
        self.grab = false;
        self
    }

    /// The same popup on the other side of its anchor.
    #[must_use]
    pub fn side(mut self, side: PopupSide) -> Self {
        self.side = side;
        self
    }

    /// The same popup with a gap between it and its anchor.
    #[must_use]
    pub fn offset(mut self, x: f32, y: f32) -> Self {
        self.offset = (x, y);
        self
    }
}

#[path = "popup_tests.rs"]
#[cfg(test)]
mod popup_tests;
