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
        Transition::ease(0.1, Ease::Linear).playback_on(&runtime, 0.0, 1.0);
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
        Transition::ease(1.0, Ease::Linear).playback_on(&runtime, 0.0, 1.0);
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
        Transition::ease(1.0, Ease::Linear).playback_on(&runtime, 0.0, 1.0);
    crate::anim::config::set_skip_animations(false);

    assert_eq!(handle.output().get(), 1.0);
    assert_eq!(handle.state(), PlayState::Finished);
}
