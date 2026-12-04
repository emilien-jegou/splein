// Responsibility: Proof that an axis word becomes the right channel set and the right flow.

use super::*;

#[test]
fn the_word_picks_the_channels() {
    assert_eq!(ScrollAxes::from(ScrollAxis::Vertical), ScrollAxes::Y);
    assert_eq!(ScrollAxes::from(ScrollAxis::Horizontal), ScrollAxes::X);
    assert_eq!(ScrollAxes::from(ScrollAxis::Both), ScrollAxes::BOTH);
    assert_eq!(ScrollAxes::from(ScrollAxis::None), ScrollAxes::NONE);
}

#[test]
fn both_is_two_channels_not_a_third_direction() {
    let both = ScrollAxes::from(ScrollAxis::Both);
    assert!(both.x && both.y);
    assert!(both.allows(true), "a 2D viewport pans sideways");
    assert!(both.allows(false));
    assert!(both.is_both());
}

#[test]
fn none_moves_nothing_but_is_still_a_set() {
    let none = ScrollAxes::from(ScrollAxis::None);
    assert!(!none.any(), "`axis=\"none\"` is overflow-hidden, not a viewport");
    assert!(!none.allows(true) && !none.allows(false));
}

#[test]
fn the_flow_follows_the_enabled_axis() {
    assert_eq!(ScrollAxes::Y.main(), riode_core::foundation::Direction::Vertical);
    assert_eq!(ScrollAxes::X.main(), riode_core::foundation::Direction::Horizontal);
    assert_eq!(
        ScrollAxes::BOTH.main(),
        riode_core::foundation::Direction::Vertical,
        "a page flows down and pans sideways"
    );
    assert_eq!(
        ScrollAxes::NONE.main(),
        riode_core::foundation::Direction::Horizontal,
        "a clipped box keeps `<g>`'s own default flow"
    );
}

#[test]
fn a_lock_closes_one_channel_and_leaves_the_other() {
    let locked = ScrollAxes::BOTH.with_axis(true, false);
    assert_eq!(locked, ScrollAxes::Y);
    assert_eq!(ScrollAxes::BOTH.with_axis(false, false), ScrollAxes::X);
    assert!(!ScrollAxes::BOTH.with_axis(true, false).allows(true));
}
