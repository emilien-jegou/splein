// Responsibility: Proof that a layer which only multiplies its content is folded, and that every case
// where that would change a pixel is refused.

//! Each test is one of the six facts `composite.rs` requires, stated from the side that must be
//! refused — because that is the side that costs a picture. The accepted side is asserted once, in
//! `a_layer_that_only_multiplies_is_folded`, so the fold is known to fire at all.
//!
//! What none of these can say is that the folded frame is *pretty*: the equivalence is pointwise
//! multiplication distributed over disjoint boxes, and the pixel-level check is a frame on screen.

use super::composite::fold_composite_layers;
use super::*;

/// A pass that multiplies by `amount` and reads nothing: what `opacity=` compiles to.
struct Scale(f32);

impl riode_core::foundation::Pass for Scale {
    fn body(&self) -> &'static str {
        "fn pass_apply(p: ptr<function, FragmentPayload>, u: vec4<f32>) { (*p).color = (*p).color * u.x; }"
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &riode_core::foundation::Geo, lanes: &mut [f32]) {
        lanes[0] = self.0;
    }
}

/// A pass that samples its neighbourhood: a pixel at the edge of one box is a pixel of the box next
/// door, which inside the group's target is its own content and outside it is the parent's.
struct Neighbourhood;

impl riode_core::foundation::Pass for Neighbourhood {
    fn body(&self) -> &'static str {
        "fn pass_apply(p: ptr<function, FragmentPayload>, u: vec4<f32>) { (*p).color = (*p).color * u.x; }"
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &riode_core::foundation::Geo, lanes: &mut [f32]) {
        lanes[0] = 1.0;
    }

    fn reach(&self, _geo: &riode_core::foundation::Geo) -> riode_core::foundation::Reach {
        riode_core::foundation::Reach::sampling(riode_core::foundation::Outsets::all(2.0))
    }
}

/// A pass that reads the layer's own content, so no per-member stage can stand for it.
struct ReadsContent;

impl riode_core::foundation::Pass for ReadsContent {
    fn body(&self) -> &'static str {
        "fn pass_apply(p: ptr<function, FragmentPayload>, u: vec4<f32>) { (*p).color = (*p).color * u.x; }"
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &riode_core::foundation::Geo, lanes: &mut [f32]) {
        lanes[0] = 1.0;
    }

    fn needs(&self) -> riode_core::foundation::Needs {
        riode_core::foundation::Needs::CONTENT
    }
}

fn box_at(x: f32, y: f32, w: f32, h: f32) -> ResolvedRect {
    ResolvedRect::builder()
        .x(x)
        .y(y)
        .width(w)
        .height(h)
        .build()
}

/// A box's paint: a surface chain and the composite stage the layer would have run.
fn member_paint() -> riode_core::foundation::LayerPaint {
    riode_core::foundation::LayerPaint {
        surface: Some(riode_core::foundation::Chain::collect([Scale(1.0)])),
        ..riode_core::foundation::LayerPaint::default()
    }
}

fn composite_of(passes: Vec<Box<dyn riode_core::foundation::Pass>>) -> riode_core::foundation::Chain {
    riode_core::foundation::Chain::from_boxes(passes)
}

/// The one-element form, for the passes below: a chain of one stage is what `opacity=` produces.
fn one(pass: Box<dyn riode_core::foundation::Pass>) -> riode_core::foundation::Chain {
    composite_of(vec![pass])
}

fn layer_paint(composite: riode_core::foundation::Chain) -> riode_core::foundation::LayerPaint {
    riode_core::foundation::LayerPaint {
        composite: Some(composite),
        ..riode_core::foundation::LayerPaint::default()
    }
}

/// A surface op: one box of `paint`, scissored to its own region.
fn surface(region: ResolvedRect, paint: riode_core::foundation::LayerPaint) -> Op {
    Op::SurfaceDirect {
        region,
        content: region,
        paint,
        scissor: Some(region),
        instances: None,
    }
}

fn begin(region: ResolvedRect, scissor: Option<ResolvedRect>, paint: riode_core::foundation::LayerPaint) -> Op {
    Op::BeginLayer {
        mask_cut: riode_core::scene::command::MaskCut::Surface,
        id: riode_core::scene::command::LayerId::from_packed(1),
        region,
        content: region,
        scissor,
        paint,
        fresh: false,
        clear_start: 0,
        clear_count: 0,
        revision: 0,
        ordinal: 0,
        cacheable: false,
    }
}

fn end(region: ResolvedRect) -> Op {
    Op::EndLayer {
        start: 0,
        count: 0,
        scissor: None,
        region,
        content: region,
        paint: riode_core::foundation::LayerPaint::default(),
    }
}

/// A layer holding `boxes` plain surfaces of `paint`, inside a `region` box.
fn layered(region: ResolvedRect, paint: riode_core::foundation::LayerPaint, boxes: &[ResolvedRect]) -> Vec<Op> {
    let mut ops = vec![begin(region, None, layer_paint(one(Box::new(Scale(0.5)))))];
    for region in boxes {
        ops.push(surface(*region, paint.clone()));
    }
    ops.push(end(region));
    ops
}

/// How many passes the op at `index` draws with.
fn passes_at(ops: &[Op], index: usize) -> usize {
    let Op::SurfaceDirect { paint, .. } = &ops[index] else {
        panic!("not a surface");
    };
    paint.surface.as_ref().map_or(0, |chain| chain.passes().len())
}

/// The fold: two disjoint boxes of one surface, a layer that only multiplies them. The layer pair is
/// gone and each box carries the stage.
#[test]
fn a_layer_that_only_multiplies_is_folded() {
    let region = box_at(0.0, 0.0, 200.0, 100.0);
    let mut ops = layered(region, member_paint(), &[box_at(0.0, 0.0, 80.0, 40.0), box_at(100.0, 50.0, 80.0, 40.0)]);
    let folded = fold_composite_layers(&mut ops);
    assert_eq!(folded, 1, "the layer survived a fold it qualified for");
    assert_eq!(ops.len(), 2, "the layer pair was kept");
    assert_eq!(passes_at(&ops, 0), 2, "the box did not gain the stage");
    assert_eq!(passes_at(&ops, 1), 2);
}

/// Group alpha is not per-box alpha where two boxes overlap: the one case isolation exists for.
#[test]
fn overlapping_boxes_keep_their_layer() {
    let region = box_at(0.0, 0.0, 200.0, 100.0);
    let mut ops = layered(region, member_paint(), &[box_at(0.0, 0.0, 80.0, 40.0), box_at(40.0, 20.0, 80.0, 40.0)]);
    let folded = fold_composite_layers(&mut ops);
    assert_eq!(folded, 0);
    assert_eq!(ops.len(), 4, "the layer pair was dropped over an overlap");
}

/// A stage that samples its neighbourhood reads across the box edge, so it cannot be per-box.
#[test]
fn a_neighbourhood_pass_keeps_its_layer() {
    let region = box_at(0.0, 0.0, 200.0, 100.0);
    let paint = layer_paint(one(Box::new(Neighbourhood)));
    let mut ops = vec![begin(region, None, paint)];
    ops.push(surface(box_at(0.0, 0.0, 80.0, 40.0), member_paint()));
    ops.push(end(region));
    assert_eq!(fold_composite_layers(&mut ops), 0);
}

/// A stage that reads the layer's own content needs the target that holds it.
#[test]
fn a_content_reading_pass_keeps_its_layer() {
    let region = box_at(0.0, 0.0, 200.0, 100.0);
    let paint = layer_paint(one(Box::new(ReadsContent)));
    let mut ops = vec![begin(region, None, paint)];
    ops.push(surface(box_at(0.0, 0.0, 80.0, 40.0), member_paint()));
    ops.push(end(region));
    assert_eq!(fold_composite_layers(&mut ops), 0);
}

/// A box the layer's target was clipping: dropping the layer would let it paint outside the box the
/// author gave it, which is a pixel the fold cannot put back.
#[test]
fn a_box_bigger_than_its_layer_keeps_it() {
    let region = box_at(0.0, 0.0, 200.0, 100.0);
    let mut ops = layered(region, member_paint(), &[box_at(150.0, 50.0, 80.0, 40.0)]);
    assert_eq!(fold_composite_layers(&mut ops), 0);
}

/// A glyph run inside the layer has no paint chain to carry the stage, so the whole layer stays — and
/// one such op is enough, because a partially folded group is not the group.
#[test]
fn a_text_run_keeps_the_layer_around_it() {
    let region = box_at(0.0, 0.0, 200.0, 100.0);
    let mut ops = vec![begin(region, None, layer_paint(one(Box::new(Scale(0.5)))))];
    ops.push(surface(box_at(0.0, 0.0, 80.0, 40.0), member_paint()));
    ops.push(Op::Glyphs {
        start: 0,
        count: 6,
        scissor: None,
        linear: true,
        page: 0,
    });
    ops.push(end(region));
    assert_eq!(fold_composite_layers(&mut ops), 0);
}

/// A box with a shape phase draws two things in one bundle; a stage appended to `surface` would scale
/// one of them and not the other.
#[test]
fn a_box_with_a_shape_keeps_the_layer() {
    let region = box_at(0.0, 0.0, 200.0, 100.0);
    let paint = riode_core::foundation::LayerPaint {
        shape: Some(riode_core::foundation::ShapeContainer::new(Scale(1.0))),
        ..member_paint()
    };
    let mut ops = layered(region, paint, &[box_at(0.0, 0.0, 80.0, 40.0)]);
    assert_eq!(fold_composite_layers(&mut ops), 0);
}

/// The layer's own paint doing anything besides the multiply — here an underlay — means the composite
/// was multiplying more than the box's surface, and a per-member stage cannot say that.
#[test]
fn a_layer_with_a_second_phase_keeps_itself() {
    let region = box_at(0.0, 0.0, 200.0, 100.0);
    let mut paint = layer_paint(one(Box::new(Scale(0.5))));
    paint.underlay = Some(riode_core::foundation::Chain::collect([Scale(1.0)]));
    let mut ops = vec![begin(region, None, paint)];
    ops.push(surface(box_at(0.0, 0.0, 80.0, 40.0), member_paint()));
    ops.push(end(region));
    assert_eq!(fold_composite_layers(&mut ops), 0);
}

/// A folded batch of boxes is one op and many draws, and every one of them has to be disjoint from
/// the others — the proof is about the boxes, not about the op.
#[test]
fn a_batched_member_is_disjoint_per_box() {
    let region = box_at(0.0, 0.0, 200.0, 100.0);
    let mut ops = vec![begin(region, None, layer_paint(one(Box::new(Scale(0.5)))))];
    let first = box_at(0.0, 0.0, 80.0, 40.0);
    let second = box_at(40.0, 20.0, 80.0, 40.0);
    ops.push(Op::SurfaceDirect {
        region: first,
        content: first,
        paint: member_paint(),
        scissor: None,
        instances: Some(std::sync::Arc::from([Placement {
            region: second,
            content: second,
        }])),
    });
    ops.push(end(region));
    assert_eq!(
        fold_composite_layers(&mut ops),
        0,
        "an overlapping placement inside a batch was not seen",
    );
}

/// The layer's scissor is the repaint clip its members were drawn under. A member whose scissor the
/// emitter's fold cleared has to inherit it back, or the folded draw escapes the damage.
#[test]
fn a_folded_member_inherits_the_layers_scissor() {
    let region = box_at(0.0, 0.0, 200.0, 100.0);
    let clip = box_at(0.0, 0.0, 120.0, 100.0);
    let mut ops = vec![begin(region, Some(clip), layer_paint(one(Box::new(Scale(0.5)))))];
    let mut box_op = surface(box_at(0.0, 0.0, 80.0, 40.0), member_paint());
    if let Op::SurfaceDirect { scissor, .. } = &mut box_op {
        *scissor = None;
    }
    ops.push(box_op);
    ops.push(end(region));
    assert_eq!(fold_composite_layers(&mut ops), 1);
    let Op::SurfaceDirect { scissor, .. } = &ops[0] else {
        panic!("the member was not a surface");
    };
    assert_eq!(*scissor, Some(clip), "the folded box lost the repaint clip");
}

/// The layer's own paint, under its content, is a member too: `begin_layer` stamps it into the
/// target before the body runs, so the composite multiplies it as well. It covers the layer's box,
/// which means any content at all overlaps it — and a group that overlaps itself is the question
/// isolation exists to answer.
#[test]
fn a_layer_whose_own_paint_sits_under_its_content_keeps_its_layer() {
    let region = box_at(0.0, 0.0, 200.0, 100.0);
    let paint = riode_core::foundation::LayerPaint {
        surface: Some(riode_core::foundation::Chain::collect([Scale(1.0)])),
        ..layer_paint(one(Box::new(Scale(0.5))))
    };
    let mut ops = vec![begin(region, None, paint)];
    ops.push(surface(box_at(0.0, 0.0, 80.0, 40.0), member_paint()));
    ops.push(end(region));
    assert_eq!(
        fold_composite_layers(&mut ops),
        0,
        "the layer's own stamp was dropped, so its fill vanished from the frame",
    );
}

/// The same paint with nothing under it: the stamp is the whole content, so folding it is one draw
/// carrying both stages, and no group alpha can differ — there is no second layer of content.
#[test]
fn a_layer_whose_own_paint_is_all_it_paints_is_folded() {
    let region = box_at(0.0, 0.0, 200.0, 100.0);
    let paint = riode_core::foundation::LayerPaint {
        surface: Some(riode_core::foundation::Chain::collect([Scale(1.0)])),
        ..layer_paint(one(Box::new(Scale(0.5))))
    };
    let mut ops = vec![begin(region, None, paint)];
    ops.push(end(region));
    assert_eq!(fold_composite_layers(&mut ops), 1);
    assert_eq!(ops.len(), 1, "the layer pair was kept");
    assert_eq!(passes_at(&ops, 0), 2, "the stamp lost the layer's stage");
}
