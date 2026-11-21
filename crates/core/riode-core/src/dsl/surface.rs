// Responsibility: Outer layout, placement, and visibility modifier properties for any Element.

use crate::dsl::core_props::CoreProps;
use crate::dsl::element::{Element, ElementNode};
use crate::dsl::reconciler::evaluate_prop;
use crate::foundation::{Anchor, Key, LayoutPresence, Margin, Size, Transform, ZIndex};
use crate::reactive::prop::Prop;
use crate::reactive::ReactiveRuntime;
use crate::tree::binding::NodeBindings;
use crate::tree::{DirtyFlags, NodeId, SubscriberRouter, TreeArena};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default, Clone)]
pub struct SurfaceProps {
    pub width: Option<Prop<Size>>,
    pub height: Option<Prop<Size>>,
    pub margin: Option<Margin>,
    pub x: Option<Prop<f32>>,
    pub y: Option<Prop<f32>>,
    pub z_index: Option<Prop<i32>>,
    pub is_absolute: bool,
    pub anchor: Option<Anchor>,
    pub presence: Option<Prop<LayoutPresence>>,
}

impl SurfaceProps {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn merge_margin(&mut self, m: Margin) {
        self.margin = Some(self.margin.unwrap_or(Margin::ZERO).merged(m));
    }

    /// Wraps the element so the surface properties apply when it reconciles.
    ///
    /// The erased `Element` cannot be mutated after construction, so surface
    /// overrides ride a thin wrapper: the inner element reconciles first and
    /// resets its own style, then the wrapper layers the overrides on top —
    /// idempotent across re-reconciles because the inner pass always writes
    /// its declaration fresh.
    pub fn apply(self, element: Element) -> Element {
        if self.is_empty() {
            return element;
        }
        Element::new(SurfaceElement {
            props: self,
            inner: element.0,
        })
    }

    fn is_empty(&self) -> bool {
        self.width.is_none()
            && self.height.is_none()
            && self.margin.is_none()
            && self.x.is_none()
            && self.y.is_none()
            && self.z_index.is_none()
            && !self.is_absolute
            && self.anchor.is_none()
            && self.presence.is_none()
    }
}

struct SurfaceElement {
    props: SurfaceProps,
    inner: Rc<dyn ElementNode>,
}

impl ElementNode for SurfaceElement {
    fn key(&self) -> Option<Key> {
        self.inner.key()
    }

    fn core_props(&self) -> &CoreProps {
        self.inner.core_props()
    }

    fn reconcile(
        &self,
        runtime: &Rc<RefCell<ReactiveRuntime>>,
        arena: &mut TreeArena,
        router: &mut SubscriberRouter,
        existing: Option<NodeId>,
    ) -> NodeId {
        let id = self.inner.reconcile(runtime, arena, router, existing);
        // Every Prop::Context below resolves against the retained ancestors of THIS node.
        let _eval_node = crate::reactive::context::enter_node(id, arena);

        let p = &self.props;
        let dyn_measure = p.width.as_ref().is_some_and(Prop::is_dynamic)
            || p.height.as_ref().is_some_and(Prop::is_dynamic)
            || p.presence.as_ref().is_some_and(Prop::is_dynamic);
        let dyn_paint = p.x.as_ref().is_some_and(Prop::is_dynamic)
            || p.y.as_ref().is_some_and(Prop::is_dynamic)
            || p.z_index.as_ref().is_some_and(Prop::is_dynamic);
        let m_sub = dyn_measure.then(|| router.measure_sub(id, &mut runtime.borrow_mut()));
        let p_sub = dyn_paint.then(|| router.paint_sub(id, &mut runtime.borrow_mut()));

        // Dynamic props join the node's existing binding store; the inner
        // reconcile just wrote it, so the clone carries the inner closures.
        let mut store = arena
            .get(id)
            .state
            .core
            .bindings
            .store()
            .cloned()
            .unwrap_or_default();
        let mut pose = store.pose.clone().unwrap_or_default();
        if let Some(c) = p.width.as_ref().and_then(Prop::dynamic_closure) {
            store.width = Some(c);
        }
        if let Some(c) = p.height.as_ref().and_then(Prop::dynamic_closure) {
            store.height = Some(c);
        }
        if let Some(c) = p.presence.as_ref().and_then(Prop::dynamic_closure) {
            store.presence = Some(c);
        }
        if let Some(c) = p.x.as_ref().and_then(Prop::dynamic_closure) {
            pose.x = Some(c);
        }
        if let Some(c) = p.y.as_ref().and_then(Prop::dynamic_closure) {
            pose.y = Some(c);
        }
        if let Some(c) = p.z_index.as_ref().and_then(Prop::dynamic_closure) {
            store.z_index = Some(c);
        }
        store.pose = pose.is_bound().then_some(pose);
        arena.get_mut(id).state.core.bindings = NodeBindings::from_store(store);

        let node = arena.get_mut(id);
        if let Some(w) = evaluate_prop(&p.width, m_sub, runtime) {
            node.style.width = w;
        }
        if let Some(h) = evaluate_prop(&p.height, m_sub, runtime) {
            node.style.height = h;
        }
        if let Some(presence) = evaluate_prop(&p.presence, m_sub, runtime) {
            node.state.core.presence = presence;
        }
        if let Some(m) = p.margin {
            node.style.margin = node.style.margin.merged(m);
        }
        if let Some(z) = evaluate_prop(&p.z_index, p_sub, runtime) {
            node.style.z_index = ZIndex::from(z);
        }
        if p.is_absolute {
            node.style.is_absolute = true;
        }
        if let Some(a) = p.anchor {
            node.style.anchor = Some(a);
            node.style.is_absolute = true;
        }

        // Static pose folds into the declared transform exactly like the
        // group reconcile does: the scheduler composes declared * pose *
        // scroll on every paint pass. Statics must live in
        // `declared_transform`; dynamic pose already rides the store.
        if let Some(statics) = static_pose(p) {
            let node = arena.get_mut(id);
            node.state.core.declared_transform =
                node.state.core.declared_transform.multiply(&statics);
        }

        arena.mark_dirty(
            id,
            DirtyFlags::MEASURE | DirtyFlags::LAYOUT | DirtyFlags::PAINT,
        );
        id
    }
}

fn static_pose(p: &SurfaceProps) -> Option<Transform> {
    let static_val = |v: &Option<Prop<f32>>| match v {
        Some(Prop::Static(v)) => Some(*v),
        _ => None,
    };
    let (x, y) = (static_val(&p.x), static_val(&p.y));
    if x.is_none() && y.is_none() {
        return None;
    }
    let mut out = Transform::IDENTITY;
    if let Some(x) = x {
        if x != 0.0 {
            out.tx = x;
        }
    }
    if let Some(y) = y {
        if y != 0.0 {
            out.ty = y;
        }
    }
    Some(out)
}
