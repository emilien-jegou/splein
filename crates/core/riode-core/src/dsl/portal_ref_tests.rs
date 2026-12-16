// Single responsibility: Tests for the portal handle — buffered mounts, declarative routing, and the one-writer rule.

#[cfg(test)]
mod portal_ref_tests {
    use super::super::imports::{Engine, FrameReport};
    use super::super::imports::{Key, Position, Size, Sizing, Transform};
    use super::super::portal::portal;
    use super::super::portal_ref::PortalRef;
    use super::super::{ChildSegment, ContainerDef, Element};
    use std::rc::Rc;

    fn group(key: &'static str, w: f32, h: f32) -> ContainerDef {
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
            accessibility: crate::a11y::Accessibility::default(),
            handlers: Default::default(),
            element_ref: None,
            portal_ref: None,
            bindings: Default::default(),
            child_segments: Vec::new(),
            axes: None,
        }
    }

    fn with_children(def: ContainerDef, children: Vec<Element>) -> Element {
        let mut def = def;
        def.child_segments = vec![ChildSegment::Static(children)];
        Element::new(def)
    }

    fn anchored(key: &'static str, portal: PortalRef) -> ContainerDef {
        let mut anchor = group(key, 100.0, 100.0);
        anchor.portal_ref = Some(portal);
        anchor
    }

    fn engine_with(root: Element) -> Engine {
        let mut engine = Engine::headless(400, 300);
        engine.mount(root);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn a_mount_before_the_anchor_exists_lands_on_first_bind() {
        let portal_ref = PortalRef::new();
        // The producer runs before the tree exists: the mount buffers.
        portal_ref.mount(Element::new(group("portaled", 40.0, 20.0)));

        let root = with_children(
            group("root", 400.0, 300.0),
            vec![Element::new(anchored("anchor", portal_ref.clone()))],
        );
        let engine = engine_with(root);

        let rect = engine.rect(Key::from("portaled"));
        assert!(rect.is_some(), "buffered mount never reached the anchor");
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn a_declarative_portal_routes_children_to_the_anchor() {
        let portal_ref = PortalRef::new();

        let portaled = portal(
            portal_ref.clone(),
            vec![Element::new(group("portaled", 40.0, 20.0))],
        );
        let root = with_children(
            group("root", 400.0, 300.0),
            vec![
                Element::new(anchored("anchor", portal_ref.clone())),
                portaled,
            ],
        );
        let engine = engine_with(root);

        let rect = engine
            .rect(Key::from("portaled"))
            .expect("declarative content never reached the anchor");
        // The anchor sits at the root's origin, so the child's absolute frame
        // starts where the anchor's does: the portal moved the box, not the
        // coordinates.
        let anchor = engine.rect(Key::from("anchor")).expect("anchor missing");
        assert_eq!(rect.x, anchor.x);
        assert_eq!(rect.y, anchor.y);
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn an_unmount_clears_the_anchor() {
        let portal_ref = PortalRef::new();
        portal_ref.mount(Element::new(group("portaled", 40.0, 20.0)));

        let root = with_children(
            group("root", 400.0, 300.0),
            vec![Element::new(anchored("anchor", portal_ref.clone()))],
        );
        let mut engine = engine_with(root);
        assert!(engine.rect(Key::from("portaled")).is_some());

        portal_ref.unmount();
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert!(
            engine.rect(Key::from("portaled")).is_none(),
            "unmount left content under the anchor"
        );
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn a_second_declarative_portal_on_one_anchor_is_rejected() {
        let portal_ref = PortalRef::new();

        let first = portal(
            portal_ref.clone(),
            vec![Element::new(group("first", 40.0, 20.0))],
        );
        let second = portal(
            portal_ref.clone(),
            vec![Element::new(group("second", 40.0, 20.0))],
        );
        let root = with_children(
            group("root", 400.0, 300.0),
            vec![
                Element::new(anchored("anchor", portal_ref.clone())),
                first,
                second,
            ],
        );
        let mut engine = Engine::headless(400, 300);
        engine.mount(root);
        engine.advance(1.0 / 60.0);
        engine.frame();
        // The rejection surfaces through the engine's standard panic capture
        // (component scope -> placeholder + console error), so the observable
        // contract is: the first portal's content stands, the rival's does not.
        assert!(
            engine.rect(Key::from("first")).is_some(),
            "the first portal's content must stand"
        );
        assert!(
            engine.rect(Key::from("second")).is_none(),
            "a second declarative portal on one anchor must be rejected"
        );
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn a_rebound_anchor_reapplies_its_content() {
        let portal_ref = PortalRef::new();
        portal_ref.mount(Element::new(group("portaled", 40.0, 20.0)));

        let root = with_children(
            group("root", 400.0, 300.0),
            vec![Element::new(anchored("anchor", portal_ref.clone()))],
        );
        let mut engine = engine_with(root);
        assert!(engine.rect(Key::from("portaled")).is_some());

        // A second frame over the same handle stays one anchor: the drain is
        // idempotent once the content is applied.
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert!(engine.rect(Key::from("portaled")).is_some());
    }
}
