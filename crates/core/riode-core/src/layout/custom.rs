// Responsibility: The two halves of an app-arranged container — what it measures to, and where each child goes.

//! The engine's side of [`Arranger`](crate::foundation::Arranger).
//!
//! Everything here is plumbing around two calls the app owns: children in, rects out. What the engine
//! keeps is the part every container needs and no app should rewrite — measuring each child under the
//! offer, placing the result, recursing into the child's own layout, and reporting the extent the
//! arrangement used.
//!
//! Three rules shape the code:
//!
//! - **Children are measured under the room the box was offered**, not under a rect the arranger has
//!   not chosen yet: a `fill` child reports the width it would take, which is what makes "arrange by my
//!   children's sizes" answerable at all.
//! - **A rect the arranger returns is a slot, not a size claim.** `place_child` clamps a child the way
//!   it clamps every other child (`w`, `h`, `min-*`, `max-*` win) and `layout_node_full` then lays the
//!   child out tight inside it, so an arranger cannot hand a child a box its author refused.
//! - **A short rect list is not an error.** The children it does not name are placed as zero-sized
//!   boxes at the origin — the same answer an empty node gives — so a rule that decides to hide
//!   something says so by naming fewer children, and a rule with a bug misplaces its own layout instead
//!   of panicking a frame.

use super::desired::{compute_child_desired, compute_child_desired_for_height};
use super::engine::{layout_node_full, place_child};
use super::imports::*;
use super::report::LayoutResult;

/// Which of the two measure passes is asking.
///
/// A height probe measures text differently from a width probe — the same fact the flow's own measure
/// reads — so it is a parameter of the measurement rather than of the arranger, which never sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Probe {
    Width,
    Height,
}

/// The normal-flow children of a container, as an arranger sees them.
///
/// One entry per child in authored order: the size it measured to (margins excluded) and the margins it
/// declared.
pub(crate) fn child_boxes(
    arena: &mut TreeArena,
    children: &[NodeId],
    constraints: Constraints,
    probe: Probe,
) -> Vec<ChildBox> {
    let mut boxes = Vec::with_capacity(children.len());
    for &child in children {
        let desired = match probe {
            Probe::Height => {
                compute_child_desired_for_height(arena, child, constraints, None, None)
            }
            Probe::Width => compute_child_desired(arena, child, constraints, None, None),
        };
        // The offer the child was given is its containing block, so a share in its margin resolves
        // here — once, before the rule sees it.
        let margin = arena
            .get(child)
            .style
            .margin
            .resolved(Some(constraints.max_width));
        boxes.push(ChildBox {
            size: Room::new(desired.width.get(), desired.height.get()),
            margin,
        });
    }
    boxes
}

/// What an app-arranged container asks for, when its author stated no size.
///
/// The room the rule is given is the content box the container was offered — `INFINITY` on an axis
/// nothing bounded, which is the same fact the flow passes read.
pub(crate) struct CustomMeasure<'a> {
    /// The rule the app owns.
    pub arranger: &'a ArrangerRef,
    /// The container's flow children, in authored order.
    pub children: &'a [NodeId],
    /// The offer, paddings included.
    pub constraints: Constraints,
    /// The container's own padding.
    pub pad: Padding,
    /// The container's outer ceilings, which cap the answer the same way they cap a flow's.
    pub outer: (f32, f32),
    /// Which pass is asking.
    pub probe: Probe,
}

pub(crate) fn measure(arena: &mut TreeArena, input: CustomMeasure<'_>) -> IntrinsicSize {
    let CustomMeasure {
        arranger,
        children,
        constraints,
        pad,
        outer,
        probe,
    } = input;
    let content = constraints.inset_by(pad);
    let boxes = child_boxes(arena, children, content, probe);
    let room = Room::new(content.max_width, content.max_height);
    let measured = arranger.measure(room, &boxes);
    IntrinsicSize::of(
        Px::from(measured.width + pad.horizontal(None)).at_most(outer.0),
        Px::from(measured.height + pad.vertical(None)).at_most(outer.1),
    )
}

/// Places every child where the arranger said, and answers how far the arrangement reached along the
/// container's main axis.
///
/// The extent is what a collapsed child (`display:none`, `layout-presence` gone) is parked at, so a
/// container with a hidden child does not stack it on top of the visible ones.
pub(crate) struct CustomArrange<'a> {
    /// The rule the app owns.
    pub arranger: &'a ArrangerRef,
    /// The container's flow children, in authored order.
    pub normal: &'a [NodeId],
    /// The container's content box.
    pub content: (f32, f32),
    /// The container's own padding, which shifts the whole arrangement.
    pub pad: Padding,
    /// The container's main axis, which decides what "the extent reached" means.
    pub dir: Direction,
    /// This container's absolute origin.
    pub node_abs: Point,
}

pub(crate) fn arrange(
    arena: &mut TreeArena,
    input: CustomArrange<'_>,
    result: &mut LayoutResult,
) -> f32 {
    let CustomArrange {
        arranger,
        normal,
        content,
        pad,
        dir,
        node_abs,
    } = input;
    let constraints = Constraints::tight_width(content.0);
    let boxes = child_boxes(arena, normal, constraints, Probe::Width);
    let rects = arranger.arrange(Room::new(content.0, content.1), &boxes);
    let mut extent = 0.0_f32;
    for (index, &child) in normal.iter().enumerate() {
        let slot = rects.get(index).copied().unwrap_or(ResolvedRect::ZERO);
        let placed = ResolvedRect::builder()
            .x(pad.left.points().get() + slot.x)
            .y(pad.top.points().get() + slot.y)
            .width(slot.width.max(0.0))
            .height(slot.height.max(0.0))
            .build();
        extent = extent.max(match dir {
            Direction::Horizontal => placed.x + placed.width,
            Direction::Vertical => placed.y + placed.height,
        });
        place_child(arena, child, placed);
        layout_node_full(
            arena,
            child,
            Constraints::tight(placed.width, placed.height),
            result,
            node_abs,
        );
    }
    extent
        - match dir {
            Direction::Horizontal => pad.left.points().get(),
            Direction::Vertical => pad.top.points().get(),
        }
}
