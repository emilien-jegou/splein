// Responsibility: The extent an open axis states, as a prop — the one form a component *body* can
// produce, because a prop resolves where a node is evaluated and a body has no node.

use super::super::area::ScrollArea;
use super::super::tracks::ScrollTrack;
use super::units::{axis_extent, local_at, AxisExtent, Span};
use super::Grow;
use riode_core::foundation::{ResolvedRect, Size, Sizing};
use riode_core::reactive::prop::Prop;
use std::cell::Cell;
use std::rc::Rc;

/// Which axis of a viewport's visible rect an extent is measured from.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ExtentAxis {
    /// The row axis: measured from `visible.y` and `visible.height`.
    Rows,
    /// The column axis: measured from `visible.x` and `visible.width`.
    Cols,
}

impl ExtentAxis {
    /// Where the viewport is looking on this axis, and how much of it there is.
    fn band(self, visible: ResolvedRect, origin: f32) -> (f64, f64) {
        match self {
            Self::Rows => (
                local_at(visible.y, origin),
                f64::from(visible.height),
            ),
            Self::Cols => (
                local_at(visible.x, origin),
                f64::from(visible.width),
            ),
        }
    }
}

/// The extent an open axis must state, as the prop a box's `h=`/`w=` takes.
///
/// An axis with no end cannot state a size a body can compute: the number it needs is the ratchet,
/// and the ratchet is a read of the viewport. A body has no node, so a context prop cannot be read
/// there — but a *prop* resolves later, at the node's own evaluation, which is exactly the place the
/// read is legal. So the statement becomes a prop: it reads the area where it is allowed to, and the
/// box that states it re-measures as the viewport moves.
///
/// The claim it ratchets through lives in the closure this returns, created once in the body — which
/// is what makes the extent monotone. A box that recomputed from scratch would shrink when the user
/// scrolled back, and the thumb would grow back with it.
///
/// Defaults follow [`ScrollWindow`](super::ScrollWindow)'s: grow by whole viewports, one viewport of
/// lead. `origin` is the pixel position of index 0 inside the box, for a canvas that has dead space
/// before its first cell.
pub fn open_extent(
    area: Prop<ScrollArea>,
    track: ScrollTrack,
    axis: ExtentAxis,
    origin: f32,
) -> Prop<Sizing> {
    let claimed = Rc::new(Cell::new(0.0f64));
    Prop::Dynamic(Rc::new(move || {
        let area = area.evaluate();
        let visible = area.visible.get();
        let (offset, viewport) = axis.band(visible, origin);
        let extent = axis_extent(AxisExtent {
            track: &track,
            span: Span::open(),
            offset,
            viewport,
            grow: Grow::Page,
            lead: 1.0,
            claimed: claimed.get(),
        });
        claimed.set(extent);
        Sizing::of(Size::Fixed(super::units::as_px(extent)))
    }))
}
