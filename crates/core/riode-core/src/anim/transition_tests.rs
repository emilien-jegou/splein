// Responsibility: Regression tests for self-driven transition playback controls.

use super::imports::*;
use super::{Ease, PlayState, Transition};
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn completed_once_playback_can_restart_and_seek() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let (_, handle) =
        Transition::ease(0.1).playback_on(&runtime, 0.0, 1.0);
    for _ in 0..10 {
        tick(&runtime, 0.02);
    }
    assert_eq!(handle.state(), PlayState::Finished);

    handle.restart();
    tick(&runtime, 0.02);
    assert_eq!(handle.state(), PlayState::Playing);
    assert!(handle.output().get() < 1.0);

    for _ in 0..10 {
        tick(&runtime, 0.02);
    }
    assert_eq!(handle.state(), PlayState::Finished);
    handle.seek(0.5);
    tick(&runtime, 0.0);
    assert_eq!(handle.state(), PlayState::Playing);
    assert!((handle.output().get() - 0.5).abs() < 0.001);
}

#[test]
fn seeking_a_paused_playback_keeps_it_paused_at_the_requested_value() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let (_, handle) =
        Transition::ease(1.0).playback_on(&runtime, 0.0, 1.0);
    tick(&runtime, 0.2);
    handle.pause();
    handle.seek(0.5);
    tick(&runtime, 0.0);

    assert_eq!(handle.state(), PlayState::Paused);
    assert!((handle.output().get() - 0.5).abs() < 0.001);
}

#[test]
fn skip_animations_lands_self_driven_playback_immediately() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    crate::anim::config::set_skip_animations(true);
    let (_, handle) =
        Transition::ease(1.0).playback_on(&runtime, 0.0, 1.0);
    crate::anim::config::set_skip_animations(false);

    assert_eq!(handle.output().get(), 1.0);
    assert_eq!(handle.state(), PlayState::Finished);
}

/// `Transition::ease(d)` is the linear transition, and `.linear()` says so out loud.
///
/// The constructor used to take the curve, which made every call site restate a
/// default as if it were a decision. This pins that the default *is* what the old
/// two-argument form meant, so the sweep removed words without changing a single
/// animation.
#[test]
fn ease_is_linear_unless_a_curve_says_otherwise() {
    assert_eq!(Transition::ease(0.25), Transition::ease_with(0.25, Ease::Linear));
    assert_eq!(Transition::ease(0.25), Transition::ease(0.25).linear());
    assert_ne!(Transition::ease(0.25), Transition::ease(0.25).out_cubic());
    // The duration survives the curve, so the order of the chain does not matter.
    assert_eq!(
        Transition::ease(0.25).out_cubic(),
        Transition::ease_with(0.25, Ease::OutCubic)
    );
    // The duration survives the curve, and the curve is the one the chain named.
    assert_eq!(
        Transition::ease(0.4).out_quint(),
        Transition::ease_with(0.4, Ease::OutQuint)
    );
}

/// A spring has no curve to bend, so a curve applied to one is ignored rather than
/// silently turned into a tween — the mode decides what a transition *is*.
#[test]
fn a_curve_leaves_a_spring_alone() {
    let spring = Transition::snappy();
    assert_eq!(spring.out_cubic(), spring);
    assert_eq!(spring.curve(Ease::OutExpo), spring);
}
