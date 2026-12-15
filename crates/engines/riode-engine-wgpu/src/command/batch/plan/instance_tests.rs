// Responsibility: Pins what the planner batches into one op's placement list, and what it refuses.

use super::*;

/// A pass with a program, a payload, and nothing it needs: exactly what an instance record carries.
///
/// Nothing here declares instancing. The pass answers the same four questions every pass answers,
/// and the planner derives the rest — which is the point of the probes below.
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

/// A second program of the same shape: one expression different, nothing else. What a key that
/// looked at anything but the code would fold together.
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

/// A pass that reads the layer's own content, so no instance record can stand for it.
struct NeedsContent;

impl riode_core::foundation::Pass for NeedsContent {
    fn body(&self) -> &'static str {
        "fn read_content(c: vec4<f32>) -> vec4<f32> { return c; }"
    }

    fn param_lanes(&self) -> usize {
        0
    }

    fn params(&self, _geo: &riode_core::foundation::Geo, _lanes: &mut [f32]) {}

    fn needs(&self) -> riode_core::foundation::Needs {
        riode_core::foundation::Needs::CONTENT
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

/// One material surface of `paint`, at `x`, scissored to its own region — what `material()` emits
/// when no ancestor clip is tighter than the box.
fn push_surface(batch: &mut Batch, x: f32, paint: &LayerPaint) {
    let region = ResolvedRect::builder()
        .x(x)
        .y(10.0)
        .width(20.0)
        .height(20.0)
        .build();
    batch.ops.push(Op::SurfaceDirect {
        region,
        content: region,
        paint: paint.clone(),
        scissor: Some(region),
        instances: None,
    });
}

/// The placements one planned batch carries, or a panic naming what was found instead.
fn batch_placements(op: &Op) -> Vec<Placement> {
    let Op::SurfaceDirect {
        region,
        content,
        instances,
        ..
    } = op
    else {
        panic!("a planned batch was not a surface op");
    };
    Op::placements(region, content, instances.as_deref()).collect()
}

#[test]
fn boxes_of_one_program_plan_to_one_op_carrying_every_box() {
    let mut batch = Batch::new();
    let paint = solid();
    for x in [10.0f32, 50.0, 90.0, 130.0] {
        push_surface(&mut batch, x, &paint);
    }
    let stats = batch.plan();
    assert_eq!(stats.draws_before, 4);
    assert_eq!(
        stats.draws_after, 1,
        "four boxes of one program planned to more than one op"
    );
    assert_eq!(
        stats.merged, 0,
        "surfaces are not a kind the vertex-range merge takes; the lane is what grouped these"
    );
    assert_eq!(
        stats.instance_blocked, 3,
        "four boxes of one program were not counted as what the lane folded together"
    );
    let mut boxes = batch_placements(&batch.ops[0])
        .iter()
        .map(|placement| placement.region.x)
        .collect::<Vec<_>>();
    assert_eq!(boxes.len(), 4, "the op does not carry all four boxes");
    // The batch's order is the run's key order and says nothing: the run proof says its members
    // are pairwise disjoint, so the draw cannot tell one order from another.
    boxes.sort_by(f32::total_cmp);
    assert_eq!(boxes, vec![10.0, 50.0, 90.0, 130.0], "a box went missing");
}

#[test]
fn a_box_that_overlaps_another_is_not_in_its_batch() {
    // The run proof, not the key, is what makes a batch sound: two boxes of one program that
    // overlap are ordered draws, and one op cannot hold both without changing the picture.
    let mut batch = Batch::new();
    let paint = solid();
    push_surface(&mut batch, 10.0, &paint);
    push_surface(&mut batch, 20.0, &paint);
    let stats = batch.plan();
    assert_eq!(
        stats.draws_after, 2,
        "overlapping boxes were grouped into one op"
    );
    assert_eq!(stats.instance_blocked, 0);
}

/// One material surface of `paint`, at `x`, clipped to `clip` — what `material()` emits inside an
/// ancestor clip that is narrower than the box.
fn push_clipped(batch: &mut Batch, x: f32, paint: &LayerPaint, clip: ResolvedRect) {
    let region = ResolvedRect::builder()
        .x(x)
        .y(10.0)
        .width(20.0)
        .height(20.0)
        .build();
    batch.ops.push(Op::SurfaceDirect {
        region,
        content: region,
        paint: paint.clone(),
        scissor: Some(clip),
        instances: None,
    });
}

#[test]
fn a_box_straddling_its_clip_is_not_in_the_batch() {
    // `material()` scissors a surface to `clip ∩ region`, and a scissor that *equals* the region is
    // what says the clip does not cut this box. That equivalence is the lane's whole rule: a batch
    // draws its members' whole quads under no scissor, which is what each member drew alone only
    // when nothing clipped it. A box an ancestor clip cuts keeps a narrower scissor and stays its
    // own draw — the minority case, since a box inside a clip is measured as fully visible.
    let mut batch = Batch::new();
    for x in [10.0f32, 50.0] {
        push_surface(&mut batch, x, &solid());
    }
    push_clipped(
        &mut batch,
        230.0,
        &solid(),
        ResolvedRect::builder()
            .x(230.0)
            .y(10.0)
            .width(10.0)
            .height(20.0)
            .build(),
    );
    let stats = batch.plan();
    assert_eq!(
        stats.draws_after, 2,
        "a cut box was folded into the batch of the boxes its clip does not cut"
    );
    assert_eq!(
        stats.instance_blocked, 1,
        "the two unclipped boxes were not the ones the lane folded"
    );
    // The batch is *found*, not indexed: a run is emitted in key order, so which of the two ops is
    // first says nothing about which one the lane folded.
    let batch_op = batch
        .ops
        .iter()
        .find(|op| {
            matches!(
                op,
                Op::SurfaceDirect {
                    instances: Some(_),
                    ..
                }
            )
        })
        .expect("no op carried a batch");
    let Op::SurfaceDirect { scissor, .. } = batch_op else {
        unreachable!("found as a surface op");
    };
    assert_eq!(
        *scissor, None,
        "the batch kept a scissor it had already proved was the region"
    );
}

#[test]
fn a_different_boundary_policy_is_not_in_the_batch() {
    // The boundary is a per-element uniform read off the op's paint — not part of the program — and a
    // batch stamps the first member's value for every element. So two boxes whose shaders are
    // identical but whose out-of-capture reads mean different things are two draws. Nothing hashed
    // this before, because an address-wide key could only ever see one paint.
    let mut batch = Batch::new();
    push_surface(&mut batch, 10.0, &solid());
    let mut transparent = solid();
    transparent.boundary = riode_core::foundation::Boundary::Transparent;
    push_surface(&mut batch, 50.0, &transparent);
    let stats = batch.plan();
    assert_eq!(
        stats.draws_after, 2,
        "two boundary policies planned to one op"
    );
    assert_eq!(
        stats.instance_blocked, 0,
        "a different boundary policy was counted as a folded box"
    );
}

#[test]
fn a_surface_that_reads_its_content_is_not_instanceable() {
    let mut batch = Batch::new();
    let paint = paint_with(Box::new(NeedsContent));
    for x in [10.0f32, 50.0, 90.0] {
        push_surface(&mut batch, x, &paint);
    }
    let stats = batch.plan();
    assert_eq!(
        stats.instance_blocked, 0,
        "a pass needing its own content needs its own target per element"
    );
}

#[test]
fn two_paints_built_alike_are_one_program() {
    // The lane keys on the program, not on the paint's address. `Chain::collect` allocates a fresh
    // chain per element, so a page of one `fill=` hands every box its own `LayerPaint`; an address
    // key made all of them distinct, which is why the lane reported `merged_draws` 0 and 2051
    // draws at 2048 boxes. Two paints built from one source are one program, so one op carries
    // both.
    let mut batch = Batch::new();
    let (first, second) = (solid(), solid());
    push_surface(&mut batch, 10.0, &first);
    push_surface(&mut batch, 50.0, &second);
    let stats = batch.plan();
    assert_eq!(
        stats.draws_after, 1,
        "two alike paints were left as two draws"
    );
    assert_eq!(
        stats.instance_blocked, 1,
        "the folded box was not counted as what the lane took"
    );
}

#[test]
fn a_different_program_is_not_in_the_batch() {
    // The other direction, and the reason the key is the program rather than something coarser
    // like the pass count: a pass whose body differs is different code, so no key may merge it
    // however alike the rest of the paint is.
    let mut batch = Batch::new();
    push_surface(&mut batch, 10.0, &solid());
    push_surface(&mut batch, 50.0, &paint_with(Box::new(Dimmer)));
    let stats = batch.plan();
    assert_eq!(stats.draws_after, 2, "two programs planned to one op");
    assert_eq!(
        stats.instance_blocked, 0,
        "a different program was counted as a folded box"
    );
}
