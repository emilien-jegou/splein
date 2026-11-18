// Responsibility: Erased container definition, child segment lifecycle, and self-contained group reconciliation.

use crate::dsl::children::{flatten_segments, ChildSegment};
use crate::dsl::cleanup::clean_orphaned_children;
use crate::dsl::core_props::{CoreProps, HasCoreProps};
use crate::dsl::element::{Element, ElementNode, IntoElement};
use crate::dsl::element_ref::ElementRef;
use crate::dsl::reconcile_children::reconcile_children;
use crate::dsl::reconciler::Reconcile;
use crate::foundation::*;
use crate::input::handlers::NodeHandlers;
use crate::input::{HandlerSet, HitTest};
use crate::reactive::ReactiveRuntime;
use crate::tree::binding::{DynamicBindings, NodeBindings};
use crate::tree::{DirtyFlags, LayoutNode, NodeId, NodeKind, SubscriberRouter, TreeArena};
use std::cell::RefCell;
use std::rc::Rc;

/// The erased container element: layout constraints, paint chain, and child segments.
#[derive(Clone)]
pub struct GroupDef {
    pub key: Option<Key>,
    pub core: CoreProps,
    pub width: Option<Size>,
    pub height: Option<Size>,
    pub transform: Transform,
    pub paint: LayerPaint,
    pub layout: LayoutConfig,
    pub padding: Padding,
    pub clip: bool,
    pub is_absolute: bool,
    pub is_overlay: bool,
    pub has_layer: bool,
    pub anchor: Option<Anchor>,
    pub aspect_ratio: Option<f32>,
    pub presence: LayoutPresence,
    pub hit_test: HitTest,
    pub handlers: HandlerSet,
    pub element_ref: Option<ElementRef>,
    pub bindings: DynamicBindings,
    pub child_segments: Vec<ChildSegment>,
}

impl HasCoreProps for GroupDef {
    #[inline(always)]
    fn core_props(&self) -> &CoreProps { &self.core }
    #[inline(always)]
    fn core_props_mut(&mut self) -> &mut CoreProps { &mut self.core }
}

impl Reconcile for GroupDef {
    fn reconcile(
        self,
        runtime: &Rc<RefCell<ReactiveRuntime>>,
        arena: &mut TreeArena,
        router: &mut SubscriberRouter,
        existing: Option<NodeId>,
    ) -> NodeId {
        let id = existing.unwrap_or_else(|| arena.insert(LayoutNode::default()));
        clean_orphaned_children(runtime, arena, router, id);
        let _eval_node = crate::reactive::context::enter_node(id, arena);

        let bindings = NodeBindings::from_store(self.bindings.clone());
        let handlers = NodeHandlers::from_store(self.handlers);
        let node = arena.get_mut(id);
        node.state.core.bindings = bindings;
        node.state.input.handlers = handlers;
        node.kind = NodeKind::Group;

        node.state.core.presence = self.presence;
        if let Some(w) = self.width { node.style.width = w; }
        if let Some(h) = self.height { node.style.height = h; }
        node.transform = self.transform;
        node.style.layout = self.layout;
        node.style.aspect_ratio = self.aspect_ratio;
        node.style.padding = self.padding;
        node.style.clip = self.clip;
        node.style.is_absolute = self.is_absolute;
        node.style.anchor = self.anchor;
        node.style.is_overlay = self.is_overlay;
        node.style.has_layer = self.has_layer;
        node.style.hit_test = self.hit_test;
        node.style.paint = self.paint;
        self.core.apply_to_node(node);

        if let Some(ref handle) = self.element_ref {
            handle.bind(id);
        }

        arena.mark_dirty(id, DirtyFlags::MEASURE | DirtyFlags::LAYOUT | DirtyFlags::PAINT);
        // Deferred children segments flatten HERE, at reconcile time — outside
        // any component body. Components invoked by their builders (e.g. a
        // scroll view's row slots) need the ambient hook-scope stack restored,
        // exactly as the observer-driven re-merge in the scheduler and the
        // pre-elements-refactor `reconcile_group.rs` did. Static-only segment
        // lists hold already-built elements (no hook calls), so they skip
        // the push. The scope is anonymous/unstable; row builders that need
        // stable hook identities press `enter_keyed` themselves.
        let has_dynamics = self
            .child_segments
            .iter()
            .any(|s| matches!(s, ChildSegment::Dynamic(_)));
        let children = if has_dynamics {
            crate::reactive::Cx::new(Rc::clone(runtime))
                .enter(|| flatten_segments(&self.child_segments))
        } else {
            flatten_segments(&self.child_segments)
        };
        reconcile_children(runtime, arena, router, id, children);
        id
    }
}

impl ElementNode for GroupDef {
    #[inline(always)]
    fn key(&self) -> Option<Key> { self.key.clone() }
    #[inline(always)]
    fn core_props(&self) -> &CoreProps { &self.core }
    fn reconcile(
        &self,
        runtime: &Rc<RefCell<ReactiveRuntime>>,
        arena: &mut TreeArena,
        router: &mut SubscriberRouter,
        existing: Option<NodeId>,
    ) -> NodeId {
        self.clone().reconcile(runtime, arena, router, existing)
    }
}

impl IntoElement for GroupDef {
    #[inline(always)]
    fn into_element(self) -> Element { Element::new(self) }
}
