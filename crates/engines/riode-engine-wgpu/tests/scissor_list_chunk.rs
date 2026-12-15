// Responsibility: Guards one-emission-per-chunk replay under multiple damage scissors.

use riode_core::foundation::{Color, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::SceneCommand;
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};
use riode_primitives::Fill;

const WIDTH: u32 = 160;
const HEIGHT: u32 = 96;

fn scene_solid(color: u32) -> Scene {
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
    chunk.push(SceneCommand::DrawSurface {
        rect: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WIDTH as f32)
            .height(HEIGHT as f32)
            .build(),
        extent: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WIDTH as f32)
            .height(HEIGHT as f32)
            .build(),
        paint: LayerPaint {
            surface: Some(Fill::solid(color).into()),
            ..LayerPaint::default()
        },
    });
    scene.push_chunk(chunk);
    scene
}

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let slice = &pixels[(y * WIDTH as usize + x) * 4..][..4];
    [slice[0], slice[1], slice[2], slice[3]]
}

#[test]
fn one_chunk_repaints_each_damage_scissor_without_union_bleed() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(WIDTH, HEIGHT)
            .await
            .expect("headless WGPU context");
        let mut renderer = WgpuRenderer::new(gpu);
        let mut readback = ReadbackBuffer::new();

        let full = {
            let mut damage = DamageRegion::new();
            damage.push(
                ResolvedRect::builder()
                    .x(0.0)
                    .y(0.0)
                    .width(WIDTH as f32)
                    .height(HEIGHT as f32)
                    .build(),
            );
            damage
        };
        renderer
            .render_scene_offscreen(&scene_solid(0xFF0000), Color::hex(0x000000), &full)
            .expect("first render");

        // Two disjoint damage rects inside the same chunk. Emitting the chunk
        // once and replaying under both scissors must touch exactly those two
        // rects; the gap between them keeps the previous frame's red.
        let mut scissors = DamageRegion::new();
        scissors.push(
            ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(32.0)
                .height(32.0)
                .build(),
        );
        scissors.push(
            ResolvedRect::builder()
                .x(64.0)
                .y(0.0)
                .width(32.0)
                .height(32.0)
                .build(),
        );
        renderer
            .render_scene_offscreen(&scene_solid(0x0000FF), Color::hex(0x000000), &scissors)
            .expect("scissored render");
        let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");

        assert_eq!(pixel(&pixels, 16, 16), [0, 0, 255, 255], "first scissor");
        assert_eq!(pixel(&pixels, 80, 16), [0, 0, 255, 255], "second scissor");
        assert_eq!(
            pixel(&pixels, 48, 16),
            [255, 0, 0, 255],
            "the gap between damage rects must not be repainted"
        );

        // Full damage adopts the new color everywhere.
        renderer
            .render_scene_offscreen(&scene_solid(0x0000FF), Color::hex(0x000000), &full)
            .expect("full render");
        let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");
        assert_eq!(pixel(&pixels, 48, 16), [0, 0, 255, 255]);
    });
}
