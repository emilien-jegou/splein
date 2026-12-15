// Responsibility: Measures the capture pyramid's Gaussian against the width a Gaussian of the
// same sigma must produce, through the real offscreen path.

//! A step edge behind a card, sampled through `blur_lod(s)` for several sigmas. A Gaussian of
//! standard deviation `sigma` turns a step into an error function, and the 10 % → 90 % width
//! of that transition is `2 * 1.2816 * sigma = 2.563 sigma`. This is the measurement the old
//! box chain could not pass and the pyramid must: a box filter's transition width does not
//! scale with `sigma` the way a Gaussian's does.

use riode::foundation::{
    Chain, Color, Geo, LayerPaint, Needs, Outsets, Pass, Point, Reach, ResolvedRect,
};
use riode::paint::Fill;
use riode::render::DamageRegion;
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};

const W: u32 = 480;
const H: u32 = 320;
/// The card, device px: wide enough that a `sigma = 32` transition fits inside it.
const CARD: (f32, f32, f32, f32) = (100.0, 60.0, 280.0, 200.0);
/// A vertical step from black to white, behind the card.
const STEP_X: f32 = 240.0;
const ROW: usize = 160;
/// The roadmap allows 15 % on the measured width.
const TOLERANCE: f32 = 0.05;

/// Samples the capture through `blur_lod(sigma)` and writes it straight out.
struct BlurProbe {
    sigma: f32,
}

const BLUR_WGSL: &str = r#"
// pass-uniforms: BlurProbeUniforms
struct BlurProbeUniforms {
    sigma: vec4<f32>,
};

fn pass_apply(payload: ptr<function, FragmentPayload>, u: BlurProbeUniforms) {
    let level = blur_lod(u.sigma.x * geo.dpr);
    let px = textureSampleLevel(backdrop_tex, pass_sampler, capture_uv((*payload).pos), level);
    (*payload).color = vec4<f32>(px.rgb, 1.0);
}
"#;

impl Pass for BlurProbe {
    fn body(&self) -> &'static str {
        BLUR_WGSL
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        lanes[0] = self.sigma;
    }

    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }

    /// The capture has to contain the kernel, or the blur is clipped by the region edge.
    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::sampling(Outsets::all(self.sigma * 3.0 + 4.0))
    }

    fn backdrop_sigma(&self, _geo: &Geo) -> f32 {
        self.sigma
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

fn scene(sigma: f32) -> Scene {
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
    for (x, width, color) in [
        (0.0, STEP_X, 0x000000u32),
        (STEP_X, W as f32 - STEP_X, 0xFFFFFF),
    ] {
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
            composite: Some(Chain::from_boxes(vec![Box::new(BlurProbe { sigma })])),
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

/// The readback is display-encoded; the transition width is a property of linear light.
fn to_linear(byte: u8) -> f32 {
    let c = byte as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance(pixels: &[u8], x: usize) -> f32 {
    let at = (ROW * W as usize + x) * 4;
    to_linear(pixels[at])
}

/// Where the profile crosses `level` of the way from black to white, to sub-pixel precision.
fn crossing(pixels: &[u8], level: f32, from: usize, to: usize) -> f32 {
    let mut previous = (from, luminance(pixels, from));
    for x in from + 1..to {
        let current = (x, luminance(pixels, x));
        if (previous.1 - level) * (current.1 - level) <= 0.0 && previous.1 != current.1 {
            let t = (level - previous.1) / (current.1 - previous.1);
            return previous.0 as f32 + t;
        }
        previous = current;
    }
    f32::NAN
}

fn render(sigma: f32) -> Vec<u8> {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(W, H)
            .await
            .expect("headless gpu");
        let mut renderer = WgpuRenderer::new(gpu);
        renderer
            .render_scene_offscreen(&scene(sigma), Color::hex(0xFFFFFF), &full_damage())
            .expect("render");
        ReadbackBuffer::new()
            .readback_rgba8(&renderer.gpu())
            .expect("readback")
    })
}

#[test]
fn the_pyramid_blurs_by_a_gaussian_width() {
    let scan = (CARD.0 as usize + 4)..(CARD.0 + CARD.2) as usize - 4;
    for sigma in [4.0f32, 8.0, 16.0, 32.0] {
        let pixels = render(sigma);
        // The profile inside the card runs from `lo` (black, far from the step) to `hi` (white).
        let lo = luminance(&pixels, scan.start);
        let hi = luminance(&pixels, scan.end - 1);
        let span = hi - lo;
        let (ten, ninety) = (
            crossing(&pixels, lo + 0.1 * span, scan.start, scan.end),
            crossing(&pixels, lo + 0.9 * span, scan.start, scan.end),
        );
        let measured = ninety - ten;
        let expected = 2.5628 * sigma;
        println!(
            "sigma {sigma:>4}: 10-90 % width {measured:>5.1} px, expected {expected:>5.1} px, \
             delivered sigma {:.2} (asked {sigma})",
            measured / 2.5628
        );
        assert!(
            measured.is_finite() && (measured - expected).abs() <= TOLERANCE * expected,
            "sigma {sigma}: 10-90 % width {measured:.1} px, expected {expected:.1} (lo {lo:.3}, hi {hi:.3})"
        );
    }
}

#[test]
fn the_transition_is_not_the_sharp_edge() {
    let pixels = render(8.0);
    let scan = (CARD.0 as usize + 4)..(CARD.0 + CARD.2) as usize - 4;
    let lo = luminance(&pixels, scan.start);
    let hi = luminance(&pixels, scan.end - 1);
    let span = hi - lo;
    let measured = crossing(&pixels, lo + 0.9 * span, scan.start, scan.end)
        - crossing(&pixels, lo + 0.1 * span, scan.start, scan.end);
    assert!(
        measured > 4.0,
        "sigma 8 blurred the step by only {measured:.1} px"
    );
}
