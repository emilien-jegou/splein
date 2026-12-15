// Responsibility: A frame with more material draws than the uniform ring used to hold keeps
// every draw, so a busy page's effect layer is not silently dropped.

use riode::foundation::{Chain, Color, LayerPaint, Pass, Point, ResolvedRect};
use riode::paint::{Fill, Glass};
use riode::render::DamageRegion;
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
use riode::scene::SceneChunk;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};

const W: u32 = 1024;
const H: u32 = 260;
/// A 16 px checker page: 640 material draws before the layer.
const CELL: f32 = 16.0;
const CARD: (f32, f32, f32, f32) = (40.0, 40.0, 484.0, 84.0);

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

fn px(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let s = &pixels[(y * W as usize + x) * 4..][..4];
    [s[0], s[1], s[2], s[3]]
}

fn quad(chunk: &mut SceneChunk, rect: (f32, f32, f32, f32), color: u32) {
    chunk.push(SceneCommand::DrawSurface {
        rect: ResolvedRect::builder()
            .x(rect.0)
            .y(rect.1)
            .width(rect.2)
            .height(rect.3)
            .build(),
        extent: ResolvedRect::builder()
            .x(rect.0)
            .y(rect.1)
            .width(rect.2)
            .height(rect.3)
            .build(),
        paint: LayerPaint {
            surface: Some(Fill::solid(color).into()),
            ..LayerPaint::default()
        },
    });
}

/// The checker page, then a frosted card over it: 640 draws before the layer's own.
fn scene() -> Scene {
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
    let mut row = 0;
    let mut y = 0.0;
    while y < H as f32 {
        let mut col = 0;
        let mut x = 0.0;
        while x < W as f32 {
            if (row + col) % 2 == 0 {
                quad(&mut chunk, (x, y, CELL, CELL), 0xFFFFFF);
            }
            x += CELL;
            col += 1;
        }
        y += CELL;
        row += 1;
    }
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: ResolvedRect::builder()
            .x(CARD.0)
            .y(CARD.1)
            .width(CARD.2)
            .height(CARD.3)
            .build(),
        extent: ResolvedRect::builder()
            .x(CARD.0)
            .y(CARD.1)
            .width(CARD.2)
            .height(CARD.3)
            .build(),
        paint: LayerPaint {
            composite: Some(Chain::from_boxes(vec![
                Box::new(Glass::builder().frost(20.0).build()) as Box<dyn Pass>,
            ])),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::DrawSurface {
        rect: ResolvedRect::builder()
            .x(CARD.0)
            .y(CARD.1)
            .width(CARD.2)
            .height(CARD.3)
            .build(),
        extent: ResolvedRect::builder()
            .x(CARD.0)
            .y(CARD.1)
            .width(CARD.2)
            .height(CARD.3)
            .build(),
        paint: LayerPaint {
            surface: Some(Fill::solid(Color::hex_alpha(0xFFFFFF, 0.0)).into()),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

/// A layer must survive a page with more material draws than the rings used to hold.
///
/// The material rings were a fixed 64 KiB — 256 `ElementGeo` slots — and every material draw
/// took one. Past 256 the allocation answered `None`, the draw paths read that as "skip this
/// draw", and the frame simply lost everything after the 256th: here, the frosted card, drawn
/// *after* the page, vanished and the raw checker showed through. Nothing failed: one `warn!`
/// nobody was listening to, and the scene rendered "fine".
///
/// The frost is the instrument: over a 16 px checker a σ = 7 Gaussian flattens the panel to a
/// mid grey, so a body pixel inside 140..235 proves both that the layer ran and that it
/// blurred. The unblurred checker is 16 and 250.
#[test]
fn a_busy_page_keeps_its_effect_layer() {
    let pixels = pollster::block_on(async {
        let gpu = WgpuContext::init_headless(W, H)
            .await
            .expect("headless gpu");
        let mut renderer = WgpuRenderer::new(gpu);
        let mut readback = ReadbackBuffer::new();
        renderer
            .render_scene_offscreen(&scene(), Color::hex(0x11131C), &full_damage())
            .expect("render");
        readback.readback_rgba8(&renderer.gpu()).expect("readback")
    });
    let mut lo = 255u8;
    let mut hi = 0u8;
    // Clear of the rim band: `depth: 20%` of the 84 px height is a 8 px band.
    for y in 60..120 {
        for x in 60..500 {
            let value = px(&pixels, x, y)[0];
            lo = lo.min(value);
            hi = hi.max(value);
        }
    }
    assert!(
        lo > 140 && hi < 235,
        "the frosted body reads {lo}..{hi}: the raw checker is showing, so the layer was dropped"
    );
}
