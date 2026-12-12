// Responsibility: Places a container's children into the shortest of its lanes — `pack="masonry"`.

//! Sequential packing fills the cells in order, so a track line is as tall as its tallest item and
//! everything shorter leaves a hole beneath it. Masonry keeps the *lanes* and drops the rows: each
//! item goes into the lane whose current end is furthest back along the growth axis, so a collection
//! of unequal cards interlocks instead of leaving gaps.
//!
//! The lanes are the container's resolved main-axis tracks, unchanged: this module decides *where* an
//! item goes, never how big a lane is. Every lane shares the container's cross extent with the others
//! and grows from the cross start, which is why one running offset per lane is the whole state.
//!
//! Two senses, one algorithm. A `<row>` lays its lanes out across the page and grows them down; a
//! `<col>` stacks its lanes down the page and grows them across. [`Sense`] is that difference, and it
//! is the same type the band pass uses — the item's own size is measured against the lane it lands in
//! either way, only the axis it is measured on changes.
//!
//! Three rules that follow from having no rows:
//!
//! - An item's cross size is its **own** — measured against its lane's extent, or stated. A `fill`
//!   cross size has no band to fill, so it reads its content, exactly as a box outside a band does.
//! - Placement is by lane *end*, ties going to the leading lane, so the arrangement is deterministic
//!   and reading order stays left to right (top to bottom across) for equidistant items.
//! - A `span` covers a **group** of lanes, and the group is the one whose *deepest* lane is shortest
//!   (the skyline rule): every covered lane then resumes at the item's end, and the gaps beneath it
//!   stay unoccupied. There is nothing to pin: `at=(col, row)` is refused in masonry, because a
//!   physical row coordinate means nothing where the rows are the lanes' own extents.

use super::allocate_cross::{child_justification, justified_offset, own_main_size};
use super::bands::measure_cross;
use super::engine::{layout_node_full, place_child};
use super::grid::Want;
use super::imports::*;
use super::report::LayoutResult;
use super::tracks::Resolved;
use super::wrap::Sense;

/// What one masonry pass needs, gathered once.
pub(crate) struct Masonry<'a> {
    /// The children that take part in the flow, in authored order.
    pub(crate) children: &'a [NodeId],
    /// The resolved main-axis tracks: one lane each.
    pub(crate) lanes: &'a Resolved,
    /// What each child states about its cell. Masonry reads the span and nothing else.
    pub(crate) wants: &'a [Want],
    /// The gap between one item and the next in the same lane, along the growth axis.
    pub(crate) gap: f32,
    pub(crate) pad: Padding,
    /// Which way the lanes are laid out, which is the container's own axis.
    pub(crate) sense: Sense,
    /// The container's content extent across the flow, for a percentage cross size.
    pub(crate) extent: f32,
    /// The container's content width, which bounds a `fit` cross size on the vertical sense.
    pub(crate) content_w: f32,
}

/// The first lane of the `span`-wide group that ends furthest back, ties to the leading lane.
///
/// A group's extent is the deepest of its lanes, not their sum: the item sits above all of them at
/// once, so what it must clear is the deepest lane it covers.
fn shortest_group(used: &[f32], span: usize) -> usize {
    let span = span.clamp(1, used.len().max(1));
    let mut best = 0;
    let mut best_offset = f32::INFINITY;
    for start in 0..=used.len().saturating_sub(span) {
        let offset = used[start..start + span]
            .iter()
            .copied()
            .fold(f32::NEG_INFINITY, f32::max);
        if offset < best_offset {
            best = start;
            best_offset = offset;
        }
    }
    best
}

/// Places the children into lanes, and answers where the deepest lane ends.
pub(crate) fn place(
    arena: &mut TreeArena,
    masonry: Masonry<'_>,
    result: &mut LayoutResult,
    node_abs: Point,
) -> f32 {
    let Masonry {
        children,
        lanes,
        wants,
        gap,
        pad,
        sense,
        extent,
        content_w,
    } = masonry;
    let count = lanes.len().max(1);
    let mut used = vec![0.0_f32; count];
    for (item, &child) in children.iter().enumerate() {
        let span = wants
            .get(item)
            .map_or(1, |want| want.main_span)
            .clamp(1, count);
        let lane = shortest_group(&used, span);
        let (main, margin, intent, main_intent) = {
            let node = arena.get(child);
            (
                sense.main_margins(&node.style.margin),
                sense.cross_margins(&node.style.margin),
                sense.cross_intent(&node.style),
                sense.main_intent(&node.style),
            )
        };
        // The lane hands the item its main-axis extent, and the item decides how much of it to
        // occupy: a stated width narrower than the lane is that width, with `self-justify` saying
        // where in the lane it sits.
        let lane_outer = lanes.span(lane, span);
        let box_outer = own_main_size(main_intent, lane_outer, main);
        let main_len = (box_outer - main.start - main.end).max(0.0);
        let main_offset = lanes.start(lane)
            + justified_offset(child_justification(arena, child), lane_outer, box_outer);
        let cross_len = match intent {
            Size::Fixed(value) => value.max(0.0),
            Size::Percent(ratio) if extent.is_finite() => (extent * ratio).max(0.0),
            _ => measure_cross(arena, child, main_len, sense, content_w),
        };
        // The item clears the deepest lane it covers, not the first: every lane of the group starts
        // it at the same edge, so a lane that ended further would cut into it.
        let offset = used[lane..lane + span]
            .iter()
            .copied()
            .fold(f32::NEG_INFINITY, f32::max)
            .max(0.0);
        let rect = sense.rect(
            pad,
            main_offset + main.start,
            offset + margin.start,
            main_len,
            cross_len.max(0.0),
        );
        place_child(arena, child, rect);
        layout_node_full(
            arena,
            child,
            Constraints::tight(rect.width, rect.height),
            result,
            node_abs,
        );
        let end = offset + cross_len + margin.start + margin.end + gap.max(0.0);
        for covered in lane..lane + span {
            used[covered] = end;
        }
    }
    // The stack ends where the deepest lane does: that is where a collapsed child lands.
    used.iter().copied().fold(0.0, f32::max)
}
