// Responsibility: Guards cached effect bindings against viewport-resize regressions.

use riode_core::foundation::{Chain, Color, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::WgpuContext;
use riode_engine_wgpu::{ReadbackBuffer, WgpuRenderer};
use riode_primitives::{effects::Opacity, Fill};

const WIDTH: u32 = 820;
const INITIAL_HEIGHT: u32 = 520;
const RESIZED_HEIGHT: u32 = 220;
fn effect_rect() -> ResolvedRect {
    ResolvedRect::builder()
        .x(40.0)
        .y(50.0)
        .width(140.0)
        .height(120.0)
        .build()
}

fn scene_with_opacity_layer() -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WIDTH as f32)
            .height(INITIAL_HEIGHT as f32)
            .build(),
        Point::ZERO,
    );
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: effect_rect(),
        extent: effect_rect(),
        paint: LayerPaint {
            composite: Some(Chain::from(Opacity::new(1.0))),
            ..Default::default()
        },
    });
    chunk.push(SceneCommand::DrawSurface {
        rect: effect_rect(),
        extent: effect_rect(),
        paint: LayerPaint {
            surface: Some(Fill::solid(0xFF0000).into()),
            ..Default::default()
        },
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

fn full_damage(width: u32, height: u32) -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(width as f32)
            .height(height as f32)
            .build(),
    );
    damage
}

#[test]
fn cached_effect_binding_uses_resized_viewport_uniform() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(WIDTH, INITIAL_HEIGHT)
            .await
            .expect("headless WGPU context");
        let mut renderer = WgpuRenderer::new(gpu);
        let scene = scene_with_opacity_layer();
        let mut readback = ReadbackBuffer::new();

        // Create and cache the effect pipeline/bind group against the original
        // viewport uniform before resizing, matching the real failure sequence.
        renderer
            .render_scene_offscreen(
                &scene,
                Color::hex(0x000000),
                &full_damage(WIDTH, INITIAL_HEIGHT),
            )
            .expect("initial render");
        let _ = readback
            .readback_rgba8(renderer.gpu())
            .expect("initial readback");

        renderer.resize(WIDTH, RESIZED_HEIGHT);
        renderer
            .render_scene_offscreen(
                &scene,
                Color::hex(0x000000),
                &full_damage(WIDTH, RESIZED_HEIGHT),
            )
            .expect("resized render");
        let pixels = readback
            .readback_rgba8(renderer.gpu())
            .expect("resized readback");

        // This point lies inside the effect quad at the new viewport size.
        // A cached 820×520 ortho uniform would map the quad to y≈21..72.
        let x = 100usize;
        let y = 100usize;
        let pixel = &pixels[(y * WIDTH as usize + x) * 4..][..4];
        assert!(
            pixel[0] > 200 && pixel[1] < 20 && pixel[2] < 20,
            "effect should cover ({x}, {y}) after resize; got {pixel:?}"
        );
    });
}
