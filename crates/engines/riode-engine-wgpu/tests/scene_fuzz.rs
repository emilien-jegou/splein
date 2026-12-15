// Responsibility: The randomized-scene fuzzer: random scenes must render
// without panics, and the same scene must render to the same pixels.

use riode_core::foundation::Point;
use riode_core::foundation::{Color, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::SceneCommand;
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};

/// A tiny deterministic xorshift: the fuzz corpus must be reproducible, so
/// the seed fully decides the scene and a regression replays on demand.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound.max(1)
    }
}

/// One random scene: a handful of rects at random positions, colours and
/// sizes over a random background. Deliberately overlapping sometimes — the
/// planner's painter order is what must stay stable.
fn random_scene(seed: u64) -> Scene {
    let mut rng = Rng(seed);
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(200.0)
            .height(160.0)
            .build(),
        Point::ZERO,
    );
    for _ in 0..rng.below(24) {
        let x = rng.below(180) as f32;
        let y = rng.below(140) as f32;
        let w = 4.0 + rng.below(120) as f32;
        let h = 4.0 + rng.below(120) as f32;
        let color = 0xFF000000u32 | (rng.below(0xFFFFFF) as u32);
        chunk.push(SceneCommand::DrawSurface {
            rect: ResolvedRect::builder().x(x).y(y).width(w).height(h).build(),
            extent: ResolvedRect::builder().x(x).y(y).width(w).height(h).build(),
            paint: riode_core::foundation::LayerPaint {
                surface: Some(riode_primitives::Fill::solid(color).into()),
                ..riode_core::foundation::LayerPaint::default()
            },
        });
    }
    scene.push_chunk(chunk);
    scene
}

#[test]
fn random_scenes_render_and_agree_with_themselves() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(200, 160)
            .await
            .expect("headless WGPU context");
        let mut renderer = WgpuRenderer::new(gpu);
        let mut readback = ReadbackBuffer::new();
        for seed in 0..64u64 {
            let scene = random_scene(seed);
            let first = render(&mut renderer, &scene, &mut readback);
            let again = render(&mut renderer, &scene, &mut readback);
            assert_eq!(
                first, again,
                "seed {seed}: the same scene rendered twice must agree"
            );
        }
    });
}

/// Renders one scene and hands back the frame's pixels.
fn render(renderer: &mut WgpuRenderer, scene: &Scene, readback: &mut ReadbackBuffer) -> Vec<u8> {
    renderer
        .render_scene_offscreen(scene, Color::hex(0x101014), &DamageRegion::default())
        .expect("render");
    // A second full-surface readback pass on the same renderer state: the
    // damage path may take shortcuts, the pixels must not differ per pass.
    readback.readback_rgba8(renderer.gpu()).expect("readback")
}
