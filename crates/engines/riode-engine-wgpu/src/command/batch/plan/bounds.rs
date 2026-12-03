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
    ResolvedRect::new(min[0], min[1], max[0] - min[0], max[1] - min[1])
}

/// Conservative one-device-pixel outset. Two quads that only touch at an
/// edge can still share a rasterized sample along that edge; inflating keeps
/// them ordered.
fn padded(rect: ResolvedRect) -> ResolvedRect {
    if rect.is_empty() {
        return rect;
    }
    ResolvedRect::new(
        rect.x - 1.0,
        rect.y - 1.0,
        rect.width + 2.0,
        rect.height + 2.0,
    )
}

/// The four vertex buffers a draw's bounds are measured over: one borrow of
/// the batch, grouped so a bounds question stays two arguments.
pub(crate) struct VertexSlices<'a> {
    pub rect: &'a [RectVertex],
    pub glyph: &'a [GlyphVertex],
    pub path: &'a [RectVertex],
    pub image: &'a [ImageVertex],
}

pub(super) fn op_bounds(op: &Op, verts: &VertexSlices) -> ResolvedRect {
    padded(raw_bounds(op, verts))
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
        // contains `content`, the shape geometry box.
        Op::SurfaceDirect { region, .. } => *region,
        Op::Chain { region, .. } => *region,
        Op::EndLayer { start, count, .. } => {
            vert_bounds(verts.rect[range(*start, *count)].iter().map(|v| v.pos))
        }
        Op::BeginLayer { .. } => ResolvedRect::ZERO,
    }
}
