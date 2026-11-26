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

pub(super) fn op_bounds(
    op: &Op,
    rect: &[RectVertex],
    glyph: &[GlyphVertex],
    image: &[ImageVertex],
) -> ResolvedRect {
    let range = |start: u32, count: u32| start as usize..(start + count) as usize;
    match op {
        Op::BaseQuads { start, count } => {
            vert_bounds(rect[range(*start, *count)].iter().map(|v| v.pos))
        }
        Op::Glyphs { start, count, .. } => {
            vert_bounds(glyph[range(*start, *count)].iter().map(|v| v.pos))
        }
        Op::Images { start, count, .. } => {
            vert_bounds(image[range(*start, *count)].iter().map(|v| v.pos))
        }
        Op::SurfaceDirect {
            region,
            underlay_region,
            ..
        } => region.union(underlay_region),
        Op::AfterChildren { region, .. } => *region,
        Op::EndLayer { start, count, .. } => {
            vert_bounds(rect[range(*start, *count)].iter().map(|v| v.pos))
        }
        Op::BeginLayer { .. } => ResolvedRect::ZERO,
    }
}
