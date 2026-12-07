// Single responsibility: Line bucketing shared by wrapped flex measurement and placement.
//
// A wrapping container groups its main-axis desired sizes into lines: accumulate
// items plus the main gap until the next item would exceed the available space,
// then start a new line. An item wider than the space alone still occupies its
// own line (the allocator shrinks it to its min-content floor; residual overflow
// paints past the box, exactly like the single-line path).

use smallvec::SmallVec;

use crate::foundation::Constraints;
use crate::foundation::{Alignment, Distribution, Padding, Point, ResolvedRect};
use crate::layout::allocate_cross::{resolve_child_cross, CrossMargins};
use crate::layout::allocate_main::{allocate_main_axis, MainAxisItems};
use crate::layout::engine::layout_node_full;
use crate::layout::desired::{compute_child_desired, compute_child_desired_for_height};
use crate::layout::report::LayoutResult;
use crate::tree::{DirtyFlags, NodeId, TreeArena};

/// Index ranges (`start..end`) of children per line, in order.
pub(crate) fn plan_lines(desired: &[f32], avail: f32, gap_main: f32) -> Vec<(usize, usize)> {
    let mut lines: Vec<(usize, usize)> = Vec::new();
    if desired.is_empty() {
        return lines;
    }
    // Unbounded: no boundary exists, so everything is one line.
    if !avail.is_finite() {
        return vec![(0, desired.len())];
    }
    let avail = avail.max(0.0);
    let gap = gap_main.max(0.0);
    let mut start = 0usize;
    let mut width = 0.0_f32;
    for (i, d) in desired.iter().enumerate() {
        let add = if i == start {
            d.max(0.0)
        } else {
            gap + d.max(0.0)
        };
        // A non-empty line that would overflow commits before this item.
        // The `i == start` guard keeps an oversized loner on its own line.
        if i != start && width + add > avail + 0.001 {
            lines.push((start, i));
            start = i;
            width = d.max(0.0);
        } else {
            width += add;
        }
    }
    lines.push((start, desired.len()));
    lines
}

/// Assigns a child's slot rect, marking it for layout when the slot changed.
///
/// Mirrors `engine::place_child`: only size changes require re-layout; every
/// placement change advances the transaction epoch for cached absolute geometry.
fn place_wrapped_child(arena: &mut TreeArena, child: NodeId, rect: ResolvedRect) {
    let previous = arena.get(child).resolved_rect;
    if previous.width != rect.width || previous.height != rect.height {
        arena.mark_dirty(child, DirtyFlags::MEASURE | DirtyFlags::LAYOUT);
    }
    if previous != rect {
        arena.get_mut(child).resolved_rect = rect;
        arena.bump_tx_frame();
        arena.seed_layout_offset(child, previous.x - rect.x, previous.y - rect.y);
    }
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

/// Places the children of a horizontal wrapping container line by line.
///
/// Each line is allocated independently against the full content width (shrink
/// only bites an oversized loner; nothing shrinks to make room for a sibling
/// that belongs on the next line). Cross-axis `Alignment` applies *within* each
/// line band, whose outer height is the tallest child in that line: `Stretch`
/// and `Fill` heights fill the band, not the container. Lines stack with the
/// cross gap. `content_h` is used only for `Percent` heights (resolved against
/// the container, as in the single-line path); pass `INFINITY` when unknown.
#[derive(Clone, Copy)]
pub(crate) struct WrapLayout<'a> {
    pub(crate) normal: &'a [NodeId],
    pub(crate) desired: &'a [f32],
    pub(crate) is_fill: &'a [bool],
    pub(crate) grow: &'a [f32],
    pub(crate) shrink: &'a [f32],
    pub(crate) margins: &'a [f32],
    pub(crate) min_sizes: &'a [f32],
    pub(crate) content_w: f32,
    pub(crate) content_h: f32,
    pub(crate) pad: Padding,
    pub(crate) align: Alignment,
    pub(crate) dist: Distribution,
    pub(crate) gap_main: f32,
    pub(crate) gap_cross: f32,
    /// Cross-axis distribution of the line bands themselves (`content=`, T3.6).
    pub(crate) content: Option<Distribution>,
    /// When set, every line holds exactly this many cells and no line
    /// buckets by content — the `cols=` mode (T4.3).
    pub(crate) force_cols: Option<usize>,
}

#[allow(clippy::too_many_lines)]
pub(crate) fn layout_wrapped_horizontal(
    arena: &mut TreeArena,
    layout: WrapLayout<'_>,
    result: &mut LayoutResult,
    node_abs: Point,
) -> f32 {
    let WrapLayout {
        normal,
        desired,
        is_fill,
        grow,
        shrink,
        margins,
        min_sizes,
        content_w,
        content_h,
        pad,
        align,
        dist,
        gap_main,
        gap_cross,
        content,
        force_cols,
    } = layout;
    let lines = match force_cols {
        Some(n) => (0..desired.len())
            .step_by(n)
            .map(|s| (s, (s + n).min(desired.len())))
            .collect(),
        None => plan_lines(desired, content_w, gap_main),
    };
    let mut line_y = 0.0_f32;
    // T3.6: a declared cross-axis distribution offsets the whole band stack.
    // The bands' heights come from a pre-pass — placement is idempotent, but
    // the offsets must be known before any band lands. Only paid when
    // `content=` is declared; the default path stays single-pass.
    let (stack_offset, extra_between) = content.map_or((0.0, 0.0), |c| {
        let band_outers: Vec<f32> = lines
            .iter()
            .map(|&(s, e)| {
                let plan = allocate_main_axis(
                    content_w,
                    gap_main,
                    dist,
                    &MainAxisItems {
                        desired: &desired[s..e],
                        is_fill: &is_fill[s..e],
                        grow: &grow[s..e],
                        shrink: &shrink[s..e],
                        margins: &margins[s..e],
                        min_sizes: &min_sizes[s..e],
                    },
                );
                horizontal_band(arena, layout, s, e, &plan.sizes).0
            })
            .collect();
        let stack: f32 = band_outers.iter().copied().sum::<f32>()
            + gap_cross * lines.len().saturating_sub(1) as f32;
        let free = (content_h - stack).max(0.0);
        match c {
            Distribution::Center => (free * 0.5, 0.0),
            Distribution::End => (free, 0.0),
            Distribution::SpaceBetween if lines.len() > 1 => {
                (0.0, free / (lines.len() - 1) as f32)
            }
            // The bands are the "items": `Around` divides the free space
            // into one gap per band (half of it leads), `Evenly` into one
            // gap per band plus the trailing one.
            Distribution::Around => {
                let gap = free / lines.len() as f32;
                (gap * 0.5, gap)
            }
            Distribution::Evenly => {
                let gap = free / (lines.len() + 1) as f32;
                (gap, gap)
            }
            _ => (0.0, 0.0),
        }
    });
    line_y += stack_offset;
    let mut last_end = 0.0_f32;
    for (li, &(s, e)) in lines.iter().enumerate() {
        let n = e - s;
        let plan = allocate_main_axis(
            content_w,
            gap_main,
            dist,
            &MainAxisItems {
                desired: &desired[s..e],
                is_fill: &is_fill[s..e],
                grow: &grow[s..e],
                shrink: &shrink[s..e],
                margins: &margins[s..e],
                min_sizes: &min_sizes[s..e],
            },
        );
        let (band_outer, intrinsics) = horizontal_band(arena, layout, s, e, &plan.sizes);
        let total_used = if n > 0 {
            plan.sizes.iter().sum::<f32>() + (n - 1) as f32 * plan.gap_px
        } else {
            0.0
        };
        let mut cursor = line_base(dist, content_w, total_used);
        let line_start = cursor;
        for k in 0..n {
            let idx = s + k;
            let child = normal[idx];
            let (m_start, m_top, m_bottom, height_intent) = {
                let c = arena.get(child);
                (
                    c.style.margin.left.get(),
                    c.style.margin.top.get(),
                    c.style.margin.bottom.get(),
                    c.style.height,
                )
            };
            // Percent resolves against the container; everything else bands.
            let parent = match height_intent {
                crate::foundation::Size::Percent(_) => content_h,
                _ => band_outer,
            };
            let (content, offset) = resolve_child_cross(
                align,
                parent,
                height_intent,
                intrinsics[k],
                CrossMargins {
                    start: m_top,
                    end: m_bottom,
                },
            );
            let rect = ResolvedRect::new(
                pad.left.get() + cursor + m_start,
                pad.top.get() + line_y + offset,
                (plan.sizes[k] - margins[idx]).max(0.0),
                content.max(0.0),
            );
            cursor += plan.sizes[k] + plan.gap_px;
            place_wrapped_child(arena, child, rect);
            layout_node_full(
                arena,
                child,
                Constraints::tight(rect.width, rect.height),
                result,
                node_abs,
            );
        }
        line_y += band_outer;
        if li + 1 < lines.len() {
            line_y += gap_cross + extra_between;
        }
        last_end = line_start + total_used;
    }
    last_end
}

fn horizontal_band(
    arena: &mut TreeArena,
    layout: WrapLayout<'_>,
    s: usize,
    e: usize,
    sizes: &[f32],
) -> (f32, SmallVec<[f32; 8]>) {
    let mut band_outer = 0.0_f32;
    let mut intrinsics: SmallVec<[f32; 8]> = SmallVec::with_capacity(e - s);
    for (k, size) in sizes.iter().enumerate().take(e - s) {
        let idx = s + k;
        let child = layout.normal[idx];
        let (m_top, m_bottom, height_intent) = {
            let c = arena.get(child);
            (c.style.margin.top.get(), c.style.margin.bottom.get(), c.style.height)
        };
        let intrinsic = if height_intent.is_fit() {
            let assigned_w = (*size - layout.margins[idx]).max(0.0);
            compute_child_desired(
                arena,
                child,
                Constraints::tight_width(assigned_w),
                None,
                None,
            )
            .height
            .get()
        } else {
            0.0
        };
        intrinsics.push(intrinsic);
        let drive = match height_intent {
            crate::foundation::Size::Fit => intrinsic + m_top + m_bottom,
            crate::foundation::Size::Fixed(v) => v.max(0.0) + m_top + m_bottom,
            crate::foundation::Size::Percent(r) if layout.content_h.is_finite() => {
                (layout.content_h * r).max(0.0)
            }
            crate::foundation::Size::Fill | crate::foundation::Size::Fold
                if layout.content_h.is_finite() =>
            {
                layout.content_h
            }
            _ => 0.0,
        };
        band_outer = band_outer.max(drive);
    }
    (band_outer, intrinsics)
}

fn vertical_band(
    arena: &mut TreeArena,
    layout: WrapLayout<'_>,
    s: usize,
    e: usize,
    sizes: &[f32],
) -> (f32, SmallVec<[f32; 8]>) {
    let mut band_outer = 0.0_f32;
    let mut intrinsics: SmallVec<[f32; 8]> = SmallVec::with_capacity(e - s);
    for (k, idx) in (s..e).enumerate() {
        let child = layout.normal[idx];
        let (m_left, m_right, width_intent) = {
            let c = arena.get(child);
            (c.style.margin.left.get(), c.style.margin.right.get(), c.style.width)
        };
        let intrinsic = if width_intent.is_fit() {
            let assigned_w = (sizes[k] - layout.margins[idx]).max(0.0);
            compute_child_desired_for_height(
                arena,
                child,
                Constraints::tight_width(assigned_w),
                Some(assigned_w),
                Some(layout.content_h),
            )
            .width
            .get()
        } else {
            0.0
        };
        intrinsics.push(intrinsic);
        let drive = match width_intent {
            crate::foundation::Size::Fit => intrinsic + m_left + m_right,
            crate::foundation::Size::Fixed(v) => v.max(0.0) + m_left + m_right,
            crate::foundation::Size::Percent(r) if layout.content_w.is_finite() => {
                (layout.content_w * r).max(0.0)
            }
            crate::foundation::Size::Fill | crate::foundation::Size::Fold
                if layout.content_w.is_finite() =>
            {
                layout.content_w
            }
            _ => 0.0,
        };
        band_outer = band_outer.max(drive);
    }
    (band_outer, intrinsics)
}

/// Places the children of a vertical wrapping container column by column.
///
/// Transpose of [`layout_wrapped_horizontal`]: children bucket along the main
/// (vertical) axis into columns, each column's outer width is its widest
/// child, columns advance left-to-right separated by the cross gap, and
/// `Alignment` applies within each column band. `content_w` serves `Percent`
/// widths only; pass `INFINITY` when unknown.
pub(crate) fn layout_wrapped_vertical(
    arena: &mut TreeArena,
    layout: WrapLayout<'_>,
    result: &mut LayoutResult,
    node_abs: Point,
) -> f32 {
    let WrapLayout {
        normal,
        desired,
        is_fill,
        grow,
        shrink,
        margins,
        min_sizes,
        content_w,
        content_h,
        pad,
        align,
        dist,
        gap_main,
        gap_cross,
        ..
    } = layout;
    let cols = plan_lines(desired, content_h, gap_main);
    let mut col_x = 0.0_f32;
    let mut last_end = 0.0_f32;
    for (ci, &(s, e)) in cols.iter().enumerate() {
        let n = e - s;
        let plan = allocate_main_axis(
            content_h,
            gap_main,
            dist,
            &MainAxisItems {
                desired: &desired[s..e],
                is_fill: &is_fill[s..e],
                grow: &grow[s..e],
                shrink: &shrink[s..e],
                margins: &margins[s..e],
                min_sizes: &min_sizes[s..e],
            },
        );
        let (band_outer, intrinsics) = vertical_band(arena, layout, s, e, &plan.sizes);
        let total_used = if n > 0 {
            plan.sizes.iter().sum::<f32>() + (n - 1) as f32 * plan.gap_px
        } else {
            0.0
        };
        let mut cursor = line_base(dist, content_h, total_used);
        let col_start = cursor;
        for k in 0..n {
            let idx = s + k;
            let child = normal[idx];
            let (m_top, m_left, m_right, width_intent) = {
                let c = arena.get(child);
                (
                    c.style.margin.top.get(),
                    c.style.margin.left.get(),
                    c.style.margin.right.get(),
                    c.style.width,
                )
            };
            let parent = match width_intent {
                crate::foundation::Size::Percent(_) => content_w,
                _ => band_outer,
            };
            // `resolve_child_cross` is axis-agnostic: parent band, intent,
            // intrinsic, margins in axis order.
            let (content, offset) = resolve_child_cross(
                align,
                parent,
                width_intent,
                intrinsics[k],
                CrossMargins {
                    start: m_left,
                    end: m_right,
                },
            );
            let rect = ResolvedRect::new(
                pad.left.get() + col_x + offset,
                pad.top.get() + cursor + m_top,
                content.max(0.0),
                (plan.sizes[k] - margins[idx]).max(0.0),
            );
            cursor += plan.sizes[k] + plan.gap_px;
            place_wrapped_child(arena, child, rect);
            layout_node_full(
                arena,
                child,
                Constraints::tight(rect.width, rect.height),
                result,
                node_abs,
            );
        }
        col_x += band_outer;
        if ci + 1 < cols.len() {
            col_x += gap_cross;
        }
        last_end = col_start + total_used;
    }
    last_end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buckets_three_plus_lonely() {
        // avail 100, gap 8: 30+8+30+8+30 = 106 > 100 → [30,30] then [30] + [80]...
        let lines = plan_lines(&[30.0, 30.0, 30.0, 80.0], 100.0, 8.0);
        assert_eq!(lines, vec![(0, 2), (2, 3), (3, 4)]);
    }

    #[test]
    fn oversized_loner_keeps_own_line() {
        let lines = plan_lines(&[200.0, 20.0], 100.0, 8.0);
        assert_eq!(lines, vec![(0, 1), (1, 2)]);
    }

    #[test]
    fn unbounded_is_single_line() {
        let lines = plan_lines(&[200.0, 300.0], f32::INFINITY, 8.0);
        assert_eq!(lines, vec![(0, 2)]);
    }

    #[test]
    fn empty_has_no_lines() {
        assert!(plan_lines(&[], 100.0, 8.0).is_empty());
    }
}
