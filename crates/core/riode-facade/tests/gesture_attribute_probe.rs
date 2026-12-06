// Responsibility: Proof that `on:pinch`, `on:swipe`, `on:key-up`, `on:focus`/`on:blur` and
// a pen's hover reach the box — the namespace members the vocabulary gained, spelled in
// `view!` and stored as handlers.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use riode::prelude::*;
use riode::input::SwipeDirection;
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
        velocity: Point::new(40.0, 0.0),
        phase: GesturePhase::Moved,
        contacts: 2,
    };
    assert_eq!(info.phase, GesturePhase::Moved);
    assert_eq!(info.contacts, 2);
}

/// The swipe member, same shape: one word per event, the return type deciding.
#[test]
fn the_swipe_member_is_spelled_on_the_box() {
    let def = built(|| {
        let thrown = Rc::new(Cell::new(None::<SwipeDirection>));
        let sink = Rc::clone(&thrown);
        let element = view! {
            <g on:swipe={move |info: &SwipeInfo| sink.set(Some(info.direction))} />
        };
        element.into_def()
    });
    assert!(def.handlers.swipe.is_some(), "`on:swipe` declares the slot");
}

/// A pen in proximity: the hover payload says what is pointing, so a preview can be a
/// pen's preview without a `proximity` prop of its own.
#[test]
fn a_hover_payload_says_what_is_pointing() {
    let def = built(|| {
        let hovering = Rc::new(Cell::new(false));
        let sink = Rc::clone(&hovering);
        let element = view! {
            <g on:pointer-enter={move |h: &HoverInfo| sink.set(h.kind.is_pen())} />
        };
        element.into_def()
    });
    assert!(
        def.handlers.pointer_enter.is_some(),
        "the enter slot carries the kind, which is the whole difference a pen needs"
    );
}

/// The key release member, same shape — beside the press member, so a reader can see the
/// pair is two words rather than one with a flag.
#[test]
fn the_key_release_member_is_spelled_on_the_box() {
    let def = built(|| {
        let element = view! {
            <g
                on:key={move |_: &KeyEvent| {}}
                on:key-up={move |_: &KeyEvent| {}}
            />
        };
        element.into_def()
    });
    assert!(def.handlers.key.is_some(), "`on:key` declares the press slot");
    assert!(
        def.handlers.key_up.is_some(),
        "`on:key-up` declares the release slot, in the kebab spelling the DSL teaches"
    );
}

/// Focus and blur, the pair the router owns: two words over one payload, so a handler
/// reads the flag only when it wants to.
#[test]
fn the_focus_members_are_spelled_on_the_box() {
    let def = built(|| {
        let sink = Rc::new(Cell::new(false));
        let element = view! {
            <g
                on:focus={move |info: &FocusInfo| sink.set(info.focused)}
                on:blur={move |_: &FocusInfo| {}}
            />
        };
        element.into_def()
    });
    assert!(def.handlers.focus.is_some(), "`on:focus` declares the slot");
    assert!(def.handlers.blur.is_some(), "`on:blur` declares the slot");
}

/// A box that wants a swipe must be allowed to drag, or the flick never happens.
#[test]
fn a_swipe_makes_the_box_a_drag_target() {
    let def = built(|| {
        let element = view! { <g on:swipe={move |_: &SwipeInfo| {}} /> };
        element.into_def()
    });
    assert!(def.handlers.handles_swipe(), "the handler asks for the drag path");
    assert!(!def.handlers.handles_drag(), "and declares no drag handler of its own");
}
