// Responsibility: A batched surface paints each box in its own colour, on the frame it is built and
// on every frame a chunk replay rebuilds it.
//
// The instance lane stages one element per member: geometry is resolved from each member's own box,
// and the payload block — a pass's params — is written from the op's single paint. That is only
// sound while every member's paint writes the same numbers, so the lane key hashes the payload
// (`plan/key.rs::hash_payload`) and two `fill=`s of different colours stay two draws.
//
// Two ways to look like success and be wrong, and both are asserted against here:
//
// - **one colour for the batch** — a lane key that names the program and not the payload folds
//   differently-coloured boxes into one draw, and every box but the first comes out in the first
//   box's colour;
// - **a first frame that disagrees with the rest** — the chunk cache bakes the op stream right after
//   emission, and a fold still holding its placements at that moment is baked without them, so the
//   live frame is right and every replay drops the folded boxes.

mod common;

use common::{full_damage, paint, pixel, renderer, BASE};
use riode_core::foundation::{Color, LayerPaint, Point, ResolvedRect};
use riode_core::scene::command::SceneCommand;
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::set_encode_census_enabled;
use riode_primitives::Fill;

/// Four boxes of one program — `Fill::solid`, built separately per box — and four colours.
///
/// Disjoint, so the lane may carry them in one draw: that is what this probe needs, because a box
/// drawn on its own could never paint in another box's colour.
const BOXES: [(f32, u32); 4] = [
    (16.0, 0xFF0000),
    (96.0, 0x00FF00),
    (176.0, 0x0000FF),
    (256.0, 0xFFFF00),
];
const BOX_Y: f32 = 40.0;
const BOX_SIZE: f32 = 64.0;

fn scene_of(colours: [u32; 4]) -> Scene {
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
    for ((x, _), color) in BOXES.into_iter().zip(colours) {
        let rect = ResolvedRect::builder()
            .x(x)
            .y(BOX_Y)
            .width(BOX_SIZE)
            .height(BOX_SIZE)
            .build();
        chunk.push(SceneCommand::DrawSurface {
            rect,
            extent: rect,
            paint: LayerPaint {
                surface: Some(Fill::solid(Color::hex(color)).into()),
                ..LayerPaint::default()
            },
        });
    }
    scene.push_chunk(chunk);
    scene
}

/// The channel triple a box's centre must carry, from the colour it was authored with.
fn wanted(color: u32) -> [u8; 3] {
    [
        ((color >> 16) & 0xFF) as u8,
        ((color >> 8) & 0xFF) as u8,
        (color & 0xFF) as u8,
    ]
}

/// Every box's centre, checked against the colour it was authored with, on the frame `frame` names.
fn assert_each_box_keeps_its_colour(pixels: &[u8], colours: [u32; 4], frame: &str) {
    for ((x, _), color) in BOXES.into_iter().zip(colours) {
        let (cx, cy) = (x + BOX_SIZE / 2.0, BOX_Y + BOX_SIZE / 2.0);
        let got = pixel(pixels, cx as usize, cy as usize);
        let want = wanted(color);
        // One sRGB round trip: authored sRGB -> linear uniform -> sRGB target. The tolerance is the
        // quantisation of that trip, not slack for a wrong colour.
        let off = (0..3)
            .map(|i| (got[i] as i32 - want[i] as i32).abs())
            .max()
            .unwrap_or(0);
        assert!(
            off <= 4,
            "{frame}: the box at x={x} authored {want:?} painted {:?} at its centre — a batch that \
             stamps one paint for several boxes paints every box but the first in the wrong colour",
            &got[..3]
        );
    }
}

/// Renders `colours` once and hands back the frame's draws and pixels.
fn render_once(
    renderer: &mut riode_engine_wgpu::WgpuRenderer,
    readback: &mut riode_engine_wgpu::ReadbackBuffer,
    colours: [u32; 4],
) -> (u64, Vec<u8>) {
    let scene = scene_of(colours);
    let counted = renderer
        .render_scene_offscreen_counted(&scene, Color::hex(BASE), &full_damage())
        .expect("render");
    let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");
    (counted.draw_calls.unwrap_or_default(), pixels)
}

#[test]
fn four_boxes_of_one_colour_are_one_draw_and_land_at_their_own_boxes() {
    let (mut renderer, mut readback) = renderer();
    set_encode_census_enabled(true);
    let colours = [0xFF0000; 4];
    let (draws, pixels) = render_once(&mut renderer, &mut readback, colours);
    assert!(
        draws <= 2,
        "four boxes of one paint and one payload cost {draws} draws: the lane did not carry them"
    );
    // One paint, four placements: this is the half of the lane that has always been right, and it is
    // what says the elements carry their own box rather than the first one's.
    assert_each_box_keeps_its_colour(&pixels, colours, "the batched frame");

    // The same scene again, from the chunk cache. The bake copies the op stream right after
    // emission, so a fold still holding its placements at that moment is baked without them: the
    // first frame draws four boxes and every replay draws one.
    let scene = scene_of(colours);
    let replayed = paint(&mut renderer, &mut readback, &scene, &full_damage());
    assert_each_box_keeps_its_colour(&replayed, colours, "the replayed frame");
}
#[test]
fn a_box_of_another_colour_is_its_own_draw_and_is_not_painted_in_the_first_boxs_colour() {
    let (mut renderer, mut readback) = renderer();
    set_encode_census_enabled(true);
    let colours = BOXES.map(|(_, colour)| colour);
    let scene = scene_of(colours);
    let counted = renderer
        .render_scene_offscreen_counted(&scene, Color::hex(BASE), &full_damage())
        .expect("render");
    let built = readback.readback_rgba8(renderer.gpu()).expect("readback");
    // The payload is part of the lane key: four colours are four payloads, so four draws. A key that
    // named the program alone would answer one, and paint every box but the first in the first
    // box's colour — which is the bug this file exists for.
    let draws = counted.draw_calls.unwrap_or_default();
    assert!(
        draws >= 4,
        "four boxes of four colours cost {draws} draws: the lane folded payloads that differ"
    );
    assert_each_box_keeps_its_colour(&built, colours, "the frame it was built on");

    // And again, from the chunk cache: the bake must carry the same op stream the emitter produced.
    let again = paint(&mut renderer, &mut readback, &scene, &full_damage());
    assert_each_box_keeps_its_colour(&again, colours, "the replayed frame");
}
