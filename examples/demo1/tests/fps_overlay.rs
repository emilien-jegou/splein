// Responsibility: pins where the dev FPS counter draws, in pixels.

//! The dev counter is a claim about where pixels land, so it is checked in pixels.
//!
//! Three things are easy to get wrong and invisible until someone looks: the run has to be placed
//! *by its own measured width* (right aligned, so its right edge does not move as the digits change),
//! `DrawGlyphs`'s origin has to be the run's top-left rather than its baseline (or the counter sinks
//! by a line), and the outline has to actually surround the fill rather than sit under it. Each is one
//! assertion below, over the real overlay code — `examples/common/fps.rs` is mounted by path, not
//! copied, so a change there cannot pass this test without the pixels following.

#[path = "../../common/fps.rs"]
mod fps;

use riode::foundation::{Color, ResolvedRect};
use riode::prelude::*;
use riode::render::DamageRegion;
use riode::scene::scene::Scene;
use riode_engine_wgpu::{WgpuContext, WgpuRenderer};

const W: u32 = 320;
const H: u32 = 200;
/// The inset the counter promises: `MARGIN` in `fps.rs`.
const MARGIN: f32 = 8.0;
const BACKGROUND: u32 = 0x101010;

fn yellow(pixel: [u8; 4]) -> bool {
    pixel[0] > 190 && pixel[1] > 190 && pixel[2] < 110
}

fn dark(pixel: [u8; 4]) -> bool {
    pixel[0] < 60 && pixel[1] < 60 && pixel[2] < 60
}

fn pixel_at(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let slice = &pixels[(y * W as usize + x) * 4..][..4];
    [slice[0], slice[1], slice[2], slice[3]]
}

/// The frame the counter would be drawn into, and the pixels that came out.
fn render_counter() -> Vec<u8> {
    text::load_font(text::DEFAULT_FONT);
    let mut scene = Scene::new();
    let caps = OverlayCaps {
        backend: "probe",
        viewport: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        background: Color::hex(BACKGROUND),
    };
    let mut diagnostics = FrameDiagnostics::default();
    // One damaged rect: the label is a frame rate, not `IDLE`.
    diagnostics.spatial.damaged_rects.push(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(10.0)
            .height(10.0)
            .build(),
    );

    let mut counter = fps::Fps::new();
    counter.render_overlay(&mut OverlayPainter::new(&mut scene, 0), &caps, &diagnostics);

    let gpu = pollster::block_on(WgpuContext::init_headless(W, H)).expect("headless context");
    let mut renderer = WgpuRenderer::new(gpu);
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
    );
    renderer
        .render_scene_offscreen(&scene, Color::hex(BACKGROUND), &damage)
        .expect("render");
    riode_engine_wgpu::ReadbackBuffer::new()
        .readback_rgba8(&renderer.gpu())
        .expect("readback")
}

/// The HUD repaints only when its own text changes: a counter that damaged itself every frame would
/// keep a settled window rebuilding, and the window it is reporting on is the one it would break.
#[test]
fn the_counter_repaints_only_when_its_text_changes() {
    text::load_font(text::DEFAULT_FONT);
    let caps = OverlayCaps {
        backend: "probe",
        viewport: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        background: Color::hex(BACKGROUND),
    };
    let mut damaged = FrameDiagnostics::default();
    damaged.spatial.damaged_rects.push(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(10.0)
            .height(10.0)
            .build(),
    );
    let settled = FrameDiagnostics::default();
    let mut counter = fps::Fps::new();
    let mut scene = Scene::new();

    // First frame: nothing has been drawn yet, so the box has to be painted once.
    counter.render_overlay(&mut OverlayPainter::new(&mut scene, 0), &caps, &damaged);
    assert!(
        counter.overlay_damage().is_some(),
        "the first frame painted no counter"
    );
    // Same label, same place: no damage, so the app's frame stays as cheap as the app made it.
    scene.clear();
    counter.render_overlay(&mut OverlayPainter::new(&mut scene, 0), &caps, &damaged);
    assert_eq!(
        counter.overlay_damage(),
        None,
        "an unchanged counter damaged the frame again"
    );
    // A different label is a repaint even though the box sits still, which is what a frame rate
    // ticking from one digit count to another looks like.
    scene.clear();
    counter.render_overlay(&mut OverlayPainter::new(&mut scene, 0), &caps, &settled);
    assert!(
        counter.overlay_damage().is_some(),
        "a changed counter did not repaint itself"
    );
}

#[test]
fn a_settled_app_reads_idle_instead_of_a_frame_rate() {
    // The runner paces presentation, so a settled app presents reused frames at the pacer's rate.
    // Reporting a number there would report the pacer, not the app.
    assert_eq!(fps::label(false, 59.8), "IDLE");
    assert_eq!(fps::label(true, 59.8), "60");
}

#[test]
fn the_counter_is_right_aligned_yellow_and_outlined() {
    let pixels = render_counter();

    let mut filled = 0usize;
    let mut right = 0usize;
    let mut top = usize::MAX;
    for y in 0..H as usize {
        for x in 0..W as usize {
            if yellow(pixel_at(&pixels, x, y)) {
                filled += 1;
                right = right.max(x);
                top = top.min(y);
            }
        }
    }
    assert!(filled > 8, "no yellow glyphs were drawn: {filled} px");

    // Right aligned: the glyphs end at the margin, measured from the window's right edge, and the
    // slack is one pixel because the last glyph's advance overshoots its ink.
    let expected = (W as f32 - MARGIN).round() as usize;
    assert!(
        (expected.saturating_sub(3)..=expected).contains(&right),
        "the counter's right edge is at x={right}, not {expected}"
    );
    // Top-right, not baseline-right: `DrawGlyphs`'s origin is the run's top-left.
    assert!(
        top <= MARGIN as usize + 4,
        "the counter starts at y={top}, which is not the top margin"
    );

    // The outline: a dark pixel next to the yellow, on the side away from the window edge.
    let outline = (top..top + 20)
        .flat_map(|y| (right.saturating_sub(20)..right).map(move |x| (x, y)))
        .any(|(x, y)| dark(pixel_at(&pixels, x, y)));
    assert!(outline, "no black outline pixels around the counter");
}
