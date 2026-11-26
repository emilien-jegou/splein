// Responsibility: Second-phase batching unit coverage.

use super::*;

use super::*;

fn glyph(pos: [f32; 2]) -> GlyphVertex {
    GlyphVertex {
        pos,
        uv: [0.0, 0.0],
        color: [1.0; 4],
    }
}

fn push_glyph_quad(batch: &mut Batch, x: f32, y: f32, scissor: Option<ResolvedRect>) {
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
        page: 0,
    });
}

#[test]
fn disjoint_same_key_glyphs_merge_into_one_draw() {
    let mut batch = Batch::new();
    push_glyph_quad(&mut batch, 0.0, 0.0, None);
    push_glyph_quad(&mut batch, 100.0, 0.0, None);
    let stats = batch.plan();
    assert_eq!(stats.draws_before, 2);
    assert_eq!(stats.draws_after, 1);
    assert_eq!(batch.ops.len(), 1);
    match &batch.ops[0] {
        Op::Glyphs { start, count, .. } => {
            assert_eq!(*start, 0);
            assert_eq!(*count, 12);
        }
        _ => panic!("expected merged glyphs"),
    }
    assert_eq!(batch.glyph_verts.len(), 12);
}

#[test]
fn overlapping_draw_breaks_the_reorder_run() {
    let mut batch = Batch::new();
    push_glyph_quad(&mut batch, 0.0, 0.0, None);
    push_glyph_quad(&mut batch, 100.0, 0.0, None);
    // Overlaps the first quad, so it cannot join the first run.
    push_glyph_quad(&mut batch, 2.0, 2.0, None);
    batch.plan();
    assert_eq!(batch.ops.len(), 2);
    let counts: Vec<u32> = batch
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Glyphs { count, .. } => Some(*count),
            _ => None,
        })
        .collect();
    assert_eq!(counts, vec![12, 6]);
}

#[test]
fn overlapping_materials_keep_painter_order() {
    let mut batch = Batch::new();
    let region = ResolvedRect::new(10.0, 10.0, 20.0, 20.0);
    for _ in 0..2 {
        batch.ops.push(Op::SurfaceDirect {
            region,
            underlay_region: region,
            paint: LayerPaint::default(),
            scissor: None,
        });
    }
    let stats = batch.plan();
    assert_eq!(stats.draws_before, 2);
    assert_eq!(stats.draws_after, 2);
    assert!(matches!(batch.ops[0], Op::SurfaceDirect { .. }));
    assert!(matches!(batch.ops[1], Op::SurfaceDirect { .. }));
}

#[test]
fn layer_ops_are_barriers_and_vertex_ranges_are_remapped() {
    let mut batch = Batch::new();
    batch.rect_verts.push(RectVertex {
        pos: [1.0, 2.0],
        color: [1.0; 4],
    });
    batch.ops.push(Op::BeginLayer {
        id: riode::scene::command::LayerId(1),
        region: ResolvedRect::new(0.0, 0.0, 10.0, 10.0),
        surface_region: ResolvedRect::new(0.0, 0.0, 10.0, 10.0),
        paint: LayerPaint::default(),
        fresh: true,
        clear_start: 0,
        clear_count: 1,
        revision: 1,
        cacheable: false,
    });
    push_glyph_quad(&mut batch, 0.0, 0.0, None);
    batch.ops.push(Op::EndLayer {
        start: 0,
        count: 1,
        scissor: None,
        region: ResolvedRect::new(0.0, 0.0, 10.0, 10.0),
        surface_region: ResolvedRect::new(0.0, 0.0, 10.0, 10.0),
        paint: LayerPaint::default(),
    });
    batch.plan();
    assert_eq!(batch.ops.len(), 3);
    match &batch.ops[0] {
        Op::BeginLayer {
            clear_start,
            clear_count,
            ..
        } => {
            assert_eq!((*clear_start, *clear_count), (0, 1));
        }
        _ => panic!("expected begin layer"),
    }
    assert_eq!(batch.rect_verts.len(), 2);
}
