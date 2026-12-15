// Responsibility: Pins `Space` to a single adaptation at the group's boundary, measured on
// white and on a mid grey.

//! A pass declares the colour space its body is written in. The engine adapts at the group's
//! boundary — encode once before the first pass, decode once after the last — so a pass never
//! carries its own conversion and no two passes can double-apply one. These probes measure
//! that, in the two places a mistake would show: white (where every encode is a fixed point)
//! and a mid grey (where one extra or one missing encode is a visible shift).

use riode::foundation::{Chain, Color, Geo, LayerPaint, Needs, Pass, Point, ResolvedRect, Space};
use riode::paint::Fill;
use riode::render::DamageRegion;
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};

const W: u32 = 240;
const H: u32 = 200;
const CARD: (f32, f32, f32, f32) = (40.0, 30.0, 160.0, 120.0);
const SAMPLE: (usize, usize) = (120, 90);

/// What a pass does to the colour it is handed.
#[derive(Clone, Copy)]
enum Op {
    /// Writes the linear value of `0x808080`.
    Grey,
    /// Leaves the colour untouched: the identity that must round-trip.
    Identity,
    /// Halves whatever space it is written in.
    Half,
}

struct Body {
    op: Op,
    space: Space,
}

const BODY_WGSL: &str = r#"
// pass-uniforms: BodyUniforms
struct BodyUniforms {
    // x: 0 grey, 1 identity, 2 half.
    op: vec4<f32>,
};

fn pass_apply(payload: ptr<function, FragmentPayload>, u: BodyUniforms) {
    if (u.op.x < 0.5) {
        // `0x808080` as an sRGB-encoded value, which is what a pass in a gamma group reads and
        // writes. The wrapper decodes the group's result, so this lands as 0.2158 in linear.
        (*payload).color = vec4<f32>(0.5, 0.5, 0.5, 1.0);
    } else if (u.op.x > 1.5) {
        // Colour only: halving alpha would blend with the page instead of measuring the space.
        (*payload).color = vec4<f32>((*payload).color.rgb * 0.5, (*payload).color.a);
    }
}
"#;

impl Pass for Body {
    fn body(&self) -> &'static str {
        BODY_WGSL
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        let op = match self.op {
            Op::Grey => 0.0f32,
            Op::Identity => 1.0,
            Op::Half => 2.0,
        };
        lanes[0] = op;
    }

    fn needs(&self) -> Needs {
        Needs::NONE
    }

    fn space(&self) -> Space {
        self.space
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

fn scene(stages: Vec<Box<dyn Pass>>) -> Scene {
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
            surface: Some(Fill::solid(0xFFFFFF).into()),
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
            composite: Some(Chain::from_boxes(stages)),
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

fn grey(pixels: &[u8]) -> u8 {
    let (x, y) = SAMPLE;
    pixels[(y * W as usize + x) * 4]
}

fn render(stages: Vec<Box<dyn Pass>>) -> u8 {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(W, H)
            .await
            .expect("headless gpu");
        let mut renderer = WgpuRenderer::new(gpu);
        renderer
            .render_scene_offscreen(&scene(stages), Color::hex(0xFFFFFF), &full_damage())
            .expect("render");
        let pixels = ReadbackBuffer::new()
            .readback_rgba8(&renderer.gpu())
            .expect("readback");
        grey(&pixels)
    })
}

/// `0x808080` in linear light, through a gamma group's identity, comes back as `0x808080`.
#[test]
fn a_gamma_identity_round_trips() {
    let through = render(vec![
        Box::new(Body {
            op: Op::Grey,
            space: Space::Gamma,
        }),
        Box::new(Body {
            op: Op::Identity,
            space: Space::Gamma,
        }),
    ]);
    assert!(
        through.abs_diff(0x80) <= 2,
        "a gamma group encoded and decoded an identity, and {through:#04x} came back for 0x80"
    );
}

/// Halving inside a gamma group halves *encoded* light, which is not halving linear light.
///
/// `0x808080` is 0.2158 linear, 0.5 encoded. Half in gamma space is 0.25 encoded, which
/// decodes to 0.0509 linear — `0x3F`. Half in linear light would be 0.1079 — `0x5F`. The two
/// are 32 codes apart, so a missing or a doubled encode cannot hide in the tolerance.
#[test]
fn halving_inside_a_gamma_group_is_not_halving_light() {
    let gamma = render(vec![
        Box::new(Body {
            op: Op::Grey,
            space: Space::Gamma,
        }),
        Box::new(Body {
            op: Op::Half,
            space: Space::Gamma,
        }),
    ]);
    let linear = render(vec![
        Box::new(Body {
            op: Op::Grey,
            space: Space::Gamma,
        }),
        Box::new(Body {
            op: Op::Half,
            space: Space::Linear,
        }),
    ]);
    assert!(
        gamma.abs_diff(0x3F) <= 4,
        "halving in gamma space produced {gamma:#04x}, expected about 0x3F"
    );
    assert!(
        linear.abs_diff(0x5F) <= 4,
        "halving in linear light produced {linear:#04x}, expected about 0x5F"
    );
    assert!(
        linear.abs_diff(gamma) >= 20,
        "the two spaces produced {gamma:#04x} and {linear:#04x}: the wrapper is not applied"
    );
}
