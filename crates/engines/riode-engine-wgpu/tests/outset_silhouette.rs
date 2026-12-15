// Responsibility: Proves a pass's silhouette resolves against the node box, not the grown quad.

//! A paint has two boxes: the node's own (`rect`) and the box grown by every outward-painting
//! pass (`extent`). The shader prelude builds `payload.dist` from the *quad* lanes
//! (`geo.width`/`geo.height`), which are the grown box, while `element_box()` — the helper that
//! exists to state the box — has no call site. If the silhouette is the quad, every pass paints
//! the whole outward band and the band's owner is never seen.
//!
//! The probe stands one hand-built quad under a white surface. The surface must fill the box and
//! stop there — the band around it belongs to whatever paints outward, and a silhouette read from
//! the quad lanes paints it white, which is what this refuses. A ring in the same paint proves the
//! band is still reachable by a pass that declares it.

mod common;

use common::{full_damage, paint, pixel, renderer, BASE};
use riode_core::foundation::{LayerPaint, Outsets, Point, ResolvedRect};
use riode_core::scene::command::SceneCommand;
use riode_core::scene::scene::Scene;
use riode_primitives::{Fill, OutsetStroke};

/// The node's own box, and the band the paint declares around it.
const BOX: (f32, f32, f32, f32) = (100.0, 60.0, 100.0, 80.0);
const BAND: f32 = 20.0;

fn scene() -> Scene {
    let rect = ResolvedRect::builder()
        .x(BOX.0)
        .y(BOX.1)
        .width(BOX.2)
        .height(BOX.3)
        .build();
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(common::WIDTH as f32)
            .height(common::HEIGHT as f32)
            .build(),
        Point::ZERO,
    );
    chunk.push(SceneCommand::DrawSurface {
        rect,
        extent: rect.outset(Outsets::all(BAND)),
        paint: LayerPaint {
            surface: Some(Fill::solid(0xFFFFFF).into()),
            ..LayerPaint::default()
        },
    });
    // The compiler emits `after_children` as its own command carrying both rects; a `DrawSurface`
    // paint never draws that phase. A ring in the band proves a fix did not simply drop the band.
    chunk.push(SceneCommand::DrawAfterChildren {
        rect,
        extent: rect.outset(Outsets::all(BAND)),
        paint: LayerPaint {
            after_children: Some(OutsetStroke::new(4.0, 0x00FF00, 8.0).into()),
            ..LayerPaint::default()
        },
    });
    scene.push_chunk(chunk);
    scene
}

fn render() -> Vec<u8> {
    let (mut renderer, mut readback) = renderer();
    paint(&mut renderer, &mut readback, &scene(), &full_damage())
}

fn background() -> [u8; 4] {
    [BASE as u8, (BASE >> 8) as u8, (BASE >> 16) as u8, 255]
}

#[test]
fn the_surface_stops_at_the_node_box_and_the_band_belongs_to_the_underlay() {
    let pixels = render();

    let centre = pixel(&pixels, 150, 100);
    assert!(
        centre[0] > 240 && centre[1] > 240 && centre[2] > 240,
        "the box centre is {centre:?}, not the surface's white"
    );

    // Inside the quad, outside the box, and outside the ring: nothing of this paint reaches here.
    // A silhouette read from the quad lanes paints these white.
    for (x, y, what) in [
        (85usize, 100usize, "the left band"),
        (215, 100, "the right band"),
        (150, 45, "the top band"),
        (150, 155, "the bottom band"),
    ] {
        let got = pixel(&pixels, x, y);
        assert_eq!(
            got,
            background(),
            "{what} at ({x}, {y}) is {got:?}, not the background: the surface's silhouette              resolved against the grown quad instead of the node box"
        );
    }

    // The ring is drawn 8 logical px outside the box with a 4 px width, so its band is [6, 10] out.
    // Eight px left of the box is its centre.
    let ring = pixel(&pixels, 92, 100);
    assert!(
        ring[1] > 200 && ring[0] < 60 && ring[2] < 60,
        "the ring at (92, 100) is {ring:?}, not green: an outward pass must still paint the band"
    );

    let outside = pixel(&pixels, 70, 100);
    assert_eq!(
        outside,
        background(),
        "a pixel outside the declared quad is {outside:?}, not the background"
    );
}

/// The same ring in the `surface` chain: distinguishes a geometry defect from an overlay-path one.
#[test]
fn a_ring_in_the_surface_chain_paints_the_band() {
    let rect = ResolvedRect::builder()
        .x(BOX.0)
        .y(BOX.1)
        .width(BOX.2)
        .height(BOX.3)
        .build();
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(common::WIDTH as f32)
            .height(common::HEIGHT as f32)
            .build(),
        Point::ZERO,
    );
    chunk.push(SceneCommand::DrawSurface {
        rect,
        extent: rect.outset(Outsets::all(BAND)),
        paint: LayerPaint {
            surface: Some(OutsetStroke::new(4.0, 0x00FF00, 8.0).into()),
            ..LayerPaint::default()
        },
    });
    scene.push_chunk(chunk);
    let (mut renderer, mut readback) = renderer();
    let pixels = paint(&mut renderer, &mut readback, &scene, &full_damage());
    let ring = pixel(&pixels, 92, 100);
    assert!(
        ring[1] > 200 && ring[0] < 60,
        "the ring at (92, 100) is {ring:?}, not green"
    );
}
