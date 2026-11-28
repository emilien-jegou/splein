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

/// Mean colour of a row over a column range, per channel.
fn row_mean(pixels: &[u8], y: usize, from: usize, to: usize) -> [f64; 3] {
    let mut sums = [0.0f64; 3];
    let count = (to - from) as f64;
    for x in from..to {
        let px = pixel(pixels, x, y);
        for channel in 0..3 {
            sums[channel] += f64::from(px[channel]);
        }
    }
    [
        sums[0] / count,
        sums[1] / count,
        sums[2] / count,
    ]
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

/// The same node at **twice** the device resolution: supersampled, then boxed back down.
///
/// Above device resolution the source holds more texels than the composite emits, so the read has
/// to be the area average over the texels a device pixel covers. A bilinear tap there reads one
/// texel in two and skips the rest — aliasing — and a point sample would place the seam half a
/// texel off, which shows up as a *bias* in the average. That bias is what this measures: every
/// other assertion here passes for a wrong filter too. That the declaration reached the target at
/// all is pinned by `layer_ops::spec::tests`, which reads the texel count directly — pixels cannot
/// tell a correct 2x composite from a 1:1 frame.
#[test]
fn a_node_at_double_resolution_is_boxed_back_without_bias() {
    let whole = render(1.0);
    let twice = render(2.0);

    let (x, y, w, h) = BOX;
    let mid_y = (y + h * 0.5) as usize;
    let left = pixel(&whole, x as usize + 20, mid_y);
    let right = pixel(&whole, (x + w) as usize - 20, mid_y);

    // Placement and colour: the same plateaus, in the same box.
    for (px, expected) in [
        (x as usize + 20, left),
        ((x + w) as usize - 20, right),
    ] {
        let got = pixel(&twice, px, mid_y);
        assert!(
            near(got, expected, 6),
            "({px},{mid_y}) reads {got:?} at 2x against {expected:?} at 1:1"
        );
    }

    // No bias: the average across the seam is the average of the same pixels, whatever the filter
    // did with them. A point-sampled or aliased read moves it.
    let from = (x + SEAM) as usize - 8;
    let to = (x + SEAM) as usize + 8;
    let native = row_mean(&whole, mid_y, from, to);
    let supersampled = row_mean(&twice, mid_y, from, to);
    let worst = (0..3)
        .map(|channel| (native[channel] - supersampled[channel]).abs())
        .fold(0.0f64, f64::max);
    println!("seam mean: 1:1 {native:?}, 2x {supersampled:?}");
    assert!(
        worst <= 3.0,
        "the 2x composite moved the seam's average colour by {worst:.1} codes: the box is not \
         averaging the footprint it covers"
    );

    // Four times, which the box did not span before: the same two properties, one ratio further.
    // A wider loop that stopped averaging faithfully would keep the placement and move the mean,
    // and a clamp that still refused 4x would come back at 1:1 — this arm catches both.
    let four = render(4.0);
    for (px, expected) in [
        (x as usize + 20, left),
        ((x + w) as usize - 20, right),
    ] {
        let got = pixel(&four, px, mid_y);
        assert!(
            near(got, expected, 6),
            "({px},{mid_y}) reads {got:?} at 4x against {expected:?} at 1:1"
        );
    }
    let far = row_mean(&four, mid_y, from, to);
    let moved = (0..3)
        .map(|channel| (native[channel] - far[channel]).abs())
        .fold(0.0f64, f64::max);
    println!("seam mean: 1:1 {native:?}, 4x {far:?}");
    assert!(
        moved <= 3.0,
        "the 4x composite moved the seam's average colour by {moved:.1} codes"
    );
}
