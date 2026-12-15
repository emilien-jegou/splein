// Responsibility: A colour glyph on the target — an emoji reaches the frame as coloured pixels, not as a
// blank and not as a grey silhouette.
//
// The claim this pins is the user-visible one, and it cannot be made from counters: `colour_glyphs` says
// a picture was rasterized, `atlas_inserts` says a slot was filled, and neither says a pixel changed.
// So this probe paints a frame and reads it back.
//
// Two things would look like success in a counter and like a bug on screen, and both are asserted
// against here:
//
// - **nothing painted at all** — the glyph reached the atlas but the page was never bound, or the wrong
//   shader sampled it;
// - **a grey silhouette** — the coverage shader reading `.r` of an RGBA page paints one channel of the
//   picture, which is a shape rather than a colour. An emoji has to come out chromatic.

use riode_core::foundation::{Color, Point, ResolvedRect, Transform};
use riode_core::render::DamageRegion;
use riode_core::scene::glyph::{FontData, FontRef, GlyphLine, GlyphPoint, GlyphRun};
use riode_core::scene::scene::Scene;
use riode_core::scene::SceneCommand;
use std::sync::Arc;

mod common;

use common::{paint, renderer_at};

const WIDTH: u32 = 160;
const HEIGHT: u32 = 160;
const SIZE: f32 = 72.0;
const COLOUR_FONT: &[u8] = include_bytes!("../../../primitives/assets/noto-color-emoji.ttf");

/// A run of one emoji, centred under the pen.
fn run() -> GlyphRun {
    let face = swash::FontRef::from_index(COLOUR_FONT, 0).expect("Noto Color Emoji parses");
    let id = face.charmap().map('\u{1F600}');
    assert_ne!(id, 0, "the vendored face maps the glyph this probe draws");
    GlyphRun {
        fonts: vec![FontRef::from(Arc::new(FontData::new(
            "Noto Color Emoji",
            Arc::new(COLOUR_FONT.to_vec()),
            0,
        )))],
        lines: vec![GlyphLine {
            font_size: SIZE,
            align_offset: 0.0,
            glyphs: vec![GlyphPoint {
                id: u32::from(id),
                x: 0.0,
                y: 0.0,
                font: 0,
                size: SIZE,
            }],
        }],
    }
}

fn scene_of(run: &GlyphRun) -> Scene {
    let mut scene = Scene::new();
    let bounds = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(WIDTH as f32)
        .height(HEIGHT as f32)
        .build();
    let mut chunk = scene.new_chunk(bounds, Point::ZERO);
    chunk.push(SceneCommand::DrawGlyphs {
        origin: Point::new(20.0, 100.0),
        run: Arc::new(run.clone()),
        color: Color::hex(0xFFFFFF),
        shadow: None,
    });
    chunk.placement = Transform::IDENTITY;
    scene.push_chunk(chunk);
    scene
}

fn full() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WIDTH as f32)
            .height(HEIGHT as f32)
            .build(),
    );
    damage
}

#[test]
fn an_emoji_paints_coloured_pixels_where_the_coverage_path_painted_nothing() {
    let (mut renderer, mut readback) = renderer_at(WIDTH, HEIGHT);
    let pixels = paint(&mut renderer, &mut readback, &scene_of(&run()), &full());

    let base = Color::hex(0x202020);
    let base = [
        (base.r * 255.0).round() as i32,
        (base.g * 255.0).round() as i32,
        (base.b * 255.0).round() as i32,
    ];

    let mut painted = 0usize;
    let mut chromatic = 0usize;
    let mut worst = 0i32;
    for chunk in pixels.chunks_exact(4) {
        let (r, g, b) = (chunk[0], chunk[1], chunk[2]);
        let delta = (r as i32 - base[0])
            .abs()
            .max((g as i32 - base[1]).abs())
            .max((b as i32 - base[2]).abs());
        if delta > 8 {
            painted += 1;
            worst = worst.max(delta);
            // A coverage glyph is one hue scaled by coverage: its channels stay in the run's colour's
            // ratio, which for a white run means equal. A picture that came through as grey means the
            // coverage shader sampled the RGBA page.
            let spread = (r as i32 - g as i32)
                .abs()
                .max((g as i32 - b as i32).abs())
                .max((r as i32 - b as i32).abs());
            if spread > 24 {
                chromatic += 1;
            }
        }
    }

    assert!(
        painted > 200,
        "the emoji painted {painted} px (worst delta {worst}): a colour glyph that draws nothing is \
         the bug this whole path exists to fix"
    );
    assert!(
        chromatic > 100,
        "only {chromatic} of {painted} painted pixels are chromatic: a grey silhouette is what \
         sampling `.r` of a colour page looks like, so the wrong fragment entry ran"
    );
}
