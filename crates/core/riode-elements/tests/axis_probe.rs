// Responsibility: Audit that `<g>` declares the engine axes a view may test without declaring them.

//! `if @hovered` is only valid on an element that declares `hovered` in its own `AXES`, and the
//! check is a `const` assertion against that list. Nothing in the build notices when an `AxisSpec`
//! is dropped from it — the condition simply stops compiling for every view that used it, which is
//! the opposite of what an audit is for. So every declared axis is named here: removing one is a
//! test failure, not a silent narrowing of the DSL.

use riode_core::dsl::axis::{bit, declares, Axes};
use riode_elements::group::AXES;

/// The axes `<g>` must keep declaring, as the strings a view writes after `@`.
const EXPECTED: [&str; 4] = ["hovered", "pressed", "focused", "disabled"];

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
fn the_declared_bits_are_distinct_and_readable_through_a_handle() {
    let hovered = bit(AXES, "hovered");
    let pressed = bit(AXES, "pressed");
    assert_ne!(hovered, pressed, "two axes must not share a bit");

    let handle = Axes::new();
    assert!(!handle.has(hovered), "a fresh element is in no state");
    handle.set(hovered);
    assert!(handle.has(hovered));
    assert!(
        !handle.has(pressed),
        "setting one axis leaves the rest clear"
    );
    assert_eq!(handle.get().bits(), 1 << hovered);
}
