// Responsibility: Erased container definition, child segment lifecycle, and self-contained group reconciliation.

use crate::dsl::children::{flatten_segments, ChildSegment};
use crate::reactive::Observer;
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

        // ── Reactive registration ────────────────────────────────────────
        // The reactive drain reaches nodes ONLY through subscriber→router
        // entries, and dynamic props subscribe only under their subscriber's
        // observer. The old `reconcile_group.rs` registered per-domain subs
        // and evaluated every dynamic binding once, right here, with the
        // observer pushed; the elements refactor dropped both halves and
        // every group-attached dynamic prop (scroll offsets, transforms,
        // dynamic paint) froze at its initial value forever. Restored to the
        // leaf's own dance (`leaf_def.rs`) + the scheduler's drain contract.
        let store = &self.bindings;
        let has_dyn_measure = store.width.is_some()
            || store.height.is_some()
            || store.transform.is_some()
            || store.z_index.is_some()
            || store.pose.as_ref().is_some_and(|p| p.is_bound());
        let has_dyn_paint = store.paint.is_some();
        let has_dyn_scroll =
            store.scroll_offset_x.is_some() || store.scroll_offset_y.is_some();

        let m_sub = has_dyn_measure
            .then(|| router.measure_sub(id, &mut runtime.borrow_mut()));
        let p_sub =
            has_dyn_paint.then(|| router.paint_sub(id, &mut runtime.borrow_mut()));
        let s_sub =
            has_dyn_scroll.then(|| router.scroll_sub(id, &mut runtime.borrow_mut()));
        let any_sub = m_sub.or(p_sub).or(s_sub);

        let bindings = NodeBindings::from_store(self.bindings.clone());
        let handlers = NodeHandlers::from_store(self.handlers);
        let node = arena.get_mut(id);
        node.state.core.bindings = bindings;
        node.state.input.handlers = handlers;
        node.kind = NodeKind::Group;

        node.state.core.presence = self.presence;
        if let Some(w) = self.width { node.style.width = w; }
        if let Some(h) = self.height { node.style.height = h; }
        // The declared transform is the base the bound evaluators recompose
        // from (`update_transform` reads it); `transform` holds the composed value.
        node.state.core.declared_transform = self.transform;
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

        // ── First evaluation of the dynamic props ───────────────────────
        // Each domain evals once under its subscriber's observer (so signal
        // reads attach to the sub that later writes route through), and
        // commits like `apply_node_binding` does. Without the observer the
        // reads escape untracked; without the eval the node never produces
        // a router entry and never drains.
        let mut reactive_dirty = DirtyFlags::NONE;
        if has_dyn_measure {
            if let Some(sub) = m_sub {
                runtime.borrow_mut().push_observer(Observer::Subscriber(sub));
            }
            let layout_changed = {
                let n = arena.get_mut(id);
                n.state
                    .core
                    .bindings
                    .update_layout(&mut n.style.width, &mut n.style.height)
            };
            let presence_changed = {
                let n = arena.get_mut(id);
                n.state
                    .core
                    .bindings
                    .update_presence(&mut n.state.core.presence)
            };
            if m_sub.is_some() {
                runtime.borrow_mut().pop_observer();
            }
            if layout_changed {
                reactive_dirty.insert(DirtyFlags::MEASURE | DirtyFlags::LAYOUT);
            }
            if presence_changed {
                reactive_dirty.insert(DirtyFlags::LAYOUT);
            }
        }
        if has_dyn_paint || has_dyn_scroll {
            if let Some(sub) = p_sub.or(s_sub) {
                runtime.borrow_mut().push_observer(Observer::Subscriber(sub));
            }
            let (tx_changed, paint_changed, z_changed) = {
                let mut n = arena.get_mut(id);
                let b = n.state.core.bindings.clone();
                (
                    b.update_transform(n.state.core.declared_transform, &mut n.transform),
                    b.update_paint(&mut n.style.paint),
                    b.update_z(&mut n.style.z_index),
                )
            };
            if p_sub.or(s_sub).is_some() {
                runtime.borrow_mut().pop_observer();
            }
            if tx_changed || paint_changed || z_changed {
                reactive_dirty.insert(DirtyFlags::PAINT);
            }
        }
        if reactive_dirty != DirtyFlags::NONE {
            arena.mark_dirty(id, reactive_dirty);
        }

        // ── Children ─────────────────────────────────────────────────────
        // Deferred segments flatten HERE, at reconcile time — outside any
        // component body. Components invoked by their builders (e.g. a
        // scroll view's row slots) need the ambient hook-scope stack restored
        // (as the observer-driven re-merge in the scheduler does), and their
        // signal reads must subscribe through the subscriber observer (as
        // the pre-refactor `reconcile_group.rs` did). Static-only segment
        // lists hold already-built elements, so they do neither.
        let has_dynamics = self
            .child_segments
            .iter()
            .any(|s| matches!(s, ChildSegment::Dynamic(_)));
        let children = if has_dynamics {
            if let Some(sub) = any_sub {
                runtime.borrow_mut().push_observer(Observer::Subscriber(sub));
            }
            let built = crate::reactive::Cx::new(Rc::clone(runtime))
                .enter(|| flatten_segments(&self.child_segments));
            if any_sub.is_some() {
                runtime.borrow_mut().pop_observer();
            }
            built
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
