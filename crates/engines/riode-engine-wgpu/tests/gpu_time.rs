//! Per-pass GPU time: recorded where it happens, published one frame late, never blocking.
//!
//! The measurement is only worth a bench row if three things hold, and each is one assertion here:
//! a frame that opens passes publishes spans for the kinds of pass it opened; the spans belong to
//! an *earlier* frame, because a same-frame read would be a wait on the GPU; and an adapter without
//! `Features::TIMESTAMP_QUERY` reports `None` rather than `0`, since "not measured" and "took no
//! time" are different facts and only one of them can be summed into a report.

mod common;

use common::{full_damage, renderer, HEIGHT, WIDTH};
use riode_core::foundation::{Color, LayerPaint, Point, ResolvedRect};
use riode_core::runtime::GpuPassTimes;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_primitives::Fill;

/// Frames rendered before the test gives up waiting for a span to come back. The first frame only
/// resolves (nothing is in flight yet), the second maps, and the callback fires once the submission
/// containing the resolve has completed — so one arrival is expected within a few frames, and the
/// rest is headroom for a driver that finishes late.
const FRAMES: usize = 16;

/// One chunk: a layer with two draws, so a frame opens the scene pass, a layer pass and a composite.
fn scene() -> Scene {
    let boxed = ResolvedRect::builder()
        .x(40.0)
        .y(40.0)
        .width(80.0)
        .height(60.0)
        .build();
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WIDTH as f32)
            .height(HEIGHT as f32)
            .build(),
        Point::ZERO,
    );
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: boxed,
        extent: boxed,
        paint: LayerPaint::default(),
    });
    for (index, color) in [0x3366CC, 0xCC6633].into_iter().enumerate() {
        let rect = ResolvedRect::builder()
            .x(44.0 + index as f32 * 20.0)
            .y(44.0)
            .width(18.0)
            .height(18.0)
            .build();
        chunk.push(SceneCommand::DrawSurface {
            rect,
            extent: rect,
            paint: LayerPaint {
                surface: Some(Fill::solid(color).into()),
                ..LayerPaint::default()
            },
        });
    }
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

#[test]
fn spans_arrive_a_frame_late_and_only_when_supported() {
    let (mut renderer, _readback) = renderer();
    let supported = renderer.gpu().gpu_time_supported();
    let scene = scene();
    let damage = full_damage();
    let mut seen: Option<(u64, u64, GpuPassTimes)> = None;
    for frame in 1..=FRAMES {
        let counters = renderer
            .render_scene_offscreen_counted(&scene, Color::hex(common::BASE), &damage)
            .expect("render");
        match (counters.gpu_ns, counters.gpu_ns_frame) {
            (Some(times), Some(stamp)) => {
                seen = Some((frame as u64, stamp, times));
                break;
            }
            (None, None) => {}
            (times, stamp) => panic!("gpu_ns and gpu_ns_frame disagree: {times:?} vs {stamp:?}"),
        }
    }

    let Some((frame, stamp, times)) = seen else {
        assert!(
            !supported,
            "adapter measures GPU time but {FRAMES} frames published no span"
        );
        return;
    };
    assert!(
        supported,
        "an unsupported adapter published {times:?}; None is the answer, never a number"
    );
    assert!(
        stamp < frame,
        "spans of frame {stamp} arrived with the counters of frame {frame}: a same-frame read is \
         a wait on the GPU"
    );
    // The layer in the fixture guarantees the scene and layer passes ran; a backend is free to
    // report a span of zero ticks, so the phase is asserted present, not positive.
    assert!(
        times.scene_ns.is_some(),
        "the scene pass ran and was marked: {times:?}"
    );
    assert!(
        times.layer_ns.is_some(),
        "the fixture opens a layer: {times:?}"
    );
    assert_eq!(
        times.blit_ns, None,
        "an offscreen frame opens no blit pass: {times:?}"
    );
    assert!(times.total_ns() <= u64::MAX / 2, "sanely summed: {times:?}");
}
