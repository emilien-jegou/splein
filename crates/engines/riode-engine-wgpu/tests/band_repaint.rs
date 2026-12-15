// Responsibility: A scroll blit plus the band it exposed must equal a full redraw.

//! The banded frame is the only frame the engine builds by moving pixels instead of painting them:
//! `apply_scroll_shifts` translates the whole clip, then the frame repaints the strip the move
//! exposed. Every other partial frame erases and redraws.
//!
//! So this is the one place where "the content disappeared" can come from the *engine* with the
//! display list perfectly correct: if the strip is narrower than the band, or the blit moves by a
//! different amount than the strip assumed, the exposed rows keep whatever the move left there.
//! On a pull past the top that reads as the top of the list being cut off; on a release it reads as
//! the bottom of the list being cut off.
//!
//! The test is a differential: a banded frame against a fresh renderer painting the same scene with
//! no history at all. No tolerance, because a copy of a rectangle is exact.

mod common;

use common::{paint, renderer as fresh, HEIGHT, WIDTH};
use riode_core::foundation::{Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::SceneCommand;
use riode_core::scene::scene::Scene;
use riode_primitives::Fill;

/// Rows of the list, in logical px.
const ROW_H: f32 = 40.0;
const ROWS: usize = 5;

fn viewport() -> ResolvedRect {
    ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(WIDTH as f32)
        .height(HEIGHT as f32)
        .build()
}

fn solid(rect: ResolvedRect, color: u32) -> SceneCommand {
    SceneCommand::DrawSurface {
        rect,
        extent: rect,
        paint: riode_core::foundation::LayerPaint {
            surface: Some(Fill::solid(color).into()),
            ..Default::default()
        },
    }
}

/// The list, translated by `band` (positive = pulled down past the top).
fn list(band: f32) -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(viewport(), Point::ZERO);
    chunk.push(solid(viewport(), 0xFFFFFF));
    for row in 0..ROWS {
        let y = row as f32 * ROW_H + band;
        chunk.push(solid(
            ResolvedRect::builder()
                .x(20.0)
                .y(y)
                .width(200.0)
                .height(ROW_H - 4.0)
                .build(),
            0x202020 + row as u32 * 0x101010,
        ));
    }
    scene.push_chunk(chunk);
    scene
}

/// A banded frame: blit the viewport by `band`, then repaint the strip the blit exposed.
///
/// The exposed edge follows the sign: a pull moves the list down and reveals at the top, a release
/// moves it up and reveals at the bottom. Both are one row wider than the move, so the seam cannot
/// be a rounding argument.
fn banded(band: f32) -> Vec<u8> {
    let (mut renderer, mut readback) = fresh();
    paint(&mut renderer, &mut readback, &list(0.0), &full());

    let mut damage = DamageRegion::new();
    let height = HEIGHT as f32;
    let strip = if band >= 0.0 {
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WIDTH as f32)
            .height(band + 1.0)
            .build()
    } else {
        ResolvedRect::builder()
            .x(0.0)
            .y(height + band - 1.0)
            .width(WIDTH as f32)
            .height(-band + 1.0)
            .build()
    };
    damage.push(strip);
    damage.push_scroll_shift(viewport(), Point::new(0.0, band));
    let shifts = damage.scroll_shifts().to_vec();
    renderer.apply_scroll_shifts(&shifts);
    paint(&mut renderer, &mut readback, &list(band), &damage)
}

fn full() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(viewport());
    damage
}

fn compare(got: &[u8], want: &[u8], what: &str) {
    let mut differing = 0usize;
    let mut first = None;
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
    for i in 0..(WIDTH as usize * HEIGHT as usize) {
        let at = i * 4;
        if got[at..at + 4] != want[at..at + 4] {
            differing += 1;
            let (x, y) = (i % WIDTH as usize, i / WIDTH as usize);
            first.get_or_insert((x, y));
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if differing > 0 {
        // The box of the disagreement is what says which way the frame is wrong: a band that did not
        // move reads as two card-sized boxes at the old and the new y.
        println!("{what}: {differing} px differ, box ({x0},{y0})..({x1},{y1})");
    }
    assert_eq!(
        differing, 0,
        "{what}: {differing} px differ from a full redraw; first at {first:?}"
    );
}

fn reference(band: f32) -> (Vec<u8>, Vec<u8>) {
    let (mut renderer, mut readback) = fresh();
    let want = paint(&mut renderer, &mut readback, &list(band), &full());
    let base = {
        let (mut r, mut rb) = fresh();
        paint(&mut r, &mut rb, &list(0.0), &full())
    };
    (want, base)
}

/// A pull past the top: the list moves down, the exposed band is at the top.
#[test]
fn a_pull_past_the_top_matches_a_full_redraw() {
    for band in [4.0f32, 10.0, 40.0] {
        let (want, _) = reference(band);
        let got = banded(band);
        compare(&got, &want, &format!("band {band} pull"));
    }
}

/// A release: the list moves back up, the exposed band is at the bottom.
#[test]
fn a_release_from_a_top_band_matches_a_full_redraw() {
    for band in [-4.0f32, -10.0, -40.0] {
        let (want, _) = reference(band);
        let got = banded(band);
        compare(&got, &want, &format!("band {band} release"));
    }
}

/// The same list, but every row is a layer of its own — which is what a card in a scrolled page is.
///
/// A layer writes a content target and then composites it, so the banded frame has two ways to go
/// wrong that a plain surface does not: the composite can land over pixels the blit moved but the
/// frame never erased, and the content target can be rebuilt from a placement that already moved.
fn card_list(band: f32) -> Scene {
    let mut scene = Scene::new();
    // One page, in its own chunk: the base colour is painted once, not once per card. A card chunk
    // that carried the page's base quad would paint the page over every earlier card.
    let mut page = scene.new_chunk(viewport(), Point::ZERO);
    page.push(solid(viewport(), 0xFFFFFF));
    scene.push_chunk(page);
    for row in 0..3 {
        let y = row as f32 * 60.0 + band;
        let rect = ResolvedRect::builder()
            .x(20.0)
            .y(y)
            .width(200.0)
            .height(56.0)
            .build();
        // The compiled chunk bounds are the box the damage walk measured, clipped by the viewport —
        // not the viewport. A card half pulled out of the box therefore has short bounds, and the
        // selection sees only that part.
        let mut chunk = scene.new_chunk(rect.intersect(&viewport()), Point::ZERO);
        chunk.push(SceneCommand::BeginLayer {
            id: riode_core::scene::command::LayerId(row as u64 + 1),
            rect,
            extent: rect,
            paint: riode_core::foundation::LayerPaint {
                composite: Some(riode_primitives::effects::Opacity::new(0.5).into()),
                ..Default::default()
            },
        });
        chunk.push(solid(rect, 0x303040 + row as u32 * 0x080808));
        chunk.push(SceneCommand::EndLayer {
            id: riode_core::scene::command::LayerId(row as u64 + 1),
        });
        chunk.fresh = false;
        scene.push_chunk(chunk);
    }
    scene
}

#[test]
fn a_band_over_a_card_list_matches_a_full_redraw() {
    for band in [0.0f32, 10.0, 40.0] {
        let (mut want_renderer, mut want_readback) = fresh();
        let want = paint(
            &mut want_renderer,
            &mut want_readback,
            &card_list(band),
            &full(),
        );

        let (mut renderer, mut readback) = fresh();
        paint(&mut renderer, &mut readback, &card_list(0.0), &full());
        let mut damage = DamageRegion::new();
        if band > 0.0 {
            damage.push(
                ResolvedRect::builder()
                    .x(0.0)
                    .y(0.0)
                    .width(WIDTH as f32)
                    .height(band + 1.0)
                    .build(),
            );
            damage.push_scroll_shift(viewport(), Point::new(0.0, band));
        }
        let shifts = damage.scroll_shifts().to_vec();
        renderer.apply_scroll_shifts(&shifts);
        let got = paint(&mut renderer, &mut readback, &card_list(band), &damage);

        compare(&got, &want, &format!("card list band {band}"));
    }
}
