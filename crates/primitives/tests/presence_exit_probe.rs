// Responsibility: Pins `use_exit` — a component declares how long its own departure lasts, the tree
// keeps it mounted for exactly that long, and the clock it paints itself with advances while it goes.

//! The call site used to own a departure: `exit=` is written by whoever holds the element, so a card
//! that animates itself out could not say so from inside its own body. `use_exit(Transition)` is that
//! claim from the component's side — a *lifetime*, not a trajectory — and the two halves this probe
//! holds are that the removal waits for it and that the component sees it happen.

use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    /// Every opacity the panel's own binding computed, in order.
    static PAINTS: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
}

use riode_core::anim::Transition;
use riode_core::dsl::{ChildSegment, Element, ContainerDef, IntoElement};
use riode_core::foundation::{Key, Position, Size, Sizing, Transform};
use riode_core::reactive::Signal;
use riode_core::runtime::Engine;
use riode_primitives_macros::view;
use riode_macros::component;

mod panel {
    use super::*;

    /// A quarter of a second, declared by the component and painted from its own clock.
    #[component]
    pub fn Panel() -> impl IntoElement {
        let exit = riode_core::dsl::presence::use_exit(Transition::ease(0.25));
        let painted = move || {
            let opacity = 1.0 - exit.progress().get();
            PAINTS.with(|log| log.borrow_mut().push(opacity));
            opacity
        };
        view! {
            <g key="panel" w=100.0 h=40.0 opacity={painted} />
        }
    }
}

mod blocked {
    use super::*;

    /// The same quarter second, asking for the deferred swap instead.
    #[component]
    pub fn Gate() -> impl IntoElement {
        let exit = riode_core::dsl::presence::use_exit_block(Transition::ease(0.25));
        let painted = move || 1.0 - exit.progress().get();
        view! {
            <g key="blocked" w=100.0 h=40.0 opacity={painted} />
        }
    }
}

use blocked::GateProps;
use panel::PanelProps;

/// The page: a box the full size of the window, whose children are the signal's answer.
fn box_def(key: Option<&str>, children: Vec<ChildSegment>) -> ContainerDef {
    ContainerDef {
        camera: None,
        placement: riode_core::dsl::placement::Placement { position: Position::Flow, reserve: false, anchor: None, ..Default::default() },
        self_align: None,
        self_justify: None,
        sharing: Default::default(),
        slot: Default::default(),
        #[cfg(feature = "devtools")]
        props: Vec::new(),
        key: key.map(Key::from),
        providers: Vec::new(),
        core: Default::default(),
        width: Some(Sizing::of(Size::Fixed(240.0))),
        height: Some(Sizing::of(Size::Fixed(200.0))),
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
        accessibility: riode_core::a11y::Accessibility::default(),
        handlers: Default::default(),
        element_ref: None,
        portal_ref: None,
        bindings: Default::default(),
        child_segments: children,
        axes: None,
    }
}

fn page() -> (Engine, Signal<bool>) {
    let mut engine = Engine::headless(240, 200);
    let open = engine.signal(true);
    let watched = open;
    let children = vec![ChildSegment::Dynamic(Rc::new(move || {
        if watched.get() {
            vec![IntoElement::into_element(view! { <Panel /> })]
        } else {
            vec![]
        }
    }))];
    let mut def = box_def(None, children.clone());
    def.bindings = riode_core::tree::binding::DynamicBindings {
        children: Some(children),
        ..Default::default()
    };
    engine.mount(Element::new(def));
    engine.frame();
    (engine, open)
}

#[test]
fn a_removed_component_waits_for_its_own_departure() {
    PAINTS.with(|log| log.borrow_mut().clear());
    let (mut engine, open) = page();
    assert!(engine.rect(Key::from("panel")).is_some(), "mounted");

    open.set(false);
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert!(
        engine.rect(Key::from("panel")).is_some(),
        "kept mounted: the component declared a departure, not an immediate purge"
    );

    // Halfway through: the component's own binding has painted something between "all there" and
    // "gone", which is the whole point of the clock being readable from inside the body.
    for _ in 0..7 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    let midway = PAINTS.with(|log| log.borrow().clone());
    assert!(
        midway.iter().any(|opacity| *opacity > 0.05 && *opacity < 0.95),
        "the departure was painted on the way out: {midway:?}"
    );

    // Past the declared 0.25 s: the clock has run out and the box is gone.
    for _ in 0..24 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    assert!(
        engine.rect(Key::from("panel")).is_none(),
        "purged when the component's own clock landed"
    );
}


#[test]
fn a_blocking_departure_holds_the_swap_until_it_lands() {
    // The other half of the hook: the replacement does not mount beside the leaver, it mounts
    // instead of it. `use_exit_block` is the only spelling that says so.
    let mut engine = Engine::headless(240, 200);
    let open = engine.signal(true);
    let watched = open;
    let children = vec![ChildSegment::Dynamic(Rc::new(move || {
        if watched.get() {
            vec![IntoElement::into_element(view! { <Gate /> })]
        } else {
            vec![IntoElement::into_element(view! { <g key="next" w=60.0 h=20.0 /> })]
        }
    }))];
    let mut def = box_def(None, children.clone());
    def.bindings = riode_core::tree::binding::DynamicBindings {
        children: Some(children),
        ..Default::default()
    };
    engine.mount(Element::new(def));
    engine.frame();
    assert!(engine.rect(Key::from("blocked")).is_some(), "mounted");

    open.set(false);
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert!(
        engine.rect(Key::from("blocked")).is_some(),
        "the leaver is still here"
    );
    assert!(
        engine.rect(Key::from("next")).is_none(),
        "and the replacement is not: the swap waits for the departure"
    );

    // Past the declared 0.25 s: the leaver is gone and the replacement took its place.
    for _ in 0..24 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    assert!(
        engine.rect(Key::from("blocked")).is_none(),
        "the leaver left"
    );
    assert!(
        engine.rect(Key::from("next")).is_some(),
        "the held swap was released the frame the clock landed"
    );
}
