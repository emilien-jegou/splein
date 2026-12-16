// Responsibility: Retained raster-layer cache regression coverage.

use super::super::super::context::WgpuContext;
use super::super::super::ReadbackBuffer;
use super::super::WgpuRenderer;
use riode_core::foundation::{Color, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::chunk::SceneChunk;
use riode_core::scene::command::SceneCommand;
use riode_core::scene::scene::Scene;

const W: u32 = 160;
const H: u32 = 96;

fn scene_with_layer(color: u32, revision: Option<u64>) -> Scene {
    let mut scene = Scene::new();
    let id = riode_core::scene::command::LayerId(7);
    let rect = ResolvedRect::builder()
        .x(32.0)
        .y(16.0)
        .width(64.0)
        .height(48.0)
        .build();
    let mut chunk = SceneChunk::with_layer(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        Point::ZERO,
        id,
    );
    chunk.push(SceneCommand::BeginLayer {
        mask_cut: riode_core::scene::command::MaskCut::Surface,
        id,
        rect,
        extent: rect,
        paint: LayerPaint::default(),
    });
    chunk.push(SceneCommand::DrawSurface {
        rect,
        extent: rect,
        paint: LayerPaint {
            surface: Some(riode_primitives::Fill::solid(color).into()),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::EndLayer { id });
    scene.push_chunk(chunk);
    if let Some(hash) = revision {
        scene.chunk_mut(0).expect("a chunk to stamp").content_hash = Some(hash);
    }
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
fn unchanged_layer_content_reuses_retained_texture() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(W, H)
            .await
            .expect("headless WGPU context");
        let mut renderer = WgpuRenderer::new(gpu);
        let mut readback = ReadbackBuffer::new();

        let first = scene_with_layer(0xFF0000, None);
        let revision = first[0].content_hash;
        renderer
            .render_scene_offscreen(&first, Color::hex(0x000000), &full_damage())
            .expect("first render");
        let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");
        assert_eq!(pixel(&pixels, 60, 40), [255, 0, 0, 255]);

        // New commands (blue) under the *same* revision. Clear the chunk
        // cache so the new stream is lowered; the retained layer must
        // still serve the old red texture.
        renderer.chunks.clear();
        renderer
            .render_scene_offscreen(
                &scene_with_layer(0x0000FF, revision),
                Color::hex(0x000000),
                &full_damage(),
            )
            .expect("cached render");
        let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");
        assert_eq!(
            pixel(&pixels, 60, 40),
            [255, 0, 0, 255],
            "unchanged revision must reuse the retained layer texture"
        );

        // A real revision change invalidates the retained texture.
        renderer.chunks.clear();
        renderer
            .render_scene_offscreen(
                &scene_with_layer(0x0000FF, None),
                Color::hex(0x000000),
                &full_damage(),
            )
            .expect("changed render");
        let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");
        assert_eq!(pixel(&pixels, 60, 40), [0, 0, 255, 255]);
    });
}
