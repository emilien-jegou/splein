// Responsibility: Proof that a popup request carries a placement and that a host without popups declines without work.

use super::{PopupAnchor, PopupRequest, PopupSide};
use super::super::host::{Host, HostEvent, Waker};
use super::super::surface::Surface;
use super::super::window::{WindowId, WindowOptions};
use std::sync::Arc;
use std::time::Instant;

/// A host that offers nothing: the shape of a platform with no popup protocol, which is every
/// platform whose loop paints the popup as an overlay inside its parent instead.
struct BareHost;

impl Host for BareHost {
    fn open(&mut self, _options: &WindowOptions) -> Option<Arc<dyn Surface>> {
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
