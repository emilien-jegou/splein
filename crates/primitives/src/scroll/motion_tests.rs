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
    assert!(
        (speed - 2800.0).abs() < 1.0,
        "first frame ran at {speed} px/s"
    );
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
    assert!(
        (slow.x - 100.0).abs() < 1e-2,
        "it settled on the asymptote, not short of it"
    );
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
        assert!(
            m.x <= 100.0 + 1e-3,
            "over-travelled to {} on frame {frames}",
            m.x
        );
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
    assert!(
        (m.v - 500.0 * (-10.0f32 / 60.0).exp()).abs() < 1e-2,
        "v = {}",
        m.v
    );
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
    assert!(
        !m.step(1.0 / 60.0, 10_000.0, V),
        "a held axis asked for a frame"
    );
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
    assert!(
        m.v > 0.0 && m.v < 600.0,
        "the first frame jumped to {}",
        m.v
    );
    for _ in 0..30 {
        m.step(1.0 / 60.0, 10_000.0, V);
    }
    assert!(
        (m.v - 600.0).abs() < 30.0,
        "v = {} after half a second",
        m.v
    );
    let before = m.x;
    m.crawl(0.0);
    assert_eq!(m.lambda, LAMBDA_ACCEL);
    m.brake();
    m.step(0.1, 10_000.0, V);
    assert!(m.x > before);
    assert!(m.v < 60.0, "the brake left {} px/s", m.v);
}

/// A bouncing axis has to be *pullable* past its end. On macOS the content offset really does leave
/// the bounds while the gesture is live and `shown` is what compresses it — that compression is the
/// band the user sees — so a wheel or a trackpad that keeps asking for content past the top must
/// leave the offset there, not stop dead at the bound.
#[test]
fn a_bouncing_axis_can_be_pulled_past_its_end() {
    let mut m = at(V, 300.0);
    m.bounce = true;
    // Eight notches at the top, each asking for 48 px of content that is not there.
    for _ in 0..8 {
        m.pull(-48.0, LAMBDA_WHEEL, f32::INFINITY);
        m.step(1.0 / 60.0, 300.0, V);
    }
    assert!(
        m.x < -1.0,
        "the offset stopped at {} — a wheel cannot reach the band at all",
        m.x
    );
    assert!(
        m.shown() < -1.0,
        "the band shows {} px at the top, which is a band nobody can see",
        m.shown()
    );
    // Apple's resistance: 48 × 8 = 384 px of pull may not show more than a viewport of band, and the
    // band saturates rather than growing linearly.
    assert!(
        m.shown() > -V,
        "the band showed {} px, past the compression it is supposed to apply",
        m.shown()
    );
}

/// A live wheel gesture that ends has to spring back, exactly like a released drag. Without it the
/// band is where the content stays: the wheel path is the one release that never got this.
#[test]
fn a_wheel_gesture_that_ends_springs_back() {
    let mut m = at(V, 300.0);
    m.bounce = true;
    for _ in 0..8 {
        m.pull(-48.0, LAMBDA_WHEEL, f32::INFINITY);
        m.step(1.0 / 60.0, 300.0, V);
    }
    assert!(m.x < -1.0, "the fixture never left the bounds: x = {}", m.x);
    m.spring_back();
    assert_eq!(m.regime, Regime::Rubber);
    let mut frames = 0;
    while m.step(1.0 / 60.0, 300.0, V) {
        frames += 1;
        assert!(
            frames < 120,
            "the wheel's spring never settled (x = {})",
            m.x
        );
    }
    assert!(m.x.abs() < 1e-3, "settled at {} instead of the top", m.x);
}

/// A held axis owns its offset, so it is not "still moving": a finger holding the content past an end
/// must not keep the frame loop awake, and must not report itself as active while nothing moves. This
/// is what a lost pointer-up turns into — a viewport that asks for every frame forever and never moves.
#[test]
fn a_held_axis_that_is_out_of_bounds_does_not_ask_for_frames() {
    let mut m = at(V, 300.0);
    m.bounce = true;
    m.place(0.0);
    m.held = true;
    // The finger has pulled the content 40 px into the band.
    m.x = -40.0;
    assert!(
        !m.step(1.0 / 60.0, 300.0, V),
        "a held axis asked for a frame while its offset was already the finger's"
    );
    assert!(
        !m.is_active(),
        "a held axis reports itself as active with nothing in flight and nothing to close"
    );
}

/// A drag released past the end springs home whatever speed it carries. Pulling the content past the
/// top and stopping before letting go is the ordinary way to use a trackpad, and it carries no
/// velocity — which used to mean "a click, land where the drag left the offset", i.e. leave the band
/// there forever, with no regime running and nothing left to return it.
#[test]
fn a_release_out_of_bounds_springs_even_without_speed() {
    let mut m = at(V, 300.0);
    m.bounce = true;
    m.held = true;
    m.x = -40.0;
    m.release(0.0, true);
    assert_eq!(
        m.regime,
        Regime::Rubber,
        "a released band carrying no speed was left where it was"
    );
    let mut frames = 0;
    while m.step(1.0 / 60.0, 300.0, V) {
        frames += 1;
        assert!(frames < 120, "the release never settled (x = {})", m.x);
    }
    assert!(m.x.abs() < 1e-3, "settled at {} instead of the top", m.x);
}

/// The speed a released band carries is the spring's initial velocity, not a fling's: a fast pull
/// past the top decelerates into the bound rather than flying off toward the other end.
#[test]
fn a_release_out_of_bounds_takes_its_speed_into_the_spring() {
    let mut m = at(V, 300.0);
    m.bounce = true;
    m.held = true;
    m.x = -40.0;
    m.release(400.0, true);
    assert_eq!(m.regime, Regime::Rubber);
    assert_eq!(m.v, 400.0, "the release kept its speed");
    while m.step(1.0 / 60.0, 300.0, V) {}
    assert!(m.x.abs() < 1e-3, "settled at {}", m.x);
}

/// Inside the bounds the old meaning stands, and it is the one worth keeping: a release with no speed
/// is a click that lands where the drag stopped, and one with speed is a throw.
#[test]
fn a_release_inside_the_bounds_keeps_the_click_and_the_throw_apart() {
    let mut click = at(V, 300.0);
    click.bounce = true;
    click.held = true;
    click.x = 120.0;
    click.release(0.0, true);
    assert_eq!(click.regime, Regime::Idle);
    assert_eq!(click.x, 120.0);

    let mut throw = at(V, 300.0);
    throw.bounce = true;
    throw.held = true;
    throw.x = 120.0;
    throw.release(1000.0, true);
    assert_eq!(throw.regime, Regime::Drive);
}

/// A mouse wheel has no phases. Each notch arrives as one event with no word on whether the roll has
/// stopped, so `Ended` is never delivered and the band a wheel pulls has to be returned by *silence*:
/// once nothing has pulled for [`WHEEL_QUIET`], the gesture is over and the axis springs home.
#[test]
fn a_wheel_band_returns_once_the_roll_goes_quiet() {
    let mut m = at(V, 300.0);
    m.bounce = true;
    m.pull(-48.0, LAMBDA_WHEEL, f32::INFINITY);
    m.step(1.0 / 60.0, 300.0, V);
    assert!(m.x < 0.0, "the notch never reached the band: x = {}", m.x);

    let mut frames = 0;
    while m.step(1.0 / 60.0, 300.0, V) {
        frames += 1;
        assert!(
            frames < 200,
            "the wheel's band never came back (x = {})",
            m.x
        );
    }
    assert!(
        m.x.abs() < 1e-3,
        "a wheel that went quiet left the band at {} instead of returning it",
        m.x
    );
}

/// Silence is measured *between* notches, so rolling keeps the band alive: a notch every few frames
/// must not be read as a finished gesture and snapped home mid-roll.
#[test]
fn a_roll_that_keeps_coming_keeps_the_band() {
    let mut m = at(V, 300.0);
    m.bounce = true;
    // Four notches, 80 ms apart — inside the quiet window, so this is one gesture.
    for _ in 0..4 {
        m.pull(-48.0, LAMBDA_WHEEL, f32::INFINITY);
        for _ in 0..5 {
            m.step(1.0 / 60.0, 300.0, V);
        }
    }
    assert!(m.x < -1.0, "the band was dropped mid-roll at x = {}", m.x);
    assert_ne!(m.regime, Regime::Rubber);
}

/// A finger holding the content past an end owns it: the quiet rule must not spring a live drag.
#[test]
fn a_held_band_is_not_sprung_by_the_quiet_rule() {
    let mut m = at(V, 300.0);
    m.bounce = true;
    m.held = true;
    m.x = -40.0;
    for _ in 0..60 {
        m.step(1.0 / 60.0, 300.0, V);
    }
    assert_eq!(
        m.x, -40.0,
        "a held band was sprung out from under the finger"
    );
    assert_ne!(m.regime, Regime::Rubber);
}

/// A wheel that stayed inside the bounds has no band to return, and must not start one.
#[test]
fn a_wheel_inside_the_bounds_just_lands() {
    let mut m = at(V, 300.0);
    m.bounce = true;
    m.pull(48.0, LAMBDA_WHEEL, f32::INFINITY);
    while m.step(1.0 / 60.0, 300.0, V) {}
    assert_eq!(m.regime, Regime::Idle);
    assert!((m.x - 48.0).abs() < 0.5, "landed at {}", m.x);
}

/// A band resists; it does not hide what it is holding.
///
/// `shown()` saturates at one *viewport*, and a continuous roll accumulates the aim past the bounds
/// — each notch may buffer `AIM_SPAN` viewports ahead — so a long enough roll walks the band to a
/// full viewport of displacement. At that displacement the content's leading edge sits on the
/// viewport's trailing edge and the box is empty: the list has not been scrolled, it is gone. Which
/// is what "the content disappears when I scroll high enough past the top" is.
///
/// A rubber band is a resistance, so the displacement it produces must stay under half the viewport:
/// whatever the gesture, the content being held is at least half visible.
#[test]
fn a_band_never_hides_the_content_it_holds() {
    let mut m = at(V, 10_000.0);
    m.bounce = true;
    for _ in 0..40 {
        // One notch, buffered as far as `AIM_SPAN` allows.
        m.pull(V * 1.5, LAMBDA_WHEEL, V * 1.5);
        m.step(1.0 / 60.0, 10_000.0, V);
    }
    let band = -m.shown();
    assert!(
        band <= V / 2.0 + 0.5,
        "a roll walked the band to {band:.1} px on a {V:.0} px viewport: at a full viewport the \
         content's own leading edge sits on the box's trailing edge and the box is empty"
    );
}

/// The same below the end: a band at the bottom must not lift the tail out of the box either.
#[test]
fn a_band_at_the_end_never_hides_the_content_it_holds() {
    let mut m = at(V, 1000.0);
    m.bounce = true;
    m.x = 1000.0;
    for _ in 0..40 {
        m.pull(-V * 1.5, LAMBDA_WHEEL, V * 1.5);
        m.step(1.0 / 60.0, 1000.0, V);
    }
    let band = m.shown() - 1000.0;
    assert!(
        band <= V / 2.0 + 0.5,
        "a roll walked the bottom band to {band:.1} px on a {V:.0} px viewport, lifting the tail \
         out of the box"
    );
}

/// The ceiling itself, stated: how far a band can displace the content, as a fraction of the box.
///
/// The position is allowed one viewport past the bounds (`aim_range`), so the largest `over` a pull
/// can produce is one viewport, and `shown` maps that to `(1 - 1/(1 + RUBBER_C))` of it — a third.
/// Which is the number that makes a band a resistance rather than a disappearance: at a third of
/// the box, two thirds of the content being held is still on screen. If a future constant walks this
/// up towards one, `a_band_never_hides_the_content_it_holds` is what fails, and this is what says
/// how far it got.
#[test]
fn a_band_displaces_the_content_by_about_a_third_of_the_box() {
    let mut m = at(V, 10_000.0);
    m.bounce = true;
    for _ in 0..400 {
        m.pull(V * 1.5, LAMBDA_WHEEL, V * 1.5);
        m.step(1.0 / 60.0, 10_000.0, V);
    }
    let band = m.shown() - 10_000.0;
    let fraction = band / V;
    assert!(
        (fraction - (1.0 - 1.0 / (1.0 + RUBBER_C))).abs() < 1.0e-3,
        "the band ceiling is {fraction:.3} of the box, not the {:.3} the rubber curve implies",
        1.0 - 1.0 / (1.0 + RUBBER_C)
    );
}

/// A coast is the fling's own integral at AppKit's momentum rate (0.998 per ms, τ ≈ 500 ms), so the
/// same speed lands five times as far — and lands *softer*: what a lifted finger feels is the tail,
/// not the first frame.
#[test]
fn a_coast_travels_five_times_a_throw() {
    let mut throw = at(V, 100_000.0);
    throw.fling(1000.0);
    let mut coast = at(V, 100_000.0);
    coast.coast(1000.0);
    assert_eq!(coast.lambda, LAMBDA_COAST);
    assert_eq!(coast.regime, Regime::Drive);
    let (mut thrown, mut coasted) = (0, 0);
    while throw.step(1.0 / 60.0, 100_000.0, V) {
        thrown += 1;
        assert!(thrown < 600, "a throw did not stop");
    }
    while coast.step(1.0 / 60.0, 100_000.0, V) {
        coasted += 1;
        assert!(coasted < 600, "a coast did not stop");
    }
    // v₀/λ either way: 100 px thrown, 500 px coasted.
    assert!(
        (throw.x - 100.0).abs() < 0.1,
        "a throw landed at {}",
        throw.x
    );
    assert!(
        (coast.x - 500.0).abs() < 0.5,
        "a coast landed at {}",
        coast.x
    );
    assert!(
        coasted > thrown * 3,
        "a coast took {coasted} frames against a throw's {thrown}"
    );
}
