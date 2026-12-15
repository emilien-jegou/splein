// Responsibility: Proves a resolved layer still reads the capture that lies under it.

//! A capture is a copy of the parent target, so it sits on the parent's grid -- one texel per
//! device pixel at the surface, and the parent's resolution under a resolved parent. Two things
//! follow, and this file is about the one a rendered frame can see: a pass's read of the capture
//! is addressed in *device* space (`capture_uv(abs_pos)`), so a layer that declared half the
//! texels must still sample the pixels that are physically under it.
//!
//! The failure it catches: dividing an absolute position by the texture's texel count instead of
//! by the rect it covers. That is invisible at one texel per pixel, and at half resolution it
//! reads twice as far along every axis -- the read lands 40 px to the right, from a box that
//! starts 40 px further left. The layer's output is therefore compared against the backdrop it
//! reads, at 1:1 and at 0.5, and the seam has to stay where it is.

mod common;

use common::{full_damage, paint, pixel, renderer, BASE, HEIGHT, WIDTH};
use riode_core::foundation::{Chain, LayerPaint, Point, ResolvedRect};
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_primitives::Fill;

/// The layer's box, and where the backdrop under it changes colour.
const BOX: (f32, f32, f32, f32) = (80.0, 50.0, 160.0, 100.0);
const SEAM: f32 = 160.0;
const RED: u32 = 0xFF0000;
const BLUE: u32 = 0x0000FF;
/// How far right of each fragment the reading pass samples: [`common::LOOK`].
const LOOK: f32 = common::LOOK;
/// The row the seam is scanned on, inside the box.
const ROW: usize = 100;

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

/// One layer that paints what is behind it, read 40 px to its right, at `resolution`.
///
/// The reading pass runs in the *surface* phase, which is the one a resolved layer is allowed to
/// keep: a composite chain samples its own content in that chain's space and is still refused.
fn scene(resolution: f32) -> Scene {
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
    // The backdrop the layer reads: two hard halves that meet at the middle of its box.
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
            .width(WIDTH as f32 - SEAM)
            .height(HEIGHT as f32)
            .build(),
        BLUE,
    ));
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: boxed,
        extent: boxed,
        paint: LayerPaint {
            resolution,
            surface: Some(Chain::from_boxes(vec![Box::new(common::LookRight)])),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

fn render(resolution: f32) -> Vec<u8> {
    let (mut renderer, mut readback) = renderer();
    paint(
        &mut renderer,
        &mut readback,
        &scene(resolution),
        &full_damage(),
    )
}

/// Where the layer's own output changes from the red half to the blue half.
///
/// The read is 40 px to the right, so the seam lands 40 px left of the backdrop's.
fn seam_column(pixels: &[u8]) -> Option<usize> {
    let (x, ..) = BOX;
    (x as usize..(x as usize + 160)).find(|x| {
        let p = pixel(pixels, *x, ROW);
        p[2] > 200 && p[0] < 60
    })
}

#[test]
fn a_resolved_layer_reads_the_capture_that_lies_under_it() {
    let native = render(1.0);
    let coarse = render(0.5);
    let expected = seam_column(&native).expect("the 1:1 layer never reached the blue half");
    assert!(
        (expected as f32 - (SEAM - LOOK)).abs() <= 2.0,
        "the 1:1 layer's seam landed at {expected}, not {}: the probe itself is wrong",
        SEAM - LOOK
    );
    let got = seam_column(&coarse).expect("the half-resolution layer never reached the blue half");
    assert!(
        (got as i64 - expected as i64).abs() <= 2,
        "the half-resolution layer's seam landed at {got} instead of {expected}: a capture under \
         a resolved layer is being addressed in texels rather than in the device px it covers"
    );
    // And the read is not only in the right place, it is the right colour on both sides.
    let left = pixel(&coarse, 90, ROW);
    let right = pixel(&coarse, 150, ROW);
    assert!(
        left[0] > 200 && left[2] < 60,
        "the half-resolution layer should read the red half at x=90; got {left:?}"
    );
    assert!(
        right[2] > 200 && right[0] < 60,
        "the half-resolution layer should read the blue half at x=150; got {right:?}"
    );
    // Outside the box the frame is the backdrop and nothing else.
    let outside = pixel(&coarse, 20, ROW);
    assert!(
        outside[0] > 200 && outside[2] < 60,
        "the layer's output escaped its box; got {outside:?} at (20,{ROW})"
    );
    assert_ne!(
        pixel(&coarse, 20, ROW),
        [0, 0, 0, 255],
        "background should be the scene's clear colour {BASE:#x}, not black"
    );
}
