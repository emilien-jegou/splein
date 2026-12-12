// Responsibility: Proof that declining the keyboard is structural — the handler is not registered,
// so there is no arm of the table running for an enclosing view or the app's own binding to outrun.

use super::imports::*;
use super::*;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::foundation::Direction;
use riode_core::reactive::{ReactiveRuntime, Signal};
use std::cell::RefCell;
use std::rc::Rc;

fn viewport(keybinds: bool) -> riode_core::dsl::container_def::ContainerDef {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let channel = |direction| ScrollAxisChannel {
        direction,
        offset: Signal::new(Rc::clone(&runtime), 0.0),
        max: Signal::new(Rc::clone(&runtime), 0.0),
        velocity: Signal::new(Rc::clone(&runtime), 0.0),
        motion: Rc::new(RefCell::new(ScrollMotion::new(100.0))),
    };
    scroll_viewport_group(
        group().scroll(ScrollAxis::Vertical),
        ScrollAxes::Y,
        ElementRef::new(Rc::clone(&runtime)),
        &channel(Direction::Horizontal),
        &channel(Direction::Vertical),
        &Rc::new(ScrollGesture::new()),
        &ElementRef::new(Rc::clone(&runtime)),
        ScrollThumbs::new(
            (
                Signal::new(Rc::clone(&runtime), 0.0),
                Signal::new(Rc::clone(&runtime), 0.0),
            ),
            (
                Signal::new(Rc::clone(&runtime), 0.0),
                Signal::new(Rc::clone(&runtime), 0.0),
            ),
        ),
        TrackClick::Page,
        true,
        &ElementRef::new(Rc::clone(&runtime)),
        ScrollSnap::None,
        0.0,
        Vec::new(),
        ScrollerStyle::Overlay,
        keybinds,
    )
    .into_def()
}

#[test]
fn a_viewport_that_declines_the_keyboard_registers_no_key_handler() {
    assert!(
        viewport(true).handlers.key_slot(false).is_some(),
        "a plain viewport stopped answering the keyboard"
    );
    assert!(
        !viewport(false).handlers.key_slot(false).is_some(),
        "`no-keybinds` registered a handler anyway"
    );
    // And the other slots are untouched: declining one input is not declining the viewport.
    assert!(viewport(false).handlers.wheel.is_some());
}
