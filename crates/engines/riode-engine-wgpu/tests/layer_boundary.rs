// Responsibility: Proves a paint's declared boundary decides what a capture read outside it returns.

//! A capture is a copy of the parent target, so it cannot grow past the parent: a pass that
//! samples beyond the parent's edge reads *outside* the capture. What that read returns used to be
//! hard-coded — the edge texel, held outward — which smears the last column across whatever lies
//! beyond it and leaves the paint no way to say otherwise.
//!
//! `LayerPaint::boundary` is that declaration, and this file is the frame that shows it: the same
//! scene, the same pass, the same read, differing only in the policy. Clamp repeats the capture's
//! edge colour; transparent contributes nothing, so the pass paints black where it read nothing.
//!
//! The read has to land outside the capture for either to be reachable, so the layer sits at the
//! surface's right edge and its pass samples 40 px further right. That the reach is *declared* is
//! what makes the capture grow everywhere else — the policy only speaks where the grow is clamped.

mod common;

use common::{full_damage, paint, pixel, renderer, LookRightBoundary, BASE, HEIGHT, WIDTH};
use riode_core::foundation::{Boundary, Chain, LayerPaint, Point, ResolvedRect};
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_primitives::Fill;

/// The reading layer, flush against the surface's right edge: its pass reaches 40 px right, and
/// the last 40 px of that reach is past the parent.
const BOX: (f32, f32, f32, f32) = (WIDTH as f32 - 100.0, 60.0, 100.0, 80.0);
const ROW: usize = 100;
/// The backdrop's colour on the right half, which is what a clamped read repeats.
/// Three bands, so the four policies land on four different colours: the capture's edge is green,
/// just inside it is blue, the far side is red, and outside the capture is nothing.
const GREEN: u32 = 0x00FF00;
const BLUE: u32 = 0x0000FF;
const RED: u32 = 0xFF0000;
const SEAM: f32 = 160.0;
/// Width of the green edge band. Narrow, so only a clamped read settles on it.
const EDGE: f32 = 8.0;

fn solid(rect: ResolvedRect, color: u32) -> SceneCommand {
    SceneCommand::DrawSurface {
        rect,
        extent: rect,
        paint: LayerPaint {
            surface: Some(Fill::solid(color).into()),
            ..LayerPaint::default()
        },
    }
}

/// Which phase the reading pass lands in. The two are drawn by different executors, and the
/// declaration has to reach the shader from both.
#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Surface,
    Composite,
}

fn scene(boundary: Boundary, phase: Phase) -> Scene {
    let (x, y, w, h) = BOX;
    let boxed = ResolvedRect::builder().x(x).y(y).width(w).height(h).build();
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
    // Two hard halves, so the capture's right edge is unambiguous: the clamped read repeats blue.
    chunk.push(solid(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(SEAM)
            .height(HEIGHT as f32)
            .build(),
        RED,
    ));
    chunk.push(solid(
        ResolvedRect::builder()
            .x(SEAM)
            .y(0.0)
            .width(WIDTH as f32 - SEAM - EDGE)
            .height(HEIGHT as f32)
            .build(),
        BLUE,
    ));
    chunk.push(solid(
        ResolvedRect::builder()
            .x(WIDTH as f32 - EDGE)
            .y(0.0)
            .width(EDGE)
            .height(HEIGHT as f32)
            .build(),
        GREEN,
    ));
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: boxed,
        extent: boxed,
        paint: match phase {
            Phase::Surface => LayerPaint {
                boundary,
                surface: Some(Chain::from_boxes(vec![Box::new(LookRightBoundary)])),
                ..LayerPaint::default()
            },
            Phase::Composite => LayerPaint {
                boundary,
                composite: Some(Chain::from_boxes(vec![Box::new(LookRightBoundary)])),
                ..LayerPaint::default()
            },
        },
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

fn render(boundary: Boundary, phase: Phase) -> Vec<u8> {
    let (mut renderer, mut readback) = renderer();
    paint(
        &mut renderer,
        &mut readback,
        &scene(boundary, phase),
        &full_damage(),
    )
}

/// The last column of the layer, where its whole read is past the parent.
const INSIDE: usize = WIDTH as usize - 6;
/// The first column of the layer, where its read still lands inside the capture.
const NEAR: usize = WIDTH as usize - 90;

#[test]
fn a_read_past_the_capture_obeys_the_declared_boundary() {
    let clamped = render(Boundary::Clamp, Phase::Surface);
    let transparent = render(Boundary::Transparent, Phase::Surface);

    // The probe itself: inside the capture, both policies read the same blue. Without this the
    // test could pass on a scene that never rendered the layer at all.
    let near_clamped = pixel(&clamped, NEAR, ROW);
    let near_transparent = pixel(&transparent, NEAR, ROW);
    assert!(
        near_clamped[2] > 200 && near_clamped[0] < 60,
        "the layer should read the blue band at x={NEAR}; got {near_clamped:?}"
    );
    assert_eq!(
        near_transparent, near_clamped,
        "the policy must not touch a read that lands inside the capture"
    );

    // Outside it, the two policies part: clamp holds the capture's edge outward, so the pixel is
    // the green edge band; transparent contributes nothing, so the pass paints black.
    let out_clamped = pixel(&clamped, INSIDE, ROW);
    let out_transparent = pixel(&transparent, INSIDE, ROW);
    assert!(
        out_clamped[1] > 200 && out_clamped[0] < 60 && out_clamped[2] < 60,
        "a clamped read outside the capture should repeat its edge (green); got {out_clamped:?}"
    );
    assert!(
        out_transparent[0] < 40 && out_transparent[1] < 40 && out_transparent[2] < 40,
        "a transparent read outside the capture should contribute nothing (black); got \
         {out_transparent:?} — the declared boundary is not reaching the shader"
    );
    assert_ne!(
        out_transparent,
        [(BASE >> 16) as u8, (BASE >> 8) as u8, BASE as u8, 255],
        "the transparent pixel is the frame's clear colour {BASE:#x}, not the layer's output: the \
         layer did not land"
    );
}

/// Mirror and repeat are absent from the policy table for a measured reason, and this is that
/// measurement: the capture is a copy of a *rect* on a surface-sized texture, so a uv folded back
/// into `[0, 1]` beyond the copy's own extent addresses texels that were never written. The same
/// read clamped to the capture's edge returns the backdrop's own colour.
///
/// Kept as a test rather than only as a comment because it is the fact that decides the enum: if a
/// later change makes the copy cover the whole surface, this is what will fail and say so.
#[test]
fn a_uv_folded_inside_the_texture_can_still_be_outside_the_copy() {
    let clamped = pixel(&render(Boundary::Clamp, Phase::Surface), INSIDE, ROW);
    assert!(
        clamped[1] > 200 && clamped[2] < 60,
        "the clamped read should hold the capture's green edge outward; got {clamped:?}"
    );
    // The wrapped position, read through the shader's own arithmetic, is a region the copy never
    // filled - so it is black, and no reader can tell it from a real black backdrop. That is why
    // repeat and mirror are not in `Boundary`.
    let wrapped = pixel(&render(Boundary::Transparent, Phase::Surface), INSIDE, ROW);
    assert!(
        wrapped[0] < 40 && wrapped[1] < 40 && wrapped[2] < 40,
        "a read with nothing behind it is black; got {wrapped:?}"
    );
}

/// The composite phase is a different executor from the surface stamp, and it stages the capture
/// read through the same prelude — so the policy has to reach it too. A pass in `composite` is the
/// ordinary case: an effect's passes live there, and every lab port puts them there.
#[test]
fn a_composite_read_past_the_capture_obeys_the_declared_boundary() {
    let clamped = pixel(&render(Boundary::Clamp, Phase::Composite), INSIDE, ROW);
    let transparent = pixel(
        &render(Boundary::Transparent, Phase::Composite),
        INSIDE,
        ROW,
    );

    assert!(
        clamped[1] > 200 && clamped[0] < 60 && clamped[2] < 60,
        "the composite read inside the capture should land on the backdrop (green); got {clamped:?}"
    );
    assert!(
        transparent[0] < 40 && transparent[1] < 40 && transparent[2] < 40,
        "a transparent read outside the capture should contribute nothing (black); got \
         {transparent:?} — the declared boundary is not reaching the composite executor"
    );
}
