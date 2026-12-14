// Responsibility: Proof that a popup request carries a placement, that a view stamps its own window on the ask, and that a host without popups declines without work.

use super::{PopupAnchor, PopupRequest, PopupSide};
use super::super::host::{Host, HostEvent, Waker};
use super::super::surface::Surface;
use super::super::window::{OpenWindows, WindowHandle, WindowId, WindowOptions, Windows};
use super::super::imports::{Element, ReactiveRuntime, Signal};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

/// A host that offers nothing: the shape of a platform with no popup protocol, which is every
/// platform whose loop paints the popup as an overlay inside its parent instead.
struct BareHost;

impl Host for BareHost {
    fn open(&mut self, _window: WindowId, _options: &WindowOptions) -> Option<Arc<dyn Surface>> {
        None
    }

    fn waker(&self) -> Waker {
        Waker::new(|| {})
    }

    fn exit(&mut self) {}

    fn wake_after(&mut self, _at: Option<Instant>) {}
}

fn trigger() -> PopupAnchor {
    PopupAnchor::Rect {
        x: 40.0,
        y: 16.0,
        w: 120.0,
        h: 28.0,
    }
}

#[test]
fn a_point_anchor_is_a_rect_with_no_area() {
    let pointer = PopupAnchor::Point { x: 12.0, y: 34.0 };
    assert_eq!(pointer.rect(), Some((12.0, 34.0, 0.0, 0.0)));
    assert_eq!(trigger().rect(), Some((40.0, 16.0, 120.0, 28.0)));
    assert_eq!(PopupAnchor::Centered.rect(), None);
}

#[test]
fn a_menu_grabs_the_seat_and_a_tooltip_does_not() {
    let menu = PopupRequest::against(WindowId::MAIN, trigger(), (180, 96));
    assert!(menu.grab);
    assert_eq!(menu.side, PopupSide::Below);

    let tooltip = PopupRequest::against(WindowId::MAIN, trigger(), (90, 24))
        .side(PopupSide::Above)
        .offset(0.0, -8.0)
        .passive();
    assert!(!tooltip.grab);
    assert_eq!(tooltip.side, PopupSide::Above);
    assert_eq!(tooltip.offset, (0.0, -8.0));
    assert_eq!(tooltip.size, (90, 24));
    assert_eq!(tooltip.parent, WindowId::MAIN);
}

#[test]
fn a_host_without_popups_declines_rather_than_failing() {
    let mut host = BareHost;
    let request = PopupRequest::against(WindowId::MAIN, trigger(), (180, 96));
    assert!(host.open_popup(&request).is_none());
    host.exit();
    host.wake_after(None);
    let _ = HostEvent::Exiting;
}

#[test]
fn a_view_asks_for_a_popup_on_its_own_window() {
    let mut windows = Windows::new();
    windows.declare(
        "main",
        WindowOptions::new("Main", 800, 600),
        Rc::new(Element::empty),
    );
    // A second declaration, so the handle's window and the main one are not the same answer by
    // accident: the popup must be stamped with the window whose runtime asked, not with `MAIN`.
    let asking = windows.declare(
        "settings",
        WindowOptions::new("Settings", 480, 360),
        Rc::new(Element::empty),
    );
    // A host that makes popup surfaces, because that is the path this probe is about — the other
    // answer is its own probe below, and an imperative popup says no there.
    windows.set_popup_surfaces(true);
    let windows = Rc::new(windows);
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let open = Signal::new(Rc::clone(&runtime), OpenWindows::default());
    let handle = WindowHandle::new(Rc::clone(&windows), open, Some(asking));

    assert_eq!(handle.window_id(), Some(asking));
    assert!(handle.popup(
        PopupRequest::against(WindowId::MAIN, trigger(), (180, 96)),
        Element::empty,
    ));

    let asked = windows.take_popup_requests();
    assert_eq!(asked.len(), 1);
    assert_eq!(
        asked[0].request.parent, asking,
        "the asking window owns the popup, whatever the request said"
    );
}

#[test]
fn a_runtime_with_no_window_asks_for_nothing() {
    let windows = Rc::new(Windows::new());
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let open = Signal::new(Rc::clone(&runtime), OpenWindows::default());
    let handle = WindowHandle::new(Rc::clone(&windows), open, None);

    assert!(!handle.popup(
        PopupRequest::against(WindowId::MAIN, trigger(), (180, 96)),
        Element::empty,
    ));
    assert!(windows.take_popup_requests().is_empty());
}

#[test]
fn an_imperative_popup_on_a_host_without_one_answers_no() {
    // The tag can fall back into its own window; this door has no tree to fall back into, so the
    // honest answer is "nothing opened" rather than an ask the loop will drop.
    let mut windows = Windows::new();
    windows.declare(
        "main",
        WindowOptions::new("Main", 800, 600),
        Rc::new(Element::empty),
    );
    let windows = Rc::new(windows);
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let open = Signal::new(Rc::clone(&runtime), OpenWindows::default());
    let handle = WindowHandle::new(Rc::clone(&windows), open, Some(WindowId::MAIN));

    assert!(!handle.popup(
        PopupRequest::against(WindowId::MAIN, trigger(), (180, 96)),
        Element::empty,
    ));
    assert!(
        windows.take_popup_requests().is_empty(),
        "nothing was queued for a loop that would drop it"
    );

    // And the same call says yes the moment the host can make one.
    windows.set_popup_surfaces(true);
    assert!(handle.popup(
        PopupRequest::against(WindowId::MAIN, trigger(), (180, 96)),
        Element::empty,
    ));
    assert_eq!(windows.take_popup_requests().len(), 1);
}
