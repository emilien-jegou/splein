// Responsibility: The geometry lane's coverage gate — what a 1.5 px stroke actually lays down.

//! A stroke thinner than two pixels is drawn almost entirely by the sampling rule, so "it looks right"
//! is not a judgement the eye makes reliably and not one a vertex count can make at all. This gate is
//! the number instead: a 1.5 px round-capped stroke on a diagonal, white on black in a 64×64 frame,
//! compared against the capsule's own area integrated at 16×16 samples per pixel.
//!
//! **What it says today.** At one sample per pixel the frame lays down **143.7% of the stroke's area**
//! and its worst pixel is **0.47 of a pixel** away from the truth: a 1.5 px pen is painted as one or
//! two whole pixels, chosen by the pen's subphase, and the edges are a staircase. The two assertions
//! below are that floor — they exist so the frame cannot get *worse* while
//! `roadmap/vector-coverage.md` owns getting it right, and they are meant to be tightened to
//! **≤ 1.02× and ≤ 0.34** the day coverage lands, in the same commit.
//!
//! **What it says about sampling.** The second test is the same fixture at two samples per axis, which
//! is the one mitigation the engine has today: **119.8% and 0.22**. More samples band-limits the
//! error, it does not remove it — which is the whole argument for coverage over samples, and it is
//! also the regression test for the scaled-context trap: a renderer that starts at scale `1.0` in a
//! two-sample target draws its scene at half size, and this arm fails at 35.9% ink when it does.

const SIZE: u32 = 64;
/// The pen, in points: Hugeicons' own `stroke-width`, and the width that made this necessary.
const PEN: f32 = 1.5;
const FROM: (f32, f32) = (10.5, 10.5);
const TO: (f32, f32) = (53.5, 53.5);
/// Supersampling of the reference integral, per axis.
const REFERENCE: u32 = 16;

use std::sync::Arc;

use riode_core::foundation::path::Cap;
use riode_core::foundation::{Color, PathData, PathStroke, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::SceneCommand;
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};

fn surface() -> ResolvedRect {
    ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(SIZE as f32)
        .height(SIZE as f32)
        .build()
}

fn full_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(surface());
    damage
}

/// One white round-capped stroke on a diagonal, over the cleared black surface.
fn stroke_scene() -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(surface(), Point::ZERO);
    let mut stroke = PathStroke::new(PEN, Color::hex(0xFFFFFF));
    stroke.cap = Cap::Round;
    chunk.push(SceneCommand::DrawPath {
        rect: surface(),
        path: Arc::new(
            PathData::parse(&format!("M {} {} L {} {}", FROM.0, FROM.1, TO.0, TO.1))
                .expect("a straight segment parses"),
        ),
        fill: None,
        stroke: Some(stroke),
    });
    scene.push_chunk(chunk);
    scene
}

/// How much of the point `(x, y)` the round-capped stroke covers, in `0..=1`.
///
/// The shape a `M…L…` stroke with round caps covers is a capsule: every point within `PEN / 2` of the
/// segment. That is the whole reference, computed here rather than baked, so the number the gate
/// compares against cannot drift away from the geometry it is about.
fn inside(x: f32, y: f32) -> bool {
    let (ax, ay) = FROM;
    let (bx, by) = TO;
    let (px, py) = (x - ax, y - ay);
    let (dx, dy) = (bx - ax, by - ay);
    let t = ((px * dx + py * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    let (ex, ey) = (x - (ax + t * dx), y - (ay + t * dy));
    ex * ex + ey * ey <= (PEN / 2.0) * (PEN / 2.0)
}

/// The capsule's area coverage of every pixel, as the integral — the image a correct lane writes.
fn reference() -> Vec<f32> {
    let mut out = vec![0.0f32; (SIZE * SIZE) as usize];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let mut hits = 0u32;
            for j in 0..REFERENCE {
                for i in 0..REFERENCE {
                    let px = x as f32 + (i as f32 + 0.5) / REFERENCE as f32;
                    let py = y as f32 + (j as f32 + 0.5) / REFERENCE as f32;
                    if inside(px, py) {
                        hits += 1;
                    }
                }
            }
            out[(y * SIZE + x) as usize] = hits as f32 / (REFERENCE * REFERENCE) as f32;
        }
    }
    out
}

/// The frame's ink as coverage: white over black, so the stored code is the coverage's transfer curve.
///
/// The target holds premultiplied linear colour and the readback is 8-bit sRGB resolved to the
/// configured size, so a white stroke's code inverted through the OETF is its coverage. The display
/// dither moves each code by at most half an LSB, far below the tolerances here.
fn measured(pixels: &[u8]) -> Vec<f32> {
    pixels
        .chunks_exact(4)
        .map(|texel| {
            let encoded = texel[0] as f32 / 255.0;
            if encoded <= 0.04045 {
                encoded / 12.92
            } else {
                ((encoded + 0.055) / 1.055).powf(2.4)
            }
        })
        .collect()
}

/// Renders the fixture in a context built at `render_scale` and returns what the frame shows.
fn frame(render_scale: f32) -> Vec<f32> {
    pollster::block_on(async move {
        let gpu = WgpuContext::init_headless_with_scale(SIZE, SIZE, render_scale)
            .await
            .expect("headless WGPU context");
        let mut renderer = WgpuRenderer::new(gpu);
        let mut readback = ReadbackBuffer::new();
        renderer
            .render_scene_offscreen(&stroke_scene(), Color::hex(0x000000), &full_damage())
            .expect("render");
        let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");
        measured(&pixels)
    })
}

/// The two numbers the gate is about: how much ink, and how wrong the worst pixel is.
fn measure(got: &[f32], want: &[f32]) -> (f32, f32) {
    let ink: f32 = got.iter().sum::<f32>() / want.iter().sum::<f32>();
    let worst = got
        .iter()
        .zip(want)
        .map(|(got, want)| (got - want).abs())
        .fold(0.0f32, f32::max);
    (ink, worst)
}

#[test]
fn one_sample_per_pixel_lays_down_the_floor_this_gate_holds() {
    let want = reference();
    let (ink, worst) = measure(&frame(1.0), &want);
    assert!(
        ink <= 1.50,
        "a {PEN} px stroke laid down {:.1}% of its area; the floor is 143.7% and the target is 102% \
         once coverage lands (roadmap/vector-coverage.md)",
        ink * 100.0
    );
    assert!(
        worst <= 0.50,
        "the worst pixel is {worst:.2} of a pixel from its coverage; the floor is 0.47 and the target \
         is 0.34, which is a staircase rather than a smooth edge"
    );
}

#[test]
fn two_samples_per_axis_band_limit_the_same_frame() {
    // The mitigation the engine ships today, and the reason `RIODE_RENDER_SCALE=2` is worth saying out
    // loud: half the error, still not coverage. It also fails at 35.9% ink if the renderer ignores the
    // context's factor and draws the scene at one sample per point into a two-sample target.
    let want = reference();
    let (ink, worst) = measure(&frame(2.0), &want);
    assert!(
        ink >= 1.00 && ink <= 1.25,
        "two samples per axis should land near the area, not {:.1}% of it",
        ink * 100.0
    );
    assert!(
        worst <= 0.26,
        "two samples per axis should halve the worst pixel (0.22 today), not {worst:.2}"
    );
}
