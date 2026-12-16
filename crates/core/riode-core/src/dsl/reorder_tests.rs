// Responsibility: Tests for the reorder state machine — grab, drag-by-
// measurement, move commits, revision bump, and the on:reorder fire.

#[cfg(test)]
mod reorder_tests {
    use super::super::flip::use_ref;
    use super::super::imports::*;
    use super::super::reorder::{ReorderMove, ReorderState};
    use super::super::{ChildSegment, ContainerDef, Element};
    use std::cell::RefCell;
    use std::rc::Rc;

    const LABELS: [&str; 3] = ["a", "b", "c"];

    fn list_element(state: &Rc<ReorderState>, rows: Vec<Element>) -> Element {
        Element::new(ContainerDef {
            camera: None,
            placement: Default::default(),
            self_align: None,
            self_justify: None,
            sharing: Default::default(),
            slot: Default::default(),
            #[cfg(feature = "devtools")]
            props: Vec::new(),
            key: Some(Key::from("list")),
            providers: Vec::new(),
            core: Default::default(),
            width: Some(Sizing::of(Size::Fixed(300.0))),
            height: Some(Sizing::of(Size::Fixed(300.0))),
            transform: Transform::IDENTITY,
            paint: Default::default(),
            layout: crate::foundation::LayoutConfig::new(
                crate::foundation::Direction::Vertical,
                Default::default(),
                Default::default(),
            ),
            padding: Default::default(),
            clip: Default::default(),
            is_overlay: false,
            has_layer: false,
            scrollable: false,
            overscroll: 0.0,
            enter: None,
            exit: None,
            scroll_timeline: None,
            layout_id: None,
            layout_motion: None,
            isolate_children: false,
            disabled: false,
            selected: false,
            aspect_ratio: None,
            presence: Default::default(),
            visible: true,
            hit_test: Default::default(),
            cursor: None,
            accessibility: crate::a11y::Accessibility::default(),
            handlers: Default::default(),
            element_ref: Some(state.list.clone()),
            portal_ref: None,
            child_segments: vec![ChildSegment::Static(rows)],
            bindings: Default::default(),
            axes: None,
        })
    }

    fn row_element(label: &'static str) -> Element {
        Element::new(ContainerDef {
            camera: None,
            placement: Default::default(),
            self_align: None,
            self_justify: None,
            sharing: Default::default(),
            slot: Default::default(),
            #[cfg(feature = "devtools")]
            props: Vec::new(),
            key: Some(Key::from(label)),
            providers: Vec::new(),
            core: Default::default(),
            width: Some(Sizing::of(Size::Fixed(300.0))),
            height: Some(Sizing::of(Size::Fixed(100.0))),
            transform: Transform::IDENTITY,
            paint: Default::default(),
            layout: Default::default(),
            padding: Default::default(),
            clip: Default::default(),
            is_overlay: false,
            has_layer: false,
            scrollable: false,
            overscroll: 0.0,
            enter: None,
            exit: None,
            scroll_timeline: None,
            layout_id: None,
            layout_motion: None,
            isolate_children: false,
            disabled: false,
            selected: false,
            aspect_ratio: None,
            presence: Default::default(),
            visible: true,
            hit_test: Default::default(),
            cursor: None,
            accessibility: crate::a11y::Accessibility::default(),
            handlers: Default::default(),
            element_ref: None,
            portal_ref: None,
            child_segments: Vec::new(),
            bindings: Default::default(),
            axes: None,
        })
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn a_drag_past_a_slot_moves_the_row_and_fires_on_reorder() {
        let mut engine = Engine::headless(400, 400);
        let order = engine.signal(vec!["a".to_string(), "b".to_string(), "c".to_string()]);
        let state = engine.cx().enter_keyed("page", || {
            let list_ref = use_ref();
            ReorderState::new(list_ref, order)
        });
        let moves = Rc::new(RefCell::new(Vec::new()));
        state.on_reorder({
            let moves = Rc::clone(&moves);
            move |m: ReorderMove| moves.borrow_mut().push(m)
        });
        engine.mount(list_element(&state, LABELS.map(row_element).to_vec()));
        engine.advance(1.0 / 60.0);
        let FrameReport { .. } = engine.frame();

        assert!(
            state.slots().len() == 3,
            "slots measured: {:?}",
            state.slots()
        );
        assert_eq!(state.slot_of("b"), 1);

        // Grab "b" at its centre, drag it past "c".
        state.grab("b");
        eprintln!("slots before: {:?}", state.slots());
        assert_eq!(state.held.get().as_deref(), Some("b"));
        let bottom_centre = {
            let rects = state.slots();
            rects[2].y + rects[2].height * 0.5
        };
        state.drag("b", bottom_centre);
        state.release();

        assert_eq!(
            *state.order.get(),
            vec!["a".to_string(), "c".to_string(), "b".to_string()],
        );
        assert_eq!(state.revision.get(), 1);
        assert_eq!(moves.borrow().as_slice(), [ReorderMove { from: 1, to: 2 }],);
        assert_eq!(state.held.get(), None);
        assert_eq!(state.want_centre.get(), None);
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn move_row_with_equal_slots_does_nothing() {
        let mut engine = Engine::headless(400, 400);
        let order = engine.signal(vec!["a".to_string(), "b".to_string()]);
        let state = engine.cx().enter_keyed("page", || {
            let list_ref = use_ref();
            ReorderState::new(list_ref, order)
        });
        engine.mount(list_element(&state, ["a", "b"].map(row_element).to_vec()));
        engine.advance(1.0 / 60.0);
        engine.frame();
        let moves = Rc::new(RefCell::new(Vec::new()));
        state.on_reorder({
            let moves = Rc::clone(&moves);
            move |m| moves.borrow_mut().push(m)
        });
        state.move_row(1, 1);
        assert_eq!(state.revision.get(), 0, "same slot: no move, no revision");
        assert!(moves.borrow().is_empty());
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn a_keyboard_nudge_moves_the_row_with_no_pointer() {
        let mut engine = Engine::headless(400, 400);
        let order = engine.signal(vec!["a".to_string(), "b".to_string(), "c".to_string()]);
        let state = engine.cx().enter_keyed("page", || {
            let list_ref = use_ref();
            ReorderState::new(list_ref, order)
        });
        engine.mount(list_element(&state, LABELS.map(row_element).to_vec()));
        engine.advance(1.0 / 60.0);
        engine.frame();
        let moves = Rc::new(RefCell::new(Vec::new()));
        state.on_reorder({
            let moves = Rc::clone(&moves);
            move |m| moves.borrow_mut().push(m)
        });

        // No grab, no pointer: the key press names the row and the direction.
        assert_eq!(state.nudge("a", 1), Some(ReorderMove { from: 0, to: 1 }));
        assert_eq!(
            state.order.get().as_slice(),
            ["b".to_string(), "a".to_string(), "c".to_string()],
        );
        assert_eq!(state.revision.get(), 1, "the displaced rows flip");

        // The clamp is the list, so a nudge past the end is the last slot.
        assert_eq!(state.nudge("b", -5), None, "already first");
        assert_eq!(state.nudge("b", 5), Some(ReorderMove { from: 0, to: 2 }));
        assert_eq!(
            state.order.get().as_slice(),
            ["a".to_string(), "c".to_string(), "b".to_string()],
        );

        assert_eq!(state.nudge("gone", 1), None, "no such row, nothing moves");
        assert_eq!(
            moves.borrow().as_slice(),
            [
                ReorderMove { from: 0, to: 1 },
                ReorderMove { from: 0, to: 2 }
            ],
        );
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn asking_again_after_the_content_moved_commits_the_move() {
        // The edge-autoscroll case, at the level the reorder owns: a drag commits when the pointer
        // asks for a different slot, and the answer is measured against the rows' *live* boxes. When
        // the container crawls under a stationary pointer the rows move and the pointer does not, so
        // no new sample ever asks — the same question has to be asked on the frame clock, which is
        // what `reorder_autoscroll` does. This pins the asking, not the crawling.
        let mut engine = Engine::headless(400, 400);
        let order = engine.signal(vec!["b".to_string(), "c".to_string(), "d".to_string()]);
        let state = engine.cx().enter_keyed("page", || {
            let list_ref = use_ref();
            ReorderState::new(list_ref, order)
        });
        let moves = Rc::new(RefCell::new(Vec::new()));
        state.on_reorder({
            let moves = Rc::clone(&moves);
            move |m: ReorderMove| moves.borrow_mut().push(m)
        });
        engine.mount(list_element(
            &state,
            ["b", "c", "d"].map(row_element).to_vec(),
        ));
        engine.advance(1.0 / 60.0);
        engine.frame();

        state.grab("b");
        // The pointer sits in the first slot — where the held row already is — and stays there, so
        // the first measurement asks for the slot the row occupies and nothing moves.
        state.drag("b", 50.0);
        assert!(
            moves.borrow().is_empty(),
            "already in that slot: nothing moved"
        );

        // The container crawls: a row is prepended, so every box moved down under the same pointer.
        // The held row is now above what the pointer is over, and only a second measurement can tell.
        state.order.update(|rows| rows.insert(0, "a".to_string()));
        engine.mount(list_element(
            &state,
            ["a", "b", "c", "d"].map(row_element).to_vec(),
        ));
        engine.advance(1.0 / 60.0);
        engine.frame();

        let held = state.held.get().expect("still held");
        assert_eq!(state.slot_of("b"), 1, "the prepended row pushed it down");
        state.drag(&held, 50.0);
        assert_eq!(state.slot_of("b"), 0, "the held row followed the content");
        assert_eq!(
            moves.borrow().as_slice(),
            [ReorderMove { from: 1, to: 0 }],
            "one measurement was not enough; the second one is the crawl's"
        );
    }
}
