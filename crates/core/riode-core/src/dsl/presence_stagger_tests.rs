// Responsibility: Proof that `enter="… stagger 0.04"` on the element is the same
// spacing the `Stagger` builder computes — the index is the engine's, not the author's.

use super::super::imports::ChildSegment;
use super::super::imports::{Engine, Position, Transform};
use super::*;

/// A row that enters with the given declaration, keyed by its index so the
/// test can read it back.
fn entering_row(index: usize, declaration: &ExitDeclaration) -> Element {
    Element::new(crate::dsl::ContainerDef {
        camera: None,
        placement: Default::default(),
        self_align: None,
        self_justify: None,
        sharing: Default::default(),
        slot: Default::default(),
        #[cfg(feature = "devtools")]
        props: Vec::new(),
        key: Some(Key::from(format!("row{index}"))),
        providers: Vec::new(),
        core: Default::default(),
        width: Some(crate::foundation::Sizing::of(
            crate::foundation::Size::Fixed(100.0),
        )),
        height: Some(crate::foundation::Sizing::of(
            crate::foundation::Size::Fixed(20.0),
        )),
        transform: Transform::IDENTITY,
        paint: Default::default(),
        layout: Default::default(),
        padding: Default::default(),
        clip: Default::default(),
        is_overlay: false,
        has_layer: false,
        scrollable: false,
        overscroll: 0.0,
        enter: Some(declaration.clone()),
        scroll_timeline: None,
        layout_id: None,
        layout_motion: None,
        exit: None,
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
    })
}

/// The element-site spelling is the whole story: `enter="opacity 0 stagger 0.04"`
/// inside a `for` needs no index handed to it, because the engine applies the
/// delay by child index. This pins that the spacing is exactly `Stagger`'s.
#[test]
fn the_element_site_stagger_is_one_offset_per_child_index() {
    let declaration = ExitDeclaration::parse("opacity 0 stagger 0.04", Transition::ease(0.2))
        .expect("the phase grammar takes the stagger word");
    assert_eq!(declaration.stagger, Some(0.04));

    let mut engine = Engine::headless(400, 300);
    let rows = declaration.clone();
    let segments = vec![ChildSegment::Dynamic(Rc::new(move || {
        (0..5).map(|index| entering_row(index, &rows)).collect()
    }))];
    let bindings = crate::tree::binding::DynamicBindings {
        children: Some(segments.clone()),
        ..Default::default()
    };
    let root = Element::new(crate::dsl::ContainerDef {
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
        width: Some(crate::foundation::Sizing::of(
            crate::foundation::Size::Fixed(400.0),
        )),
        height: Some(crate::foundation::Sizing::of(
            crate::foundation::Size::Fixed(300.0),
        )),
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
        child_segments: segments,
        bindings,
        axes: None,
    });
    engine.mount(root);
    engine.frame();

    // The first frame may already have advanced the presence step by one
    // quantum, and it advances every run by the same amount — so the spacing
    // is the difference from the first row, not the absolute elapsed time.
    let elapsed = |index: usize| -> f32 {
        let id = engine
            .nodes()
            .id(Key::from(format!("row{index}")))
            .unwrap_or_else(|| panic!("row{index} did not mount"));
        engine
            .nodes()
            .with_arena(|arena, _root| {
                arena
                    .get(id)
                    .state
                    .core
                    .entering
                    .as_ref()
                    .map(|run| run.elapsed)
            })
            .unwrap_or_else(|| panic!("row{index} is not entering"))
    };
    let base = elapsed(0);
    let stagger = crate::anim::Stagger::new(5, 0.04);
    for index in 0..5 {
        let delay = base - elapsed(index);
        assert!(
            (delay - stagger.offset(index)).abs() < 1e-5,
            "row {index} waits {delay}s, Stagger says {}",
            stagger.offset(index)
        );
    }
    assert_eq!(base - elapsed(4), 0.16, "the run spans four steps");
}
