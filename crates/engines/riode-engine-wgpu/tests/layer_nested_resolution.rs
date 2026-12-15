// Responsibility: Proves a child's absolute position survives a rect-sized parent at any resolution.

//! A resolved parent — one that declared a resolution of its own — renders into a target that
//! holds fewer (or more) texels than the device region it covers. Every absolute quantity a
//! composite pass reads (`payload.pos`, the capture uv, the content uv) is stated in *device*
//! pixels, so none of them may be derived from the framebuffer texel: that is target-local, and
//! a nested child then lands wherever the parent's texel grid puts it instead of where the layout
//! does.
//!
//! One scene, two parents: the same child, painted by the same backdrop-reading composite, under
//! a parent that keeps device resolution and under one at 0.5x. The read is 40 px right of each
//! fragment, so the colour it returns walks the backdrop's bands, and the column where it changes
//! band is the child's absolute position in disguise. Both cases must land that column on the same
//! device pixel.

mod common;

use common::{full_damage, look_right, paint, pixel, renderer, WIDTH};
use riode_core::foundation::{Chain, LayerPaint, Point, ResolvedRect};
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_primitives::Fill;

/// The parent: rect-sized, and the region a resolved target is cut from.
const PARENT: (f32, f32, f32, f32) = (40.0, 20.0, 240.0, 160.0);
/// The child inside it. Its own composite reads the backdrop, which is what makes the parent
/// complex — the case a region-sized target has to handle or refuse.
const CHILD: (f32, f32, f32, f32) = (60.0, 40.0, 180.0, 120.0);
/// A row of the child, clear of both edges.
const ROW: usize = 100;
/// The backdrop's bands. The child's read is 40 px right, so the bands' edges at 150 and 250 are
/// what a probe sees at child columns 110 and 210.
const RED: u32 = 0xFF0000;
const BLUE: u32 = 0x0000FF;
const GREEN: u32 = 0x00FF00;
const SEAM_A: f32 = 150.0;
const SEAM_B: f32 = 250.0;
/// Where the read crosses out of blue and into green, in device px.
const GREEN_FROM: usize = SEAM_B as usize - common::LOOK as usize;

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

fn scene(parent_resolution: f32) -> Scene {
    let (px, py, pw, ph) = PARENT;
    let (cx, cy, cw, ch) = CHILD;
    let parent = ResolvedRect::builder()
        .x(px)
        .y(py)
        .width(pw)
        .height(ph)
        .build();
    let child = ResolvedRect::builder()
        .x(cx)
        .y(cy)
        .width(cw)
        .height(ch)
        .build();
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WIDTH as f32)
            .height(200.0)
            .build(),
        Point::ZERO,
    );
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: parent,
        extent: parent,
        paint: LayerPaint {
            resolution: parent_resolution,
            ..LayerPaint::default()
        },
    });
    // The bands live *inside* the parent: a nested child's capture is the parent's target, so
    // this is what its read walks.
    chunk.push(solid(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(SEAM_A)
            .height(200.0)
            .build(),
        RED,
    ));
    chunk.push(solid(
        ResolvedRect::builder()
            .x(SEAM_A)
            .y(0.0)
            .width(SEAM_B - SEAM_A)
            .height(200.0)
            .build(),
        BLUE,
    ));
    chunk.push(solid(
        ResolvedRect::builder()
            .x(SEAM_B)
            .y(0.0)
            .width(WIDTH as f32 - SEAM_B)
            .height(200.0)
            .build(),
        GREEN,
    ));
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(2),
        rect: child,
        extent: child,
        paint: LayerPaint {
            composite: Some(look_right()),
            ..LayerPaint::default()
        },
    });
    chunk.push(solid(child, 0xFFFFFF));
    chunk.push(SceneCommand::EndLayer { id: LayerId(2) });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

/// The row as painted, at the given parent resolution.
fn row(parent_resolution: f32) -> Vec<u8> {
    let (mut renderer, mut readback) = renderer();

    paint(
        &mut renderer,
        &mut readback,
        &scene(parent_resolution),
        &full_damage(),
    )
}

/// The first column of the child where the read returns green rather than blue.
fn green_from(frame: &[u8]) -> usize {
    let (cx, _, cw, _) = CHILD;
    (cx as usize + 2..cx as usize + cw as usize - 2)
        .find(|x| {
            let p = pixel(frame, *x, ROW);
            p[1] > 180 && p[0] < 60 && p[2] < 60
        })
        .unwrap_or_else(|| panic!("no green column in the child's row"))
}

/// The band the child's read sees is its own absolute position: a nested child under a resolved
/// parent must land on the same device column as one under a device-resolution parent.
#[test]
fn a_resolved_parent_does_not_move_its_childs_backdrop_read() {
    let device = row(1.0);
    let half = row(0.5);
    assert_eq!(
        green_from(&device),
        GREEN_FROM,
        "the device-resolution parent must place the read at the laid-out column"
    );
    // At 0.5x one target texel covers two device pixels, so the reconstructed edge can only land
    // on that grid: one device pixel is the resolution's own quantum, not a placement error. What
    // would fail here is a *scaled* column — a read placed by the target's texel grid lands the
    // seam twice as far from the parent's origin (or half as far, going the other way).
    let half_seam = green_from(&half) as i32;
    let error = (half_seam - GREEN_FROM as i32).abs();
    assert!(
        error <= 1,
        "the 0.5x parent placed the read at column {half_seam}, not at {GREEN_FROM} (+-1)"
    );
}

/// A parent that declares nothing keeps a surface-sized target when its child reads the backdrop,
/// which is why the case above needs a declaration to be reachable at all.
#[test]
fn a_rect_sized_parent_at_device_resolution_still_carries_its_child() {
    let frame = row(0.0);
    assert_eq!(green_from(&frame), GREEN_FROM);
}

/// Compile-time shape check: the child's composite is the shared reading chain, so a fixture edit
/// that swapped in a non-reading chain would otherwise make the test above vacuous.
#[test]
fn the_fixture_carries_a_backdrop_reading_composite() {
    let paint = LayerPaint {
        composite: Some(look_right()),
        ..LayerPaint::default()
    };
    assert!(paint.reads_backdrop());
    assert!(matches!(paint.composite, Some(Chain { .. })));
}
