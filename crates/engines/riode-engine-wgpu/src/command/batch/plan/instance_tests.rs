// Responsibility: Pins the counterfactual an instance lane would act on.

use super::*;

/// A pass with a program, a payload, and nothing it needs: exactly what an instance record carries.
///
/// Nothing here declares instancing. The pass answers the same four questions every pass answers,
/// and the planner derives the rest — which is the point of the probes below.
struct Tint;

impl riode::foundation::Pass for Tint {
    fn body(&self) -> &'static str {
        "fn tint(c: vec4<f32>) -> vec4<f32> { return c * 0.5; }"
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &riode::foundation::Geo, lanes: &mut [f32]) {
        lanes.fill(0.5);
    }
}

/// A pass that reads the layer's own content, so no instance record can stand for it.
struct NeedsContent;

impl riode::foundation::Pass for NeedsContent {
    fn body(&self) -> &'static str {
        "fn read_content(c: vec4<f32>) -> vec4<f32> { return c; }"
    }

    fn param_lanes(&self) -> usize {
        0
    }

    fn params(&self, _geo: &riode::foundation::Geo, _lanes: &mut [f32]) {}

    fn needs(&self) -> riode::foundation::Needs {
        riode::foundation::Needs::CONTENT
    }
}

fn paint_with(pass: Box<dyn riode::foundation::Pass>) -> LayerPaint {
    LayerPaint {
        surface: Some(riode::foundation::Chain::from_boxes(vec![pass])),
        ..LayerPaint::default()
    }
}

fn solid() -> LayerPaint {
    paint_with(Box::new(Tint))
}

/// One material surface of `paint`, at `x`, scissored to its own region — what `material()` emits
/// when no ancestor clip is tighter than the box.
fn push_surface(batch: &mut Batch, x: f32, paint: &LayerPaint) {
    let region = ResolvedRect::new(x, 10.0, 20.0, 20.0);
    batch.ops.push(Op::SurfaceDirect {
        region,
        content: region,
        paint: paint.clone(),
        scissor: Some(region),
    });
}

#[test]
fn boxes_of_one_program_are_still_one_draw_each() {
    let mut batch = Batch::new();
    let paint = solid();
    for x in [10.0f32, 50.0, 90.0, 130.0] {
        push_surface(&mut batch, x, &paint);
    }
    let stats = batch.plan();
    assert_eq!(stats.draws_before, 4);
    assert_eq!(
        stats.draws_after, 4,
        "four boxes of one program became one draw, so the lane exists and this probe is stale"
    );
    assert_eq!(stats.merged, 0, "surfaces are not a kind the planner merges");
    assert_eq!(
        stats.instance_blocked, 3,
        "four boxes of one program were not counted as what an instance lane would merge"
    );
}

#[test]
fn a_tighter_ancestor_clip_is_not_an_instance_record() {
    let mut batch = Batch::new();
    let paint = solid();
    for x in [10.0f32, 50.0] {
        let region = ResolvedRect::new(x, 10.0, 20.0, 20.0);
        batch.ops.push(Op::SurfaceDirect {
            region,
            content: region,
            paint: paint.clone(),
            // Tighter than the box: real state one draw cannot hold for two of them.
            scissor: Some(ResolvedRect::new(x, 10.0, 10.0, 20.0)),
        });
    }
    let stats = batch.plan();
    assert_eq!(
        stats.instance_blocked, 0,
        "a clip narrower than the box was charged to the missing lane"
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
fn two_paints_built_alike_are_two_programs() {
    // The key is structural identity of the shared pass list, so a paint rebuilt from the same
    // source is a different program. Pinned because it bounds the counter: a scene that styles each
    // card separately reads zero here however alike the cards look.
    let mut batch = Batch::new();
    let (first, second) = (solid(), solid());
    push_surface(&mut batch, 10.0, &first);
    push_surface(&mut batch, 50.0, &second);
    let stats = batch.plan();
    assert_eq!(
        stats.instance_blocked, 0,
        "two separately built paints were counted as one program"
    );
}
