// Responsibility: One handler shape on the surface a component tag's attributes ride — the
// closure's return type decides whether the event continues.

//! A component tag's events land on `SurfaceProps`, the record the props builder merges onto the
//! element the body returns. Those setters used to take `impl Fn(&Event)` for every event but one,
//! which had an `on_key_handled` twin for the declining form — two doors to one field, and the
//! second one a spelling an author had to guess at.
//!
//! Every setter is generic over the return type now, the same shape `GroupElement`'s `on:` setters
//! take: `()` bubbles, `Propagation::Stop` stops the walk. These four assertions are the whole
//! claim — both shapes reach one setter, and what the stored handler answers is what the router
//! will read.

use super::surface::SurfaceProps;
use super::super::input::handler::Handler;
use super::super::input::{ClickInfo, KeyEvent, Propagation};

/// A handler that returns nothing bubbles; what the slot stores says so.
#[test]
fn a_handler_that_returns_nothing_bubbles() {
    let mut surface = SurfaceProps::new();
    surface.on_click(|_: &ClickInfo| ());
    let handler = click_slot(&surface);
    assert!(handler.is_some(), "the closure was stored");
    assert_eq!(
        handler.invoke(&click()),
        Propagation::Bubble,
        "a `()` return is `Bubble`, so the press reaches the ancestor"
    );
}

/// The same setter and the same attribute: only the return type differs.
#[test]
fn a_handler_that_answers_stops_the_walk() {
    let mut surface = SurfaceProps::new();
    surface.on_click(|_: &ClickInfo| Propagation::Stop);
    assert_eq!(
        click_slot(&surface).invoke(&click()),
        Propagation::Stop
    );
}

/// The key is not special: it takes the one shape like every other event, so there is no
/// `on_key_handled` to reach for.
#[test]
fn the_key_is_not_a_second_shape() {
    let mut surface = SurfaceProps::new();
    surface.on_key(|_: &KeyEvent| Propagation::Stop);
    let key: &Handler<KeyEvent> = &surface.handlers.key;
    assert!(key.is_some());
    assert_eq!(
        key.invoke(&KeyEvent::new(crate::input::KeyCode::Escape)),
        Propagation::Stop
    );
}

/// A slot nobody filled lets the event through rather than needing an `Option` at the call site.
#[test]
fn an_empty_slot_bubbles() {
    let surface = SurfaceProps::new();
    assert!(!click_slot(&surface).is_some());
    assert_eq!(
        click_slot(&surface).invoke(&click()),
        Propagation::Bubble
    );
}

fn click_slot(surface: &SurfaceProps) -> Handler<ClickInfo> {
    surface.handlers.click.clone()
}

/// A click at the origin, one tap, one finger: the handler does not read it here, so the values
/// only have to exist.
fn click() -> ClickInfo {
    ClickInfo {
        position: crate::foundation::Point::default(),
        click_count: 1,
        contacts: 1,
    }
}
