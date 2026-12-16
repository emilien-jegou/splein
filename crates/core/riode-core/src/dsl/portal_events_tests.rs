// Responsibility: Proof that a portal moves hits and bubbled clicks, not reactivity — a click lands on the portaled node and rises through the anchor, never the authoring site.

#[cfg(test)]
mod portal_events_tests {
    use super::super::imports::*;
    use super::super::portal::portal;
    use super::super::portal_ref::PortalRef;
    use super::super::{ChildSegment, ContainerDef, Element, IntoElement};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Every click that fired, innermost first — the whole point is the order
    /// and the absence of the site that declared the content.
    type Log = Rc<RefCell<Vec<&'static str>>>;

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
            accessibility: Accessibility::default(),
            handlers: Default::default(),
            element_ref: None,
            portal_ref: None,
            bindings: Default::default(),
            child_segments: Vec::new(),
            axes: None,
        }
    }

    /// A group that records its own clicks under `who` and keeps bubbling.
    fn clicking(mut def: ContainerDef, log: &Log, who: &'static str) -> ContainerDef {
        let log = Rc::clone(log);
        def.handlers = HandlerSet {
            click: Handler::new(move |_: &ClickInfo| {
                log.borrow_mut().push(who);
            }),
            ..Default::default()
        };
        def
    }

    fn with_children(mut def: ContainerDef, children: Vec<Element>) -> ContainerDef {
        def.child_segments = vec![ChildSegment::Static(children)];
        def
    }

    fn anchored(key: &'static str, portal: PortalRef) -> ContainerDef {
        let mut anchor = group(key, 100.0, 100.0);
        anchor.portal_ref = Some(portal);
        anchor
    }

    fn engine_with(mut root: ContainerDef) -> Engine {
        let mut engine = Engine::headless(400, 300);
        engine.mount(Element::new(root));
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine
    }

    /// Clicks the centre of a keyed element and returns what fired, in order.
    fn click_centre(engine: &mut Engine, key: &'static str, log: &Log) -> Vec<&'static str> {
        let rect = engine
            .absolute_rect(Key::from(key))
            .unwrap_or_else(|| panic!("`{key}` is not on screen"));
        log.borrow_mut().clear();
        let x = rect.x + rect.width / 2.0;
        let y = rect.y + rect.height / 2.0;
        engine.queue_pointer_down(x, y);
        engine.frame();
        engine.queue_pointer_up(x, y);
        engine.frame();
        log.borrow().clone()
    }

    /// The scene: an anchor on the left, the site that declares the portal on
    /// the right, and the portal's box landing in the anchor.
    fn scene(log: &Log) -> (Engine, PortalRef) {
        let handle = PortalRef::new();
        let mut author = clicking(group("author", 120.0, 120.0), log, "author");
        author.transform = Transform::from_translation(220.0, 0.0);
        author.child_segments = vec![ChildSegment::Static(vec![
            Element::new(group("marker_sibling", 20.0, 20.0)),
            portal(
                handle.clone(),
                vec![Element::new(clicking(
                    group("target", 60.0, 40.0),
                    log,
                    "target",
                ))],
            ),
        ])];
        let mut anchor = anchored("anchor", handle.clone());
        anchor = clicking(anchor, log, "anchor");
        let root = with_children(
            group("root", 400.0, 300.0),
            vec![Element::new(anchor), Element::new(author)],
        );
        (engine_with(root), handle)
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn a_click_on_portaled_content_rises_through_the_anchor_not_the_author() {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let (mut engine, _handle) = scene(&log);

        let fired = click_centre(&mut engine, "target", &log);

        // The portaled box is the anchor's child, so the chain is
        // target -> anchor -> root. The group that *declared* the content is a
        // sibling of the anchor: it is not in the chain and never sees the
        // click, even though writing the tag there is what created the box.
        assert_eq!(
            fired,
            vec!["target", "anchor"],
            "hits must follow the real tree: {fired:?}"
        );
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn the_authoring_site_still_takes_its_own_clicks() {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let (mut engine, _handle) = scene(&log);

        let fired = click_centre(&mut engine, "author", &log);

        // The same element that authored the portal behaves like the ordinary
        // box it is: its own clicks are its own, and no portaled node is hit
        // through it.
        assert_eq!(fired, vec!["author"], "the author keeps its own hits");
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn an_overlay_anchor_declared_last_wins_the_hit() {
        // The modal pattern, and why the demo puts its anchors after the
        // content: paint order decides the hit, and an anchor is painted where
        // it sits in the tree, not where the portal was written.
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let scrim = PortalRef::new();
        let mut anchor = group("scrim_anchor", 400.0, 300.0);
        // Absolute, like the demo's overlays: an anchor is placed by its own
        // element, so the overlay sits over the page instead of below it.
        anchor.placement.position = Position::Absolute;
        anchor.portal_ref = Some(scrim.clone());
        // The feature declares the scrim where it lives; the shell owns the
        // anchor and puts it last, so the overlay paints over the page.
        let page = with_children(
            clicking(group("page", 400.0, 300.0), &log, "page"),
            vec![portal(
                scrim,
                vec![Element::new(clicking(
                    group("scrim", 400.0, 300.0),
                    &log,
                    "scrim",
                ))],
            )],
        );
        let root = with_children(
            group("root", 400.0, 300.0),
            vec![Element::new(page), Element::new(anchor)],
        );
        let mut engine = engine_with(root);

        let fired = click_centre(&mut engine, "scrim", &log);

        // The scrim's parent is the anchor, so it bubbles to the anchor (which
        // has no handler) and then the root — never to `page`, which the
        // overlay covers.
        assert_eq!(
            fired,
            vec!["scrim"],
            "the overlay must absorb the hit: {fired:?}"
        );
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn a_removed_portal_stops_taking_hits() {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let (mut engine, handle) = scene(&log);
        assert!(engine.absolute_rect(Key::from("target")).is_some());

        // The producer lets go: the detach removes the box from the anchor and
        // from the hit chain with it.
        handle.unmount();
        engine.advance(1.0 / 60.0);
        engine.frame();

        assert!(
            engine.absolute_rect(Key::from("target")).is_none(),
            "a detached portaled box must stop existing, not merely stop painting"
        );
    }
}
