// Single responsibility: Tests for the A3 scale compensation — a size change
// between layouts renders as a spring-settling scale, never as a re-layout.

#[cfg(test)]
mod flip_scale_tests {
    use super::super::flip::{use_layout, use_ref};
    use super::super::imports::{
        Cx, Engine, FrameReport, Key, Position, Size, Sizing, Spring, Transform,
    };
    use super::super::{ChildSegment, ContainerDef, Element, ElementRef};
    use std::rc::Rc;

    fn row(key: &'static str, w: f32, h: f32, target: Option<ElementRef>) -> Element {
        Element::new(ContainerDef {
            camera: None,
            placement: Default::default(),
            self_align: None,
            self_justify: None,
            sharing: Default::default(),
            slot: Default::default(),
            #[cfg(feature = "devtools")]
            props: Vec::new(),
            key: Some(Key::from(key)),
            providers: Vec::new(),
            core: Default::default(),
            width: Some(Sizing::of(Size::Fixed(w))),
            height: Some(Sizing::of(Size::Fixed(h))),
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
            element_ref: target,
            portal_ref: None,
            bindings: Default::default(),
            child_segments: Vec::new(),
            axes: None,
        })
    }

    fn column_root(segments: Vec<ChildSegment>) -> Element {
        let bindings = crate::tree::binding::DynamicBindings {
            children: Some(segments.clone()),
            ..Default::default()
        };
        Element::new(ContainerDef {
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
        })
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn a_resize_seeds_a_scale_that_settles_to_identity() {
        let mut engine = Engine::headless(400, 300);
        let grow = engine.signal(false);
        let transform = engine.signal(Transform::IDENTITY);

        let segments = vec![ChildSegment::Dynamic(Rc::new(move || {
            let cx = Cx::expect_current();
            let grow = grow.clone();
            let transform = transform.clone();
            cx.enter_keyed("row", move || {
                let target = use_ref();
                let (t, _handle) = use_layout(target.clone(), Spring::snappy());
                t.watch(move |v| transform.set(*v));
                let (w, h) = if grow.get() {
                    (200.0, 150.0)
                } else {
                    (100.0, 100.0)
                };
                vec![row("row", w, h, Some(target))]
            })
        }))];
        engine.mount(column_root(segments));
        engine.advance(1.0 / 60.0);
        let FrameReport { .. } = engine.frame();

        grow.set(true);
        engine.advance(1.0 / 60.0);
        let FrameReport { .. } = engine.frame();

        let seeded = transform.get();
        assert!(
            (seeded.a - 1.0).abs() > 0.01 || (seeded.d - 1.0).abs() > 0.01,
            "the resize seeded a scale compensation: {:?}",
            seeded
        );

        // The springs grow the scale home to exactly 1.0.
        for _ in 0..600 {
            engine.advance(1.0 / 60.0);
            engine.frame();
            let t = transform.get();
            if t.a == 1.0 && t.d == 1.0 {
                return;
            }
        }
        panic!("the scale never settled to identity: {:?}", transform.get());
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn a_sub_epsilon_resize_is_not_scaled() {
        let mut engine = Engine::headless(400, 300);
        let jiggle = engine.signal(false);
        let transform = engine.signal(Transform::IDENTITY);

        let segments = vec![ChildSegment::Dynamic(Rc::new(move || {
            let cx = Cx::expect_current();
            let jiggle = jiggle.clone();
            let transform = transform.clone();
            cx.enter_keyed("row", move || {
                let target = use_ref();
                let (t, _handle) = use_layout(target.clone(), Spring::snappy());
                t.watch(move |v| transform.set(*v));
                // Half a pixel: under SCALE_EPSILON as a ratio on a 100px box.
                let w = if jiggle.get() { 100.4 } else { 100.0 };
                vec![row("row", w, 100.0, Some(target))]
            })
        }))];
        engine.mount(column_root(segments));
        engine.advance(1.0 / 60.0);
        let FrameReport { .. } = engine.frame();

        jiggle.set(true);
        engine.advance(1.0 / 60.0);
        let FrameReport { .. } = engine.frame();

        let t = transform.get();
        assert!(
            t.a == 1.0 && t.d == 1.0,
            "fractional jitter must not scale: {:?}",
            t
        );
    }
}
