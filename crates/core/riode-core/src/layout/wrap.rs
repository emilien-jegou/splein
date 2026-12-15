// Responsibility: Places the children of a wrapped flow — the cells each line hands out, the band
// each line occupies, and the two axes written once.

//! A wrapping container groups its main-axis desired sizes into lines ([`super::buckets`]), each
//! line's band is measured ([`super::bands`]) and stacked ([`super::cross`]); this module is what is
//! left: where each child lands.
//!
//! Two things it does not do any more, because the plan does them: it does not derive a cell from a
//! child's *index* ([`super::grid`] owns occupancy, so a span or a pinned coordinate is read rather
//! than inferred), and it does not write the horizontal and vertical paths twice ([`Sense`] is the
//! only difference between them).
//!
//! Each line is allocated independently against the full content extent — shrink only bites an
//! oversized loner, because nothing shrinks to make room for a sibling that belongs on the next line.

use smallvec::SmallVec;

use super::allocate_cross::{
    child_alignment, child_justification, justified_offset, own_main_size, resolve_child_cross,
    CrossMargins,
};
use super::allocate_main::{allocate_main_axis, MainAxisItems, Stated};
use super::bands::{band, Band, Cell};
use super::baseline;
use super::buckets::plan_lines;
use super::cross::{cross_layout, implicit_bands, stated_len};
use super::engine::{layout_node_full, place_child};
use super::grid::Grid;
use super::imports::*;
use super::report::LayoutResult;
use super::tracks::{Offered, Resolved};

/// Which way a wrapped flow runs, and the four style readers that follow from it.
///
/// The main axis is the flow's own; the cross axis is the one bands stack along. Written as a type
/// so the placement is one function: the two directions differ in *which* field states a size, never
/// in what is done with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sense {
    Horizontal,
    Vertical,
}

impl Sense {
    /// The sense of a container's own direction.
    pub(crate) fn of(dir: Direction) -> Self {
        match dir {
            Direction::Horizontal => Self::Horizontal,
            Direction::Vertical => Self::Vertical,
        }
    }

    /// The container's content extent along the flow.
    fn main_extent(self, layout: WrapLayout<'_>) -> f32 {
        match self {
            Self::Horizontal => layout.content_w,
            Self::Vertical => layout.content_h,
        }
    }

    /// The container's content extent across the flow.
    pub(crate) fn cross_extent(self, layout: WrapLayout<'_>) -> f32 {
        match self {
            Self::Horizontal => layout.content_h,
            Self::Vertical => layout.content_w,
        }
    }

    /// The cross-axis margins of one box, in axis order.
    ///
    /// `against` is the container's content width: a share in a margin is a fraction of the
    /// containing block's *inline* size, on both axes, which is CSS's rule and the reason one
    /// reference is enough.
    pub(crate) fn cross_margins(self, margins: &Margin, against: Option<f32>) -> CrossMargins {
        match self {
            Self::Horizontal => CrossMargins {
                start: margins.top.resolve(against).get(),
                end: margins.bottom.resolve(against).get(),
            },
            Self::Vertical => CrossMargins {
                start: margins.left.resolve(against).get(),
                end: margins.right.resolve(against).get(),
            },
        }
    }

    /// The margin one box spends before its main-axis content starts.
    pub(crate) fn main_margin(self, margins: &Margin, against: Option<f32>) -> f32 {
        self.main_margins(margins, against).start
    }

    /// Both of a box's main-axis margins, leading then trailing, in the order the flow spends them.
    pub(crate) fn main_margins(self, margins: &Margin, against: Option<f32>) -> CrossMargins {
        match self {
            Self::Horizontal => CrossMargins {
                start: margins.left.resolve(against).get(),
                end: margins.right.resolve(against).get(),
            },
            Self::Vertical => CrossMargins {
                start: margins.top.resolve(against).get(),
                end: margins.bottom.resolve(against).get(),
            },
        }
    }

    /// The size a box states along the flow.
    pub(crate) fn main_intent(self, style: &NodeStyle) -> Size {
        match self {
            Self::Horizontal => style.width,
            Self::Vertical => style.height,
        }
    }

    /// The size a box states across the flow.
    pub(crate) fn cross_intent(self, style: &NodeStyle) -> Size {
        match self {
            Self::Horizontal => style.height,
            Self::Vertical => style.width,
        }
    }

    /// The content rect from a leading offset and a size, both in this sense's axes.
    ///
    /// Two pairs rather than four numbers: a caller that mixes `main_len` with `cross` gets a
    /// plausible rect, and `(main, cross)` names which is which at every call site.
    pub(crate) fn rect(
        self,
        pad: Padding,
        (main, cross): (f32, f32),
        (main_len, cross_len): (f32, f32),
    ) -> ResolvedRect {
        match self {
            Self::Horizontal => ResolvedRect::builder()
                .x(pad.left.points().get() + main)
                .y(pad.top.points().get() + cross)
                .width(main_len)
                .height(cross_len)
                .build(),
            Self::Vertical => ResolvedRect::builder()
                .x(pad.left.points().get() + cross)
                .y(pad.top.points().get() + main)
                .width(cross_len)
                .height(main_len)
                .build(),
        }
    }
}

/// One band's worth of placement: the cells it holds, in traversal order.
struct Row {
    cells: SmallVec<[Cell; 8]>,
}

/// What one placement pass needs, gathered once.
///
/// A `Copy` borrow of the numbers the pass reads: the caller (the engine) owns the style, the
/// prepared axis and the resolved tracks, and this view exists so the placement functions take one
/// argument instead of twenty.
#[derive(Clone, Copy)]
pub(crate) struct WrapLayout<'a> {
    pub(crate) normal: &'a [NodeId],
    pub(crate) desired: &'a [f32],
    pub(crate) is_fill: &'a [bool],
    /// The share of the free space each child's size states (`w="fill(2)"` is 2).
    pub(crate) weight: &'a [f32],
    pub(crate) margins: &'a [f32],
    pub(crate) min_sizes: &'a [f32],
    /// What each child's author stated about its main size (`min_w`/`max_w`), margin box included.
    pub(crate) stated: &'a [Stated],
    /// Whether each child asked for its line's leftover (`self-justify`), which the allocator hands
    /// out before the placement has anything to align.
    pub(crate) claims: &'a [bool],
    pub(crate) content_w: f32,
    pub(crate) content_h: f32,
    pub(crate) pad: Padding,
    pub(crate) align: Alignment,
    pub(crate) dist: Distribution,
    pub(crate) gap_main: f32,
    pub(crate) gap_cross: f32,
    /// Cross-axis distribution of the line bands themselves (`content=`, T3.6).
    pub(crate) content: Option<Distribution>,
    /// The container's tracks, when it stated any: every band then holds the cells whose cell starts
    /// in it, and the cells' offsets and widths are already resolved.
    pub(crate) tracks: Option<&'a Resolved>,
    /// The occupancy plan that pairs with those tracks: which cell each child takes, and how many it
    /// covers. `None` — nothing is stated, so the flow partitions by content and every child takes
    /// one cell.
    pub(crate) grid: Option<&'a Grid>,
    /// The list stated on the *cross* axis (`rows` on a `<row>`, `cols` on a `<col>`), resolved here
    /// rather than in the engine: a `fit` cross track reads the bands' own heights, and only this
    /// module measures them.
    pub(crate) cross: Option<&'a TrackList>,
    /// The size of every cross-axis track past that list (`auto-rows` on a `<row>`, `auto-cols` on a
    /// `<col>`). `None` — implicit bands are content-sized, the default for every list.
    pub(crate) implicit: Option<&'a Track>,
    /// The window, for the `vw`/`vh` family a cross track may state.
    pub(crate) window: (f32, f32),
}

impl WrapLayout<'_> {
    /// The bands this flow occupies, each with the cells that touch it.
    ///
    /// A stated track list answers from the plan: every band is a cross track of the grid, and a
    /// child covering several bands appears in each of them — which is what lets the band pass read
    /// a share of it. Without one, the children are bucketed by their own sizes and each band
    /// allocates itself.
    /// Every band the container owns, occupied or not.
    ///
    /// `cross` is how many cross tracks the container *stated*; a stated track exists whether or not
    /// a child landed in it, so the count never falls below it. That is what keeps a hole a hole —
    /// with `rows=3` and two children the third band is still there, empty, and `content=` distributes
    /// the leftover space around all three rather than around two.
    fn rows(&self, arena: &TreeArena, sense: Sense, cross: usize) -> Vec<Row> {
        let extent = sense.main_extent(*self);
        match (self.grid, self.tracks) {
            (Some(grid), Some(tracks)) => (0..grid.cross().max(cross))
                .map(|index| Row {
                    cells: grid
                        .row(index)
                        .iter()
                        .map(|&index| {
                            let place = grid.place(index);
                            let size = tracks.span(place.main, place.main_span);
                            Cell {
                                child: index,
                                offset: tracks.start(place.main),
                                size,
                                // A cell offers its width and the box decides how much of it to
                                // occupy — the one asymmetry with a line, which offers what the
                                // allocator already divided.
                                box_size: own_cell_box(
                                    arena,
                                    sense,
                                    self.normal[index],
                                    size,
                                    Some(self.content_w),
                                ),
                                share: place.cross_span as f32,
                            }
                        })
                        .collect(),
                })
                .collect(),
            _ => plan_lines(self.desired, extent, self.gap_main)
                .into_iter()
                .map(|(s, e)| Row {
                    cells: self
                        .allocate(s, e, extent)
                        .into_iter()
                        .enumerate()
                        .map(|(k, (offset, size, box_size))| Cell {
                            child: s + k,
                            offset,
                            size,
                            box_size,
                            share: 1.0,
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    /// One line's cells when no track list states them: the band allocates itself from its children
    /// and the distribution offsets the stack against the line's used extent.
    fn allocate(&self, s: usize, e: usize, extent: f32) -> SmallVec<[(f32, f32, f32); 8]> {
        let plan = allocate_main_axis(
            extent,
            self.gap_main,
            self.dist,
            &MainAxisItems {
                desired: &self.desired[s..e],
                is_fill: &self.is_fill[s..e],
                weight: &self.weight[s..e],
                margins: &self.margins[s..e],
                min_sizes: &self.min_sizes[s..e],
                stated: Some(&self.stated[s..e]),
                claims: Some(&self.claims[s..e]),
            },
        );
        let used = if s == e {
            0.0
        } else {
            plan.sizes.iter().sum::<f32>() + (e - s - 1) as f32 * plan.gap_px
        };
        let mut offset = line_base(self.dist, extent, used);
        let mut cells: SmallVec<[(f32, f32, f32); 8]> = SmallVec::with_capacity(e - s);
        for (index, size) in plan.sizes.iter().enumerate() {
            cells.push((offset, *size, plan.boxes[index]));
            offset += *size + plan.gap_px;
        }
        cells
    }
}

/// The main extent a child's own box takes inside a track cell.
///
/// A cell offers its width; the box decides how much of it to occupy, which is the whole of the
/// track-allocates/box-decides rule — and the reason a `w=200` box in a `fill` column is 200 wide
/// with something left over for `self-justify` to move it through. An intent that measures its
/// content reads the cell instead, because inside a tight cell the content width and the cell are
/// one number.
fn own_cell_box(
    arena: &TreeArena,
    sense: Sense,
    child: NodeId,
    cell: f32,
    against: Option<f32>,
) -> f32 {
    let node = arena.get(child);
    own_main_size(
        sense.main_intent(&node.style),
        cell,
        sense.main_margins(&node.style.margin, against),
    )
}

/// Base main-axis offset for one line under the container distribution.
fn line_base(dist: Distribution, avail: f32, total_used: f32) -> f32 {
    if !avail.is_finite() {
        return 0.0;
    }
    match dist {
        Distribution::Center => ((avail - total_used) * 0.5).max(0.0),
        Distribution::End => (avail - total_used).max(0.0),
        _ => 0.0,
    }
}

/// Places the children of a wrapped flow, one band at a time.
///
/// Cross-axis `Alignment` applies *within* each band, whose outer extent is the size of that band:
/// `Stretch` and `Fill` cross sizes fill the band, not the container. Bands stack with the cross gap.
/// The container's cross extent is used only for `Percent` sizes (resolved against the container, as
/// in the single-line path); it is `INFINITY` when nobody bounded the axis.
///
/// The pipeline is three passes over the whole container rather than one per band, because a child
/// covering several bands needs every one of them measured before it can be placed: measure, stack,
/// then place.
pub(crate) fn layout_wrapped(
    arena: &mut TreeArena,
    layout: WrapLayout<'_>,
    result: &mut LayoutResult,
    node_abs: Point,
    sense: Sense,
) -> f32 {
    let WrapLayout {
        normal,
        margins,
        pad,
        align,
        gap_cross,
        content,
        cross,
        implicit: auto_cross,
        window,
        ..
    } = layout;
    let content_cross = sense.cross_extent(layout);
    // How many cross tracks the container stated — the band count's floor, expanded exactly as
    // `cross_layout` will expand the same list so the two counts cannot disagree.
    let stated_cross = cross.map_or(0, |list| {
        list.expanded(
            content_cross.is_finite().then_some(content_cross),
            gap_cross,
        )
        .len()
    });
    let rows = layout.rows(arena, sense, stated_cross);
    // The bands' own extents, once: a cross-axis `fit` track reads them, `content=` distributes
    // them, and a `fill` child cannot inflate the one it is handed.
    let measured: Vec<(Band, SmallVec<[f32; 8]>)> = rows
        .iter()
        .map(|row| band(arena, layout, &row.cells, sense))
        .collect();
    let bands: Vec<Band> = measured.iter().map(|(band, _)| *band).collect();
    let offered = Offered {
        extent: content_cross,
        gap: gap_cross,
        window,
    };
    let (cross_stack, stack_offset, extra_between) = cross_layout(&bands, cross, offered, content);
    let beyond = implicit_bands(&bands, cross_stack.as_ref(), auto_cross, offered);
    let (tops, heights) = stack(
        &bands,
        cross_stack.as_ref(),
        stated_len(&cross_stack),
        &beyond,
        (stack_offset, gap_cross, extra_between),
    );
    let mut last_end = 0.0_f32;
    for (index, row) in rows.iter().enumerate() {
        // A band is sized before anything in it is placed, because a baseline cannot be answered one
        // cell at a time: the band has to know every child's metric before the first of them moves.
        // Each entry is the box one cell gets — its cross content size and where it starts — and the
        // cells a span places in an earlier band are not in it, since they are not this band's line.
        let mut sized: SmallVec<[(f32, f32); 8]> = SmallVec::with_capacity(row.cells.len());
        let mut banded: SmallVec<[(usize, NodeId); 8]> = SmallVec::with_capacity(row.cells.len());
        for (k, cell) in row.cells.iter().enumerate() {
            let child = normal[cell.child];
            let place = layout.grid.map(|grid| grid.place(cell.child));
            // A child covering several bands is placed once, in the band its cell starts in, with the
            // extent of all of them. Without a plan every cell is one band deep, so every child is
            // placed where it is read.
            if place.is_some_and(|place| place.cross != index) {
                sized.push((0.0, 0.0));
                continue;
            }
            let span = place.map_or(1, |place| place.cross_span.max(1));
            let band_extent = (index..index + span)
                .map(|track| heights.get(track).copied().unwrap_or(0.0))
                .sum::<f32>()
                + gap_cross * span.saturating_sub(1) as f32;
            let (margin, intent) = {
                let node = arena.get(child);
                (node.style.margin, sense.cross_intent(&node.style))
            };
            // Percent resolves against the container; everything else bands.
            let parent = match intent {
                Size::Percent(_) => content_cross,
                _ => band_extent,
            };
            let (content_len, offset) = resolve_child_cross(
                child_alignment(arena, child, align),
                parent,
                intent,
                measured[index].1[k],
                sense.cross_margins(&margin, Some(layout.content_w)),
            );
            sized.push((content_len, offset));
            banded.push((k, child));
        }
        let borders: SmallVec<[f32; 8]> = banded.iter().map(|&(k, _)| sized[k].0).collect();
        let members: SmallVec<[NodeId; 8]> = banded.iter().map(|&(_, child)| child).collect();
        if let Some(line) =
            baseline::group(arena, align, &members, &borders, Some(layout.content_w))
        {
            for (slot, offset) in baseline::offsets(arena, align, &members, &borders, line) {
                sized[banded[slot].0].1 = offset;
            }
        }
        for (k, cell) in row.cells.iter().enumerate() {
            // A cell that was not this band's line has nothing sized for it, and a span places its
            // child once: both were recorded as zero above.
            let place = layout.grid.map(|grid| grid.place(cell.child));
            if place.is_some_and(|place| place.cross != index) {
                continue;
            }
            let child = normal[cell.child];
            let (content_len, offset) = sized[k];
            let margin = arena.get(child).style.margin;
            // Where the box sits inside the cell it was given: nothing for a box that fills its
            // cell, the slack for one that states a narrower size or claimed its line's leftover.
            let main_offset = cell.offset
                + justified_offset(child_justification(arena, child), cell.size, cell.box_size);
            let rect = sense.rect(
                pad,
                (
                    main_offset + sense.main_margin(&margin, Some(layout.content_w)),
                    tops.get(index).copied().unwrap_or(0.0) + offset,
                ),
                (
                    (cell.box_size - margins[cell.child]).max(0.0),
                    content_len.max(0.0),
                ),
            );
            place_child(arena, child, rect);
            layout_node_full(
                arena,
                child,
                Constraints::tight(rect.width, rect.height),
                result,
                node_abs,
            );
        }
        last_end = row
            .cells
            .last()
            .map_or(last_end, |cell| cell.offset + cell.size);
    }
    last_end
}

/// Where each band starts and how thick it is.
///
/// A stated cross track owns its band's extent; past the last stated track a band is implicit — it
/// reads its own content unless `auto-rows=`/`auto-cols=` states the size they all take. `content=`
/// is already inside the stack's edges when tracks are stated, and offsets a content-sized stack
/// otherwise, which is why the two answers are returned together.
fn stack(
    bands: &[Band],
    cross_stack: Option<&Resolved>,
    stated: usize,
    beyond: &[f32],
    (offset, gap, extra): (f32, f32, f32),
) -> (SmallVec<[f32; 8]>, SmallVec<[f32; 8]>) {
    // `offset` is the lead before the first band, `gap` the stated cross gap, and `extra` what a
    // `content=` distribution opens between two bands. Three numbers that only ever travel together.

    let mut tops: SmallVec<[f32; 8]> = SmallVec::with_capacity(bands.len());
    let mut heights: SmallVec<[f32; 8]> = SmallVec::with_capacity(bands.len());
    let mut cursor = offset;
    for (index, band) in bands.iter().enumerate() {
        let (top, height) = match cross_stack {
            Some(stack) if index < stack.len() => (stack.start(index), stack.size(index)),
            _ => {
                let implicit = index
                    .checked_sub(stated)
                    .and_then(|past| beyond.get(past))
                    .copied();
                let height = implicit.unwrap_or_else(|| band.outer());
                (cursor, height)
            }
        };
        tops.push(top);
        heights.push(height);
        cursor = top + height + gap + extra;
    }
    (tops, heights)
}
