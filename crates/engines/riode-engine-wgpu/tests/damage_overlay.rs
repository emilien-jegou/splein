// Responsibility: Proves the damage overlay tints exactly the region a frame was told to repaint.

//! The overlay exists because the damage system's claim — "only this changed" — is the one thing a
//! frame cannot show about itself. The overlay is only worth having if it is
//! honest, so the probe checks both halves of that: every pixel inside a damage rect is tinted,
//! and no pixel outside one is. A tint that leaked past the rect would make an over-claiming
//! plan look fine; a tint that stopped short would make an under-claiming one look fine.
//!
//! The switch is a renderer setting, and its boot value comes from `RenderOptions::show_damage`, so
//! one process renders both arms of the same frame and diffs them, and `RIODE_SHOW_DAMAGE=1` still
//! turns it on for a demo with no code.

mod common;

use common::{full_damage, paint, pixel, renderer, renderer_with, HEIGHT, WIDTH};
use riode_core::foundation::{LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::SceneCommand;
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::RenderOptions;
use riode_primitives::Fill;

/// The marker the small damage rect covers, well inside the frame.
const MARKER: (f32, f32, f32, f32) = (100.0, 60.0, 40.0, 30.0);
/// The damage the narrow arm asks for: the marker plus a margin, deliberately not the frame.
const NARROW: (f32, f32, f32, f32) = (80.0, 40.0, 80.0, 60.0);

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

/// A white page and a saturated marker: any tint over it is unmistakable, and no colour in the
/// frame is close to the overlay's magenta.
fn scene() -> Scene {
    let mut scene = Scene::new();
    let viewport = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(WIDTH as f32)
        .height(HEIGHT as f32)
        .build();
    let mut chunk = scene.new_chunk(viewport, Point::ZERO);
    chunk.push(solid(viewport, 0xF0F0F0));
    chunk.push(solid(
        ResolvedRect::builder()
            .x(MARKER.0)
            .y(MARKER.1)
            .width(MARKER.2)
            .height(MARKER.3)
            .build(),
        0x1060F0,
    ));
    scene.push_chunk(chunk);
    scene
}

fn damage(rect: Option<(f32, f32, f32, f32)>) -> DamageRegion {
    match rect {
        None => full_damage(),
        Some((x, y, w, h)) => {
            let mut damage = DamageRegion::new();
            damage.push(ResolvedRect::builder().x(x).y(y).width(w).height(h).build());
            damage
        }
    }
}

/// Every pixel of `rect` differs from `before`, and no pixel outside it does.
fn assert_tinted_exactly(before: &[u8], after: &[u8], rect: (f32, f32, f32, f32), what: &str) {
    let mut inside = 0usize;
    let mut inside_untinted = 0usize;
    let mut outside = 0usize;
    for y in 0..HEIGHT as usize {
        for x in 0..WIDTH as usize {
            let centre = Point::new(x as f32 + 0.5, y as f32 + 0.5);
            let covered = ResolvedRect::builder()
                .x(rect.0)
                .y(rect.1)
                .width(rect.2)
                .height(rect.3)
                .build()
                .contains(centre);
            let changed = pixel(before, x, y) != pixel(after, x, y);
            match (covered, changed) {
                (true, true) => inside += 1,
                (true, false) => inside_untinted += 1,
                (false, true) => outside += 1,
                (false, false) => {}
            }
        }
    }
    assert_eq!(
        outside, 0,
        "{what}: {outside} pixels changed outside the damage rect — the overlay claims a region \
         the frame was never told to repaint"
    );
    assert_eq!(
        inside_untinted, 0,
        "{what}: {inside_untinted} pixels inside the damage rect were left untinted, so the tint \
         stops short of the region the frame repainted"
    );
    assert!(inside > 0, "{what}: nothing was tinted at all");
}

/// Reports the first differing pixel instead of dumping both frames.
fn assert_first_difference(before: &[u8], after: &[u8], what: &str) {
    for y in 0..HEIGHT as usize {
        for x in 0..WIDTH as usize {
            if pixel(before, x, y) != pixel(after, x, y) {
                panic!(
                    "{what}: ({x}, {y}) reads {:?} then {:?}",
                    pixel(before, x, y),
                    pixel(after, x, y)
                );
            }
        }
    }
}

#[test]
fn the_overlay_tints_exactly_the_rects_the_frame_was_given() {
    let (mut renderer, mut readback) = renderer();
    assert!(
        !renderer.damage_overlay(),
        "the overlay starts off: this renderer was built with the default options"
    );
    let scene = scene();

    // Two identical frames first: without that, every difference below could be the renderer and
    // not the tint.
    let full = paint(&mut renderer, &mut readback, &scene, &full_damage());
    let again = paint(&mut renderer, &mut readback, &scene, &full_damage());
    assert_first_difference(
        &full,
        &again,
        "two full-damage frames disagree, so nothing here could be attributed to the overlay",
    );

    renderer.set_damage_overlay(true);
    let tinted_full = paint(&mut renderer, &mut readback, &scene, &full_damage());
    assert_tinted_exactly(
        &full,
        &tinted_full,
        (0.0, 0.0, WIDTH as f32, HEIGHT as f32),
        "full damage",
    );

    // The narrow arm, both ways: first without the overlay, which is the baseline, then with it.
    renderer.set_damage_overlay(false);
    let control = paint(&mut renderer, &mut readback, &scene, &damage(Some(NARROW)));
    renderer.set_damage_overlay(true);
    let tinted = paint(&mut renderer, &mut readback, &scene, &damage(Some(NARROW)));
    assert_tinted_exactly(&control, &tinted, NARROW, "narrow damage");

    // Mid-frame grey is inside the damage rect and outside the marker: the tint must be visible
    // where the frame painted nothing but the page.
    let page = pixel(&tinted, 82, 42);
    assert!(
        i32::from(page[0]) > i32::from(page[1]) + 8,
        "a page pixel inside the damage rect reads {page:?}, which is not a magenta tint"
    );

    // Turning it off again must restore the frame exactly: the overlay owns no state that
    // outlives the frame it was drawn into.
    renderer.set_damage_overlay(false);
    let restored = paint(&mut renderer, &mut readback, &scene, &full_damage());
    assert_first_difference(
        &full,
        &restored,
        "the frame after the overlay is not the frame before it: the tint left something behind",
    );
}

/// The boot arm comes from the options, not from the environment.
///
/// This is the half that proves the dial *arrives*: the test above proves the overlay is off by
/// default, and a default that nothing can change would pass it too.
#[test]
fn the_overlay_boots_on_when_the_options_say_so() {
    let (renderer, _readback) = renderer_with(RenderOptions {
        show_damage: true,
        ..RenderOptions::default()
    });
    assert!(
        renderer.damage_overlay(),
        "show_damage in the options must reach the renderer's boot state"
    );
}
