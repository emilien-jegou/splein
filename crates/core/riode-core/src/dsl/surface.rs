// Responsibility: Outer layout, placement, and visibility modifier properties for any Element.

use crate::dsl::core_props::CoreProps;
use crate::dsl::element::{Element, ElementNode};
use crate::dsl::reconcile_ctx::ReconcileCtx;
use crate::dsl::reconciler::evaluate_prop;
use crate::foundation::{Anchor, Key, LayoutPresence, Margin, Position, Sizing, Transform, ZIndex};
use crate::input::{
    ClickInfo, DragInfo, Handler, HandlerSet, HoverInfo, KeyEvent, NodeHandlers, PointerEvent,
    Propagation, WheelInfo,
};
use crate::reactive::prop::Prop;
use crate::tree::binding::NodeBindings;
use crate::tree::{DirtyFlags, NodeId};
use std::rc::Rc;

/// One gated statement about the surface: `if @open { w=320 }` on a component tag.
///
/// The gate is why the arm can be inert: an inactive arm writes *nothing*, so the box keeps the
/// size its own body stated. That is the whole difference between this and a `Prop::when`, where an
/// inactive branch still has to produce a value and would silently override the body.
#[derive(Clone)]
pub struct SurfaceGate<T> {
    /// Whether the arm's statement holds this frame.
    pub active: Rc<dyn Fn() -> bool>,
    /// What it states when it does.
    pub value: Prop<T>,
}

impl<T: Clone + 'static> SurfaceGate<T> {
    /// The value this gate states now: `None` when the arm is inert.
    pub fn resolve(&self) -> Option<T> {
        (self.active)().then(|| self.value.evaluate())
    }
}

#[derive(Default, Clone)]
pub struct SurfaceProps {
    pub width: Option<Prop<Sizing>>,
    pub height: Option<Prop<Sizing>>,
    /// `if @axis { w=… }` written on the component tag: the arm wins while it holds, and states
    /// nothing at all when it does not — the box's own `w` survives.
    pub width_when: Option<SurfaceGate<Sizing>>,
    /// The `h` twin of [`SurfaceProps::width_when`].
    pub height_when: Option<SurfaceGate<Sizing>>,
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

    pub fn on_click<R: Into<Propagation> + 'static>(&mut self, f: impl Fn(&ClickInfo) -> R + 'static) {
        self.handlers.click = Handler::new(f);
    }
    pub fn on_pointer_down<R: Into<Propagation> + 'static>(&mut self, f: impl Fn(&PointerEvent) -> R + 'static) {
        self.handlers.pointer_down = Handler::new(f);
    }
    pub fn on_pointer_up<R: Into<Propagation> + 'static>(&mut self, f: impl Fn(&PointerEvent) -> R + 'static) {
        self.handlers.pointer_up = Handler::new(f);
    }
    pub fn on_pointer_move<R: Into<Propagation> + 'static>(&mut self, f: impl Fn(&PointerEvent) -> R + 'static) {
        self.handlers.pointer_move = Handler::new(f);
    }
    pub fn on_pointer_enter<R: Into<Propagation> + 'static>(&mut self, f: impl Fn(&HoverInfo) -> R + 'static) {
        self.handlers.pointer_enter = Handler::new(f);
    }
    pub fn on_pointer_leave<R: Into<Propagation> + 'static>(&mut self, f: impl Fn(&HoverInfo) -> R + 'static) {
        self.handlers.pointer_leave = Handler::new(f);
    }
    pub fn on_drag_start<R: Into<Propagation> + 'static>(&mut self, f: impl Fn(&DragInfo) -> R + 'static) {
        self.handlers.drag_start = Handler::new(f);
    }
    pub fn on_drag_step<R: Into<Propagation> + 'static>(&mut self, f: impl Fn(&DragInfo) -> R + 'static) {
        self.handlers.drag_step = Handler::new(f);
    }
    pub fn on_drag_end<R: Into<Propagation> + 'static>(&mut self, f: impl Fn(&DragInfo) -> R + 'static) {
        self.handlers.drag_end = Handler::new(f);
    }
    pub fn on_wheel<R: Into<Propagation> + 'static>(&mut self, f: impl Fn(&WheelInfo) -> R + 'static) {
        self.handlers.wheel = Handler::new(f);
    }
    pub fn on_key<R: Into<Propagation> + 'static>(&mut self, f: impl Fn(&KeyEvent) -> R + 'static) {
        self.handlers.key = Handler::new(f);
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
            && self.width_when.is_none()
            && self.height_when.is_none()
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

    fn reconcile(&self, ctx: &mut ReconcileCtx<'_>, existing: Option<NodeId>) -> NodeId {
        let id = self.inner.reconcile(ctx, existing);
        let (runtime, arena, router) = ctx.parts_mut();
        // Every Prop::Context below resolves against the retained ancestors of THIS node.
        let _eval_node = crate::reactive::context::enter_node(id, arena);

        let p = &self.props;
        let dyn_measure = p.width.as_ref().is_some_and(Prop::is_dynamic)
            || p.height.as_ref().is_some_and(Prop::is_dynamic)
            || p.width_when.is_some()
            || p.height_when.is_some()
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
        // A `Sizing` binding keeps its bounds: `w=sig` where the signal carries a `clamp(...)`
        // has to move its `min_w`/`max_w` with it, not just the size.
        let style_before = arena.get(id).style.clone();
        // The rule the box states about each dimension, arm included: a gated arm speaks over the
        // base while it holds and says nothing when it does not, so the base is captured here. A
        // plain `w=` is the base itself, which is why the two arms differ by one closure.
        let width_bound = match &p.width_when {
            Some(gate) => {
                let base = stated_rule(&p.width, store.width.clone(), &style_before, true);
                Some(gated(gate, base))
            }
            None => p.width.as_ref().and_then(Prop::dynamic_closure),
        };
        let height_bound = match &p.height_when {
            Some(gate) => {
                let base = stated_rule(&p.height, store.height.clone(), &style_before, false);
                Some(gated(gate, base))
            }
            None => p.height.as_ref().and_then(Prop::dynamic_closure),
        };
        store.width = width_bound.clone();
        store.height = height_bound.clone();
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
        // An inert arm writes the base rather than the arm, so the box keeps the statement its own
        // body made; a live arm writes the arm.
        let width_now = match &width_bound {
            Some(rule) => Some(evaluate_rule(rule, m_sub, runtime)),
            None => evaluate_prop(&p.width, m_sub, runtime),
        };
        let height_now = match &height_bound {
            Some(rule) => Some(evaluate_rule(rule, m_sub, runtime)),
            None => evaluate_prop(&p.height, m_sub, runtime),
        };
        for (sizing, is_width) in [(width_now, true), (height_now, false)] {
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

/// The rule the box states about one dimension when no gated arm is speaking: the caller's `w=`,
/// else the body's own, else whatever the style already holds.
///
/// Captured as a rule, not a value, because the arm composes with it every frame: the base the arm
/// falls back to is whatever the box says *now*, including a live `w={signal}` from the body.
fn stated_rule(
    prop: &Option<Prop<Sizing>>,
    own: Option<Rc<dyn Fn() -> Sizing>>,
    style: &crate::tree::style::NodeStyle,
    is_width: bool,
) -> Rc<dyn Fn() -> Sizing> {
    if let Some(closure) = prop.as_ref().and_then(Prop::dynamic_closure) {
        return closure;
    }
    if let Some(prop) = prop.clone() {
        return Rc::new(move || prop.evaluate());
    }
    if let Some(closure) = own {
        return closure;
    }
    let stated = stated_from_style(style, is_width);
    Rc::new(move || stated)
}

/// What the style says about one dimension, as the `Sizing` that produced it.
fn stated_from_style(style: &crate::tree::style::NodeStyle, is_width: bool) -> Sizing {
    if is_width {
        Sizing {
            min: style.min_width,
            size: style.width,
            max: style.max_width,
        }
    } else {
        Sizing {
            min: style.min_height,
            size: style.height,
            max: style.max_height,
        }
    }
}

/// Evaluates one rule against the node's measure subscriber.
///
/// A gate reads whatever published its axis — a signal, usually — so the read has to happen
/// *inside* the observer: that read is the only thing that subscribes the node's measure arm to
/// the writer, and without it a live arm would be evaluated once and then never asked again.
fn evaluate_rule(
    rule: &Rc<dyn Fn() -> Sizing>,
    sub: Option<crate::reactive::SubscriberId>,
    runtime: &Rc<std::cell::RefCell<crate::reactive::ReactiveRuntime>>,
) -> Sizing {
    let Some(sub) = sub else { return rule() };
    let _observer = crate::reactive::runtime::ObserverGuard::push(
        runtime,
        crate::reactive::Observer::Subscriber(sub),
    );
    rule()
}

/// One gated arm over a base rule: the arm while it holds, the base while it does not.
fn gated(gate: &SurfaceGate<Sizing>, base: Rc<dyn Fn() -> Sizing>) -> Rc<dyn Fn() -> Sizing> {
    let gate = gate.clone();
    Rc::new(move || gate.resolve().unwrap_or_else(|| base()))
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
