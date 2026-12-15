// Responsibility: Tests effect and nested-layer origin handling.

use super::*;

#[test]
fn region_effect_layer_rebases_composite_sampling() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(WIDTH, HEIGHT)
            .await
            .expect("headless WGPU context");
        let mut renderer = WgpuRenderer::new(gpu);
        let mut readback = ReadbackBuffer::new();

        renderer
            .render_scene_offscreen(
                &scene_with_effect_layer(),
                Color::hex(0x000000),
                &full_damage(),
            )
            .expect("render");
        let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");

        let inside = pixel(&pixels, 100, 70);
        assert!(
            inside[0] > 200 && inside[1] < 20 && inside[2] < 20,
            "effect layer content should cover (100,70); got {inside:?}"
        );
        let corner = pixel(&pixels, 190, 120);
        assert!(
            corner[0] > 200 && corner[1] < 20 && corner[2] < 20,
            "effect layer content should cover (190,120); got {corner:?}"
        );
        let outside = pixel(&pixels, 10, 10);
        assert!(
            outside[0] < 20 && outside[1] < 20 && outside[2] < 20,
            "outside the layer should stay background; got {outside:?}"
        );
    });
}

#[test]
fn nested_effect_layer_inside_region_parent_keeps_its_origin() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(WIDTH, HEIGHT)
            .await
            .expect("headless WGPU context");
        let mut renderer = WgpuRenderer::new(gpu);
        let mut readback = ReadbackBuffer::new();

        renderer
            .render_scene_offscreen(
                &scene_with_nested_effect_layer(),
                Color::hex(0x000000),
                &full_damage(),
            )
            .expect("render");
        let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");

        let inside = pixel(&pixels, 120, 76);
        assert!(
            inside[1] > 200 && inside[0] < 20 && inside[2] < 20,
            "nested effect content should cover (120,76); got {inside:?}"
        );
        for (x, y) in [(10, 10), (205, 150)] {
            let outside = pixel(&pixels, x, y);
            assert!(
                outside[0] < 20 && outside[1] < 20 && outside[2] < 20,
                "({x},{y}) should stay background; got {outside:?}"
            );
        }
    });
}
