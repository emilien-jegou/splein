// Responsibility: Outer layout, placement, and visibility modifier properties for any Element.

use crate::dsl::core_props::CoreProps;
use crate::dsl::element::{Element, ElementNode};
use crate::dsl::reconciler::evaluate_prop;
use crate::foundation::{Anchor, Key, LayoutPresence, Margin, Position, Sizing, Transform, ZIndex};
use crate::input::{
    ClickInfo, DragInfo, HandlerSet, HoverInfo, KeyEvent, NodeHandlers, PointerEvent, Propagation,
    WheelInfo,
};
use crate::reactive::prop::Prop;
use crate::reactive::ReactiveRuntime;
use crate::tree::binding::NodeBindings;
use crate::tree::{DirtyFlags, NodeId, SubscriberRouter, TreeArena};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default, Clone)]
pub struct SurfaceProps {
    pub width: Option<Prop<Sizing>>,
    pub height: Option<Prop<Sizing>>,
    pub margin: Option<Margin>,
    pub x: Option<Prop<f32>>,
    pub y: Option<Prop<f32>>,
    pub z_index: Option<Prop<i32>>,
    pub position: Position,
    pub anchor: Option<Anchor>,
    pub presence: Option<Prop<LayoutPresence>>,
    pub handlers: HandlerSet,
    pub element_ref: Option<super::element_ref::ElementRef>,
    pub portal_ref: Option<super::portal_ref::PortalRef>,
}

impl SurfaceProps {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn merge_margin(&mut self, m: Margin) {
        self.margin = Some(self.margin.unwrap_or(Margin::ZERO).merged(m));
    }

    pub fn bind_ref(&mut self, target: impl Into<super::ref_target::RefTarget>) {
        match target.into() {
            super::ref_target::RefTarget::Element(element_ref) => {
                self.element_ref = Some(element_ref);
            }
            super::ref_target::RefTarget::Portal(portal_ref) => {
                self.portal_ref = Some(portal_ref);
            }
        }
    }

    pub fn on_click(&mut self, f: impl Fn(&ClickInfo) + 'static) {
        self.handlers.click = Some(Rc::new(move |event| {
            f(event);
            Propagation::Bubble
        }));
    }
    pub fn on_pointer_down(&mut self, f: impl Fn(&PointerEvent) + 'static) {
        self.handlers.pointer_down = Some(Rc::new(move |event| {
            f(event);
            Propagation::Bubble
        }));
    }
    pub fn on_pointer_up(&mut self, f: impl Fn(&PointerEvent) + 'static) {
        self.handlers.pointer_up = Some(Rc::new(move |event| {
            f(event);
            Propagation::Bubble
        }));
    }
    pub fn on_pointer_move(&mut self, f: impl Fn(&PointerEvent) + 'static) {
        self.handlers.pointer_move = Some(Rc::new(move |event| {
            f(event);
            Propagation::Bubble
        }));
    }
    pub fn on_pointer_enter(&mut self, f: impl Fn(&HoverInfo) + 'static) {
        self.handlers.pointer_enter = Some(Rc::new(move |event| {
            f(event);
            Propagation::Bubble
        }));
    }
    pub fn on_pointer_leave(&mut self, f: impl Fn(&HoverInfo) + 'static) {
        self.handlers.pointer_leave = Some(Rc::new(move |event| {
            f(event);
            Propagation::Bubble
        }));
    }
    pub fn on_drag_start(&mut self, f: impl Fn(&DragInfo) + 'static) {
        self.handlers.drag_start = Some(Rc::new(move |event| {
            f(event);
            Propagation::Bubble
        }));
    }
    pub fn on_drag_step(&mut self, f: impl Fn(&DragInfo) + 'static) {
        self.handlers.drag_step = Some(Rc::new(move |event| {
            f(event);
            Propagation::Bubble
        }));
    }
    pub fn on_drag_end(&mut self, f: impl Fn(&DragInfo) + 'static) {
        self.handlers.drag_end = Some(Rc::new(move |event| {
            f(event);
            Propagation::Bubble
        }));
    }
    pub fn on_wheel(&mut self, f: impl Fn(&WheelInfo) + 'static) {
        self.handlers.wheel = Some(Rc::new(move |event| {
            f(event);
            Propagation::Bubble
        }));
    }
    pub fn on_key(&mut self, f: impl Fn(&KeyEvent) + 'static) {
        self.handlers.key = Some(Rc::new(move |event| {
            f(event);
            Propagation::Bubble
        }));
    }
    /// The declining form: the handler reports whether it consumed the key.
    pub fn on_key_handled(&mut self, f: impl Fn(&KeyEvent) -> Propagation + 'static) {
        self.handlers.key = Some(Rc::new(f));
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
            && !self.position.is_absolute()
            && self.anchor.is_none()
            && self.presence.is_none()
            && self.handlers.is_empty()
            && self.element_ref.is_none()
            && self.portal_ref.is_none()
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
        // A `Sizing` binding keeps its bounds: `w={sig}` where the signal carries a `clamp(...)`
        // has to move its `min_w`/`max_w` with it, not just the size.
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
        // The bounds land with the size: a static `clamp(..)` on a surface element and a signal
        // carrying one both reach the same three fields.
        for (sizing, is_width) in [
            (evaluate_prop(&p.width, m_sub, runtime), true),
            (evaluate_prop(&p.height, m_sub, runtime), false),
        ] {
            if let Some(sizing) = sizing {
                crate::dsl::prop::apply_sizing(&mut node.style, is_width, sizing);
            }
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
        if p.position.is_absolute() {
            node.style.position = Position::Absolute;
        }
        if let Some(a) = p.anchor {
            node.style.anchor = Some(a);
            node.style.position = Position::Absolute;
        }
        if !p.handlers.is_empty() {
            let node = arena.get_mut(id);
            let mut handlers = node.state.input.handlers.get().cloned().unwrap_or_default();
            overlay_handlers(&mut handlers, p.handlers.clone());
            node.state.input.handlers = NodeHandlers::from_store(handlers);
        }
        if let Some(element_ref) = &p.element_ref {
            element_ref.bind(id);
            arena.get_mut(id).state.input.typed = element_ref.listeners().clone();
        }
        if let Some(portal_ref) = &p.portal_ref {
            portal_ref.bind(arena, id);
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

fn overlay_handlers(target: &mut HandlerSet, source: HandlerSet) {
    macro_rules! overlay {
        ($($field:ident),+ $(,)?) => {
            $(if source.$field.is_some() {
                target.$field = source.$field;
            })+
        };
    }
    overlay!(
        click,
        pointer_down,
        pointer_up,
        pointer_move,
        pointer_enter,
        pointer_leave,
        drag_start,
        drag_step,
        drag_end,
        wheel,
        key,
    );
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
