// Responsibility: The batching probes' shared fixtures — one glyph quad, with or without a page.

use super::*;

pub(super) fn glyph(pos: [f32; 2]) -> GlyphVertex {
    GlyphVertex {
        pos,
        uv: [0.0, 0.0],
        color: [1.0; 4],
    }
}

pub(super) fn push_glyph_quad(batch: &mut Batch, x: f32, y: f32, scissor: Option<ResolvedRect>) {
    push_glyph_quad_on_page(batch, x, y, scissor, 0);
}

pub(super) fn push_glyph_quad_on_page(
    batch: &mut Batch,
    x: f32,
    y: f32,
    scissor: Option<ResolvedRect>,
    page: u16,
) {
    let start = batch.glyph_verts.len() as u32;
    for [dx, dy] in [
        [0.0, 0.0],
        [10.0, 0.0],
        [0.0, 10.0],
        [10.0, 0.0],
        [10.0, 10.0],
        [0.0, 10.0],
    ] {
        batch.glyph_verts.push(glyph([x + dx, y + dy]));
    }
    batch.ops.push(Op::Glyphs {
        start,
        count: 6,
        scissor,
        linear: true,
        page,
    });
}
