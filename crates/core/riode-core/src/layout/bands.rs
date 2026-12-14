// Responsibility: Measures a band of a wrapped flow — what its children ask for, and the extent a
// container-relative child would take once the band exists.

//! A band is one line's worth of cross axis, and it has two candidate sizes that must not be
//! confused: what the children ask for themselves, and what a container-relative child (`fill`,
//! `fold`, a percentage of the container) would take once the band is handed to it. Keeping them
//! apart is what lets a cross-axis `fit` track read the first while a `fill` child cannot inflate the
//! second — the reason a `fill` sibling does not decide its band's height.
//!
//! The function is axis-agnostic because the band is: a `<row>` stacks bands down, a `<col>` stacks
//! them across, and the only difference is which style field states the cross size and which side of
//! the rect the band's extent lands on. [`Sense`] is that difference, stated once.

use smallvec::SmallVec;

use super::desired::{compute_child_desired, compute_child_desired_for_height};
use super::imports::*;
use super::min_size::compute_min_size;
use super::tracks::{asks, asks_track};
use super::wrap::{Sense, WrapLayout};

/// A band's two candidate outer cross sizes and the two ends of its content's measurement.
///
/// `natural` is what the children ask for themselves — the number a cross-axis `fit` track reads.
/// `container` is the extent a container-relative child asks for (`fill`, `fold`, a percentage of
/// the container), which it can only take once a band is handed to it. The band is the larger: a
/// `fill` child does not shrink a band its siblings built, and it does not inflate one either.
#[derive(Clone, Copy)]
pub(crate) struct Band {
    pub(crate) natural: f32,
    /// The narrowest the band's content can be without breaking, and the widest it would be
    /// unwrapped — the readings a `fit(min)` / `fit(max)` cross track asks for.
    ///
    /// Both are measured only when such a track exists, and both default to [`natural`](Self::natural)
    /// otherwise, so a cross track that reads an end always reads a number the content produced.
    pub(crate) min: f32,
    pub(crate) max: f32,
    pub(crate) container: f32,
}

impl Band {
    /// The band's outer cross extent when nothing states one, which is the content-sized default.
    pub(crate) fn outer(self) -> f32 {
        self.natural.max(self.container)
    }
}

/// One child's cell inside one band, as this pass reads it.
#[derive(Clone, Copy)]
pub(crate) struct Cell {
    /// Index into the container's flow children.
    pub(crate) child: usize,
    /// Where the cell starts along the main axis, from the band's leading edge.
    pub(crate) offset: f32,
    /// The cell's extent along the flow's main axis.
    pub(crate) size: f32,
    /// The main extent the child's *own* box takes inside that cell, margin box included.
    ///
    /// Equal to `size` for every box that takes what it is offered, which is almost all of them: a
    /// stated width narrower than its track, or a box that claimed its line's leftover with
    /// `self-justify`, is the one that differs — and the difference is exactly what placement has
    /// to move through.
    pub(crate) box_size: f32,
    /// How many bands the cell covers, so a child spanning several offers each an equal share of
    /// itself instead of its whole size (see `tracks::intrinsic_of`, the same rule on the other axis).
    pub(crate) share: f32,
}

/// One band's measurements: its two candidate sizes, and the intrinsic cross size of each cell.
///
/// A child's `fit` cross size is measured against the cell it lands in — the main extent the track
/// gave it, not the container's — which is the one place a band reads a child's own layout. A
/// `fit` cross size in a band with no cell (a wrapped flow that partitions by content) is measured
/// against the container, because there is no track to read.
pub(crate) fn band(
    arena: &mut TreeArena,
    layout: WrapLayout<'_>,
    cells: &[Cell],
    sense: Sense,
) -> (Band, SmallVec<[f32; 8]>) {
    let (want_min, want_max) = asked(&layout);
    let mut band = Band {
        natural: 0.0,
        min: 0.0,
        max: 0.0,
        container: 0.0,
    };
    let mut intrinsics: SmallVec<[f32; 8]> = SmallVec::with_capacity(cells.len());
    for cell in cells {
        let child = layout.normal[cell.child];
        let (cross_intent, cross_margins) = {
            let node = arena.get(child);
            // The band's own line is the containing block, and its inline size is the width the
            // flow was given.
            let margins = sense.cross_margins(&node.style.margin, Some(layout.content_w));
            (sense.cross_intent(&node.style), margins)
        };
        let measured = cross_intent.measures_content();
        let intrinsic = if measured {
            measure_cross(arena, child, cell.size, sense, layout.content_w)
        } else {
            0.0
        };
        intrinsics.push(intrinsic);
        let outer = intrinsic + cross_margins.start + cross_margins.end;
        // The two ends, at the same cell the preferred reading was measured against. Neither is taken
        // unless a cross track names it, which is why a layout without `fit(min)`/`fit(max)` measures
        // each child exactly once.
        let mut end = |kind: Intrinsic, asked: bool| -> Option<f32> {
            (measured && asked).then(|| {
                measure_cross_kind(arena, child, (cell.size, layout.content_w), sense, kind)
            })
        };
        let low = end(Intrinsic::Min, want_min);
        let high = end(Intrinsic::Max, want_max);
        // What the child asks for itself, and what it would take of the container's extent. The two
        // are kept apart because a cross-axis `fit` track may read the first and only the band may
        // read the second — a `fill` child cannot also be the reason its band is tall.
        let share = cell.share.max(1.0);
        match cross_intent {
            Size::Auto | Size::Fit | Size::FitMin | Size::FitMax => {
                band.natural = band.natural.max(outer / share);
                let ends = cross_margins.start + cross_margins.end;
                band.min = band.min.max(low.map_or(outer, |low| low + ends) / share);
                band.max = band.max.max(high.map_or(outer, |high| high + ends) / share);
            }
            Size::Fixed(v) => {
                let outer = (v.max(0.0) + cross_margins.start + cross_margins.end) / share;
                band.natural = band.natural.max(outer);
                // A stated cross size is one number, so all three readings are that number.
                band.min = band.min.max(outer);
                band.max = band.max.max(outer);
            }
            Size::Percent(ratio) if sense.cross_extent(layout).is_finite() => {
                band.container = band.container.max((sense.cross_extent(layout) * ratio).max(0.0));
            }
            Size::Fill { .. } | Size::Fold if sense.cross_extent(layout).is_finite() => {
                band.container = band.container.max(sense.cross_extent(layout));
            }
            _ => {}
        }
    }
    // Nobody asked: an end reads the preferred measurement rather than a zero nobody produced.
    if !want_min {
        band.min = band.natural;
    }
    if !want_max {
        band.max = band.natural;
    }
    (band, intrinsics)
}

/// Which ends of the content the cross tracks will read.
///
/// The container's stated list and the implicit track both count, because both size a band; asking
/// here rather than in `cross` keeps the measurement and the reading in one place.
fn asked(layout: &WrapLayout<'_>) -> (bool, bool) {
    let reads = |kind: Intrinsic| {
        layout.cross.is_some_and(|list| asks(list, kind))
            || layout.implicit.is_some_and(|track| asks_track(track, kind))
    };
    (reads(Intrinsic::Min), reads(Intrinsic::Max))
}

/// The natural cross size of a `fit` child, measured against what the band offers it.
///
/// Public inside the crate because masonry measures the same question with the same rule: an item
/// that states no cross size is as big as its content, under the box the flow gives it.
pub(crate) fn measure_cross(
    arena: &mut TreeArena,
    child: NodeId,
    cell: f32,
    sense: Sense,
    content_w: f32,
) -> f32 {
    let cell = cell.max(0.0);
    match sense {
        Sense::Horizontal => compute_child_desired(
            arena,
            child,
            Constraints::tight_width(cell),
            None,
            None,
        )
        .height
        .get(),
        // A column's width is its widest child, so a `fit`-width child is measured against the
        // container — the same loose probe `prepare_axis` uses for the vertical cross axis. The
        // cell's own extent is a height here, and feeding it in as a width would answer a question
        // nobody asked.
        Sense::Vertical => compute_child_desired_for_height(
            arena,
            child,
            Constraints::loose(content_w, f32::INFINITY),
            Some(content_w),
            Some(f32::INFINITY),
        )
        .width
        .get(),
    }
}

/// The same question at one end of the content, for a `fit(min)` / `fit(max)` cross track.
///
/// The two ends are the child's own, not its content's alone: the minimum is the floor it would shrink
/// to on that axis, and the maximum is the box it would be with that axis unbounded — so a child that
/// states a cross size answers *that* size at the high end, which is what a `fit(max)` band is asking
/// about. Both keep the main-axis cell the preferred reading was measured against, because that is
/// the room the child was actually given.
pub(crate) fn measure_cross_kind(
    arena: &mut TreeArena,
    child: NodeId,
    (cell, content_w): (f32, f32),
    sense: Sense,
    kind: Intrinsic,
) -> f32 {
    let cell = cell.max(0.0);
    match (sense, kind) {
        (Sense::Horizontal, Intrinsic::Min) => {
            compute_min_size(arena, child, Direction::Vertical)
        }
        // A row's cross axis is already unbounded in the preferred measurement — the width is tight
        // and the height is what this asks for — so the high end is the same question.
        (Sense::Horizontal, Intrinsic::Max) => {
            measure_cross(arena, child, cell, sense, content_w)
        }
        (Sense::Vertical, Intrinsic::Min) => compute_min_size(arena, child, Direction::Horizontal),
        (Sense::Vertical, Intrinsic::Max) => compute_child_desired_for_height(
            arena,
            child,
            Constraints::loose(f32::INFINITY, f32::INFINITY),
            None,
            Some(f32::INFINITY),
        )
        .width
        .get(),
        // `Preferred` is `measure_cross`'s own question, and `intrinsic_for` answers the content's
        // reading rather than the box's — neither is what a caller reaches for here.
        (_, Intrinsic::Preferred) => measure_cross(arena, child, cell, sense, content_w),
    }
}
