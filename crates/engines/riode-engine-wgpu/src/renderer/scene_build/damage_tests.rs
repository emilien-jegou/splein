// Responsibility: Pins which layer chunks may be repainted under a scissor, and which may not.

use super::*;
use riode_core::foundation::{Chain, Geo, LayerPaint, Needs, Outsets, Point, Reach, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;

/// One chunk holding one layer whose paint states `paint` over a 120x80 box.
fn chunk_with(paint: LayerPaint) -> riode_core::scene::SceneChunk {
    let mut scene = Scene::new();
    let box_rect = ResolvedRect::builder()
        .x(80.0)
        .y(50.0)
        .width(120.0)
        .height(80.0)
        .build();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(320.0)
            .height(200.0)
            .build(),
        Point::ZERO,
    );
    chunk.push(SceneCommand::BeginLayer {
        mask_cut: riode_core::scene::command::MaskCut::Surface,
        id: LayerId(1),
        rect: box_rect,
        extent: box_rect,
        paint,
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    chunk
}

/// A pass that reads its content at a distance, so the layer's output depends on texels around it.
struct Tap;

impl riode_core::foundation::Pass for Tap {
    fn param_lanes(&self) -> usize {
        0
    }
    fn params(&self, _geo: &Geo, _lanes: &mut [f32]) {}
    fn needs(&self) -> Needs {
        Needs::CONTENT
    }
    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::sampling(Outsets::all(4.0))
    }
}

/// A pass that reads its own content at a distance and declares **no** reach.
///
/// The shape `tests/layer_body_complete.rs` was written for: the declaration a renderer might lean
/// on is the one an author forgets, so the predicate has to read `Needs::content` instead.
struct UndeclaredReader;

impl riode_core::foundation::Pass for UndeclaredReader {
    fn param_lanes(&self) -> usize {
        0
    }
    fn params(&self, _geo: &Geo, _lanes: &mut [f32]) {}
    fn needs(&self) -> Needs {
        Needs::CONTENT
    }
}

/// A pass that reads the parent capture: no scissor can make that read valid.
struct Backdrop;

impl riode_core::foundation::Pass for Backdrop {
    fn param_lanes(&self) -> usize {
        0
    }
    fn params(&self, _geo: &Geo, _lanes: &mut [f32]) {}
    fn needs(&self) -> Needs {
        Needs::backdrop(false)
    }
}

fn repaint_rect() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(82.0)
            .y(52.0)
            .width(20.0)
            .height(20.0)
            .build(),
    );
    damage
}

#[test]
fn a_layer_that_reads_only_its_own_fragments_may_be_scissored() {
    let chunk = chunk_with(LayerPaint::default());
    assert!(
        !reads_beyond_its_output(&chunk),
        "a layer that reads nothing beyond the fragment it writes was treated as a distance reader"
    );
    let clips = repaint_clips(&chunk, &repaint_rect(), false);
    assert_eq!(
        clips,
        vec![Some(
            ResolvedRect::builder()
                .x(82.0)
                .y(52.0)
                .width(20.0)
                .height(20.0)
                .build()
        )],
        "the repaint clip was dropped for a layer with no read outside its output"
    );
}

#[test]
fn a_displaced_sample_keeps_the_whole_chunk() {
    let chunk = chunk_with(LayerPaint {
        surface: Some(Chain::from_boxes(vec![Box::new(Tap)])),
        ..LayerPaint::default()
    });
    assert!(
        reads_beyond_its_output(&chunk),
        "a 4 px sampling reach was not seen, so a clipped body would hand the composite a \
         partial intermediate"
    );
    assert_eq!(
        repaint_clips(&chunk, &repaint_rect(), false),
        vec![None],
        "a distance-reading chunk was clipped"
    );
}

#[test]
fn a_content_read_with_no_declared_reach_keeps_the_whole_chunk() {
    let chunk = chunk_with(LayerPaint {
        surface: Some(Chain::from_boxes(vec![Box::new(UndeclaredReader)])),
        ..LayerPaint::default()
    });
    assert!(
        reads_beyond_its_output(&chunk),
        "a layer that samples its own content and declares no reach was clipped, which hands the \
         composite a partial intermediate"
    );
    assert_eq!(repaint_clips(&chunk, &repaint_rect(), false), vec![None]);
}

#[test]
fn a_capture_read_keeps_the_whole_chunk() {
    let chunk = chunk_with(LayerPaint {
        surface: Some(Chain::from_boxes(vec![Box::new(Backdrop)])),
        ..LayerPaint::default()
    });
    assert!(
        reads_beyond_its_output(&chunk),
        "a backdrop read was not seen"
    );
    assert_eq!(repaint_clips(&chunk, &repaint_rect(), false), vec![None]);
}

#[test]
fn a_scaled_node_keeps_the_whole_chunk() {
    // The one that is not a reach at all: the reconstruction tap reads the neighbouring content
    // texels, so a clip edge is a half-texel seam even though every pass declared no inset.
    let chunk = chunk_with(LayerPaint {
        resolution: 0.5,
        ..LayerPaint::default()
    });
    assert!(
        reads_beyond_its_output(&chunk),
        "a sub-resolution node was clipped, so its reconstruction filter reads stale neighbours"
    );
    assert_eq!(repaint_clips(&chunk, &repaint_rect(), false), vec![None]);
}

#[test]
fn a_clear_frame_repaints_everything_whatever_the_layers_read() {
    let chunk = chunk_with(LayerPaint::default());
    assert_eq!(repaint_clips(&chunk, &repaint_rect(), true), vec![None]);
}

#[test]
fn a_distance_reading_chunk_widens_the_damage_and_a_plain_one_does_not() {
    let mut scene = Scene::new();
    let mut plain = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(320.0)
            .height(200.0)
            .build(),
        Point::ZERO,
    );
    plain.push(SceneCommand::DrawSurface {
        rect: ResolvedRect::builder()
            .x(10.0)
            .y(10.0)
            .width(20.0)
            .height(20.0)
            .build(),
        extent: ResolvedRect::builder()
            .x(10.0)
            .y(10.0)
            .width(20.0)
            .height(20.0)
            .build(),
        paint: LayerPaint::default(),
    });
    scene.push_chunk(plain);
    scene.push_chunk(chunk_with(LayerPaint {
        surface: Some(Chain::from_boxes(vec![Box::new(Tap)])),
        ..LayerPaint::default()
    }));

    let mut damage = repaint_rect();
    expand_unclipped_rebuilds(&scene, &mut damage);
    assert!(
        damage.rects().iter().any(|rect| rect.contains_rect(
            &ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(320.0)
                .height(200.0)
                .build()
        )),
        "the distance-reading chunk replays unclipped, so the erase has to cover its bounds"
    );

    let mut scene = Scene::new();
    scene.push_chunk(chunk_with(LayerPaint::default()));
    let mut damage = repaint_rect();
    expand_unclipped_rebuilds(&scene, &mut damage);
    assert_eq!(
        damage.rects().len(),
        1,
        "a chunk that is clipped needed no widening, so the erase set was grown for nothing"
    );
}
