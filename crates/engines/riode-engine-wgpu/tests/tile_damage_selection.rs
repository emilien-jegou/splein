// Responsibility: Guards tile-based damage selection against repainting clean chunks.

use riode_core::foundation::{Color, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::SceneCommand;
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};
use riode_primitives::Fill;

const WIDTH: u32 = 256;
const HEIGHT: u32 = 128;

fn solid_chunk(scene: &mut Scene, origin: Point, bounds: ResolvedRect, color: u32) {
    let mut chunk = scene.new_chunk(bounds, origin);
    chunk.push(SceneCommand::DrawSurface {
        rect: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(bounds.width)
            .height(bounds.height)
            .build(),
        extent: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(bounds.width)
            .height(bounds.height)
            .build(),
        paint: LayerPaint {
            surface: Some(Fill::solid(color).into()),
            ..LayerPaint::default()
        },
    });
    scene.push_chunk(chunk);
}

fn scene_with(left: u32, right: u32) -> Scene {
    let mut scene = Scene::new();
    solid_chunk(
        &mut scene,
        Point::ZERO,
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(64.0)
            .height(64.0)
            .build(),
        left,
    );
    solid_chunk(
        &mut scene,
        Point::new(128.0, 0.0),
        ResolvedRect::builder()
            .x(128.0)
            .y(0.0)
            .width(64.0)
            .height(64.0)
            .build(),
        right,
    );
    scene
}

fn damage(rect: ResolvedRect) -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(rect);
    damage
}

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let slice = &pixels[(y * WIDTH as usize + x) * 4..][..4];
    [slice[0], slice[1], slice[2], slice[3]]
}

#[test]
fn damage_tiles_select_only_intersecting_chunks() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(WIDTH, HEIGHT)
            .await
            .expect("headless WGPU context");
        let mut renderer = WgpuRenderer::new(gpu);
        let mut readback = ReadbackBuffer::new();
        let full = damage(
            ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(WIDTH as f32)
                .height(HEIGHT as f32)
                .build(),
        );

        renderer
            .render_scene_offscreen(&scene_with(0xFF0000, 0x00FF00), Color::hex(0x000000), &full)
            .expect("first render");
        let pixels = readback
            .readback_rgba8(renderer.gpu())
            .expect("first readback");
        assert_eq!(pixel(&pixels, 32, 32), [255, 0, 0, 255]);
        assert_eq!(pixel(&pixels, 160, 32), [0, 255, 0, 255]);

        // Simulate a frame whose scene changed on both sides but whose damage
        // covers only the left chunk. The tile query must not wake the right
        // chunk, so its retained pixels stay green.
        let left_only = damage(
            ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(64.0)
                .height(64.0)
                .build(),
        );
        renderer
            .render_scene_offscreen(
                &scene_with(0x0000FF, 0xFFFF00),
                Color::hex(0x000000),
                &left_only,
            )
            .expect("second render");
        let pixels = readback
            .readback_rgba8(renderer.gpu())
            .expect("second readback");
        assert_eq!(pixel(&pixels, 32, 32), [0, 0, 255, 255]);
        assert_eq!(pixel(&pixels, 160, 32), [0, 255, 0, 255]);

        // A full frame adopts the changed right chunk, proving the previous
        // frame's green was retention and not a stale-code path.
        renderer
            .render_scene_offscreen(&scene_with(0x0000FF, 0xFFFF00), Color::hex(0x000000), &full)
            .expect("third render");
        let pixels = readback
            .readback_rgba8(renderer.gpu())
            .expect("third readback");
        assert_eq!(pixel(&pixels, 160, 32), [255, 255, 0, 255]);
    });
}
