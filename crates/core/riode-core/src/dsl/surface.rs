// Responsibility: Outer layout, placement, and visibility modifier properties for any Element.

use crate::dsl::core_props::CoreProps;
use crate::dsl::element::{Element, ElementNode};
use crate::dsl::reconcile_ctx::ReconcileCtx;
use crate::dsl::reconciler::evaluate_prop;
use crate::foundation::{
    Anchor, Key, LayerPaint, LayoutPresence, Margin, Position, Sizing, Transform, ZIndex,
};
use crate::input::{
    ClickInfo, DragInfo, Handler, HandlerSet, HoverInfo, KeyEvent, NodeHandlers, PointerEvent,
    Propagation, WheelInfo,
};
use crate::reactive::prop::Prop;
use crate::reactive::Observer;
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
    /// The box's margin, as the parts the author wrote, in `Margin`'s own precedence — one field
    /// (`m`/`mx`/`my`/`mt`/`mb`/`ml`/`mr`) rather than seven, so a part may be live and a part
    /// written under an arm states nothing while the arm is off.
    pub margin: Prop<Margin>,
    /// The arm in force, if any: `if @open { m=8 }` runs the ordinary part-setter with this set, so
    /// the conditional form of a slot is its plain form rather than a second setter that can drift.
    gate: Option<Rc<dyn Fn() -> bool>>,
    pub x: Option<Prop<f32>>,
    pub y: Option<Prop<f32>>,
    pub z_index: Option<Prop<i32>>,
    /// The box's placement mode, `absolute` being the statement.
    pub position: Option<Prop<Position>>,
    /// The mode written under a condition: an inert arm states the box's own mode back, because a
    /// *mode* has no identity value — `None` here would leave the previous arm's mode standing.
    pub position_when: Option<SurfaceGate<Position>>,
    pub anchor: Option<Anchor>,
    pub presence: Option<Prop<LayoutPresence>>,
    /// The painted arms a call site wrote on the component tag: `if @hovered { fill=… }`.
    ///
    /// They land on the component's *root node*, composed over whatever the body stated, because the
    /// call site has no box of its own and the wrapper is the one thing every component tag already
    /// carries. Delivering them here is what makes the arm impossible to drop in silence.
    pub paint_when: Vec<crate::dsl::PaintArm>,
    pub handlers: HandlerSet,
    /// The axes interface this component instance publishes, when the component declares one.
    ///
    /// A component tag has no box of its own, so the interface would otherwise live only on the
    /// root box the body splatted it onto — unreachable for anyone outside the body. Installing it
    /// here is what makes `ref={user}` an address: the ref's axes resolve to this handle, which is
    /// the same store the body publishes into.
    pub axes: Option<crate::dsl::axis::Axes>,
    pub element_ref: Option<super::element_ref::ElementRef>,
    pub portal_ref: Option<super::portal_ref::PortalRef>,
}

impl SurfaceProps {
    pub fn new() -> Self {
        Self::default()
    }

    /// Merges one part of the box's margin: `m=8 mx=4` is one field written in parts.
    ///
    /// The parts merge by precedence — `Margin`'s own rule, the more specific declaration wins and an
    /// equal one wins by write order — so a live part composes with the parts around it rather than
    /// replacing them, whether it came from `m={space}` or from an arm.
    pub fn merge_margin(&mut self, part: impl crate::reactive::prop::IntoProp<Margin>) {
        let part = self.arm_part(part.into_prop(), Margin::ZERO);
        self.margin = Prop::combine(std::mem::take(&mut self.margin), part, Margin::merged);
    }

    /// Runs `apply` with `condition` in force: the arm's shape on a component tag.
    ///
    /// An arm over a component tag cannot state a value on every frame. It states one while it holds
    /// and *nothing* while it does not, so the box keeps what its own body wrote — which is why the
    /// condition rides the write rather than an else-branch on the slot.
    pub fn gated(mut self, condition: Rc<dyn Fn() -> bool>, apply: impl FnOnce(&mut Self)) -> Self {
        let previous = self.gate.replace(condition);
        apply(&mut self);
        self.gate = previous;
        self
    }

    /// `x`, under an arm when one is in force: the caller's base while the condition holds, the arm
    /// while it does not, and `0.0` when nothing stated a base.
    ///
    /// A zero translation *is* "nothing stated" for a pose, so this needs no gate on the node: the slot
    /// is already a per-frame binding, and composing the arm into it makes the arm live for free.
    pub fn set_x(&mut self, v: impl crate::reactive::prop::IntoProp<f32>) {
        let base = self.x.take();
        self.x = self.arm_or(base, 0.0, v);
    }

    /// The `y` twin of [`SurfaceProps::set_x`].
    pub fn set_y(&mut self, v: impl crate::reactive::prop::IntoProp<f32>) {
        let base = self.y.take();
        self.y = self.arm_or(base, 0.0, v);
    }

    /// The `z` twin of [`SurfaceProps::set_x`]: `0` is the flow's own stacking, so an inert arm states
    /// nothing here either.
    pub fn set_z(&mut self, v: impl crate::reactive::prop::IntoProp<i32>) {
        let base = self.z_index.take();
        self.z_index = self.arm_or(base, 0, v);
    }

    /// `absolute`, under an arm when one is in force: the mode while the condition holds, the box's
    /// own while it does not.
    ///
    /// A mode is not a value: there is no mode that states nothing, so an arm is a gate over the mode
    /// the box's own body stated ([`SurfaceProps::position_when`]), and an inert arm states that base
    /// back rather than a fabricated `Flow` that would overwrite it.
    pub fn set_absolute(&mut self, value: impl crate::reactive::prop::IntoProp<bool>) {
        // The same fold the group's `absolute` uses, because it is the same word: `true` is
        // `Absolute`, `false` is `Flow`, and a binding keeps moving.
        let mode = value.into_prop().map(|on| {
            if on {
                Position::Absolute
            } else {
                Position::Flow
            }
        });
        match self.gate.clone() {
            None => self.position = Some(mode),
            Some(condition) => {
                self.position_when = Some(SurfaceGate {
                    active: condition,
                    value: mode,
                })
            }
        }
    }

    /// A value slot written under a condition: the arm while it holds, the base otherwise.
    fn arm_or<T: Clone + 'static>(
        &self,
        base: Option<Prop<T>>,
        identity: T,
        value: impl crate::reactive::prop::IntoProp<T>,
    ) -> Option<Prop<T>> {
        let value = value.into_prop();
        let Some(condition) = self.gate.clone() else {
            return Some(value);
        };
        let base = base.unwrap_or(Prop::Static(identity));
        Some(base.when(move || condition(), value))
    }

    /// One written part, as an arm when a condition is in force: off states the merge identity.
    fn arm_part<T: Clone + 'static>(&self, part: Prop<T>, identity: T) -> Prop<T> {
        let Some(condition) = self.gate.clone() else {
            return part;
        };
        Prop::dynamic(move || {
            if condition() {
                part.evaluate()
            } else {
                identity.clone()
            }
        })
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
            && matches!(self.margin, Prop::Static(m) if m == Margin::ZERO)
            && self.x.is_none()
            && self.y.is_none()
            && self.z_index.is_none()
            && self.position.is_none()
            && self.position_when.is_none()
            && self.anchor.is_none()
            && self.presence.is_none()
            && self.paint_when.is_empty()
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
        // The mode: the arm while it holds, the box's own otherwise — captured as a rule for the same
        // reason a size is, because the base is whatever the body stated and only this pass can see it.
        let position_base = p
            .position
            .as_ref()
            .map(|prop| prop.evaluate())
            .unwrap_or(style_before.position);
        let position_rule = match &p.position_when {
            Some(gate) => {
                let gate = gate.clone();
                Some(Rc::new(move || gate.resolve().unwrap_or(position_base))
                    as Rc<dyn Fn() -> Position>)
            }
            None => p.position.as_ref().and_then(Prop::dynamic_closure),
        };
        store.position = position_rule.clone();
        // The box's margin is a rule when a part of it is live or an arm writes one: the statement
        // the caller made merges over whatever the body said, and an arm that goes off withdraws with
        // no rebuild because the merge's identity is what it contributes then.
        let margin_rule = p.margin.is_dynamic().then(|| {
            let base: Rc<dyn Fn() -> Margin> = match &store.margin {
                Some(inner) => inner.clone(),
                None => {
                    let stated = style_before.margin;
                    Rc::new(move || stated)
                }
            };
            let part = p.margin.clone();
            Rc::new(move || base().merged(part.evaluate())) as Rc<dyn Fn() -> Margin>
        });
        store.margin = margin_rule.clone();
        // The painted arms: the body's own paint with the active arms applied over it, recomputed on
        // the paint lane. Captured from what the inner reconcile just wrote, so "the body's paint" is
        // literally the paint the body stated rather than a second guess at it.
        if !p.paint_when.is_empty() {
            let base: Rc<dyn Fn() -> LayerPaint> = match &store.paint {
                Some(inner) => Rc::clone(inner),
                None => {
                    let stated = style_before.paint.clone();
                    Rc::new(move || stated.clone())
                }
            };
            let arms = p.paint_when.clone();
            store.paint = Some(Rc::new(move || {
                let mut paint = base();
                let borrowed = arms.iter().collect::<Vec<_>>();
                crate::dsl::apply_arms(&borrowed, &mut paint);
                paint
            }));
        }
        store.pose = pose.is_bound().then_some(pose);
        // The subscriptions are read off the store rather than off the props that filled it: a slot
        // that holds a rule is a slot the frame has to re-resolve, so a field added to the store is
        // subscribed to by construction — there is no second list here to forget it in.
        let dyn_measure = store.has_dimension_bindings() || store.presence.is_some();
        let dyn_paint = store.z_index.is_some()
            || store.pose.as_ref().is_some_and(|pose| pose.is_bound())
            || !p.paint_when.is_empty();
        arena.get_mut(id).state.core.bindings = NodeBindings::from_store(store);
        let m_sub = dyn_measure.then(|| router.measure_sub(id, &mut runtime.borrow_mut()));
        let p_sub = dyn_paint.then(|| router.paint_sub(id, &mut runtime.borrow_mut()));
        // The first frame is painted from the rule rather than one frame late from an empty bundle,
        // and it is *resolved under the node's own paint observer*: the rule polls a condition, and a
        // condition reads a signal or an axis, so the read is what subscribes this node to whatever
        // the arm asks. Resolving it outside an observer would leave the arm with no dependency at
        // all — the shape of a frame that never comes back.
        let paint_now = {
            let bindings = arena.get(id).state.core.bindings.clone();
            if let Some(sub) = p_sub {
                runtime.borrow_mut().push_observer(Observer::Subscriber(sub));
            }
            let resolved = bindings.inner_paint();
            if p_sub.is_some() {
                runtime.borrow_mut().pop_observer();
            }
            resolved
        };
        let node = arena.get_mut(id);
        if let Some(paint) = paint_now {
            node.style.paint = paint;
        }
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
        // A rule writes the merged margin (the arm's statement withdrawn when it is off); a static
        // margin merges once, exactly as it always did.
        let margin_now = match &margin_rule {
            Some(rule) => Some(evaluate_rule(rule, m_sub, runtime)),
            None => Some(p.margin.evaluate()),
        };
        if let Some(m) = margin_now {
            node.style.margin = m;
        }
        if let Some(z) = evaluate_prop(&p.z_index, p_sub, runtime) {
            node.style.z_index = ZIndex::from(z);
        }
        let position_now = match &position_rule {
            Some(rule) => Some(evaluate_rule(rule, m_sub, runtime)),
            None => p.position.as_ref().map(|prop| prop.evaluate()),
        };
        if let Some(position) = position_now {
            node.style.position = position;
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
        // An instance's interface reaches the tree here. A box the body already declared keeps its
        // own store — the group's names and the engine's are one table, and overwriting it would
        // silently retire `hovered` on the very box that owns it.
        if let Some(axes) = &p.axes {
            if arena.get(id).state.input.axes.is_none() {
                arena.get_mut(id).state.input.axes = Some(crate::dsl::axis::AxisBits {
                    handle: axes.clone(),
                });
                axes.install(id);
            }
        }
        if let Some(element_ref) = &p.element_ref {
            element_ref.bind(id);
            // The ref addresses this instance's interface: the same store the body publishes into,
            // so a read from beside the tag is a read of the component's own state.
            if let Some(axes) = &p.axes {
                element_ref.bind_axes(axes);
            }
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
fn evaluate_rule<T>(
    rule: &Rc<dyn Fn() -> T>,
    sub: Option<crate::reactive::SubscriberId>,
    runtime: &Rc<std::cell::RefCell<crate::reactive::ReactiveRuntime>>,
) -> T {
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
