// Responsibility: Guards region-sized targets for backdrop-reading layers.

use riode_core::foundation::{Chain, Color, Geo, LayerPaint, Needs, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};
use riode_primitives::Fill;

const WIDTH: u32 = 320;
const HEIGHT: u32 = 200;

fn layer() -> ResolvedRect {
    ResolvedRect::builder()
        .x(80.0)
        .y(50.0)
        .width(120.0)
        .height(80.0)
        .build()
}

fn full_damage() -> DamageRegion {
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
}

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let slice = &pixels[(y * WIDTH as usize + x) * 4..][..4];
    [slice[0], slice[1], slice[2], slice[3]]
}

struct BackdropTint;

impl riode_core::foundation::Pass for BackdropTint {
    fn body(&self) -> &'static str {
        "fn pass_apply(payload: ptr<function, FragmentPayload>) {\n    (*payload).color = vec4<f32>(1.0, 0.0, 1.0, 1.0);\n}\n"
    }
    fn param_lanes(&self) -> usize {
        0
    }
    fn params(&self, _geo: &Geo, _buffer: &mut [f32]) {}
    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }
}

fn scene_with_backdrop_layer() -> Scene {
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
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: layer(),
        extent: layer(),
        paint: LayerPaint {
            composite: Some(Chain::from_boxes(vec![Box::new(BackdropTint)])),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::DrawSurface {
        rect: layer(),
        extent: layer(),
        paint: LayerPaint {
            surface: Some(Fill::solid(0xFF0000).into()),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

#[test]
fn backdrop_layer_region_target_keeps_content_origin() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(WIDTH, HEIGHT)
            .await
            .expect("headless WGPU context");
        let mut renderer = WgpuRenderer::new(gpu);
        let mut readback = ReadbackBuffer::new();

        renderer
            .render_scene_offscreen(
                &scene_with_backdrop_layer(),
                Color::hex(0x000000),
                &full_damage(),
            )
            .expect("render");
        let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");

        let inside = pixel(&pixels, 120, 76);
        assert!(
            inside[0] > 200 && inside[2] > 200 && inside[1] < 20,
            "backdrop effect should cover (120,76); got {inside:?}"
        );
        let outside = pixel(&pixels, 10, 10);
        assert!(
            outside[0] < 20 && outside[1] < 20 && outside[2] < 20,
            "outside the layer should stay background; got {outside:?}"
        );
    });
}
