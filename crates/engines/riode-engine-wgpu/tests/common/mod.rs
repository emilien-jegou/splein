// Responsibility: Shared headless GPU helpers for repaint regression tests.

#![allow(dead_code, unreachable_pub)]

use riode_core::foundation::{Chain, Color, Geo, Needs, Outsets, Pass, Point, Reach, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::{Extent, ReadbackBuffer, RenderOptions, WgpuContext, WgpuRenderer};

pub const WIDTH: u32 = 320;
pub const HEIGHT: u32 = 200;
pub const BASE: u32 = 0x202020;

pub fn renderer() -> (WgpuRenderer, ReadbackBuffer) {
    renderer_at(WIDTH, HEIGHT)
}

/// Paints one frame and hands back its counters — the arm a probe takes when its claim is about
/// cache reuse rather than pixels.
///
/// `paint` drops them, because a probe that only diffs pixels should not carry a struct around;
/// reading them back out of the frame trace instead would be a different measurement.
pub fn paint_counted(
    renderer: &mut WgpuRenderer,
    scene: &Scene,
    damage: &DamageRegion,
) -> riode_core::runtime::RendererCounters {
    renderer
        .render_scene_offscreen_counted(scene, Color::hex(BASE), damage)
        .expect("render")
}

/// A headless renderer carrying `options` — how a probe states its arm instead of exporting a
/// variable and hoping nothing read it first.
pub fn renderer_with(options: RenderOptions) -> (WgpuRenderer, ReadbackBuffer) {
    renderer_at_with(WIDTH, HEIGHT, options)
}

/// A headless renderer on a surface of `width` x `height`.
///
/// Probes want the small surface, where a fixture that draws a whole frame is cheap. The workload
/// wants a large one: its elements have to be far enough apart that one element's bounds do not
/// touch its neighbour's, or the damage widening that protects a distance-reading chunk cascades
/// across the whole frame and the measurement describes a full repaint.
pub fn renderer_at(width: u32, height: u32) -> (WgpuRenderer, ReadbackBuffer) {
    renderer_at_with(width, height, RenderOptions::default())
}

/// The same, on a surface of `width` x `height`, with the dials stated.
pub fn renderer_at_with(
    width: u32,
    height: u32,
    options: RenderOptions,
) -> (WgpuRenderer, ReadbackBuffer) {
    let gpu = pollster::block_on(WgpuContext::headless(Extent::new(width, height), options))
        .expect("headless WGPU context");
    (WgpuRenderer::new(gpu), ReadbackBuffer::new())
}

pub fn full_damage() -> DamageRegion {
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

pub fn paint(
    renderer: &mut WgpuRenderer,
    readback: &mut ReadbackBuffer,
    scene: &Scene,
    damage: &DamageRegion,
) -> Vec<u8> {
    renderer
        .render_scene_offscreen(scene, Color::hex(BASE), damage)
        .expect("render");
    readback.readback_rgba8(renderer.gpu()).expect("readback")
}

pub fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let slice = &pixels[(y * WIDTH as usize + x) * 4..][..4];
    [slice[0], slice[1], slice[2], slice[3]]
}

/// Asserts no pixel changed, or — when `ignore` is given — that none changed
/// outside the area the frame legitimately repainted.
pub fn assert_stable(first: &[u8], second: &[u8], ignore: Option<ResolvedRect>, what: &str) {
    let mut worst = (0i32, 0usize, 0usize);
    let mut differing = 0usize;
    for y in 0..HEIGHT as usize {
        for x in 0..WIDTH as usize {
            let center = Point::new(x as f32 + 0.5, y as f32 + 0.5);
            if ignore.is_some_and(|rect| rect.contains(center)) {
                continue;
            }
            let a = pixel(first, x, y);
            let b = pixel(second, x, y);
            if a != b {
                differing += 1;
                let delta = (0..4)
                    .map(|i| (b[i] as i32 - a[i] as i32).abs())
                    .max()
                    .unwrap_or(0);
                if delta > worst.0 {
                    worst = (delta, x, y);
                }
            }
        }
    }
    assert!(
        differing == 0,
        "{what}: repaint changed {differing} px; worst at ({},{}) {:?} -> {:?}",
        worst.1,
        worst.2,
        pixel(first, worst.1, worst.2),
        pixel(second, worst.1, worst.2),
    );
}

/// A composite pass that writes the capture 40 px to the right of each fragment, and declares it.
///
/// The reading pass every dependency probe needs: it makes a layer's output depend on backdrop
/// outside the layer's own box, which is the case damage planning and the coverage audit disagree
/// about. Shared rather than copied, because the shader and the declared reach have to match and two
/// copies of a matching pair is how they stop matching.
pub struct LookRight;

/// How far right of each fragment [`LookRight`] samples, in logical px.
pub const LOOK: f32 = 40.0;

const LOOK_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>) {
    let at = (*payload).pos + vec2<f32>(40.0, 0.0);
    let px = textureSampleLevel(backdrop_tex, pass_sampler, capture_uv(at), 0.0);
    (*payload).color = vec4<f32>(px.rgb, 1.0);
}
"#;

/// The same read as [`LookRight`], routed through the composed boundary helper, so a paint's
/// declared policy decides what happens when the read lands outside the capture.
///
/// This is the shape any pass uses: `sample_backdrop` is the one place a capture read happens, and
/// the policy is a lane in the geometry the engine already stages per draw.
const LOOK_BOUNDARY_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>) {
    let at = (*payload).pos + vec2<f32>(40.0, 0.0);
    let px = sample_backdrop(capture_uv(at), 0.0);
    (*payload).color = vec4<f32>(px.rgb, 1.0);
}
"#;

pub struct LookRightBoundary;

impl Pass for LookRightBoundary {
    fn body(&self) -> &'static str {
        LOOK_BOUNDARY_WGSL
    }

    fn param_lanes(&self) -> usize {
        0
    }

    fn params(&self, _geo: &Geo, _buffer: &mut [f32]) {}

    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }

    /// The same reach as [`LookRight`]: the pass says how far it samples, and the capture grows by
    /// it. What makes the boundary observable is that the capture cannot grow past the parent, so
    /// a layer near the surface's edge reads outside it.
    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::sampling(Outsets::all(LOOK))
    }
}

impl Pass for LookRight {
    fn body(&self) -> &'static str {
        LOOK_WGSL
    }

    fn param_lanes(&self) -> usize {
        0
    }

    fn params(&self, _geo: &Geo, _buffer: &mut [f32]) {}

    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }

    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::sampling(Outsets::all(LOOK))
    }
}

/// A composite chain of one [`LookRight`].
pub fn look_right() -> Chain {
    Chain::from_boxes(vec![Box::new(LookRight)])
}

/// A composite pass that reads the capture pyramid at a declared blur radius.
///
/// The engine tests need a layer that *is* a backdrop-reading effect — a capture, a level
/// chain, an effect draw — without depending on any shipped primitive to be one. That is what
/// this is: the same shape as a frosted panel, stated in the engine's own vocabulary, so the
/// census it feeds measures the engine rather than a product.
pub struct Frost;

/// The radius [`Frost`] asks for, in logical px.
///
/// Four pyramid levels, which is what a real frosted panel with a refractive rim asks for: the
/// level count is `1 + log2(sigma / CAPTURE_SIGMA)`, so a probe that wants the same chain depth a
/// shipped effect produces has to ask for the same radius rather than for the same *look*.
pub const FROST_SIGMA: f32 = 24.0;

const FROST_WGSL: &str = r#"
// Coverage of the node's own box: 1 inside, 0 outside.
//
// A composite's quad is the whole target, not the layer's box, so a chain that returns colour
// unconditionally paints the surface with its own capture — invisible for a region-sized layer
// target, where the sample clamps to the box's edge, and a smear for a surface-sized one, whose
// texels outside the box are a pooled slot's leftovers. Every shipped composite masks itself;
// this fixture has to as well, or it measures the engine's over-draw instead of its work.
fn box_coverage(p: vec2<f32>) -> f32 {
    let lo = vec2<f32>(geo.x, geo.y);
    let hi = lo + vec2<f32>(geo.width, geo.height);
    return step(lo.x, p.x) * step(lo.y, p.y) * step(p.x, hi.x) * step(p.y, hi.y);
}

fn pass_apply(payload: ptr<function, FragmentPayload>) {
    // One bilinear tap of the level the radius selects: the contract every backdrop stage
    // relies on, and the reason the capture carries a chain at all.
    let px = textureSampleLevel(
        backdrop_tex,
        pass_sampler,
        capture_uv((*payload).pos),
        blur_lod(24.0),
    );
    let mask = box_coverage((*payload).pos);
    (*payload).color = vec4<f32>(px.rgb * mask, mask);
}
"#;

impl Pass for Frost {
    fn body(&self) -> &'static str {
        FROST_WGSL
    }

    fn param_lanes(&self) -> usize {
        0
    }

    fn params(&self, _geo: &Geo, _buffer: &mut [f32]) {}

    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }

    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::sampling(Outsets::all(FROST_SIGMA))
    }

    fn backdrop_sigma(&self, _geo: &Geo) -> f32 {
        FROST_SIGMA
    }
}

/// A composite chain of one [`Frost`].
pub fn frost() -> Chain {
    Chain::from_boxes(vec![Box::new(Frost)])
}
