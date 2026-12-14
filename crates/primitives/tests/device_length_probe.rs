// Responsibility: Gate that a device unit on a type size or a tracking is resolved against the
// surface the run is shaped on — `13px` is 13 points at `@1x` and 6.5 at `@2x`.

//! `fs` and `ls` take `pt` and `px`, and the two differ by exactly the surface's scale. The failure
//! this file exists to catch is the one a type cannot: a `Length` that is silently resolved when it
//! is written, so a run shaped on a HiDPI display is twice the size it should be.
//!
//! The tests live in a binary of their own *and* take a lock: the scale is process-wide ambient state
//! (`foundation::set_scale_factor`), so two of them running at once would be a flaky witness of
//! nothing.

use std::sync::Arc;

use riode_core::foundation::{set_scale_factor, Constraints, Geo, Length, Pass};
use riode_primitives::primitives::shapes::{RoundedRect, Squircle};
use riode_primitives::text::{self, LetterSpacing, TextConfig, TextLayout};

/// The ambient scale is process-wide, so the probes here take turns.
fn scale_free() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn shaped(size: Length, tracking: LetterSpacing) -> Arc<TextLayout> {
    text::load_font(text::DEFAULT_FONT);
    let config = TextConfig {
        content: "Tracking the letters".to_string(),
        size: size.resolve().get(),
        letter_spacing: tracking,
        ..TextConfig::default()
    };
    text::shared_text().shape_config(&config, Constraints::loose(600.0, f32::INFINITY), false)
}

fn width(size: Length, tracking: LetterSpacing) -> f32 {
    shaped(size, tracking).total_size.width.get()
}

#[test]
fn a_device_unit_resolves_on_the_surface_the_run_is_shaped_on() {
    let _turn = scale_free();
    set_scale_factor(1.0);
    let at_one = width(Length::pixels(13.0), LetterSpacing::device(2.0));
    // The same run, stated the long way round: thirteen points and two points of tracking.
    assert_eq!(
        at_one,
        width(Length::from(13.0), LetterSpacing::points(2.0)),
        "at @1x a device unit is its own number of points"
    );

    set_scale_factor(2.0);
    let at_two = width(Length::pixels(13.0), LetterSpacing::device(2.0));
    assert_eq!(
        at_two,
        width(Length::from(6.5), LetterSpacing::points(1.0)),
        "at @2x thirteen pixels is six and a half points, and the run measures like it"
    );
    assert!(
        at_two < at_one,
        "the same device size is a smaller run on the denser surface: {at_two} vs {at_one}"
    );
    set_scale_factor(1.0);
}

/// A corner radius is a distance too, and `rounded="2px"` is the case the idiom exists for: one
/// device pixel of corner, whatever the display does. The shader resolves it where it paints, so the
/// numbers it receives are already points.
#[test]
fn a_corner_radius_resolves_on_the_surface_it_paints_on() {
    let _turn = scale_free();
    let mut geo = Geo::default();
    let mut lanes = [0.0f32; 4];

    set_scale_factor(1.0);
    RoundedRect::from_length(Length::pixels(2.0)).params(&geo, &mut lanes);
    assert_eq!(lanes, [2.0; 4], "two pixels is two points at @1x");

    set_scale_factor(2.0);
    RoundedRect::from_length(Length::pixels(2.0)).resolve_geo(&mut geo);
    assert_eq!(
        geo.corners, [1.0; 4],
        "and one point at @2x, where the shader scales it back to two pixels"
    );

    // The squircle is the same rule with an exponent beside it.
    let squircle = Squircle::from_length(Length::pixels(2.0));
    squircle.params(&geo, &mut lanes);
    assert_eq!(lanes[0], 1.0);
    assert_eq!(lanes[1], Squircle::DEFAULT_EXPONENT);
    set_scale_factor(1.0);
}
