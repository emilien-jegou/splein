// Responsibility: Separates sampling reach from paint reach through the real offscreen path.

//! `Reach` has two audiences and they are not interchangeable: `inset` says how far a pass
//! *samples* and grows the capture region, `outset` says how far it *paints* and grows the
//! node's box at compile time. This probe measures the half the engine is responsible for: a
//! pass that samples 30 px outside its box must find real backdrop there, not the clamped edge
//! of a capture that stopped at the box.
//!
//! The paint half is not observable from pixels — the box is grown before the engine sees the
//! scene — so it is pinned in `pass_lists.rs`, against `LayerPaint::outsets`.

use riode::foundation::{
    Chain, Color, Geo, LayerPaint, Needs, Outsets, Pass, Point, Reach, ResolvedRect,
};
use riode::paint::Fill;
use riode::render::DamageRegion;
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};

const W: u32 = 400;
const H: u32 = 300;
const CARD: (f32, f32, f32, f32) = (120.0, 90.0, 160.0, 120.0);
/// A black strip just outside the card's right edge: only a capture that reaches past the box
/// can see it.
const STRIP_X: f32 = CARD.0 + CARD.2 + 8.0;
const STRIP_W: f32 = 20.0;
/// How far the probe samples, and in which direction.
const LOOK: f32 = 20.0;

/// Samples the capture 20 px to the right of each fragment and writes it out.
struct LookAside {
    inset: f32,
    /// `0` reports the tap, `1` reports whether the capture covers the declared footprint.
    mode: f32,
}

const LOOK_WGSL: &str = r#"
// pass-uniforms: LookAsideUniforms
struct LookAsideUniforms {
    // x: the inset this pass declared. A capture that contains the footprint is `>= 2 * inset`
    // larger than the box on each axis.
    probe: vec4<f32>,
};

fn pass_apply(payload: ptr<function, FragmentPayload>, u: LookAsideUniforms) {
    let at = (*payload).pos + vec2<f32>(20.0, 0.0);
    let px = textureSampleLevel(backdrop_tex, pass_sampler, capture_uv(at), 0.0);
    let inset = u.probe.x;
    let covers = geo.capture_width - geo.width >= 2.0 * inset - 1.0
        && geo.capture_height - geo.height >= 2.0 * inset - 1.0;
    // `probe.y == 0` reports the tap, `1` reports whether the capture covers the footprint.
    if (u.probe.y < 0.5) {
        (*payload).color = vec4<f32>(px.rgb, 1.0);
        return;
    }
    let alpha = select(0.0, 1.0, covers);
    (*payload).color = vec4<f32>(vec3<f32>(alpha), alpha);
}
"#;

impl Pass for LookAside {
    fn body(&self) -> &'static str {
        LOOK_WGSL
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        lanes[0] = self.inset;
        lanes[1] = self.mode;
    }

    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }

    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::sampling(Outsets::all(self.inset))
    }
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

fn scene(inset: f32, mode: f32) -> Scene {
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
    for (x, width, color) in [(0.0, W as f32, 0xFFFFFFu32), (STRIP_X, STRIP_W, 0x000000)] {
        chunk.push(SceneCommand::DrawSurface {
            rect: ResolvedRect::builder()
                .x(x)
                .y(0.0)
                .width(width)
                .height(H as f32)
                .build(),
            extent: ResolvedRect::builder()
                .x(x)
                .y(0.0)
                .width(width)
                .height(H as f32)
                .build(),
            paint: LayerPaint {
                surface: Some(Fill::solid(color).into()),
                ..LayerPaint::default()
            },
        });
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
            composite: Some(Chain::from_boxes(vec![Box::new(LookAside { inset, mode })])),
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

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let at = (y * W as usize + x) * 4;
    [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
}

fn render(inset: f32, mode: f32) -> Vec<u8> {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(W, H)
            .await
            .expect("headless gpu");
        let mut renderer = WgpuRenderer::new(gpu);
        renderer
            .render_scene_offscreen(&scene(inset, mode), Color::hex(0xFFFFFF), &full_damage())
            .expect("render");
        ReadbackBuffer::new()
            .readback_rgba8(&renderer.gpu())
            .expect("readback")
    })
}

/// The far right of the card samples the strip: `pos + LOOK` lands on it.
const FACE_X: usize = (CARD.0 + CARD.2) as usize - 4;
const ROW: usize = (CARD.1 + CARD.3 / 2.0) as usize;

#[test]
fn a_tap_outside_the_box_sees_the_true_backdrop() {
    let pixels = render(LOOK, 0.0);
    assert_eq!(
        pixel(&pixels, FACE_X, ROW),
        [0, 0, 0, 255],
        "a tap {LOOK} px outside the box did not see the strip: the capture stopped short"
    );
}

/// The capture the shader is handed must contain the pass's sampling footprint. This is the
/// invariant a refractive rim depends on: the lens bends the backdrop *inward* from outside
/// its own box, so a capture that stops at the box has nothing to bend.
#[test]
fn the_capture_covers_the_declared_inset() {
    let inset = 40.0f32;
    let pixels = render(inset, 1.0);
    assert_eq!(
        pixel(&pixels, FACE_X, ROW),
        [255, 255, 255, 255],
        "the capture was smaller than the box plus {inset} px on every edge"
    );
}

/// `LOOK` is a literal in the shader, so it cannot drift from the Rust constant.
#[test]
fn the_shader_looks_as_far_as_the_probe_claims() {
    assert!(
        LOOK_WGSL.contains(&format!("vec2<f32>({LOOK:.1}, 0.0)")),
        "the probe's WGSL must look {LOOK} px aside"
    );
}
