// Responsibility: Device-space draw bounds used to prove reorder safety.

use super::*;

fn vert_bounds(positions: impl Iterator<Item = [f32; 2]>) -> ResolvedRect {
    let mut min = [f32::INFINITY; 2];
    let mut max = [f32::NEG_INFINITY; 2];
    for pos in positions {
        min[0] = min[0].min(pos[0]);
        min[1] = min[1].min(pos[1]);
        max[0] = max[0].max(pos[0]);
        max[1] = max[1].max(pos[1]);
    }
    if !min[0].is_finite() {
        return ResolvedRect::ZERO;
    }
    ResolvedRect::builder()
        .x(min[0])
        .y(min[1])
        .width(max[0] - min[0])
        .height(max[1] - min[1])
        .build()
}

/// Conservative one-device-pixel outset. Two quads that only touch at an
/// edge can still share a rasterized sample along that edge; inflating keeps
/// them ordered.
///
/// The one statement of that padding in the crate: the planner registers an op's bounds through it,
/// and the emitter proves two boxes disjoint through it (`Batch::push_surface`), so a run the planner
/// accepts and a run the emitter accepts cannot disagree about what "touching" means.
pub(crate) fn padded(rect: ResolvedRect) -> ResolvedRect {
    if rect.is_empty() {
        return rect;
    }
    ResolvedRect::builder()
        .x(rect.x - 1.0)
        .y(rect.y - 1.0)
        .width(rect.width + 2.0)
        .height(rect.height + 2.0)
        .build()
}

/// The four vertex buffers a draw's bounds are measured over: one borrow of
/// the batch, grouped so a bounds question stays two arguments.
pub(crate) struct VertexSlices<'a> {
    pub rect: &'a [RectVertex],
    pub glyph: &'a [GlyphVertex],
    pub path: &'a [RectVertex],
    pub image: &'a [ImageVertex],
}

/// The smallest rect holding both. Empty counts as nothing to hold, so a degenerate member cannot
/// drag the box to the origin.
fn union(a: ResolvedRect, b: ResolvedRect) -> ResolvedRect {
    if a.is_empty() {
        return b;
    }
    if b.is_empty() {
        return a;
    }
    let x1 = (a.x + a.width).max(b.x + b.width);
    let y1 = (a.y + a.height).max(b.y + b.height);
    let x0 = a.x.min(b.x);
    let y0 = a.y.min(b.y);
    ResolvedRect::builder()
        .x(x0)
        .y(y0)
        .width(x1 - x0)
        .height(y1 - y0)
        .build()
}

pub(super) fn op_bounds(op: &Op, verts: &VertexSlices) -> ResolvedRect {
    padded(raw_bounds(op, verts))
}

/// Collects the device boxes one op draws, padded, in the form the run proof reads them.
///
/// One box for every kind of op, and several for a surface the emitter folded other stamps into: the
/// proof is about the *boxes*, so each member has to register on its own, exactly as it would have if
/// the emitter had left it its own op. Registering the union instead would swear that nothing sits
/// between two members, which is the opposite of what a union means.
///
/// Written into the caller's buffer because the loop measures these once and reads them twice — to
/// prove the newcomer disjoint from the run, and to register it — and it used to recompute the whole
/// bounds query for each half. On a page of two thousand boxes that second measurement was a share of
/// what an op cost. The buffer is the loop's, so nothing here allocates.
pub(super) fn op_boxes(op: &Op, verts: &VertexSlices, into: &mut Vec<ResolvedRect>) {
    match op {
        Op::SurfaceDirect {
            region,
            content,
            instances,
            ..
        } => into.extend(
            Op::placements(region, content, instances.as_deref())
                .map(|placement| padded(placement.region)),
        ),
        _ => into.push(op_bounds(op, verts)),
    }
}

fn raw_bounds(op: &Op, verts: &VertexSlices) -> ResolvedRect {
    let range = |start: u32, count: u32| start as usize..(start + count) as usize;
    match op {
        Op::BaseQuads { start, count } => {
            vert_bounds(verts.rect[range(*start, *count)].iter().map(|v| v.pos))
        }
        Op::Glyphs { start, count, .. } => {
            vert_bounds(verts.glyph[range(*start, *count)].iter().map(|v| v.pos))
        }
        Op::Path { start, count, .. } => {
            vert_bounds(verts.path[range(*start, *count)].iter().map(|v| v.pos))
        }
        Op::Images { start, count, .. } => {
            vert_bounds(verts.image[range(*start, *count)].iter().map(|v| v.pos))
        }
        // `region` is the coverage box (the paint outsets): it already
        // contains `content`, the shape geometry box. A planned batch covers
        // the union of its instances, which is what an order proof reads: the
        // op either misses a rect or does not, whatever it stamps inside.
        Op::SurfaceDirect {
            region, instances, ..
        } => instances
            .iter()
            .flat_map(|list| list.iter())
            .fold(*region, |acc, placement| union(acc, placement.region)),
        Op::Chain { region, .. } => *region,
        Op::EndLayer { start, count, .. } => {
            vert_bounds(verts.rect[range(*start, *count)].iter().map(|v| v.pos))
        }
        Op::BeginLayer { .. } => ResolvedRect::ZERO,
    }
}
