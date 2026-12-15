// Responsibility: Tests typed-event listener precedence during input propagation.

use super::*;

fn install_typed<T: 'static>(
    arena: &mut TreeArena,
    id: NodeId,
    verdict: Propagation,
) -> Rc<RefCell<u32>> {
    let hits = Rc::new(RefCell::new(0));
    let counter = Rc::clone(&hits);
    let listeners = TypedListeners::default();
    listeners.on::<T>(move |_: &T| {
        *counter.borrow_mut() += 1;
        verdict
    });
    arena.get_mut(id).state.input.typed = listeners;
    hits
}

#[test]
fn a_typed_wheel_listener_claims_the_wheel() {
    let (mut arena, root, inner) = nested_boxes();
    let inner_hits = Rc::new(RefCell::new(0));
    install_wheel(&mut arena, inner, Propagation::Stop, Rc::clone(&inner_hits));
    let typed = install_typed::<WheelInfo>(&mut arena, root, Propagation::Stop);

    let mut router = PointerRouter::new();
    let handled = router.dispatch_wheel(&mut arena, root, &wheel_at(50.0, 50.0));

    assert!(handled, "a claimed wheel is handled");
    assert_eq!(*typed.borrow(), 1, "the listener saw it");
    assert_eq!(
        *inner_hits.borrow(),
        0,
        "and the wheel slot never ran: the typed walk goes first"
    );
}

#[test]
fn a_typed_pointer_listener_claims_the_press() {
    let (mut arena, root, inner) = nested_boxes();
    let down_hits = Rc::new(RefCell::new(0));
    let handler = {
        let down_hits = Rc::clone(&down_hits);
        move |_: &PointerEvent| {
            *down_hits.borrow_mut() += 1;
            Propagation::Bubble
        }
    };
    arena.get_mut(inner).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        pointer_down: Handler::new(handler),
        ..Default::default()
    });
    let typed = install_typed::<PointerEvent>(&mut arena, root, Propagation::Stop);

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &press_at(50.0, 50.0));

    assert_eq!(*typed.borrow(), 1, "the typed listener saw the press");
    assert_eq!(*down_hits.borrow(), 0, "the `pointer_down` slot never ran");
}

#[test]
fn a_bubbling_typed_pointer_listener_leaves_the_press_to_the_slot() {
    let (mut arena, root, inner) = nested_boxes();
    let down_hits = Rc::new(RefCell::new(0));
    let handler = {
        let down_hits = Rc::clone(&down_hits);
        move |_: &PointerEvent| {
            *down_hits.borrow_mut() += 1;
            Propagation::Bubble
        }
    };
    arena.get_mut(inner).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        pointer_down: Handler::new(handler),
        ..Default::default()
    });
    install_typed::<PointerEvent>(&mut arena, root, Propagation::Bubble);

    let mut router = PointerRouter::new();
    router.dispatch(&mut arena, root, &press_at(50.0, 50.0));

    assert_eq!(*down_hits.borrow(), 1, "observing is not claiming");
}

fn press_at(x: f32, y: f32) -> PointerEvent {
    PointerEvent {
        kind: crate::input::PointerKind::Mouse,
        force: None,
        position: Point::new(x, y),
        button: PointerButton::Primary,
        phase: PointerPhase::Down,
        id: super::super::event::PointerId::PRIMARY,
        click_count: 0,
        shift: false,
        alt: false,
        ctrl: false,
        meta: false,
    }
}
