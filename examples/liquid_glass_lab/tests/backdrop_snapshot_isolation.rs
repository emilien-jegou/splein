// Responsibility: A backdrop snapshot must not carry anything from the frame before it: a
// recycled snapshot texture whose unfilled margin still held the previous page mixed that page
// into the frost wherever the chain samples across the region's edge.

use riode::foundation::{Chain, Color, LayerPaint, Pass, Point, ResolvedRect};
use riode::paint::{Fill, Glass};
use riode::render::DamageRegion;
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};

const W: u32 = 640;
const H: u32 = 400;
/// A small card: its snapshot region is a fraction of the surface, so most of the surface-sized
/// snapshot texture is margin.
const CARD: (f32, f32, f32, f32) = (240.0, 160.0, 160.0, 80.0);
/// A frosted card asks for a level chain, so taps cross the region's edge at LOD >= 1.
const FROST: f32 = 40.0;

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

/// `page` fills the whole surface; the frosted card sits on top of it.
fn scene(page: u32) -> Scene {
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
    chunk.push(SceneCommand::DrawSurface {
        rect: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        extent: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        paint: LayerPaint {
            surface: Some(Fill::solid(page).into()),
            ..LayerPaint::default()
        },
    });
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
                Box::new(Glass::builder().frost(FROST).build()) as Box<dyn Pass>,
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

fn render(renderer: &mut WgpuRenderer, page: u32) -> Vec<u8> {
    let mut readback = ReadbackBuffer::new();
    renderer
        .render_scene_offscreen(&scene(page), Color::hex(0x000000), &full_damage())
        .expect("render");
    readback.readback_rgba8(renderer.gpu()).expect("readback")
}

/// The same frame must render the same whatever was on screen before it.
///
/// The snapshot is surface-sized while only the layer's region is copied into it, so a slot
/// that already held a frame keeps the rest of that frame in the margin. Building the level
/// chain over the whole texture then averages that margin into every level, and a frost tap
/// near the region's edge reads it: the card kept a halo of the previous page. Filling a black
/// card after a white page is the smallest scene that shows it.
#[test]
fn a_recycled_snapshot_does_not_keep_the_previous_frame() {
    let pixels = pollster::block_on(async {
        let gpu = WgpuContext::init_headless(W, H)
            .await
            .expect("headless gpu");
        let mut dirty = WgpuRenderer::new(gpu);
        render(&mut dirty, 0xFFFFFF);
        let after_white = render(&mut dirty, 0x000000);

        let gpu = WgpuContext::init_headless(W, H)
            .await
            .expect("headless gpu");
        let mut fresh = WgpuRenderer::new(gpu);
        let only_black = render(&mut fresh, 0x000000);
        (after_white, only_black)
    });
    let (after_white, only_black) = pixels;
    let mut worst = 0i32;
    for y in (CARD.1 as usize)..(CARD.1 + CARD.3) as usize {
        for x in (CARD.0 as usize)..(CARD.0 + CARD.2) as usize {
            let a = px(&after_white, x, y);
            let b = px(&only_black, x, y);
            for channel in 0..4 {
                worst = worst.max((a[channel] as i32 - b[channel] as i32).abs());
            }
        }
    }
    assert!(
        worst <= 2,
        "a black card rendered after a white page differs from the same card on a fresh \
         renderer by {worst}/255: the snapshot kept the previous frame"
    );
}
