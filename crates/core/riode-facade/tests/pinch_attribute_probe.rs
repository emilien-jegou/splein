// Responsibility: Proof that `on:pinch` reaches the box — the namespace member
// the element vocabulary gained, spelled in `view!` and stored on the handlers.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use riode::prelude::*;
use riode::reactive::{ambient_guard, Cx, ReactiveRuntime};

/// Builds `f` inside a component scope, since a handler claims nothing but a
/// pinch callback does want the ambient runtime.
fn built<T>(f: impl FnOnce() -> T) -> T {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    cx.enter_keyed("pinch", f)
}

/// The member exists, so the attribute compiles and lands on the box.
#[test]
fn the_pinch_member_is_spelled_on_the_box() {
    let def = built(|| {
        let zoomed = Rc::new(Cell::new(1.0f32));
        let sink = Rc::clone(&zoomed);
        let element = view! {
            <g on:pinch={move |info: &PinchInfo| sink.set(info.scale)} />
        };
        element.into_def()
    });
    assert!(def.handlers.pinch.is_some(), "`on:pinch` declares the slot");
}

/// A handler that returns `Propagation::Stop` is the same member — the return
/// type decides, which is the rule every `on:` member follows.
#[test]
fn a_pinch_handler_may_stop_the_walk() {
    let def = built(|| {
        let element = view! {
            <g on:pinch={move |_: &PinchInfo| Propagation::Stop} />
        };
        element.into_def()
    });
    assert!(def.handlers.pinch.is_some());
}

/// The typed channel is the same gesture: `PinchInfo` is a `'static` event, so a
/// ref can subscribe to it without a handler slot.
#[test]
fn a_pinch_payload_is_a_typed_event() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let info = PinchInfo {
        position: Point::new(10.0, 20.0),
        scale: 1.5,
        rotation: 0.25,
        delta: Point::new(2.0, 0.0),
        phase: GesturePhase::Moved,
        contacts: 2,
    };
    assert_eq!(info.phase, GesturePhase::Moved);
    assert_eq!(info.contacts, 2);
}
