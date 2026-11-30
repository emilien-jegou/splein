// Single responsibility: The determinism tests from §15.13 — every value is closed-form, so each is asserted.

use super::*;

/// A motion at rest with a viewport and an upper bound, ready for one regime.
fn at(viewport: f32, max: f32) -> ScrollMotion {
    let mut m = ScrollMotion::new(viewport);
    m.step(0.0, max, viewport);
    m
}

const V: f32 = 700.0;

/// §15.13: λ = 10, v₀ = 1000 px/s, one frame of 100 ms. The distance is `v₀(1−e⁻¹)/λ`, not `v₀·dt`.
#[test]
fn a_fling_advances_by_the_exact_integral() {
    let mut m = at(V, 10_000.0);
    m.fling(1000.0);
    m.step(0.1, 10_000.0, V);
    assert!((m.x - 63.2121).abs() < 1e-3, "x = {}", m.x);
    assert!((m.v - 367.879).abs() < 1e-2, "v = {}", m.v);
}

/// §15.13: run to rest, and the total travel is `v₀/λ` exactly — the asymptote is the landing point.
#[test]
fn a_fling_travels_v0_over_lambda_in_total() {
    let mut m = at(V, 10_000.0);
    m.fling(1000.0);
    let mut frames = 0;
    while m.step(1.0 / 60.0, 10_000.0, V) {
        frames += 1;
        assert!(frames < 600, "a 1000 px/s fling did not stop in 10 s");
    }
    assert!((m.x - 100.0).abs() < 1e-2, "total = {}", m.x);
    assert_eq!(m.regime, Regime::Idle);
    // e⁻¹ after 100 ms, e⁻² after 200 ms, e⁻⁴ … under ε_v = 2 px/s by ~7τ.
    assert!(frames < 60, "{frames} frames to stop a 1000 px/s fling");
}

/// §15.13: the brake is the same integral at λ = 30, so 100 ms covers 31.674 px and leaves 49.787 px/s.
#[test]
fn a_brake_stops_in_a_third_of_the_time() {
    let mut m = at(V, 10_000.0);
    m.fling(1000.0);
    m.brake();
    assert_eq!(m.lambda, LAMBDA_BRAKE);
    m.step(0.1, 10_000.0, V);
    assert!((m.x - 31.674).abs() < 1e-3, "x = {}", m.x);
    assert!((m.v - 49.787).abs() < 1e-2, "v = {}", m.v);
}

/// §15.13: one time constant closes 63.212 % of a position gap. The frame is 100 ms, not 1/λ, because
/// `dt` is clamped before anything else (§15.1) — so λ = 10 is the rate a 100 ms frame can express.
#[test]
fn a_smooth_scroll_closes_63_percent_per_time_constant() {
    let mut m = at(V, 10_000.0);
    m.aim(100.0, LAMBDA_WHEEL);
    m.step(MAX_STEP_SECS, 10_000.0, V);
    assert!((m.x - 63.2121).abs() < 1e-3, "x = {}", m.x);
    assert_eq!(m.regime, Regime::Smooth, "36.8 px of gap is not arrived");
    // And the identity `damp` is named for: two half-frames equal one whole one.
    let mut halves = at(V, 10_000.0);
    halves.aim(100.0, LAMBDA_WHEEL);
    halves.step(MAX_STEP_SECS * 0.5, 10_000.0, V);
    halves.step(MAX_STEP_SECS * 0.5, 10_000.0, V);
    assert!((halves.x - m.x).abs() < 1e-3, "{} vs {}", halves.x, m.x);
}

/// §15.13: a 4000 px jump at λ = 12 asks for 48000 px/s. The legibility cap answers 2800.
#[test]
fn a_smooth_scroll_is_capped_by_the_viewport_not_by_the_gap() {
    let mut m = at(V, 10_000.0);
    m.aim(4000.0, LAMBDA_KEYS);
    let before = m.x;
    m.step(1.0 / 60.0, 10_000.0, V);
    let speed = (m.x - before) * 60.0;
    assert!((speed - 2800.0).abs() < 1.0, "first frame ran at {speed} px/s");
}

/// The whole point of closed forms: the same wall time covers the same distance at 60 Hz and 144 Hz.
#[test]
fn the_same_wall_time_covers_the_same_distance_at_any_rate() {
    let mut slow = at(V, 10_000.0);
    slow.fling(1000.0);
    for _ in 0..60 {
        slow.step(1.0 / 60.0, 10_000.0, V);
    }
    let mut fast = at(V, 10_000.0);
    fast.fling(1000.0);
    for _ in 0..144 {
        fast.step(1.0 / 144.0, 10_000.0, V);
    }
    assert!((slow.x - fast.x).abs() < 0.5, "{} vs {}", slow.x, fast.x);
    assert!((slow.x - 100.0).abs() < 1e-2, "it settled on the asymptote, not short of it");
}

/// A hitched frame is shorter work, never a teleport: 100 ms in one step equals six frames of 1/60 s.
#[test]
fn a_long_frame_advances_the_same_distance_as_many_short_ones() {
    let mut one = at(V, 10_000.0);
    one.fling(1000.0);
    one.step(0.1, 10_000.0, V);
    let mut many = at(V, 10_000.0);
    many.fling(1000.0);
    for _ in 0..6 {
        many.step(1.0 / 60.0, 10_000.0, V);
    }
    assert!((one.x - many.x).abs() < 1e-3, "{} vs {}", one.x, many.x);
    // And past the clamp, 250 ms is paid as 100 ms: a stall slows the fling instead of skipping it.
    let mut stall = at(V, 10_000.0);
    stall.fling(1000.0);
    stall.step(0.25, 10_000.0, V);
    assert!((stall.x - one.x).abs() < 1e-3, "the clamp did not bite");
}

/// §15.13: a fling of 3000 px/s with 100 px of room would stop at 300; it is re-aimed to exactly 1000
/// px/s *before* the frame, so it lands on the bound with the same shape and no correction frame.
#[test]
fn a_fling_lands_on_the_bound_without_over_travel() {
    let mut m = at(V, 100.0);
    m.fling(3000.0);
    let mut frames = 0;
    while m.step(1.0 / 60.0, 100.0, V) {
        frames += 1;
        assert!(m.x <= 100.0 + 1e-3, "over-travelled to {} on frame {frames}", m.x);
        assert!(frames < 200, "did not land");
    }
    assert!((m.x - 100.0).abs() < 1e-2, "landed at {}", m.x);
}

/// A fling with less momentum than the room left is left alone: it never reaches the bound.
#[test]
fn a_fling_that_cannot_reach_the_bound_keeps_its_velocity() {
    let mut m = at(V, 10_000.0);
    m.fling(500.0);
    m.step(1.0 / 60.0, 10_000.0, V);
    assert!((m.v - 500.0 * (-10.0f32 / 60.0).exp()).abs() < 1e-2, "v = {}", m.v);
}

/// The rubber band's *resistance* is a fraction of the viewport, so a short and a tall window feel the
/// same. A fixed 120 px constant could not do this.
#[test]
fn overscroll_resistance_scales_with_the_viewport() {
    for view in [200.0, 700.0, 2000.0] {
        let mut m = at(view, 100.0);
        m.place(108.0);
        let shown = m.shown();
        let travelled = shown - 100.0;
        assert!(
            (travelled - 8.0 * RUBBER_C).abs() < 0.15,
            "8 px past the end showed {travelled} px at V = {view}"
        );
    }
    // And it is symmetric: 8 px before the start shows the same band upwards.
    let mut m = at(V, 100.0);
    m.place(-8.0);
    assert!((m.shown() + 4.37).abs() < 0.05, "shown = {}", m.shown());
}

/// A gesture released past an end springs back, critically damped, and settles on the bound.
#[test]
fn a_released_overscroll_springs_back_to_the_bound() {
    let mut m = at(V, 100.0);
    m.place(160.0);
    m.spring_back();
    assert_eq!(m.regime, Regime::Rubber);
    let mut frames = 0;
    while m.step(1.0 / 60.0, 100.0, V) {
        frames += 1;
        assert!(frames < 120, "the spring never settled (x = {})", m.x);
    }
    assert!((m.x - 100.0).abs() < 1e-3, "settled at {}", m.x);
    // ω = 20 rad/s is visually settled in ~250 ms, and ε_v tightens that to a third of a second.
    // Critically damped means it never crosses the bound: a bounce reads as a bug on a desktop.
    assert!(frames < 40, "{frames} frames to settle");
}

/// Reduced motion resolves in the frame it is asked for, and a fling becomes no fling at all.
#[test]
fn reduced_motion_never_glides() {
    let mut m = at(V, 10_000.0);
    m.reduced_motion = true;
    m.aim(500.0, LAMBDA_WHEEL);
    assert!(!m.step(1.0 / 60.0, 10_000.0, V), "still animating");
    assert_eq!(m.x, 500.0);
    assert_eq!(m.regime, Regime::Idle);
    m.fling(3000.0);
    assert!(!m.step(1.0 / 60.0, 10_000.0, V));
    assert_eq!(m.v, 0.0);
}

/// A held axis belongs to the finger: no regime may move it, however much momentum is in flight.
#[test]
fn a_held_axis_is_never_moved_by_the_physics() {
    let mut m = at(V, 10_000.0);
    m.fling(3000.0);
    m.held = true;
    m.place(10.0);
    m.held = true;
    m.fling(3000.0);
    assert!(!m.step(1.0 / 60.0, 10_000.0, V), "a held axis asked for a frame");
    assert_eq!(m.x, 10.0);
    assert_eq!(m.v, 0.0);
}

/// Content shorter than the viewport has nowhere to go, and says so: `max = 0` pins every aim to 0.
#[test]
fn content_shorter_than_the_viewport_pins_the_offset() {
    let mut m = at(V, 0.0);
    m.aim(500.0, LAMBDA_KEYS);
    assert!(!m.step(1.0 / 60.0, 0.0, V));
    assert_eq!(m.x, 0.0);
}

/// A retarget while a fling is in flight keeps the velocity and only changes the destination — the
/// reason the state carries `v` at all.
#[test]
fn a_retarget_keeps_the_velocity_it_had() {
    let mut m = at(V, 10_000.0);
    m.fling(3000.0);
    m.step(1.0 / 60.0, 10_000.0, V);
    let carried = m.v;
    assert!(carried > 2500.0);
    m.aim(9_000.0, LAMBDA_KEYS);
    assert_eq!(m.v, carried, "the aim threw the velocity away");
}

/// A drag autoscroll ramps toward its asked speed instead of arriving there in one frame, and a pointer
/// that leaves the band brakes rather than stopping dead.
#[test]
fn a_crawl_ramps_up_and_brakes_on_release() {
    let mut m = at(V, 10_000.0);
    m.crawl(600.0);
    m.step(1.0 / 60.0, 10_000.0, V);
    assert!(m.v > 0.0 && m.v < 600.0, "the first frame jumped to {}", m.v);
    for _ in 0..30 {
        m.step(1.0 / 60.0, 10_000.0, V);
    }
    assert!((m.v - 600.0).abs() < 30.0, "v = {} after half a second", m.v);
    let before = m.x;
    m.crawl(0.0);
    assert_eq!(m.lambda, LAMBDA_ACCEL);
    m.brake();
    m.step(0.1, 10_000.0, V);
    assert!(m.x > before);
    assert!(m.v < 60.0, "the brake left {} px/s", m.v);
}
