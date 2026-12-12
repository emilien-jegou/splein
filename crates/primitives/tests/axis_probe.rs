// Responsibility: Audit that `<g>` declares the engine axes a view may test without declaring them.

//! `if @hovered` is only valid on an element that declares `hovered` in its own `AXES`, and the
//! check is a `const` assertion against that list. Nothing in the build notices when an `AxisSpec`
//! is dropped from it — the condition simply stops compiling for every view that used it, which is
//! the opposite of what an audit is for. So every declared axis is named here: removing one is a
//! test failure, not a silent narrowing of the DSL.

use riode_core::dsl::axis::{declares, Axes};
use riode_primitives::group::AXES;

/// The axes `<g>` must keep declaring, as the strings a view writes after `@`.
///
/// `available` is the one *layout* fact on the list: it is written by the layout pass rather than by
/// the router or a body, and it is what makes `if @available.w < 640.0` a breakpoint.
const EXPECTED: [&str; 5] = ["hovered", "pressed", "focused", "disabled", "available"];

#[test]
fn a_group_declares_every_axis_a_view_may_test_without_declaring_it() {
    for name in EXPECTED {
        assert!(declares(AXES, name), "`<g>` must declare `@{name}`");
    }
    assert!(
        !declares(AXES, "toto"),
        "a name no element declares must not resolve"
    );
}

#[test]
fn every_declared_axis_is_readable_through_a_handle() {
    // A name is a name: `hovered` and `pressed` are two entries, not two bits taken from one
    // number, so declaring a sixth axis (an app's own) cannot collide with either.
    let handle = Axes::declaring(AXES);
    assert!(!handle.has("hovered"), "a fresh element is in no state");
    handle.set("hovered");
    assert!(handle.has("hovered"));
    assert!(
        !handle.has("pressed"),
        "setting one axis leaves the rest clear"
    );
    let state: Vec<(&str, bool)> = handle
        .snapshot()
        .into_iter()
        .filter(|(_, on)| *on)
        .collect();
    assert_eq!(state, vec![("hovered", true)]);
}
