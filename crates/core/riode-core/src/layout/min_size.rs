// Single responsibility: Min-content size of a node along one axis, the CSS `min-*: auto` shrink floor.

use smallvec::SmallVec;

use super::imports::*;

pub(crate) fn compute_min_size(arena: &mut TreeArena, id: NodeId, axis: Direction) -> f32 {
    if let Some(cached) = cached_min_size(&arena.get(id).state.core.cache, axis) {
        return cached;
    }

    let measured = measure_min_size(arena, id, axis).max(0.0);
    match axis {
        Direction::Horizontal => arena.get_mut(id).state.core.cache.min_inline = Some(measured),
        Direction::Vertical => arena.get_mut(id).state.core.cache.min_block = Some(measured),
    }
    measured
}

/// Whether `clip` on this axis removes the content floor — which is only true of a **viewport**.
///
/// Scrolled content stays reachable, so a viewport may be smaller than what it holds; that is CSS's
/// automatic minimum size for a scroll container, and the one case where a clip is a sizing fact. A
/// box that only *crops* keeps its floor: `clip` is a painting decision, and letting it answer
/// `min-content` with the padding meant writing `clip` to stop paint spilling also silently allowed
/// the box to be crushed. An author who wants the crush says so, with `min-w=0`.
fn floor_is_reachable(style: &NodeStyle, axis: Direction) -> bool {
    let clipped = match axis {
        Direction::Horizontal => style.clip.x,
        Direction::Vertical => style.clip.y,
    };
    style.scrollable && clipped
}

fn cached_min_size(cache: &LayoutCache, axis: Direction) -> Option<f32> {
    match axis {
        Direction::Horizontal => cache.min_inline,
        Direction::Vertical => cache.min_block,
    }
}

fn measure_min_size(arena: &mut TreeArena, id: NodeId, axis: Direction) -> f32 {
    // Read under one shared borrow, mutate after it ends: the `style.clone()` that used to sit here
    // was paying for a whole `NodeStyle` — paint layers included — on every min-content query, and
    // the primitive and the style it reads both come from the same node.
    let (pad, reachable, leaf_floor) = {
        let node = arena.get(id);
        let style = &node.style;
        // A min-content pass has no containing block to name: the box's own offer is exactly what
        // this pass is computing toward, so a share in the padding is zero here (CSS's own rule for
        // a percentage against an indefinite size). It contributes to the used size, not the floor.
        let pad = match axis {
            Direction::Horizontal => style.padding.horizontal(None),
            Direction::Vertical => style.padding.vertical(None),
        };
        let reachable = floor_is_reachable(style, axis);
        // Encapsulated polymorphic dispatch: no leaking of leaf variants
        let floor = node.kind.primitive().map(|p| p.min_content(style, axis));
        (pad, reachable, floor)
    };
    if reachable {
        return pad;
    }
    let content_floor = leaf_floor.unwrap_or_else(|| min_group_size(arena, id, axis));
    // A declared `Fixed` size is the flex BASIS, not the floor: the
    // `min-*: auto` floor is the content minimum, so a fixed-width box can
    // still give way to a shrinking line (its own `min-*` prop raises the
    // floor explicitly). Counting the declared width as the floor made
    // every fixed box unshrinkable and left overflow undistributed.
    content_floor + pad
}

fn min_group_size(arena: &mut TreeArena, id: NodeId, axis: Direction) -> f32 {
    let (own_dir, gap, wrapping) = {
        // `LayoutConfig` is read for three scalars; cloning it first copied the sharing groups with
        // it, on every min-content query of every container.
        let layout = &arena.get(id).style.layout;
        (
            layout.direction,
            layout.effective_gap(),
            layout.wrap == Wrap::Auto,
        )
    };

    let flow: SmallVec<[NodeId; 8]> = arena
        .each_child(id)
        .filter(|child| {
            let style = &arena.get(*child).style;
            (style.reserve || !style.position.is_absolute())
                && arena.get(*child).state.core.presence.occupies_space()
        })
        .collect();
    if flow.is_empty() {
        let pad = arena.get(id).style.padding;
        return match axis {
            Direction::Horizontal => pad.horizontal(None),
            Direction::Vertical => pad.vertical(None),
        };
    }

    let mut sum = 0.0_f32;
    let mut widest = 0.0_f32;
    for child in &flow {
        let child_min = compute_min_size(arena, *child, axis);
        let margins = match axis {
            // The child's containing block is this box's content, which is what this pass is
            // measuring — so a share in its margin has no reference and states nothing.
            Direction::Horizontal => arena.get(*child).style.margin.horizontal(None),
            Direction::Vertical => arena.get(*child).style.margin.vertical(None),
        };
        let item = child_min + margins;
        sum += item;
        widest = widest.max(item);
    }

    // An app-arranged container has no main axis to stack along, so its floor is the widest child on
    // each axis rather than a sum the arrangement may well overlap: a circle of four children is as
    // small as its widest one, not as four in a row.
    let custom = arena.get(id).style.layout.arranger.is_some();
    if custom || own_dir != axis || (own_dir == axis && wrapping) {
        let pad = arena.get(id).style.padding;
        return widest
            + match axis {
                Direction::Horizontal => pad.horizontal(None),
                Direction::Vertical => pad.vertical(None),
            };
    }
    let gap_px = gap.along(axis).0;
    let pad = arena.get(id).style.padding;
    sum + gap_px * (flow.len().saturating_sub(1)) as f32
        + match axis {
            Direction::Horizontal => pad.horizontal(None),
            Direction::Vertical => pad.vertical(None),
        }
}

#[cfg(test)]
#[path = "min_size_tests.rs"]
mod tests;
