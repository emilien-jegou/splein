// Responsibility: The stated scroll axis — what the word decides, and the group wire-up it implies.

use super::axes::ScrollAxes;
use super::DEFAULT_OVERSCROLL;
use crate::group::GroupElement;
use riode_core::foundation::ClipAxes;
use riode_core::foundation::Direction;

/// The axis a viewport states: which way it moves, or that it does not.
///
/// Four words rather than two, because the grid has four corners: one axis (either), both, and
/// neither. `None` is not a degenerate case — it is `overflow: hidden`, a box that clips its
/// content without being a viewport, and it used to be unexpressible: `clip` alone still let a
/// wheel or a key drive an offset that no viewport owned.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ScrollAxis {
    Vertical,
    Horizontal,
    Both,
    None,
}

/// Everything a stated axis decides about the box.
///
/// The four facts travel together because every caller must set them the same way: `finalize_scroll`
/// for the static tag and `scroll_when` for a conditional one. Two hand-written copies of this was
/// how `Both` came to mean nothing — one of them had an empty arm.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct AxisSettlement {
    /// A viewport cuts both ways, whatever it may move along.
    pub clip: ClipAxes,
    /// Whether this box owns an offset, a damage rule and a rubber band.
    pub scrollable: bool,
    /// The preload band kept encoded beyond each edge.
    pub overscroll: f32,
    /// The content's main axis.
    pub direction: Direction,
}

impl ScrollAxis {
    /// Whether this axis moves at all. `None` is the only word that does not.
    pub fn moves(self) -> bool {
        !matches!(self, Self::None)
    }

    /// The box this word implies, given the band already on it.
    ///
    /// `overscroll` is left alone when the caller stated one, so an explicit `overscroll=0` — "keep
    /// no band, viewport only" — survives; only the unstated zero takes the default.
    pub fn settle(self, overscroll: f32) -> AxisSettlement {
        AxisSettlement {
            clip: ClipAxes::BOTH,
            scrollable: self.moves(),
            overscroll: if overscroll == 0.0 {
                DEFAULT_OVERSCROLL
            } else {
                overscroll
            },
            direction: ScrollAxes::from(self).main(),
        }
    }
}

/// Finalizes scroll viewport settings onto the group builder at Element build time.
pub fn finalize_scroll(mut def: GroupElement) -> GroupElement {
    let Some(axis) = def.scroll else {
        return def;
    };

    // A viewport is a *node kind*, so its identity is decided at build: whether this box is one at all,
    // and which way its content flows. What being one implies (it clips, it gets a rubber band) is the
    // layout fold's rule, stated once there — `axis="none"` is the case that needs the clip without the
    // hint, which is why the settlement still states both here.
    // Only the one fact the fold cannot derive: which way the content flows. Whether the box clips,
    // whether it scrolls and how much band it spends are what *being* a viewport implies, and the layout
    // fold states that once, so an author's arm and the axis cannot disagree about it.
    def.layout.direction = axis.settle(def.overscroll.evaluate()).direction;

    def
}

impl From<ScrollAxes> for ScrollAxis {
    /// The word that states a set, for the `<scroll axis=…>` tag the view assembles.
    ///
    /// A set is exactly the four corners the word has, so this loses nothing — which is the test
    /// that the two types are the same vocabulary seen from two sides.
    fn from(axes: ScrollAxes) -> Self {
        match (axes.x, axes.y) {
            (true, true) => Self::Both,
            (true, false) => Self::Horizontal,
            (false, true) => Self::Vertical,
            (false, false) => Self::None,
        }
    }
}
