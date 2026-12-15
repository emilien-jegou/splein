// Responsibility: Proof that the emitter folds one program's surfaces into one draw, and refuses the
// rest.

//! Two things have to be true at once for a fold to be a fold rather than a reorder: the boxes must be
//! provably disjoint (so any drawing order is the same picture), and the draw must carry no state per
//! box that a batch cannot hold twice. Every test below is one of those two facts, in both directions
//! — what joins the run, and what must not.
//!
//! What this file deliberately does not re-test is the planner's own lane (`plan/instance_tests.rs`):
//! the two share the key and the padding rule, and the last test here is the hand-off — the plan
//! consumes a stream the emitter already folded and does not fold it twice.

use super::*;

/// A pass with a program, a payload, and nothing it needs: what an instance record carries.
struct Tint;

impl riode_core::foundation::Pass for Tint {
    fn body(&self) -> &'static str {
        "fn tint(c: vec4<f32>) -> vec4<f32> { return c * 0.5; }"
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &riode_core::foundation::Geo, lanes: &mut [f32]) {
        lanes.fill(0.5);
    }
}

/// The same pass with one expression different: the program is not the same program.
struct Dimmer;

impl riode_core::foundation::Pass for Dimmer {
    fn body(&self) -> &'static str {
        "fn tint(c: vec4<f32>) -> vec4<f32> { return c * 0.25; }"
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &riode_core::foundation::Geo, lanes: &mut [f32]) {
        lanes.fill(0.25);
    }
}

fn paint_with(pass: Box<dyn riode_core::foundation::Pass>) -> LayerPaint {
    LayerPaint {
        surface: Some(riode_core::foundation::Chain::from_boxes(vec![pass])),
        ..LayerPaint::default()
    }
}

fn solid() -> LayerPaint {
    paint_with(Box::new(Tint))
}

/// A 20×20 box at `x`, alone on its row: `(x, 10)` to `(x + 20, 30)`.
fn box_at(x: f32) -> ResolvedRect {
    ResolvedRect::builder()
        .x(x)
        .y(10.0)
        .width(20.0)
        .height(20.0)
        .build()
}

/// One surface of `paint` at `x`, scissored to its own region — what `material()` emits when no
/// ancestor clip cuts the box.
fn push(batch: &mut Batch, x: f32, paint: &LayerPaint) {
    let region = box_at(x);
    batch.push_surface(region, region, paint.clone(), Some(region));
}

/// One surface at `x` under a clip narrower than its box — `material()`'s other shape.
fn push_clipped(batch: &mut Batch, x: f32, paint: &LayerPaint, clip: ResolvedRect) {
    let region = box_at(x);
    batch.push_surface(region, region, paint.clone(), Some(clip));
}

/// Every box the op at `index` draws, its own first.
fn members(batch: &Batch, index: usize) -> Vec<Placement> {
    let Op::SurfaceDirect {
        region,
        content,
        instances,
        ..
    } = &batch.ops[index]
    else {
        panic!("the emitter pushed something that is not a surface");
    };
    Op::placements(region, content, instances.as_deref()).collect()
}

/// Two boxes of one program, far apart: one draw carries both, and neither box is lost.
#[test]
fn two_boxes_of_one_program_are_one_draw() {
    let mut batch = Batch::new();
    push(&mut batch, 10.0, &solid());
    push(&mut batch, 50.0, &solid());
    assert_eq!(batch.ops.len(), 1, "the second box became its own draw");
    // The accumulated placements land on the op when the run closes, which is what `plan` does
    // first — the list is only ever read afterwards.
    let stats = batch.plan();
    let drawn = members(&batch, 0);
    assert_eq!(drawn.len(), 2, "the fold lost a box");
    assert_eq!(drawn[1].region.x, 50.0, "the placement is not where the box is");
    assert_eq!(stats.draws_after, 1, "the plan split the emitter's run");
    assert_eq!(
        stats.instance_blocked, 0,
        "the plan had to re-fold what the emitter already folded",
    );
}

/// The proof the fold rests on: two boxes that only *touch* are not provably disjoint, because a
/// shared edge can still share a rasterized sample. They stay two draws, exactly as the planner
/// keeps them apart.
#[test]
fn touching_boxes_stay_two_draws() {
    let mut batch = Batch::new();
    push(&mut batch, 10.0, &solid());
    push(&mut batch, 30.0, &solid());
    assert_eq!(batch.ops.len(), 2, "a shared edge was treated as disjoint");
}

/// A box drawn after another box that is nowhere near it, with the same program: still a fold. The
/// index is what makes this answer affordable at two thousand boxes, so the far-apart case is the
/// case worth asserting.
#[test]
fn a_distant_box_still_joins_the_run() {
    let mut batch = Batch::new();
    push(&mut batch, 10.0, &solid());
    push(&mut batch, 900.0, &solid());
    push(&mut batch, 40.0, &solid());
    assert_eq!(batch.ops.len(), 1);
    batch.plan();
    assert_eq!(members(&batch, 0).len(), 3);
}

/// One expression apart is a different program: the batch stamps the first member's uniforms, so a
/// box whose shader differs must not be folded into another's draw.
#[test]
fn a_different_program_is_its_own_draw() {
    let mut batch = Batch::new();
    push(&mut batch, 10.0, &solid());
    push(&mut batch, 50.0, &paint_with(Box::new(Dimmer)));
    assert_eq!(batch.ops.len(), 2);
}

/// A clip tighter than the box is real state one draw cannot hold for two boxes, so it keeps its own
/// draw — and keeps its scissor, which is what makes it a scissor.
#[test]
fn a_clipped_box_is_its_own_draw() {
    let mut batch = Batch::new();
    push(&mut batch, 10.0, &solid());
    let clip = ResolvedRect::builder()
        .x(10.0)
        .y(10.0)
        .width(10.0)
        .height(20.0)
        .build();
    push_clipped(&mut batch, 230.0, &solid(), clip);
    assert_eq!(batch.ops.len(), 2);
    let Op::SurfaceDirect { scissor, .. } = &batch.ops[1] else {
        panic!("a surface was not a surface");
    };
    assert_eq!(*scissor, Some(clip), "the cut box lost the scissor that cuts it");
}

/// The fold reaches only the tail of the stream. A box of the same program emitted after something
/// else is a new run, because proving it disjoint from the boxes *around* that something else is the
/// whole-stream question the planner exists to answer.
#[test]
fn an_op_between_two_boxes_closes_the_run() {
    let mut batch = Batch::new();
    push(&mut batch, 10.0, &solid());
    batch.ops.push(Op::Path {
        start: 0,
        count: 0,
        scissor: None,
    });
    push(&mut batch, 50.0, &solid());
    assert_eq!(batch.ops.len(), 3, "the fold reached across an op it did not own");
}

/// Two retained chunks share a batch, and their ops are not one stream: the first op of a fresh chunk
/// must not join what the previous chunk left open.
#[test]
fn a_fresh_chunk_does_not_join_the_run_before_it() {
    let mut batch = Batch::new();
    push(&mut batch, 10.0, &solid());
    batch.begin_chunk(true);
    push(&mut batch, 50.0, &solid());
    assert_eq!(batch.ops.len(), 2);
}

/// A surface that is not instanceable at all — nothing in its paint for a batch to stamp — is
/// emitted exactly as it was before the fold existed.
#[test]
fn a_bare_surface_is_its_own_draw() {
    let mut batch = Batch::new();
    let bare = LayerPaint::default();
    push(&mut batch, 10.0, &bare);
    push(&mut batch, 50.0, &bare);
    assert_eq!(batch.ops.len(), 2);
}

/// A chunk emission is speculative and can be rolled back. The open run goes with the ops it was
/// adding to, or the next frame's first box would join a draw that no longer exists.
#[test]
fn a_rollback_forgets_the_open_run() {
    let mut batch = Batch::new();
    let checkpoint = batch.checkpoint();
    push(&mut batch, 10.0, &solid());
    batch.truncate(checkpoint);
    assert!(batch.ops.is_empty(), "the rollback kept an op");

    push(&mut batch, 50.0, &solid());
    assert_eq!(batch.ops.len(), 1);
    batch.plan();
    assert_eq!(
        members(&batch, 0).len(),
        1,
        "the new run inherited a placement from the rolled-back stream",
    );
}

/// The frame ends with one more fold the planner can still make: two runs of one program separated by
/// an unrelated op. The emitter cannot see across it; the planner can, and its count says so.
#[test]
fn the_planner_still_folds_across_what_the_emitter_could_not() {
    let mut batch = Batch::new();
    push(&mut batch, 10.0, &solid());
    push(&mut batch, 50.0, &solid());
    batch.ops.push(Op::Path {
        start: 0,
        count: 0,
        scissor: None,
    });
    push(&mut batch, 200.0, &solid());
    push(&mut batch, 240.0, &solid());
    assert_eq!(batch.ops.len(), 3);

    let stats = batch.plan();
    assert_eq!(
        stats.instance_blocked, 1,
        "the second run of the program was not folded into the first draw",
    );
    assert_eq!(stats.draws_after, 2, "the plan lost the path between the runs");
}
