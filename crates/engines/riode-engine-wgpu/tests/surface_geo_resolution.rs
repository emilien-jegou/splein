// Responsibility: Gate that a corner-reading pass authored in `surface` or an overlay phase receives the node's resolved silhouette.

//! `effect.rs` has always resolved the shape before handing a pass its params; the surface and overlay
//! phases did not. They built a bare `Geo` — zero on all four corners, zero exponent — so a rim pass
//! authored in `surface` or `after_children` painted a square silhouette the clip then truncated: the
//! rim vanished exactly in the four corner arcs it exists for. Every shipped glass probe puts its chain
//! in `composite`, where the geo was resolved, which is why nothing caught it.
//!
//! The claim is causally direct rather than pictorial: a pass that writes the radii it was handed into
//! its uniform lanes paints those lanes back as a colour, so one pixel tells whether the pass saw 24 or
//! 0. Whether the resulting rim *looks* right is the developer's eye (`DESIGN.md`); that the pass is
//! handed the shape at all is this file.

mod common;

use common::{full_damage, paint, pixel, renderer};
use riode_core::foundation::{Chain, Geo, LayerPaint, Pass, Reach, ResolvedRect};
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_primitives::Shape;

/// The box, and the radius it is drawn with. Both corners and centre are read, so a probe that passed
/// only by accident of the centre still has to answer for the corner it clipped.
const BOX: (f32, f32, f32, f32) = (40.0, 40.0, 120.0, 80.0);
const RADIUS: f32 = 24.0;

/// A pass that reads the element's four corner radii and paints them.
///
/// Every lane is normalised by the declared radius, so `RADIUS` reads as 1.0 — full channel — and an
/// unresolved `Geo` reads as 0.0.
const CORNER_READING: &str = r#"// pass-uniforms: CornerReadingUniforms
struct CornerReadingUniforms {
    corners: vec4<f32>,
}

fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: CornerReadingUniforms) {
    (*payload).color = vec4<f32>(uniforms.corners.xyz / 24.0, 1.0);
}
"#;

/// The probe pass.
#[derive(Clone, Copy)]
struct CornerReading;

impl Pass for CornerReading {
    fn body(&self) -> &'static str {
        CORNER_READING
    }

    fn reach(&self, _geo: &Geo) -> Reach {
        // In its box: the claim is about what the pass is told, not about how far it paints.
        Reach::painting(riode_core::foundation::Outsets::all(0.0))
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, geo: &Geo, lanes: &mut [f32]) {
        lanes.copy_from_slice(&geo.corners);
    }
}

/// One box with `paint` drawn in `phase`'s chain.
fn scene(paint: LayerPaint) -> Scene {
    let (x, y, w, h) = BOX;
    let boxed = ResolvedRect::builder().x(x).y(y).width(w).height(h).build();
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(common::WIDTH as f32)
            .height(common::HEIGHT as f32)
            .build(),
        riode_core::foundation::Point::ZERO,
    );
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: boxed,
        extent: boxed,
        paint: LayerPaint::default(),
    });
    chunk.push(SceneCommand::DrawSurface {
        rect: boxed,
        extent: boxed,
        paint,
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

/// The chain of one pass, in the phase under test.
fn corner_reading() -> Chain {
    Chain::collect([CornerReading])
}

/// The box's centre and its top-left corner arc, in device pixels.
fn centre() -> (usize, usize) {
    let (x, y, w, h) = BOX;
    ((x + w * 0.5) as usize, (y + h * 0.5) as usize)
}

/// A pixel deep inside the top-left corner arc — inside the rounded silhouette, where the difference
/// between a square and an arc is a painted pixel against a clipped one.
fn corner_arc() -> (usize, usize) {
    let (x, y, _w, _h) = BOX;
    ((x + RADIUS * 0.35) as usize, (y + RADIUS * 0.35) as usize)
}

#[test]
fn a_surface_phase_pass_reads_the_nodes_resolved_corners() {
    let layer = LayerPaint {
        shape: Some(Shape::rounded(RADIUS)),
        surface: Some(corner_reading()),
        ..LayerPaint::default()
    };
    let (mut renderer, mut readback) = renderer();
    let frame = paint(&mut renderer, &mut readback, &scene(layer), &full_damage());

    // Red is the top-left radius, green the top-right, blue the bottom-right: all three are 24, so all
    // three channels are full. An unresolved `Geo` leaves them at zero and the box paints black.
    let (cx, cy) = centre();
    let centre_pixel = pixel(&frame, cx, cy);
    assert!(
        centre_pixel[0] > 200 && centre_pixel[1] > 200 && centre_pixel[2] > 200,
        "the pass was handed the corner radii, not zeros: got {centre_pixel:?}"
    );
}

#[test]
fn a_corner_arc_paints_inside_the_rounded_silhouette() {
    // The same paint, read where a square silhouette and a rounded one disagree: the arc's own pixel.
    let layer = LayerPaint {
        shape: Some(Shape::rounded(RADIUS)),
        surface: Some(corner_reading()),
        ..LayerPaint::default()
    };
    let (mut renderer, mut readback) = renderer();
    let frame = paint(&mut renderer, &mut readback, &scene(layer), &full_damage());

    let (ax, ay) = corner_arc();
    let arc = pixel(&frame, ax, ay);
    assert!(
        arc[0] > 200,
        "the corner arc is painted by a pass that knows the radius: got {arc:?}"
    );
}

#[test]
fn an_overlay_phase_pass_reads_the_same_corners() {
    // `after_children` is the other phase that staged a bare `Geo`. Its own command drives it —
    // `DrawAfterChildren` is what the sink turns into an overlay stamp, so a probe can reach the phase
    // without inventing a box with children.
    let (x, y, w, h) = BOX;
    let boxed = ResolvedRect::builder().x(x).y(y).width(w).height(h).build();
    let layer = LayerPaint {
        shape: Some(Shape::rounded(RADIUS)),
        surface: Some(corner_reading()),
        ..LayerPaint::default()
    };
    let overlay = LayerPaint {
        shape: Some(Shape::rounded(RADIUS)),
        after_children: Some(corner_reading()),
        ..LayerPaint::default()
    };
    let mut scene = scene(layer);
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(common::WIDTH as f32)
            .height(common::HEIGHT as f32)
            .build(),
        riode_core::foundation::Point::ZERO,
    );
    chunk.push(SceneCommand::DrawAfterChildren {
        rect: boxed,
        extent: boxed,
        paint: overlay,
    });
    scene.push_chunk(chunk);

    let (mut renderer, mut readback) = renderer();
    let frame = paint(&mut renderer, &mut readback, &scene, &full_damage());

    let (cx, cy) = centre();
    let centre_pixel = pixel(&frame, cx, cy);
    assert!(
        centre_pixel[0] > 200 && centre_pixel[1] > 200 && centre_pixel[2] > 200,
        "the overlay pass was handed the corner radii too: got {centre_pixel:?}"
    );
}
