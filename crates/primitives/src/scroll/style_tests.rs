// Responsibility: Proof of the one rule that turns a device into a bar style, and of the four words
// the style is written in.

use super::*;
use riode_core::foundation::{set_last_scroll_delta, ScrollDelta};

/// A wheel steps, so its bar has to be there to be grabbed; everything continuous — and everything
/// unknown — is the overlay a gesture-driven interface expects.
#[test]
fn the_device_decides_the_style() {
    for (device, style) in [
        (ScrollDevice::Mouse, ScrollerStyle::Always),
        (ScrollDevice::Trackpad, ScrollerStyle::Overlay),
        (ScrollDevice::Touch, ScrollerStyle::Overlay),
        (ScrollDevice::Pen, ScrollerStyle::Overlay),
        // X11 collapses a wheel and a trackpad into the same notched delta, so the honest answer is
        // "unknown" — and an overlay never puts a bar over content it was not asked for.
        (ScrollDevice::Unknown, ScrollerStyle::Overlay),
    ] {
        assert_eq!(device.style(), style, "{device:?}");
    }
}

/// `Automatic` is a value, not a call: everything else resolves to itself, and the three questions a
/// viewport asks — drawn, fading, space — come from the resolved answer.
#[test]
fn a_stated_style_resolves_to_itself() {
    for style in [
        ScrollerStyle::Overlay,
        ScrollerStyle::Always,
        ScrollerStyle::Hidden,
    ] {
        assert_eq!(style.resolved(), style, "{style:?}");
    }
    assert!(ScrollerStyle::Overlay.fades());
    assert!(ScrollerStyle::Overlay.shown());
    assert!(!ScrollerStyle::Always.fades());
    assert!(ScrollerStyle::Always.shown());
    assert!(!ScrollerStyle::Hidden.shown());
    // Nothing takes layout space in any style; AppKit's `legacy` bar does, and copying that would
    // reflow the page when the last device changes.
    for style in [
        ScrollerStyle::Automatic,
        ScrollerStyle::Overlay,
        ScrollerStyle::Always,
        ScrollerStyle::Hidden,
    ] {
        assert!(!style.reserve_space(), "{style:?}");
    }
}

/// A device change is not a remount: `Automatic` resolves at the question, so the same value answers
/// the overlay's fade on a trackpad and the permanent bar on a wheel, frame after frame.
#[test]
fn automatic_follows_the_device_without_being_remounted() {
    let style = ScrollerStyle::Automatic;
    set_last_scroll_delta(ScrollDelta::Precise);
    assert_eq!(ScrollDevice::last(), ScrollDevice::Trackpad);
    assert!(style.fades(), "a trackpad gets the overlay, which fades");
    set_last_scroll_delta(ScrollDelta::Notched);
    assert_eq!(ScrollDevice::last(), ScrollDevice::Mouse);
    assert!(!style.fades(), "a wheel gets the bar that stays to be grabbed");
    assert!(style.shown());
    set_last_scroll_delta(ScrollDelta::Unknown);
    assert_eq!(ScrollDevice::last(), ScrollDevice::Unknown);
}

/// The two defaults: a style nobody stated, and a device nobody has scrolled with yet — plus the app
/// door, which writes the first one. Kept in one test because both read the same process-wide cell,
/// and two tests racing on it would only measure the scheduler.
#[test]
fn the_defaults_are_automatic_and_unknown() {
    assert_eq!(ScrollerStyle::default(), ScrollerStyle::Automatic);
    assert_eq!(ScrollDevice::default(), ScrollDevice::Unknown);
    // Before the first scroll the app's own default is what a viewport inherits.
    assert_eq!(default_scroller_style(), ScrollerStyle::Automatic);
    set_default_scroller_style(ScrollerStyle::Hidden);
    assert_eq!(default_scroller_style(), ScrollerStyle::Hidden);
    set_default_scroller_style(ScrollerStyle::Automatic);
    assert_eq!(default_scroller_style(), ScrollerStyle::Automatic);
}
