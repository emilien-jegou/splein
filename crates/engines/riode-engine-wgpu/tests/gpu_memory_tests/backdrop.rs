// Responsibility: Tests backdrop capture allocation and retained-target lifetime.

use super::*;

#[test]
fn a_backdrop_capture_is_booked_as_the_chain_it_allocates() {
    let _guard = gpu_guard();
    let Some(gpu) = context() else {
        eprintln!("no usable GPU adapter; skipping");
        return;
    };
    let mut renderer = WgpuRenderer::new(gpu);
    let mut blurred = Scene::new();
    card(
        &mut blurred,
        LayerPaint {
            composite: Some(Chain::from_boxes(vec![Box::new(Blur(16.0))])),
            ..LayerPaint::default()
        },
    );
    renderer
        .render_scene_offscreen(&blurred, Color::hex(0x101010), &full_damage())
        .expect("render");
    let with_capture = renderer.gpu_memory_report().allocated_bytes;

    let Some(gpu) = context() else {
        return;
    };
    let mut plain_renderer = WgpuRenderer::new(gpu);
    let mut plain = Scene::new();
    card(
        &mut plain,
        LayerPaint {
            composite: Some(Chain::from_boxes(vec![Box::new(Blur(0.0))])),
            ..LayerPaint::default()
        },
    );
    plain_renderer
        .render_scene_offscreen(&plain, Color::hex(0x101010), &full_damage())
        .expect("render");
    let without_capture = plain_renderer.gpu_memory_report().allocated_bytes;

    // The two scenes allocate the same content target and the same capture level 0; they differ
    // only in how many levels sit below it. So the delta is exactly the extra levels -- and a
    // booking that charges one level per capture makes it zero, without needing to know the
    // capture's own size.
    let delta = with_capture.saturating_sub(without_capture);
    assert!(
        delta > 0,
        "a sigma-16 capture booked the same {without_capture} bytes as a sigma-0 one: the \
         pyramid's levels are allocated but not booked"
    );
}

/// Depth is content-dependent: a popover opens four levels deep once and never again. The pool
/// must release what no frame reaches, or its peak is the process's peak.
#[test]
fn a_deep_frame_does_not_pin_its_targets_for_ever() {
    let _guard = gpu_guard();
    let Some(gpu) = context() else {
        eprintln!("no usable GPU adapter; skipping");
        return;
    };
    let mut renderer = WgpuRenderer::new(gpu);

    let mut deep = Scene::new();
    let mut chunk = deep.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(640.0)
            .height(480.0)
            .build(),
        Point::ZERO,
    );
    chunk.push(solid(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(640.0)
            .height(480.0)
            .build(),
        0x202020,
    ));
    for depth in 0..6u64 {
        chunk.push(SceneCommand::BeginLayer {
            id: LayerId(depth + 1),
            rect: ResolvedRect::builder()
                .x(10.0)
                .y(10.0)
                .width(400.0)
                .height(300.0)
                .build(),
            extent: ResolvedRect::builder()
                .x(10.0)
                .y(10.0)
                .width(400.0)
                .height(300.0)
                .build(),
            paint: LayerPaint::default(),
        });
    }
    for depth in (0..6u64).rev() {
        chunk.push(SceneCommand::EndLayer {
            id: LayerId(depth + 1),
        });
    }
    deep.push_chunk(chunk);
    renderer
        .render_scene_offscreen(&deep, Color::hex(0x101010), &full_damage())
        .expect("render");
    let deep_bytes = renderer.gpu_memory_report().allocated_bytes;

    let mut shallow = Scene::new();
    let mut chunk = shallow.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(640.0)
            .height(480.0)
            .build(),
        Point::ZERO,
    );
    chunk.push(solid(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(640.0)
            .height(480.0)
            .build(),
        0x202020,
    ));
    shallow.push_chunk(chunk);
    for _ in 0..140 {
        renderer
            .render_scene_offscreen(&shallow, Color::hex(0x101010), &full_damage())
            .expect("render");
    }
    let shallow_bytes = renderer.gpu_memory_report().allocated_bytes;
    assert!(
        shallow_bytes < deep_bytes,
        "six unreached layer depths still hold {deep_bytes} bytes against {shallow_bytes}: the \
         pool never releases a depth it stops reaching"
    );
}
