// Responsibility: Proof that the viewport answers the platform's key table and can decline the
// keyboard entirely, so an enclosing scroll area or the app's own binding still gets the key.

use super::*;

fn with(code: KeyCode, alt: bool, meta: bool, shift: bool) -> KeyEvent {
    KeyEvent {
        alt,
        meta,
        shift,
        ..press(code)
    }
}

#[test]
fn a_platform_arrow_goes_to_the_end_it_names() {
    // ⌘↑/⌘↓ are "to the top" and "to the bottom" in every AppKit scroll view. They used to scroll one
    // line, which also swallowed an app's own ⌘↓ under any viewport on the focus path.
    let (b, x, y) = bindings(ScrollAxes::BOTH);
    assert_eq!(
        b.key(&with(KeyCode::Down, false, true, false)),
        Propagation::Stop
    );
    assert_eq!(y.motion.borrow().target, 400.0, "⌘↓ did not reach the end");
    assert_eq!(
        b.key(&with(KeyCode::Up, false, true, false)),
        Propagation::Stop
    );
    assert_eq!(y.motion.borrow().target, 0.0, "⌘↑ did not reach the start");
    // The channel the arrow names, so a two-axis viewport sends each to its own end.
    assert_eq!(
        b.key(&with(KeyCode::Right, false, true, false)),
        Propagation::Stop
    );
    assert_eq!(
        x.motion.borrow().target,
        400.0,
        "⌘→ did not reach the end of x"
    );
}

#[test]
fn an_option_arrow_with_no_measured_viewport_bubbles() {
    // Option+arrow is the larger step a compact keyboard has no key for. With no measured viewport
    // there is nothing to page, and the same rule as PageUp applies: it bubbles rather than
    // travelling a fabricated 0.9 × 600 px. The measured half needs a live layout, so it is the
    // owner's eye and `08Scroll`'s example, not a probe.
    let (b, _, _) = bindings(ScrollAxes::BOTH);
    assert_eq!(
        b.key(&with(KeyCode::Down, true, false, false)),
        Propagation::Bubble
    );
    // The unmodified arrow still moves, so the two are distinguishable without a measurement.
    assert_eq!(b.key(&press(KeyCode::Down)), Propagation::Stop);
}

#[test]
fn an_unmodified_arrow_still_steps_one_line() {
    // The table grew two modifier arms; the plain arrow is untouched.
    let (b, _, y) = bindings(ScrollAxes::Y);
    assert_eq!(b.key(&press(KeyCode::Down)), Propagation::Stop);
    let target = y.motion.borrow().target;
    assert!(
        (target - SCROLL_LINE).abs() < 1e-3,
        "an arrow moved {target} px, not one {SCROLL_LINE} px line"
    );
}
