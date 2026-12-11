// Responsibility: Guards region-sized layer targets against origin offset regressions.

use riode_core::foundation::{Color, Chain, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::image::ImageSource;
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};
use riode_primitives::{effects::Opacity, Fill};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 200;
fn layer() -> ResolvedRect {
    ResolvedRect::new(80.0, 50.0, 120.0, 80.0)
}

fn solid_image() -> ImageSource {
    let pixels = [255u8, 0, 0, 255].repeat(4 * 4);
    ImageSource::from_rgba8(4, 4, pixels)
}

fn scene_with_image_layer() -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32),
        Point::ZERO,
    );
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: layer(),
        extent: layer(),
        // Plain isolation: no material, effect, or overlay pass, so the
        // renderer may size the target to the layer region.
        paint: LayerPaint::default(),
    });
    chunk.push(SceneCommand::DrawImage {
        rect: layer(),
        image: solid_image(),
        tint: Color::WHITE,
        cut: None,
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

fn scene_with_material_layer() -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32),
        Point::ZERO,
    );
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: layer(),
        extent: layer(),
        paint: LayerPaint::default(),
    });
    chunk.push(SceneCommand::DrawSurface {
        rect: layer(),
        extent: layer(),
        paint: LayerPaint {
            surface: Some(Fill::solid(0x00FF00).into()),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

fn scene_with_effect_layer() -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32),
        Point::ZERO,
    );
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: layer(),
        extent: layer(),
        paint: LayerPaint {
            surface: Some(Fill::solid(0xFF0000).into()),
            composite: Some(Chain::from(Opacity::new(1.0))),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

fn scene_with_nested_effect_layer() -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32),
        Point::ZERO,
    );
    let inner = ResolvedRect::new(96.0, 60.0, 48.0, 32.0);
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: layer(),
        extent: layer(),
        paint: LayerPaint::default(),
    });
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(2),
        rect: inner,
        extent: inner,
        paint: LayerPaint {
            composite: Some(Chain::from(Opacity::new(1.0))),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::DrawSurface {
        rect: inner,
        extent: inner,
        paint: LayerPaint {
            surface: Some(Fill::solid(0x00FF00).into()),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(2) });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

fn full_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(ResolvedRect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32));
    damage
}

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let slice = &pixels[(y * WIDTH as usize + x) * 4..][..4];
    [slice[0], slice[1], slice[2], slice[3]]
}

#[test]
fn region_layer_keeps_content_at_its_device_origin() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(WIDTH, HEIGHT)
            .await
            .expect("headless WGPU context");
        let mut renderer = WgpuRenderer::new(gpu);
        let mut readback = ReadbackBuffer::new();

        renderer
            .render_scene_offscreen(
                &scene_with_image_layer(),
                Color::hex(0x000000),
                &full_damage(),
            )
            .expect("render");
        let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");

        // Inside the layer: the red image must land at the layer's absolute
        // position, not at the region-local origin or a surface-normalized one.
        let inside = pixel(&pixels, 100, 70);
        assert!(
            inside[0] > 200 && inside[1] < 20 && inside[2] < 20,
            "layer content should cover (100,70); got {inside:?}"
        );

        // Outside the layer stays on the cleared background.
        let outside = pixel(&pixels, 10, 10);
        assert!(
            outside[0] < 20 && outside[1] < 20 && outside[2] < 20,
            "outside the layer should stay background; got {outside:?}"
        );

        // Near the layer's far corner, proving the target covers the whole
        // region rather than a truncated/offset slice.
        let corner = pixel(&pixels, 190, 120);
        assert!(
            corner[0] > 200 && corner[1] < 20 && corner[2] < 20,
            "layer content should cover (190,120); got {corner:?}"
        );
    });
}

#[test]
fn region_layer_rebases_material_geometry() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(WIDTH, HEIGHT)
            .await
            .expect("headless WGPU context");
        let mut renderer = WgpuRenderer::new(gpu);
        let mut readback = ReadbackBuffer::new();

        renderer
            .render_scene_offscreen(
                &scene_with_material_layer(),
                Color::hex(0x000000),
                &full_damage(),
            )
            .expect("render");
        let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");

        let inside = pixel(&pixels, 100, 70);
        assert!(
            inside[1] > 200 && inside[0] < 20 && inside[2] < 20,
            "material layer content should cover (100,70); got {inside:?}"
        );
        let outside = pixel(&pixels, 10, 10);
        assert!(
            outside[0] < 20 && outside[1] < 20 && outside[2] < 20,
            "outside the layer should stay background; got {outside:?}"
        );
    });
}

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
