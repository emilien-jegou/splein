// Responsibility: Guards two-phase batching painter-order and disjoint-reorder behavior.

use riode_core::foundation::{Color, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::SceneCommand;
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};
use riode_primitives::Fill;

const W: u32 = 200;
const H: u32 = 160;

fn rect(x: f32, y: f32, w: f32, h: f32, color: u32) -> SceneCommand {
    SceneCommand::DrawSurface {
        rect: ResolvedRect::builder().x(x).y(y).width(w).height(h).build(),
        extent: ResolvedRect::builder().x(x).y(y).width(w).height(h).build(),
        paint: LayerPaint {
            surface: Some(Fill::solid(color).into()),
            ..LayerPaint::default()
        },
    }
}

fn scene(commands: Vec<SceneCommand>) -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        Point::ZERO,
    );
    for command in commands {
        chunk.push(command);
    }
    scene.push_chunk(chunk);
    scene
}

fn full_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
    );
    damage
}

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let slice = &pixels[(y * W as usize + x) * 4..][..4];
    [slice[0], slice[1], slice[2], slice[3]]
}

#[test]
fn disjoint_materials_keep_their_colors_after_reordering() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(W, H)
            .await
            .expect("headless WGPU context");
        let mut renderer = WgpuRenderer::new(gpu);
        let mut readback = ReadbackBuffer::new();
        let scene = scene(vec![
            rect(0.0, 0.0, 40.0, 40.0, 0xFF0000),
            rect(60.0, 0.0, 40.0, 40.0, 0x00FF00),
            rect(0.0, 60.0, 40.0, 40.0, 0x0000FF),
            rect(60.0, 60.0, 40.0, 40.0, 0xFFFF00),
        ]);
        renderer
            .render_scene_offscreen(&scene, Color::hex(0x000000), &full_damage())
            .expect("render");
        let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");
        assert_eq!(pixel(&pixels, 20, 20), [255, 0, 0, 255]);
        assert_eq!(pixel(&pixels, 80, 20), [0, 255, 0, 255]);
        assert_eq!(pixel(&pixels, 20, 80), [0, 0, 255, 255]);
        assert_eq!(pixel(&pixels, 80, 80), [255, 255, 0, 255]);
    });
}

#[test]
fn overlapping_materials_keep_painter_order() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(W, H)
            .await
            .expect("headless WGPU context");
        let mut renderer = WgpuRenderer::new(gpu);
        let mut readback = ReadbackBuffer::new();
        let scene = scene(vec![
            rect(20.0, 20.0, 60.0, 60.0, 0xFF0000),
            rect(40.0, 40.0, 60.0, 60.0, 0x0000FF),
        ]);
        renderer
            .render_scene_offscreen(&scene, Color::hex(0x000000), &full_damage())
            .expect("render");
        let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");
        assert_eq!(pixel(&pixels, 30, 30), [255, 0, 0, 255]);
        assert_eq!(pixel(&pixels, 50, 50), [0, 0, 255, 255]);
    });
}
