// Responsibility: Proves a node's declared resolution reaches its target and is reconstructed.

//! II.7.4 is an assignment, not a switch: a node says how many texels per device pixel its own
//! layer is materialised at, the engine sizes that layer's target accordingly, and the *composite*
//! owes the reconstruction. Three things have to hold for the declaration to mean anything, and
//! each of them is one assertion here:
//!
//! 1. the target really is smaller — a declaration the engine ignores is worse than none;
//! 2. the content lands in the same device box — the resolution changes the sample grid, not the
//!    geometry;
//! 3. the composite reconstructs it — a hard edge inside the layer arrives as a filtered ramp one
//!    texel wide per texel the source lost, not as a staircase or a shift.

mod common;

use common::{full_damage, paint, pixel, renderer, BASE};
use riode::foundation::{LayerPaint, Point, ResolvedRect};
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
use riode_primitives::Fill;

/// The layer's box, and the seam its content splits on.
const BOX: (f32, f32, f32, f32) = (40.0, 40.0, 120.0, 80.0);
const SEAM: f32 = 63.0;
const RED: u32 = 0xFF0000;
const BLUE: u32 = 0x0000FF;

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

/// One isolated layer whose content is two hard-edged halves, at `resolution`.
///
/// The halves meet at an odd offset from the box's left edge, so at half resolution the seam falls
/// *between* two texels of the layer's target. That is what makes the reconstruction visible: a 1:1
/// layer's seam is one device pixel of antialiasing, and a half-resolution layer's is the bilinear
/// ramp across the two texels the seam straddles.
fn scene(resolution: f32) -> Scene {
    let (x, y, w, h) = BOX;
    let boxed = ResolvedRect::new(x, y, w, h);
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::new(0.0, 0.0, common::WIDTH as f32, common::HEIGHT as f32),
        Point::ZERO,
    );
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: boxed,
        extent: boxed,
        paint: LayerPaint {
            resolution,
            ..LayerPaint::default()
        },
    });
    chunk.push(solid(
        ResolvedRect::new(x, y, SEAM, h),
        RED,
    ));
    chunk.push(solid(
        ResolvedRect::new(x + SEAM, y, w - SEAM, h),
        BLUE,
    ));
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

fn render(resolution: f32) -> Vec<u8> {
    let (mut renderer, mut readback) = renderer();
    paint(&mut renderer, &mut readback, &scene(resolution), &full_damage())
}

/// Whether `pixel` is within `tolerance` of `reference`, per channel.
fn near(pixel: [u8; 4], reference: [u8; 4], tolerance: i32) -> bool {
    (0..3).all(|i| (i32::from(pixel[i]) - i32::from(reference[i])).abs() <= tolerance)
}

/// Count of pixels along the seam row that match neither plateau: the width of the blend.
fn seam_width(pixels: &[u8], left: [u8; 4], right: [u8; 4]) -> usize {
    let y = (BOX.1 + BOX.3 * 0.5) as usize;
    let from = (BOX.0 + SEAM) as usize - 8;
    let to = (BOX.0 + SEAM) as usize + 8;
    (from..to)
        .filter(|&x| {
            let px = pixel(pixels, x, y);
            !near(px, left, 24) && !near(px, right, 24)
        })
        .count()
}

/// The same node at 1:1 and at half resolution, compared where the geometry has to agree.
#[test]
fn a_node_at_half_resolution_keeps_its_box_and_is_reconstructed() {
    let whole = render(1.0);
    let half = render(0.5);

    let (x, y, w, h) = BOX;
    let mid_y = (y + h * 0.5) as usize;
    // Plateaus, read from the pixel itself so the comparison is not a colour-space guess.
    let left = pixel(&whole, x as usize + 20, mid_y);
    let right = pixel(&whole, (x + w) as usize - 20, mid_y);
    assert!(
        left != right,
        "the layer's two halves did not render: {left:?} and {right:?} are the same"
    );

    // Placement: the content reaches the same device box, with the same colour, at both
    // resolutions. A declaration that moved or recoloured the node would fail here.
    for (px, py) in [
        (x as usize + 20, mid_y),
        ((x + w) as usize - 20, mid_y),
        (x as usize + 20, y as usize + 10),
    ] {
        let a = pixel(&whole, px, py);
        let b = pixel(&half, px, py);
        assert!(
            near(a, b, 6),
            "({px},{py}) moved between resolutions: {a:?} at 1:1, {b:?} at half"
        );
    }
    // And nothing leaked outside it.
    assert_eq!(pixel(&half, 10, 10), pixel(&whole, 10, 10), "outside the box");
    assert_eq!(pixel(&whole, 10, 10)[..3], [BASE as u8, (BASE >> 8) as u8, (BASE >> 16) as u8]);

    // Reconstruction: the target is materially smaller, so the seam is a wider ramp.
    let sharp = seam_width(&whole, left, right);
    let filtered = seam_width(&half, left, right);
    println!("seam blend: {sharp} px at 1:1, {filtered} px at half resolution");
    assert!(
        filtered > sharp,
        "the seam is {filtered} px wide at half resolution against {sharp} at 1:1: the layer was \
         not materialised at the resolution it declared"
    );
}
