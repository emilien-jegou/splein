// Responsibility: Proof that a box whose size does not read its content is the layout boundary for what is inside it.

//! The rule this file pins was wrong in a way only a measurement could show: a keystroke inside a
//! `w="fill" h=260` card relaid out the entire document — 8 000 rows, 5.6 ms, 8 002 layout visits —
//! because boundary selection demanded *both* axes stated (`is_layout_boundary`), and a card that
//! fills its parent's width states neither. Nothing inside such a box can change its size, so it is
//! exactly what a boundary means, and the two readings of "definite size" now agree: propagation
//! stops at a parent that does not measure content, and boundary selection picks the same node.

use super::super::a11y::Accessibility;
use super::super::dsl::{ChildSegment, ContainerDef, Element};
use super::super::foundation::{Key, Size, Sizing, Transform};
use super::boundary::find_layout_boundary;
use super::Engine;

fn boxed(key: &str, width: Option<Sizing>, height: Option<Sizing>, children: Vec<Element>) -> Element {
    Element::new(ContainerDef {
        camera: None,
        placement: Default::default(),
        self_align: None,
        self_justify: None,
        sharing: Default::default(),
        slot: Default::default(),
        #[cfg(feature = "devtools")]
        props: Vec::new(),
        key: Some(Key::new(key)),
        providers: Vec::new(),
        core: Default::default(),
        width,
        height,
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
        accessibility: Accessibility::default(),
        handlers: Default::default(),
        element_ref: None,
        portal_ref: None,
        bindings: Default::default(),
        child_segments: if children.is_empty() {
            Vec::new()
        } else {
            vec![ChildSegment::Static(children)]
        },
        axes: None,
    })
}

/// The shape the edit workload has: a page, a card that fills the width and states its height, an
/// auto-sized run inside it, and a list that must not be touched by a change in that run.
fn page() -> Element {
    let run = boxed("body", None, None, Vec::new());
    let card = boxed(
        "card",
        Some(Sizing::of(Size::Fill { weight: 1 })),
        Some(Sizing::of(Size::Fixed(260.0))),
        vec![run],
    );
    let rows = (0..8)
        .map(|index| {
            boxed(
                &format!("row-{index}"),
                Some(Sizing::of(Size::Fill { weight: 1 })),
                Some(Sizing::of(Size::Fixed(26.0))),
                Vec::new(),
            )
        })
        .collect();
    boxed(
        "page",
        Some(Sizing::of(Size::Fill { weight: 1 })),
        Some(Sizing::of(Size::Fill { weight: 1 })),
        std::iter::once(card)
            .chain(std::iter::once(boxed(
                "list",
                Some(Sizing::of(Size::Fill { weight: 1 })),
                Some(Sizing::of(Size::Fill { weight: 1 })),
                rows,
            )))
            .collect(),
    )
}

/// A change inside the card is contained by the card, not by the document.
#[test]
#[ntest::timeout(30_000)]
fn a_sized_box_is_the_layout_boundary_for_what_is_inside_it() {
    let mut engine = Engine::headless(400, 300);
    engine.mount(page());
    engine.advance(1.0 / 60.0);
    engine.frame();

    let (boundary, card, root) = engine.with_arena(|arena, root| {
        let body = arena.node_for_key(&Key::from("body")).expect("the run mounted");
        let card = arena.node_for_key(&Key::from("card")).expect("the card mounted");
        (find_layout_boundary(arena, root, body), card, root)
    });

    assert_ne!(boundary, root, "a keystroke in the card must not relayout the page");
    assert_eq!(
        boundary, card,
        "the nearest box whose size does not read its content is the boundary: the card fills its \
         parent's width and states its height, so nothing inside it can move it"
    );
}

/// A box that measures its content is not a boundary: the change can move it, so the climb goes on.
#[test]
#[ntest::timeout(30_000)]
fn a_content_sized_box_is_not_a_boundary() {
    let run = boxed("deep", None, None, Vec::new());
    // Neither axis stated: this box takes its content's size, so laying it out alone would leave
    // its parent's box stale.
    let fit = boxed("fit", None, None, vec![run]);
    let root_el = boxed(
        "page",
        Some(Sizing::of(Size::Fixed(400.0))),
        Some(Sizing::of(Size::Fixed(300.0))),
        vec![fit],
    );

    let mut engine = Engine::headless(400, 300);
    engine.mount(root_el);
    engine.advance(1.0 / 60.0);
    engine.frame();

    let (boundary, page, deep) = engine.with_arena(|arena, root| {
        let deep = arena.node_for_key(&Key::from("deep")).expect("the run mounted");
        let page = arena.node_for_key(&Key::from("page")).expect("the page mounted");
        (find_layout_boundary(arena, root, deep), page, deep)
    });

    assert_eq!(
        boundary, page,
        "an auto-sized box cannot contain a change: the climb must reach the page"
    );
    assert!(engine.rect(Key::from("deep")).is_some(), "and the run is placed");
    let _ = deep;
}
