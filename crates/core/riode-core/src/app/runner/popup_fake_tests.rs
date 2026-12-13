// Responsibility: Proof that a popup is a surface of its own — opened on request, drawn, dismissed alone, and gone with its window.

use std::sync::atomic::Ordering;

use super::fake_host::{Fixture, Step};
use super::fake_host_records::frames_on;
use super::imports::*;

/// A popup opened over a window, then dismissed: the window keeps drawing, and closing it ends the app.
///
/// The order is the argument. `Draw(1)` proves the popup got a frame — a surface the loop never
/// registered is silently skipped, so a presented frame on it is a registration. `Gone(1)` proves a
/// popup's dismissal is not a window's: the frame `Draw(0)` after it presents on a window that a
/// window-close would have already taken down, and the loop is still running. `Gone(0)` then ends it.
#[test]
fn a_popup_is_opened_drawn_and_dismissed_on_its_own() {
    let (fixture, host) = Fixture::new(
        &[("main", WindowOptions::new("Main", 800, 600))],
        vec![
            Step::Ready,
            Step::Popup(0),
            Step::AboutToWait,
            Step::Draw(1),
            Step::Gone(1),
            Step::Draw(0),
            Step::Gone(0),
        ],
    );
    fixture.run(host);

    let surfaces = &fixture.records.surfaces;
    let windows = std::rc::Rc::clone(&fixture.windows);
    let exited = &fixture.records.exited;
    let opened = fixture.records.opened.borrow().clone();
    assert_eq!(opened.len(), 2, "the window, and the popup over it");

    let asked = fixture.records.popups.borrow().clone();
    assert_eq!(asked.len(), 1, "the host was asked for exactly one popup");
    let ask = &asked[0];
    assert_eq!(ask.parent, WindowId::MAIN, "a popup names the window it hangs off");
    assert_eq!(ask.size, (240, 120), "the size asked for reached the host");
    assert!(ask.grab, "a menu takes the seat; a tooltip would not");

    assert!(
        frames_on(opened[1]) > 0,
        "the popup's own surface presented a frame"
    );
    assert!(
        frames_on(opened[0]) > 0,
        "the window drew after the popup was dismissed"
    );
    assert!(
        exited.load(Ordering::Relaxed),
        "closing the window ends the loop"
    );
    assert!(
        windows.open_keys().is_empty(),
        "the window is recorded as closed"
    );
    // Both surfaces were released by the loop: what is left is the fixture's own arc. A popup that
    // outlived its window, or a slot left in the table, would keep one of these alive.
    for (index, surface) in surfaces.borrow().iter().enumerate() {
        assert_eq!(
            std::sync::Arc::strong_count(surface),
            1,
            "surface {index} was let go by the loop"
        );
    }
}

/// A popup whose window goes away is gone with it, without the loop seeing a close for it.
#[test]
fn a_popup_does_not_outlive_the_window_it_hangs_off() {
    let (fixture, host) = Fixture::new(
        &[("main", WindowOptions::new("Main", 800, 600))],
        vec![
            Step::Ready,
            Step::Popup(0),
            Step::AboutToWait,
            Step::Draw(1),
            Step::Gone(0),
        ],
    );
    fixture.run(host);

    let surfaces = &fixture.records.surfaces;
    let exited = &fixture.records.exited;

    assert!(exited.load(Ordering::Relaxed), "the loop ended with its window");
    let surfaces = surfaces.borrow();
    assert_eq!(surfaces.len(), 2, "the window, and the popup over it");
    for (index, surface) in surfaces.iter().enumerate() {
        assert_eq!(
            std::sync::Arc::strong_count(surface),
            1,
            "surface {index} went with the window, popup included"
        );
    }
}

/// A dismissal the compositor performed is told to the app that asked — and only then.
///
/// Without it the signal that mounted the tag stays `true`: the surface is gone, the state says it is
/// up, and the menu cannot be reopened coherently.
#[test]
fn a_dismissal_reaches_the_app_that_asked() {
    let (fixture, host) = Fixture::new(
        &[("main", WindowOptions::new("Main", 800, 600))],
        vec![
            Step::Ready,
            Step::Popup(0),
            Step::AboutToWait,
            Step::Gone(1),
        ],
    );
    let dismissed = std::sync::Arc::clone(&fixture.records.dismissed);
    fixture.run(host);

    assert_eq!(
        dismissed.load(Ordering::Relaxed),
        1,
        "the app heard about the dismissal exactly once"
    );
}

/// A popup whose declaring node is gone closes on the next quiet moment; an imperative one does not.
///
/// Two passes: the first opens the surface, the second prunes it. The marker is a node the fake host
/// never built, so `holds_node` answers "no" — which is what an unmounted branch looks like to the
/// loop, and the whole reason the tag asks with a node in the first place.
#[test]
fn a_popup_whose_marker_is_gone_closes_itself() {
    let (fixture, host) = Fixture::new(
        &[("main", WindowOptions::new("Main", 800, 600))],
        vec![
            Step::Ready,
            Step::Popup(7),
            Step::AboutToWait,
            Step::AboutToWait,
            Step::Draw(1),
            Step::Gone(0),
        ],
    );
    let records = std::rc::Rc::clone(&fixture.records);
    fixture.run(host);

    assert_eq!(records.opened.borrow().len(), 2, "the window, and the popup over it");
    let popup = records.opened.borrow()[1];
    assert_eq!(
        frames_on(popup),
        0,
        "the popup was closed before the frame asked for it — a prune, not the window's close \
         (which happens after `Draw(1)` in this script)"
    );
}

/// An imperative ask has no marker, so nothing prunes it: it stays until it is dismissed or its
/// window closes.
#[test]
fn an_untied_popup_survives_the_prune() {
    let (fixture, host) = Fixture::new(
        &[("main", WindowOptions::new("Main", 800, 600))],
        vec![
            Step::Ready,
            Step::Popup(0),
            Step::AboutToWait,
            Step::AboutToWait,
            Step::Draw(1),
            Step::Gone(0),
        ],
    );
    let records = std::rc::Rc::clone(&fixture.records);
    fixture.run(host);

    let popup = records.opened.borrow()[1];
    assert!(
        frames_on(popup) > 0,
        "the popup still drew after two quiet moments"
    );
    assert_eq!(
        records.dismissed.load(Ordering::Relaxed),
        0,
        "the window closing is not a dismissal the app hears about"
    );
}
