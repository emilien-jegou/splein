// Responsibility: Pins painter order — what the reorder run may not move, and the barriers that
// stop it.

use super::test_support::*;
use super::*;

#[test]
fn overlapping_runs_keep_painter_order_whatever_the_key_says() {
    let key_of = |page: u16| {
        op_key(&Op::Glyphs {
            start: 0,
            count: 6,
            scissor: None,
            linear: true,
            page,
        })
    };
    // The probe is only worth its assertions if the sort would have swapped the pair, so the pair is
    // *found* rather than assumed: two pages whose keys order the opposite way to the declaration
    // order the test writes them in. A key change that removes such a pair fails this line instead of
    // quietly turning the test below into a test of nothing.
    let (first, second) = (1..=16u16)
        .find_map(|first| {
            (0..first)
                .find(|second| key_of(first) > key_of(*second))
                .map(|second| (first, second))
        })
        .expect("two pages whose keys sort against declaration order");
    let mut batch = Batch::new();
    push_glyph_quad_on_page(&mut batch, 0.0, 0.0, None, first);
    push_glyph_quad_on_page(&mut batch, 2.0, 2.0, None, second);
    batch.plan();
    let pages: Vec<u16> = batch
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Glyphs { page, .. } => Some(*page),
            _ => None,
        })
        .collect();
    assert_eq!(
        pages,
        vec![first, second],
        "the sort moved an overlapping run, so the second colour painted under the first"
    );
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
    let region = ResolvedRect::builder()
        .x(10.0)
        .y(10.0)
        .width(20.0)
        .height(20.0)
        .build();
    for _ in 0..2 {
        batch.ops.push(Op::SurfaceDirect {
            region,
            content: region,
            paint: LayerPaint::default(),
            scissor: None,
            instances: None,
        });
    }
    let stats = batch.plan();
    assert_eq!(stats.draws_before, 2);
    assert_eq!(stats.draws_after, 2);
    assert!(matches!(batch.ops[0], Op::SurfaceDirect { .. }));
    assert!(matches!(batch.ops[1], Op::SurfaceDirect { .. }));
}

#[test]
fn edge_touching_quads_stay_ordered() {
    let mut batch = Batch::new();
    push_glyph_quad(&mut batch, 0.0, 0.0, None);
    push_glyph_quad(&mut batch, 10.0, 0.0, None);
    batch.plan();
    assert_eq!(
        batch.ops.len(),
        2,
        "edge-sharing quads must not be reordered across a shared raster sample"
    );
}

#[test]
fn overlapping_quads_never_change_relative_order() {
    let mut batch = Batch::new();
    let mut rects = Vec::new();
    let mut state = 0x9E3779B97F4A7C15u64;
    let mut next = |limit: f32| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((state >> 33) as f32 / (u32::MAX >> 1) as f32) * limit
    };
    for id in 0..40u32 {
        let x = next(180.0);
        let y = next(140.0);
        let w = 8.0 + next(30.0);
        let h = 8.0 + next(30.0);
        rects.push(ResolvedRect::builder().x(x).y(y).width(w).height(h).build());
        let start = batch.glyph_verts.len() as u32;
        for [dx, dy] in [[0.0, 0.0], [w, 0.0], [0.0, h], [w, 0.0], [w, h], [0.0, h]] {
            batch.glyph_verts.push(GlyphVertex {
                pos: [x + dx, y + dy],
                uv: [0.0, 0.0],
                color: [id as f32, 0.0, 0.0, 1.0],
            });
        }
        batch.ops.push(Op::Glyphs {
            start,
            count: 6,
            scissor: None,
            linear: true,
            page: 0,
        });
    }
    batch.plan();

    // Recover the original quad id of every output vertex block.
    let mut output_order = Vec::new();
    let mut index = 0;
    while index < batch.glyph_verts.len() {
        output_order.push(batch.glyph_verts[index].color[0] as usize);
        index += 6;
    }
    assert_eq!(output_order.len(), 40, "every quad must survive");
    let mut seen = [false; 40];
    for id in &output_order {
        assert!(!seen[*id], "quad emitted twice");
        seen[*id] = true;
    }

    let position: Vec<usize> = {
        let mut p = vec![0usize; 40];
        for (slot, id) in output_order.iter().enumerate() {
            p[*id] = slot;
        }
        p
    };
    for i in 0..40 {
        for j in (i + 1)..40 {
            if rects[i].intersects(&rects[j]) {
                assert!(
                    position[i] < position[j],
                    "overlapping quads {i},{j} were reordered"
                );
            }
        }
    }
}
