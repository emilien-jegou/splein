// Responsibility: The `<portal>` element — declarative content routed into a portal anchor elsewhere in the tree.

use std::cell::RefCell;
use std::rc::Rc;

use super::CoreProps;
use super::element::{Element, ElementNode};
use super::imports::*;
use super::portal_ref::PortalRef;

/// Renders `children` into the portal anchor `on` instead of here.
///
/// The anchor is an ordinary element bound to the same [`PortalRef`] — a
/// group with `ref={...}`. The children become that element's children: they
/// position in its coordinate space, paint with its layer, and take hits
/// through its ancestors, while their reactivity stays in this scope.
///
/// One `<portal>` owns an anchor at a time; a second live `<portal>` on the
/// same handle is rejected. Imperative writes (`PortalRef::mount`) compose
/// with the declarative content — both drive the same child list through the
/// same owner.
pub fn portal(on: PortalRef, children: Vec<Element>) -> Element {
    Element::new(PortalElement { on, children })
}

struct PortalElement {
    on: PortalRef,
    children: Vec<Element>,
}

impl ElementNode for PortalElement {
    fn key(&self) -> Option<Key> {
        None
    }

    fn core_props(&self) -> &CoreProps {
        &CoreProps::ZERO
    }

    fn reconcile(
        &self,
        _runtime: &Rc<RefCell<ReactiveRuntime>>,
        arena: &mut TreeArena,
        _router: &mut SubscriberRouter,
        existing: Option<NodeId>,
    ) -> NodeId {
        let id = existing.unwrap_or_else(|| arena.insert(LayoutNode::default()));
        // The marker node doubles as the claim token: a rebuilt portal keeps
        // its node (and its claim); a rival portal gets a different node and
        // is rejected; a dead owner's node is invalid and may be replaced.
        self.on.claim_declarative(id, arena, self.children.clone());
        arena.mark_dirty(id, DirtyFlags::MEASURE | DirtyFlags::LAYOUT | DirtyFlags::PAINT);
        id
    }
}
