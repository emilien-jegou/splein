// Responsibility: Tests swipe recognition and cancellation routing.

use super::*;

fn install_swipe(arena: &mut TreeArena, id: NodeId, hits: Rc<RefCell<Vec<SwipeInfo>>>) {
    let handler = move |info: &SwipeInfo| {
        hits.borrow_mut().push(*info);
    };
    arena.get_mut(id).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        pointer_down: Handler::new(move |_: &PointerEvent| {}),
        swipe: Handler::new(handler),
        ..Default::default()
    });
}

#[test]
fn a_flick_fires_one_swipe_and_a_slow_drag_fires_none() {
    let (mut arena, root, _left, _right) = two_rows();
    let swipes: Rc<RefCell<Vec<SwipeInfo>>> = Rc::new(RefCell::new(Vec::new()));
    install_swipe(&mut arena, root, Rc::clone(&swipes));

    let mut router = PointerRouter::new();
    router.dispatch(
        &mut arena,
        root,
        &press_event(0, PointerPhase::Down, 20.0, 100.0),
    );
    // 200 px in 0.02 s, in steps: 10 000 px/s, unmistakably thrown.
    router.advance_clock(0.02);
    router.dispatch(
        &mut arena,
        root,
        &press_event(0, PointerPhase::Drag, 120.0, 100.0),
    );
    router.advance_clock(0.02);
    router.dispatch(
        &mut arena,
        root,
        &press_event(0, PointerPhase::Drag, 220.0, 100.0),
    );
    router.advance_clock(0.02);
    router.dispatch(
        &mut arena,
        root,
        &press_event(0, PointerPhase::Up, 220.0, 100.0),
    );

    let seen = swipes.borrow().clone();
    assert_eq!(seen.len(), 1, "one throw, one swipe: {seen:?}");
    assert_eq!(
        seen[0].direction,
        super::super::event::SwipeDirection::Right
    );
    assert_eq!(seen[0].contacts, 1);

    // The same travel, slowly, is a drag that lands where it was put.
    swipes.borrow_mut().clear();
    let mut router = PointerRouter::new();
    router.dispatch(
        &mut arena,
        root,
        &press_event(0, PointerPhase::Down, 20.0, 100.0),
    );
    for _ in 0..20 {
        router.advance_clock(0.1);
        router.dispatch(
            &mut arena,
            root,
            &press_event(0, PointerPhase::Drag, 40.0, 100.0),
        );
    }
    router.advance_clock(0.1);
    router.dispatch(
        &mut arena,
        root,
        &press_event(0, PointerPhase::Up, 40.0, 100.0),
    );
    assert!(swipes.borrow().is_empty(), "a slow drag is not a swipe");
}

fn install_cancel(arena: &mut TreeArena, id: NodeId, hits: Rc<RefCell<Vec<CancelInfo>>>) {
    let handler = move |info: &CancelInfo| {
        hits.borrow_mut().push(*info);
    };
    arena.get_mut(id).state.input.handlers = NodeHandlers::from_store(HandlerSet {
        pointer_down: Handler::new(move |_: &PointerEvent| {}),
        pointer_cancel: Handler::new(handler),
        ..Default::default()
    });
}

#[test]
fn an_abandoned_drag_is_reported_to_the_chain_that_held_it() {
    let (mut arena, root, _left, _right) = two_rows();
    let cancels: Rc<RefCell<Vec<CancelInfo>>> = Rc::new(RefCell::new(Vec::new()));
    install_cancel(&mut arena, root, Rc::clone(&cancels));

    let mut router = PointerRouter::new();
    router.dispatch(
        &mut arena,
        root,
        &press_event(0, PointerPhase::Down, 30.0, 100.0),
    );
    router.advance_clock(0.02);
    router.dispatch(
        &mut arena,
        root,
        &press_event(0, PointerPhase::Drag, 30.0, 140.0),
    );

    let handled = router.cancel_gesture(&mut arena);
    let seen = cancels.borrow().clone();
    assert!(handled, "somebody heard it");
    assert_eq!(seen.len(), 1, "one report for one abandoned gesture");
    assert_eq!(seen[0].position, Point::new(30.0, 140.0));
    assert!(!router.is_dragging(), "and the drag is gone");
}

#[test]
fn an_abandoned_pinch_reports_its_cancellation_before_the_press() {
    let (mut arena, root, left, right) = two_rows();
    let pinches: Rc<RefCell<Vec<PinchInfo>>> = Rc::new(RefCell::new(Vec::new()));
    let cancels: Rc<RefCell<Vec<CancelInfo>>> = Rc::new(RefCell::new(Vec::new()));
    // One store per node: a second `install_*` on the same node would replace the
    // handlers the first one set, which is exactly the bug this test would hide.
    {
        let pinch_hits = Rc::clone(&pinches);
        let cancel_hits = Rc::clone(&cancels);
        arena.get_mut(root).state.input.handlers = NodeHandlers::from_store(HandlerSet {
            pinch: Handler::new(move |info: &PinchInfo| pinch_hits.borrow_mut().push(*info)),
            pointer_cancel: Handler::new(move |info: &CancelInfo| {
                cancel_hits.borrow_mut().push(*info)
            }),
            ..Default::default()
        });
    }
    install_press_and_click(&mut arena, left, Rc::new(RefCell::new(0)));
    install_press_and_click(&mut arena, right, Rc::new(RefCell::new(0)));

    let mut router = PointerRouter::new();
    router.dispatch(
        &mut arena,
        root,
        &press_event(0, PointerPhase::Down, 50.0, 100.0),
    );
    router.dispatch(
        &mut arena,
        root,
        &press_event(1, PointerPhase::Down, 150.0, 100.0),
    );

    router.cancel_gesture(&mut arena);
    assert_eq!(
        pinches.borrow().last().map(|info| info.phase),
        Some(GesturePhase::Cancelled),
        "the geometry handler learns its gesture was taken away",
    );
    assert_eq!(cancels.borrow().len(), 1, "and so does the press");
}
