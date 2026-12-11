// Responsibility: Proof of the wheel's acceleration curve — flat for a slow roll, rising with the
// rate of a flick, and never amplifying the first notch of anything.

use super::{WheelAccel, MAX_GAIN, SLOW_GAP};

/// A slow roll: one notch every 250 ms, each worth exactly itself.
#[test]
fn a_slow_roll_is_taken_at_face_value() {
    let mut accel = WheelAccel::new();
    for _ in 0..6 {
        assert_eq!(accel.gain(Some(0.25)), 1.0);
    }
}

/// The gate, as a *rate* curve can honestly meet it: the same total distance, delivered as a burst
/// and as a dribble, must not land the same.
///
/// The roadmap stated this as "4 events over 200 ms against 16 over 800 ms" — 67 ms and 53 ms between
/// events, which is the same rate with a different event count. Any curve that reads a rate answers
/// those two nearly alike, so that gate could never have discriminated. What separates a flick from a
/// nudge is the gap between notches, so this is what the probe compares: twelve notches at 50 ms
/// against twelve at 250 ms.
#[test]
fn a_flick_lands_further_than_a_nudge_of_the_same_distance() {
    let mut flick = WheelAccel::new();
    let burst: f32 = (0..4).map(|_| flick.gain(Some(0.05)) * 3.0).sum();
    let mut nudge = WheelAccel::new();
    let gentle: f32 = (0..12).map(|_| nudge.gain(Some(0.25)) * 1.0).sum();
    assert!(
        burst > gentle * 2.0,
        "a flick of twelve notches landed {burst} against a nudge's {gentle}: the same distance, \
         so no acceleration is reaching the offset"
    );
}

/// Monotone and bounded: a faster roll never reaches less far, and no rate reaches past the cap.
#[test]
fn the_curve_rises_with_the_rate_and_saturates() {
    let mut previous = 0.0;
    let mut gap = SLOW_GAP;
    while gap > 0.004 {
        let gain = WheelAccel::new().gain(Some(gap));
        assert!(
            (1.0..=MAX_GAIN).contains(&gain),
            "a gap of {gap} s was worth {gain} notches"
        );
        assert!(
            gain >= previous,
            "a faster roll ({gap} s) reached less far than a slower one"
        );
        previous = gain;
        gap *= 0.85;
    }
    assert_eq!(
        previous, MAX_GAIN,
        "the curve never reached its saturation, so the cap is dead weight"
    );
}

/// The first notch of a gesture is worth itself: a rate has to exist before it can be read.
#[test]
fn the_first_notch_is_never_amplified() {
    assert_eq!(WheelAccel::new().gain(None), 1.0);
}

/// A pause ends the roll. Otherwise a flick would leave a rate behind and the *next* deliberate
/// nudge — the one a reader makes to move a line — would arrive amplified.
#[test]
fn a_pause_ends_the_roll() {
    let mut accel = WheelAccel::new();
    for _ in 0..4 {
        accel.gain(Some(0.02));
    }
    assert_eq!(
        accel.gain(Some(0.4)),
        1.0,
        "a notch after a pause inherited the previous flick's rate"
    );
}

/// A reset leaves no faster estimate behind: the next gap is read on its own, not through the roll
/// that came before it.
#[test]
fn a_reset_forgets_the_rate() {
    let mut fast = WheelAccel::new();
    for _ in 0..4 {
        fast.gain(Some(0.02));
    }
    fast.reset();
    let mut fresh = WheelAccel::new();
    assert_eq!(fast.gain(Some(0.05)), fresh.gain(Some(0.05)));
    assert!(
        fast.gain(Some(0.05)) < MAX_GAIN,
        "a reset roll still answered as if it were at full tilt"
    );
}
