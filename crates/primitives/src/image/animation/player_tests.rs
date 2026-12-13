// Responsibility: Probes for the animation player — what it writes, when, and whether it keeps asking for frames.

use super::super::frame::{Animation, Frame};
use super::super::imports::*;
use super::{AnimatedImage, use_animation};
use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, ReactiveRuntime, tick};
use riode_core::scene::image::ImageSource;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

/// Two frames, one tenth of a second each, a distinct red channel apiece.
fn two_frames() -> Animation {
    let frame = |red: u8| {
        Frame::new(
            ImageSource::from_rgba8(4, 4, [red, 0, 0, 255].repeat(16)),
            Duration::from_millis(100),
        )
    };
    Animation::new([frame(10), frame(200)])
}

/// A player over `two_frames`, built inside a component body under a fresh runtime.
///
/// `enter_keyed` is the body: `use_animation` is a hook, so it needs one — the same rule the engine
/// holds every `use_*` to.
fn harness() -> (Rc<RefCell<ReactiveRuntime>>, AnimatedImage) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let player = cx.enter_keyed("probe", || use_animation(two_frames()));
    (runtime, player)
}

#[test]
fn the_first_frame_is_written_before_anything_ticks() {
    let (_runtime, player) = harness();
    assert_eq!(player.frame_index(), 0);
    assert_eq!(
        player.size(),
        (4, 4),
        "the box has pixels to lay out before the first tick"
    );
    assert_eq!(
        player.image().generation(),
        1,
        "one write: the first frame, and only it"
    );
}

#[test]
fn a_frame_is_written_when_it_is_due_and_not_before() {
    let (runtime, player) = harness();
    tick(&runtime, 0.05);
    assert_eq!(player.frame_index(), 0, "half a delay is not a frame");
    assert_eq!(player.image().generation(), 1, "no second write yet");
    tick(&runtime, 0.06);
    assert_eq!(player.frame_index(), 1, "past the delay, the second frame");
    assert_eq!(player.image().generation(), 2, "and it was written once");
    assert_eq!(player.position(), 0.11);
}

#[test]
fn the_pump_keeps_the_loop_awake_while_playing_and_lets_it_idle_when_paused() {
    let (runtime, player) = harness();
    assert!(
        runtime.borrow().has_active_tickers(),
        "a playing animation asks for frames"
    );
    player.pause();
    assert!(
        !runtime.borrow().has_active_tickers(),
        "a paused one lets the loop idle; that is the battery half of this feature"
    );
    player.play();
    assert!(
        runtime.borrow().has_active_tickers(),
        "and it can be woken again — a pump that retired itself could not be"
    );
}

#[test]
fn seeking_writes_the_frame_due_there_immediately() {
    let (_runtime, player) = harness();
    player.seek(0.15);
    assert_eq!(player.frame_index(), 1);
    assert_eq!(player.image().generation(), 2);
    assert_eq!(player.position(), 0.15);
}

#[test]
fn a_seek_past_the_end_wraps_a_looping_list_and_holds_a_one_shot() {
    let (_runtime, player) = harness();
    player.seek(9.0);
    assert_eq!(
        player.position(),
        player.duration(),
        "the playhead is clamped to the pass, not left past it"
    );
    assert_eq!(
        player.frame_index(),
        0,
        "the end of a looping pass is the start of the next one"
    );
    player.pause();
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let once = cx.enter_keyed("once", || use_animation(two_frames().once()));
    once.seek(9.0);
    assert_eq!(
        once.frame_index(),
        1,
        "a finished clip holds its last frame rather than flicking back"
    );
}

#[test]
fn a_one_frame_list_never_asks_for_frames() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let player = cx.enter_keyed("probe", || {
        use_animation(Animation::still(ImageSource::from_rgba8(
            2,
            2,
            [255u8; 16].to_vec(),
        )))
    });
    assert!(!player.is_animated());
    assert!(
        !runtime.borrow().has_active_tickers(),
        "a still is not an animation and must not tick"
    );
    tick(&runtime, 1.0);
    assert_eq!(player.frame_index(), 0);
}
