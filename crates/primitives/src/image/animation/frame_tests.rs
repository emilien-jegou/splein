// Responsibility: Probes for the frame list's timing rules — the delay floor, the loop and the hold.

use super::{Animation, FLOOR_DELAY, Frame, MIN_DELAY};
use riode_core::scene::image::ImageSource;
use std::time::Duration;

/// A distinct one-colour picture per frame, so a probe can say *which* frame it got.
fn frame(rgba: u32) -> ImageSource {
    ImageSource::from_rgba8(1, 1, [rgba as u8, 0, 0, 255].to_vec())
}

/// Three frames of `100 ms` each, cycling.
fn three() -> Animation {
    Animation::new([
        Frame::new(frame(1), Duration::from_millis(100)),
        Frame::new(frame(2), Duration::from_millis(100)),
        Frame::new(frame(3), Duration::from_millis(100)),
    ])
}

#[test]
fn the_due_frame_follows_the_delays() {
    let animation = three();
    assert_eq!(animation.index_at(0.0), 0);
    assert_eq!(animation.index_at(0.099), 0, "a delay is exclusive at its end");
    assert_eq!(animation.index_at(0.1), 1);
    assert_eq!(animation.index_at(0.25), 2);
}

#[test]
fn a_looping_list_wraps_and_a_one_shot_holds_its_last_frame() {
    let looping = three();
    assert_eq!(looping.index_at(0.3), 0, "the fourth tenth is the first frame");
    assert_eq!(looping.index_at(1.05), 1);
    let once = three().once();
    assert_eq!(
        once.index_at(9.0),
        once.len() - 1,
        "a finished clip holds its last frame; flicking back to the first reads as a restart"
    );
}

#[test]
fn an_encoded_zero_delay_is_read_as_the_floor() {
    let report = Frame::new(frame(1), Duration::ZERO);
    assert_eq!(report.effective_delay(), FLOOR_DELAY);
    let barely = Frame::new(frame(1), MIN_DELAY - Duration::from_millis(1));
    assert_eq!(barely.effective_delay(), FLOOR_DELAY);
    let honest = Frame::new(frame(1), Duration::from_millis(40));
    assert_eq!(
        honest.effective_delay(),
        Duration::from_millis(40),
        "a real delay is not rounded up to the floor"
    );
    // Two frames, both claiming no delay: the pass is a floor each, not zero.
    let animation = Animation::new([
        Frame::new(frame(1), Duration::ZERO),
        Frame::new(frame(2), Duration::ZERO),
    ]);
    assert_eq!(animation.duration(), FLOOR_DELAY * 2);
    assert_eq!(animation.index_at(0.099), 0);
    assert_eq!(animation.index_at(0.1), 1);
}

#[test]
fn one_frame_is_a_still_not_an_animation() {
    let still = Animation::still(frame(7));
    assert!(!still.is_animated());
    assert_eq!(still.index_at(5.0), 0, "a still has no second frame to reach");
}

#[test]
fn an_empty_list_answers_the_first_index_rather_than_panicking() {
    let empty = Animation::new([]);
    assert!(empty.is_empty());
    assert!(!empty.is_animated());
    assert_eq!(empty.index_at(3.0), 0);
    assert!(empty.frame(0).is_none());
}
