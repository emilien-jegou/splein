// Single responsibility: Tests for the `layout` hook — any rect move animates.

#[cfg(test)]
mod flip_layout_tests {
    use super::super::flip::{use_layout, use_ref};
    use super::super::imports::Cx;
    use super::super::imports::Spring;
    use super::super::imports::{Engine, FrameReport};
    use super::super::imports::{Key, Position, Size, Sizing, Transform};
    use super::super::{ChildSegment, ContainerDef, Element};
    use std::rc::Rc;

    #[test]
    #[ntest::timeout(30_000)]
    fn a_rect_move_animates_back_to_rest() {
        let mut engine = Engine::headless(400, 300);
        let go_right = engine.signal(false);
        let moved = engine.signal(Transform::IDENTITY);
        let seen = moved;

        let segments = vec![ChildSegment::Dynamic(Rc::new(move || {
            // Keyed scope: the cell and the post-layout callback recall.
            let cx = Cx::expect_current();
            let go = go_right;
            let seen = seen;
            cx.enter_keyed("row", move || {
                let target = use_ref();
                let (transform, _handle) = use_layout(target.clone(), Spring::snappy());
                transform.watch(move |t| seen.set(*t));
                // The move: a spacer above the row grows, so layout pushes the row down.
                let spacer = Element::new(ContainerDef {
                    camera: None,
                    placement: Default::default(),
                    self_align: None,
                    self_justify: None,
                    sharing: Default::default(),
                    slot: Default::default(),
                    #[cfg(feature = "devtools")]
                    props: Vec::new(),
                    key: Some(Key::from("spacer")),
                    providers: Vec::new(),
                    core: Default::default(),
                    width: Some(Sizing::of(Size::Fixed(0.0))),
                    height: Some(Sizing::of(Size::Fixed(if go.get() { 100.0 } else { 0.0 }))),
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
                    activation: Default::default(),
                    cursor: None,
                    accessibility: crate::a11y::Accessibility::default(),
                    handlers: Default::default(),
                    element_ref: None,
                    portal_ref: None,
                    bindings: Default::default(),
                    child_segments: Vec::new(),
                    axes: None,
                });
                vec![
                    spacer,
                    Element::new(ContainerDef {
                        camera: None,
                        placement: Default::default(),
                        self_align: None,
                        self_justify: None,
                        sharing: Default::default(),
                        slot: Default::default(),
                        #[cfg(feature = "devtools")]
                        props: Vec::new(),
                        key: Some(Key::from("row")),
                        providers: Vec::new(),
                        core: Default::default(),
                        width: Some(Sizing::of(Size::Fixed(100.0))),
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
                        activation: Default::default(),
                        cursor: None,
                        accessibility: crate::a11y::Accessibility::default(),
                        handlers: Default::default(),
                        element_ref: Some(target),
                        portal_ref: None,
                        bindings: Default::default(),
                        child_segments: Vec::new(),
                        axes: None,
                    }),
                ]
            })
        }))];
        let bindings = crate::tree::binding::DynamicBindings {
            children: Some(segments.clone()),
            ..Default::default()
        };
        let root = Element::new(ContainerDef {
            camera: None,
            placement: Default::default(),
            self_align: None,
            self_justify: None,
            sharing: Default::default(),
            slot: Default::default(),
            #[cfg(feature = "devtools")]
            props: Vec::new(),
            key: None,
            providers: Vec::new(),
            core: Default::default(),
            width: Some(Sizing::of(Size::Fixed(400.0))),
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
            activation: Default::default(),
            cursor: None,
            accessibility: crate::a11y::Accessibility::default(),
            handlers: Default::default(),
            element_ref: None,
            portal_ref: None,
            child_segments: segments,
            bindings,
            axes: None,
        });
        engine.mount(root);
        engine.advance(1.0 / 60.0);
        let FrameReport { .. } = engine.frame();

        go_right.set(true);
        engine.advance(1.0 / 60.0);
        let FrameReport { .. } = engine.frame();
        let _ = (
            engine.rect(Key::from("spacer")),
            engine.absolute_rect(Key::from("row")),
        );
        assert!(
            moved.get().ty != 0.0 || moved.get().tx != 0.0,
            "the move armed an offset: {:?}",
            moved.get()
        );
        // The spring decays the offset home.
        for _ in 0..600 {
            engine.advance(1.0 / 60.0);
            engine.frame();
            if moved.get().tx == 0.0 && moved.get().ty == 0.0 {
                return;
            }
        }
        panic!("the offset never settled: {:?}", moved.get());
    }
}
