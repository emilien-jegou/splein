// Single responsibility: Tests for portal ownership and footprint — teardown, a childless anchor, a refused cycle, and the marker taking no slot.

use super::imports::*;
use super::portal::portal;
use super::portal_ref::PortalRef;
use super::{ChildSegment, ContainerDef, Element, ExitDeclaration};
use std::rc::Rc;

pub(super) fn group(key: &'static str, w: f32, h: f32) -> ContainerDef {
    ContainerDef {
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
        accessibility: Accessibility::default(),
        handlers: Default::default(),
        element_ref: None,
        portal_ref: None,
        bindings: Default::default(),
        child_segments: Vec::new(),
        axes: None,
    }
}

pub(super) fn with_children(def: ContainerDef, children: Vec<Element>) -> Element {
    let mut def = def;
    def.child_segments = vec![ChildSegment::Static(children)];
    Element::new(def)
}

pub(super) fn anchored(key: &'static str, portal: PortalRef) -> ContainerDef {
    let mut anchor = group(key, 100.0, 100.0);
    anchor.portal_ref = Some(portal);
    anchor
}

pub(super) fn engine_with(root: Element) -> Engine {
    let mut engine = Engine::headless(400, 300);
    engine.mount(root);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine
}

#[test]
#[ntest::timeout(30_000)]
fn a_removed_portal_takes_its_content_with_it() {
    let portal_ref = PortalRef::new();
    let mounted = portal(
        portal_ref.clone(),
        vec![Element::new(group("portaled", 40.0, 20.0))],
    );
    let root = with_children(
        group("root", 400.0, 300.0),
        vec![
            Element::new(anchored("anchor", portal_ref.clone())),
            mounted,
        ],
    );
    let mut engine = engine_with(root);
    assert!(engine.rect(Key::from("portaled")).is_some());

    // The `<if>` around the portal went false: the marker node is gone, so
    // the content it owned goes too. The anchor stays — it is an ordinary
    // element, still declared.
    engine.mount(with_children(
        group("root", 400.0, 300.0),
        vec![Element::new(anchored("anchor", portal_ref.clone()))],
    ));
    engine.advance(1.0 / 60.0);
    engine.frame();

    assert!(
        engine.rect(Key::from("portaled")).is_none(),
        "a portal's content must die with the portal that claimed the anchor"
    );
    assert!(
        engine.rect(Key::from("anchor")).is_some(),
        "the anchor outlives the portal"
    );
}

#[test]
#[ntest::timeout(30_000)]
fn an_anchor_with_children_of_its_own_refuses_the_bind() {
    let portal_ref = PortalRef::new();
    let owned = with_children(
        anchored("anchor", portal_ref.clone()),
        vec![Element::new(group("own", 20.0, 10.0))],
    );
    let root = with_children(
        group("root", 400.0, 300.0),
        vec![
            owned,
            portal(
                portal_ref.clone(),
                vec![Element::new(group("portaled", 40.0, 20.0))],
            ),
        ],
    );
    let engine = engine_with(root);

    // Two owners of one child list would erase each other: the group's own
    // children win, and the portal never lands.
    assert!(
        engine.rect(Key::from("own")).is_some(),
        "the group's declared children must survive"
    );
    assert!(
        engine.rect(Key::from("portaled")).is_none(),
        "an anchor that declares children is not an anchor"
    );
}

#[test]
#[ntest::timeout(30_000)]
fn an_anchor_inside_its_own_portal_is_refused() {
    let portal_ref = PortalRef::new();
    // The content is an element anchored to the same handle: binding it
    // would move the anchor inside its own content, and each drain would
    // nest one level deeper.
    let root = || {
        with_children(
            group("root", 400.0, 300.0),
            vec![
                Element::new(anchored("anchor", portal_ref.clone())),
                portal(
                    portal_ref.clone(),
                    vec![Element::new(anchored("inner", portal_ref.clone()))],
                ),
            ],
        )
    };
    let mut engine = engine_with(root());
    assert!(engine.rect(Key::from("inner")).is_some());

    // A rebuild re-claims the anchor, and the inner group asks for the same
    // handle from inside the content: refused, so the outer anchor keeps it.
    engine.mount(root());
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert!(engine.rect(Key::from("inner")).is_some());

    // Which node the handle points at is the whole observable: clearing
    // the content must take the portaled box with it. Had the inner bind
    // won, the handle would clear `inner`'s own children and the box would
    // survive under the outer anchor.
    portal_ref.unmount();
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert!(
        engine.rect(Key::from("inner")).is_none(),
        "the handle was re-bound inside its own content"
    );
}
/// The `<portal>` marker owns no content of its own, so it must not claim a
/// slot: as a flow child it inserted a gap's worth of spacing between its
/// neighbours (and centring counted it).
#[test]
#[ntest::timeout(30_000)]
fn the_portal_marker_takes_no_slot_in_its_parent() {
    let handle = PortalRef::new();
    let column = |with_portal: bool| {
        let mut col = group("col", 200.0, 300.0);
        col.layout = LayoutConfig {
            direction: Direction::Vertical,
            gap: Gap::both(10.0),
            ..Default::default()
        };
        let mut kids = vec![Element::new(group("a", 100.0, 20.0))];
        if with_portal {
            kids.push(portal(handle.clone(), Vec::new()));
        }
        kids.push(Element::new(group("b", 100.0, 20.0)));
        col.child_segments = vec![ChildSegment::Static(kids)];
        Element::new(col)
    };
    let second_row_y = |with_portal: bool| {
        let mut engine = Engine::headless(400, 300);
        engine.mount(with_children(
            group("root", 400.0, 300.0),
            vec![column(with_portal)],
        ));
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine.rect(Key::from("b")).map(|r| r.y)
    };

    let without = second_row_y(false);
    let with = second_row_y(true);
    assert_eq!(without, Some(30.0), "20 px row + 10 px gap");
    assert_eq!(with, without, "a portal must not add a gap slot");
}

/// The teardown goes through the anchor's child diff, so a portaled box that
/// declares `exit=` gets the ordinary exit run and is purged when it lands —
/// the removal is a real child removal, not a shortcut.
#[test]
#[ntest::timeout(30_000)]
fn portaled_content_with_an_exit_is_kept_for_its_run() {
    let handle = PortalRef::new();
    let mut content = group("portaled", 40.0, 20.0);
    content.exit = ExitDeclaration::parse("opacity 0", Transition::from_str("0.2s"));
    let root = with_children(
        group("root", 400.0, 300.0),
        vec![
            Element::new(anchored("anchor", handle.clone())),
            portal(handle.clone(), vec![Element::new(content)]),
        ],
    );
    let mut engine = engine_with(root);
    assert!(engine.rect(Key::from("portaled")).is_some());

    handle.unmount();
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert!(
        engine.rect(Key::from("portaled")).is_some(),
        "the declared exit must hold the box, not drop it on the detach"
    );

    for _ in 0..120 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    assert!(
        engine.rect(Key::from("portaled")).is_none(),
        "the exit run must settle and purge"
    );
}
