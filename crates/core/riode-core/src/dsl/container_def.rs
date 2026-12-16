// Responsibility: Erased container definition, child segment lifecycle, and self-contained group reconciliation.

use crate::dsl::children::{flatten_segments, ChildSegment};
use crate::dsl::core_props::{CoreElement, CoreProps, HasCoreProps};
use crate::dsl::element::{Element, ElementNode, IntoElement};
use crate::dsl::element_ref::ElementRef;
use crate::dsl::prop::settle;
use crate::dsl::reconcile_children::reconcile_children;
use crate::dsl::reconcile_ctx::ReconcileCtx;
use crate::foundation::*;
use crate::input::handlers::NodeHandlers;
use crate::input::{Activation, HandlerSet, HitTest};
use crate::reactive::context::{CtxId, Data, ProviderValue};
use crate::reactive::{Observer, ReactiveRuntime};
use crate::tree::binding::{ContainerLayoutTarget, DynamicBindings, NodeBindings};
#[cfg(test)]
use crate::tree::SubscriberRouter;
use crate::tree::{DirtyFlags, LayoutNode, NodeId, NodeKind, TreeArena};
use std::cell::RefCell;
use std::rc::Rc;

/// The erased container element: layout constraints, paint chain, and child segments.
#[derive(Clone)]
pub struct ContainerDef {
    pub key: Option<Key>,
    pub core: CoreProps,
    /// Contexts this box publishes to its subtree. Empty for almost every group; a viewport fills
    /// it so the content it scrolled can read where it is looking without being handed a handle.
    pub providers: Vec<Data>,
    pub width: Option<Sizing>,
    pub height: Option<Sizing>,
    pub transform: Transform,
    /// The camera this box projects its subtree with, when it is a plane (`<plane camera=…>`).
    ///
    /// Not a transform, because a plane's matrix is resolved against the box the engine scales
    /// about — see [`crate::tree::LayoutNode::camera`]. A live camera rides `DynamicBindings::camera`
    /// and lands on the node's own field on the paint drain.
    pub camera: Option<Camera>,
    pub paint: LayerPaint,
    pub layout: LayoutConfig,
    pub padding: Padding,
    /// Which axes this box cuts at its own edge.
    pub clip: ClipAxes,
    /// Where this box sits: in the flow or out of it, the anchor it pins to, and the coordinates it
    /// states. One field, because those four facts answer one question — see [`Placement`].
    pub placement: crate::dsl::placement::Placement,
    /// This box's own cross-axis alignment (`self-align=`), overriding the container's `items=`.
    pub self_align: Option<Alignment>,
    /// This box's own main-axis placement inside the share the allocator gave it (`self-justify=`).
    pub self_justify: Option<Alignment>,
    /// Which siblings share this box's bands (`share-rows=`/`share-cols=`), and what the parent
    /// resolved for the group. Author-stated names and parent-written extents, one value.
    pub sharing: Sharing,
    /// Where this box sits in its parent's tracks (`span=`/`at=`), physically.
    pub slot: Slot,
    pub is_overlay: bool,
    pub has_layer: bool,
    /// Viewport semantics: this group is a scroll viewport (damage's
    /// ancestor-clip threading + the blit shift rule key on it).
    pub scrollable: bool,
    /// The rubber band a viewport spends past its own content — the *settled* value, hint included.
    ///
    /// It has a static path like `margin` and `padding` because it has a static value: a band that
    /// nobody animates is a number the box states, and leaving it to the layout drain made
    /// `<scroll overscroll=40>` depend on the drain being opened for an unrelated reason.
    pub overscroll: f32,
    /// How this group animates out under a presence container (`exit=`).
    /// `None` — the default — leaves immediately.
    pub exit: Option<crate::dsl::presence::ExitDeclaration>,
    /// How this group animates IN on first mount (`enter=`). `None` — the
    /// default — mounts at its declared values.
    pub enter: Option<crate::dsl::presence::ExitDeclaration>,
    /// A motion whose playhead is this box's own travel through the viewport
    /// (`from=` + `timeline=`): the enter's twin with scroll position in place
    /// of the clock. `None` — the default — the box just sits where it lands.
    pub scroll_timeline: Option<crate::dsl::scroll_timeline::ScrollTimeline>,
    /// The shared-element identity (§5.2).
    pub layout_id: Option<String>,
    /// Whether a relayout of this box glides into place. `None` — the default —
    /// keeps the box's own default (it glides); `layout-motion="none"` states
    /// the opt-out.
    pub layout_motion: Option<bool>,
    /// Children compile as their own chunks (the virtual-list split).
    pub isolate_children: bool,
    /// Latched disabled (T3.4): the engine blocks hits at this box and
    /// refuses it focus; `@disabled` styles the dim.
    pub disabled: bool,
    /// Latched selection (T5.8 step 4): the owner's one-of-its-siblings choice.
    /// Latches the `@selected` bit at reconcile; mutual exclusion is the
    /// owner's job — the element never touches its siblings.
    pub selected: bool,
    pub aspect_ratio: Option<f32>,
    pub presence: LayoutPresence,
    /// Whether this group is drawn. A paint fact: the box keeps its slot (see `VisibleProp`).
    pub visible: bool,
    pub hit_test: HitTest,
    /// The moment this box's click fires — the press (`Activation::Down`, `activate="down"`) or the
    /// release that ends it (the default).
    pub activation: Activation,
    pub cursor: Option<crate::input::CursorIcon>,
    /// The accessibility declaration (T4.4) this box hands to the retained node.
    pub accessibility: crate::a11y::Accessibility,
    pub handlers: HandlerSet,
    /// The router-written axis bits this group declared, if any.
    pub axes: Option<crate::dsl::axis::AxisBits>,
    pub element_ref: Option<ElementRef>,
    pub portal_ref: Option<crate::dsl::portal_ref::PortalRef>,
    pub bindings: DynamicBindings,
    pub child_segments: Vec<ChildSegment>,
    /// The props this box applied, in the `(ORDER, NAME)` order it applied them — provenance the
    /// inspector reads and no frame ever touches (`devtools` only).
    #[cfg(feature = "devtools")]
    pub props: Vec<crate::dsl::AppliedProp>,
}

/// A container that declares nothing: the box a caller makes when it has only a *position* and a
/// handler to give — the popup overlay's full-window dismissal backdrop is the one caller today.
///
/// Written out rather than derived because three fields are not their type's zero: `padding` is
/// `ZERO` (a copy of transparent sides rather than a `Default` that would have to be inferred),
/// `visible` is `true` (a box you cannot see is a mistake, not a starting point), and `presence` is
/// `Present` (a container that begins mid-exit would need an owner to finish it).
impl Default for ContainerDef {
    fn default() -> Self {
        Self {
            key: None,
            core: CoreProps::default(),
            providers: Vec::new(),
            width: None,
            height: None,
            transform: Transform::IDENTITY,
            camera: None,
            paint: LayerPaint::default(),
            layout: LayoutConfig::default(),
            padding: Padding::ZERO,
            clip: ClipAxes::NONE,
            placement: crate::dsl::placement::Placement::default(),
            self_align: None,
            self_justify: None,
            sharing: Sharing::NONE,
            slot: Slot::AUTO,
            is_overlay: false,
            has_layer: false,
            scrollable: false,
            overscroll: 0.0,
            exit: None,
            enter: None,
            scroll_timeline: None,
            layout_id: None,
            layout_motion: None,
            isolate_children: false,
            disabled: false,
            selected: false,
            aspect_ratio: None,
            presence: LayoutPresence::Present,
            visible: true,
            hit_test: HitTest::default(),
            activation: Activation::default(),
            cursor: None,
            accessibility: crate::a11y::Accessibility::default(),
            handlers: HandlerSet::default(),
            axes: None,
            element_ref: None,
            portal_ref: None,
            bindings: DynamicBindings::default(),
            child_segments: Vec::new(),
            #[cfg(feature = "devtools")]
            props: Vec::new(),
        }
    }
}

impl HasCoreProps for ContainerDef {
    #[inline(always)]
    fn core_props(&self) -> &CoreProps {
        &self.core
    }
}

impl CoreElement for ContainerDef {
    #[inline(always)]
    fn core_props_mut(&mut self) -> &mut CoreProps {
        &mut self.core
    }
}

/// The two observers a group evaluates under before its children are reconciled.
///
/// Two rather than three: a paint binding and a scroll offset drain through the same arm, so a group
/// with only a scroll offset has one too — and a `None` is a domain with nothing dynamic to read.
struct Domains {
    /// The LAYOUT|MEASURE observer, when that domain is bound.
    measure: Option<Observer>,
    /// The PAINT observer, when the paint or the scroll domain is bound.
    paint: Option<Observer>,
}

/// One evaluation per dynamic domain, under that domain's observer.
///
/// Returns whether any rule it evaluated landed a value the node did not already hold. A rebuild that
/// says the same thing twice is the ordinary frame of a windowed page, and a rule that answers
/// differently is a change the reconcile has to report — the two halves of the mark, one from the
/// declarations and one from the rules.
fn eval_first(
    id: NodeId,
    arena: &mut TreeArena,
    runtime: &Rc<RefCell<ReactiveRuntime>>,
    domains: Domains,
) -> bool {
    let Domains { measure, paint } = domains;
    let mut moved = false;
    if let Some(sub) = measure {
        runtime.borrow_mut().push_observer(sub);
        let n = arena.get_mut(id);
        let b = n.state.core.bindings.clone();
        moved |= b.update_layout(&mut n.style);
        moved |= b.update_group_layout(&mut ContainerLayoutTarget::of(&mut n.style));
        moved |= b.update_presence(&mut n.state.core.presence);
        runtime.borrow_mut().pop_observer();
    }
    if let Some(sub) = paint {
        runtime.borrow_mut().push_observer(sub);
        let n = arena.get_mut(id);
        let b = n.state.core.bindings.clone();
        moved |= b.update_transform(n.state.core.declared_transform, &mut n.transform);
        moved |= b.update_camera(n.state.core.declared_camera, &mut n.camera);
        moved |= b.update_paint(&mut n.style.paint);
        moved |= b.update_z(&mut n.style.z_index);
        moved |= b.update_visible(&mut n.style.visible);
        runtime.borrow_mut().pop_observer();
    }
    moved
}

impl ContainerDef {
    /// Everything the arena has to be told about this group once its id exists: the element and
    /// portal handles it attaches, and the fact that its motion is driven by its own scrolling.
    ///
    /// The element handle also hands its typed listener registry to the node: a subscription is a
    /// statement about where an element is, so it travels with the bind that says where that is.
    ///
    /// A portal anchor must declare no children of its own: the anchor's child list belongs to the
    /// portal that claims it, and a group writing that same list would erase the portaled nodes on
    /// every rebuild (and be erased by them in turn). The bind is refused rather than silently
    /// letting the two owners alternate.
    fn attach_declarations(&self, arena: &mut TreeArena, id: NodeId) {
        // Arming the timeline scan here — the one place reconcile hands the arena to a group's own
        // declarations — is what lets the frame loop ask a single bool instead of walking the tree.
        if self.scroll_timeline.is_some() {
            arena.note_scroll_timeline();
        }
        if let Some(handle) = &self.element_ref {
            handle.bind(arena, id);
            // The ref addresses the instance: its axes resolve to the store this group installs, so
            // a sibling's condition can read a state this box owns.
            if let Some(axes) = &self.axes {
                handle.bind_axes(&axes.handle);
            }
            arena.get_mut(id).state.input.typed = handle.listeners().clone();
        }
        if let Some(handle) = &self.portal_ref {
            if self.child_segments.is_empty() {
                handle.bind(arena, id);
            } else {
                handle.note_childless_anchor();
            }
        }
    }

    /// Writes this group's declaration over the node's, and reports whether anything moved.
    ///
    /// Takes `&self`: elements are shared behind `Element`, the arena owns
    /// the state, and a by-value take here forced a full deep clone of the
    /// definition (bindings, segments, handlers) on EVERY re-render.
    ///
    /// The report is the half of the reconcile's dirty mark that a rebuild owes: a windowed page
    /// rebuilds every mounted cell on every frame and every one of them says exactly what it said
    /// last frame, so a write that cannot tell the two apart makes the page re-solve itself for
    /// nothing. `settle` compares at the write site, which is the only place the old value is still
    /// there.
    fn apply_style(&self, node: &mut LayoutNode, inherited_motion: bool) -> bool {
        let mut moved = false;
        moved |= settle(&mut node.state.core.presence, &self.presence);
        moved |= settle(&mut node.style.visible, &self.visible);
        node.state.core.declared_transform = self.transform;
        moved |= settle(&mut node.transform, &self.transform);
        node.state.core.declared_camera = self.camera;
        moved |= settle(&mut node.camera, &self.camera);
        moved |= settle(&mut node.style.layout, &self.layout);
        moved |= settle(&mut node.style.aspect_ratio, &self.aspect_ratio);
        moved |= settle(&mut node.style.padding, &self.padding);
        moved |= settle(&mut node.style.clip, &self.clip);
        moved |= settle(&mut node.style.position, &self.placement.position);
        moved |= settle(&mut node.style.self_align, &self.self_align);
        moved |= settle(&mut node.style.self_justify, &self.self_justify);
        moved |= settle(&mut node.style.insets, &self.placement.insets);
        moved |= settle(&mut node.style.world, &self.placement.world);
        moved |= settle(&mut node.style.within, &self.placement.within);
        moved |= settle(&mut node.style.sharing, &self.sharing);
        moved |= settle(&mut node.style.slot, &self.slot);
        moved |= settle(&mut node.style.anchor, &self.placement.anchor);
        moved |= settle(&mut node.style.is_overlay, &self.is_overlay);
        moved |= settle(&mut node.style.has_layer, &self.has_layer);
        moved |= settle(&mut node.style.scrollable, &self.scrollable);
        moved |= settle(&mut node.style.overscroll, &self.overscroll);
        moved |= settle(&mut node.style.isolate_children, &self.isolate_children);
        moved |= settle(&mut node.style.reserve, &self.placement.reserve);
        moved |= settle(&mut node.style.hit_test, &self.hit_test);
        moved |= settle(&mut node.style.activation, &self.activation);
        moved |= settle(&mut node.style.cursor, &self.cursor);
        moved |= settle(&mut node.style.accessibility, &self.accessibility);
        moved |= settle(&mut node.style.exit, &self.exit);
        moved |= settle(&mut node.style.enter, &self.enter);
        moved |= settle(&mut node.style.layout_id, &self.layout_id);
        // Motion is the container's declaration and the subtree's inheritance: a box that says
        // nothing glides exactly when the container it is being reconciled into does, and one that
        // says nothing at all anywhere jumps.
        moved |= settle(
            &mut node.style.layout_motion,
            &self.layout_motion.unwrap_or(inherited_motion),
        );
        moved |= settle(&mut node.style.paint, &self.paint);
        #[cfg(feature = "devtools")]
        {
            moved |= settle(&mut node.style.props, &self.props);
        }
        // The timeline is the enter's twin, and it needs one thing apply_style alone can give it:
        // the composite its fade rides over, read here because this is the one moment the paint is
        // the *declared* paint and not a pose this type already wrote. The capture runs whenever the
        // node holds a timeline, equal or not, because a paint that moved under an unchanged
        // timeline is exactly a composite that has to be re-read.
        moved |= settle(&mut node.style.scroll_timeline, &self.scroll_timeline);
        if let Some(timeline) = node.style.scroll_timeline.as_mut() {
            timeline.capture(node.style.paint.composite.clone());
        }
        moved |= self.core.apply_to_node(node);
        // A `clamp(...)` bound is the more specific of the two statements, so it lands last:
        // `w=clamp(280, "fill", 600)` and `w="fill" min_w=280 max_w=600` reach the same three fields,
        // and `apply_to_node` clearing them to `None` cannot erase a bound the size prop declared.
        for (sizing, is_width) in [(self.width, true), (self.height, false)] {
            if let Some(sizing) = sizing {
                moved |= crate::dsl::prop::apply_sizing(&mut node.style, is_width, sizing);
            }
        }
        moved
    }

    pub fn reconcile(&self, ctx: &mut ReconcileCtx<'_>, existing: Option<NodeId>) -> NodeId {
        // A group rebuilds its node and its provider map, which is the tree's own business: the
        // privileged accessors exist for this, not for extension code.
        let (runtime, arena, router) = ctx.parts_mut();
        let id = existing.unwrap_or_else(|| arena.insert(LayoutNode::default()));
        // NO clean_orphaned_children here: the key diff below reconciles
        // against the live children and purges exactly the stale keys
        // (reconcile_children's Remove arm). This line used to wipe every
        // retained child BEFORE the diff could match keys, so every
        // reconcile of every group remounted its whole child list — with
        // per-frame reactive re-flattens (scroll windows, dynamic rows) that
        // meant re-shaping, re-laying-out, re-compiling, and mount/unmount
        // damage for every row on every frame (the virtual list's
        // flash-then-vanish). Zero-baggage: the diff IS the cleanup.
        let provided = self.publish_providers(id, arena);
        let _eval_node = crate::reactive::context::enter_node(id, arena);

        // ── Reactive registration ────────────────────────────────────────
        // The reactive drain reaches nodes ONLY through subscriber→router
        // entries, and dynamic props subscribe only under their subscriber's
        // observer. The old `reconcile_group.rs` registered per-domain subs
        // and evaluated every dynamic binding once, right here, with the
        // observer pushed; the elements refactor dropped both halves and
        // every group-attached dynamic prop (scroll offsets, transforms,
        // dynamic paint) froze at its initial value forever. Restored to the
        // leaf's own dance (`primitive_def.rs`) + the scheduler's drain contract.
        let store = &self.bindings;
        // Domain split (mirrors the pre-refactor `reconcile_group.rs`):
        // - MEASURE|LAYOUT: width/height/presence — anything that resizes or
        //   presence-toggles the box — plus dynamic child segments (their
        //   re-merge runs in the drain's layout arm);
        // - PAINT: the whole transform family (transform, z, pose x/y/scale/
        //   rotate) plus the paint chain — these move the transform, never
        //   the box, so they must drain under the arm that recomposes
        //   `update_transform`;
        // - SCROLL: the scroll offsets (paint-class, separate so the damage
        //   plan can apply the scroll rule).
        // Getting a domain wrong freezes it: a transform bound under
        // `measure_sub` drains as MEASURE|LAYOUT, which never recomposes the
        // transform (the X+Y drift row froze exactly this way).
        let pose_bound = store.pose.as_ref().is_some_and(|p| p.is_bound());
        // The binding slots only hold dynamic closures (static props resolve
        // at build time and leave the slot None), so slot presence == dynamic.
        let has_dyn_measure = store.width.is_some()
            || store.height.is_some()
            || store.presence.is_some()
            || store.group_layout.is_some()
            || self
                .child_segments
                .iter()
                .any(|s| matches!(s, ChildSegment::Dynamic(_)));
        // A camera is paint-class: it re-projects the subtree without touching a box. Leaving it out
        // of this list gave a plane no subscriber at all, so the camera it was built with was the
        // camera it kept — a pan moved the signal and the picture did not move.
        let has_dyn_paint = store.paint.is_some()
            || store.camera.is_some()
            || store.transform.is_some()
            || store.z_index.is_some()
            || store.visible.is_some()
            || pose_bound;
        let has_dyn_scroll = store.scroll_offset_x.is_some() || store.scroll_offset_y.is_some();

        let m_sub = has_dyn_measure.then(|| router.measure_sub(id, &mut runtime.borrow_mut()));
        let p_sub = has_dyn_paint.then(|| router.paint_sub(id, &mut runtime.borrow_mut()));
        let s_sub = has_dyn_scroll.then(|| router.scroll_sub(id, &mut runtime.borrow_mut()));
        let any_sub = m_sub.or(p_sub).or(s_sub);

        let bindings = NodeBindings::from_store(self.bindings.clone());
        let handlers = NodeHandlers::from_store(self.handlers.clone());
        // The answer this box inherits, read before its own style is written: the container that is
        // reconciling it opened the scope (`enter_layout_motion`), because the tree's `parent` link
        // is set after a child list reconciles, not before.
        let inherited_motion = crate::tree::style::inherited_layout_motion();
        let node = arena.get_mut(id);
        // A node that was a leaf a moment ago is the one thing this rebuild cannot judge by its
        // declarations: the leaf's state is dropped below, and the kind change is what the compile
        // reads to decide it has to emit this node at all.
        let was_group = matches!(node.kind, NodeKind::Group);
        node.state.core.bindings = bindings;
        node.state.input.handlers = handlers;
        node.state.input.axes = self.axes.clone();
        // The store learns which node owns it: a write reaches the nodes that read it, and the owner
        // is one of them.
        if let Some(axes) = &node.state.input.axes {
            axes.handle.install(id);
        }
        // T3.4: a disabled group latches its bit through the shared handle —
        // the same write path the router uses, so conditions and hit tests
        // see one mask.
        if self.disabled {
            if let Some(bits) = &node.state.input.axes {
                bits.set_disabled(true);
            }
        }
        // T5.8 step 4: the owner's selection latches through the same handle
        // as the router writes and the disabled latch — one mask, one write
        // path. Sibling exclusion stays with the owner: an element never
        // touches its siblings' masks.
        if let Some(bits) = &node.state.input.axes {
            bits.set_selected(self.selected);
        }
        node.state.leaf_state = None;
        node.kind = NodeKind::Group;

        let declared = self.apply_style(node, inherited_motion);

        self.attach_declarations(arena, id);

        // ── First evaluation of the dynamic props ───────────────────────
        // Each domain evals once under its subscriber's observer, so the signal reads attach to the
        // sub that later writes route through, and the FIRST composed values commit like
        // `apply_node_binding` would. Without it the reads escape untracked and the node never
        // drains — every group-attached dynamic prop would freeze.
        let evaluated = eval_first(
            id,
            arena,
            runtime,
            Domains {
                measure: m_sub.map(Observer::Subscriber),
                paint: p_sub.or(s_sub).map(Observer::Subscriber),
            },
        );

        // ── The mark, which is a difference and not a call ──────────────
        // The mark is what a rebuild *changed*: the declarations `apply_style` compared one field at
        // a time, the rules `eval_first` re-ran, and the one thing neither can see — a node that
        // arrived as something else, which has no rect and no chunk yet. A rebuild that moved none of
        // them is a node the layout pass, the damage walk and the compile can all skip, and on a
        // scroll page that is every mounted cell that did not change: a window builds fresh
        // `Element`s for its cells on every frame, and restating a value is not a change.
        //
        // What is deliberately *not* part of the question: the bindings, handlers and axes the
        // rebuild replaced (input and the reactive graph, no geometry) and the child list, whose
        // gain, loss or reorder marks this node in `reconcile_children` where it is decided.
        if !was_group || declared || evaluated {
            arena.mark_dirty(
                id,
                DirtyFlags::MEASURE | DirtyFlags::LAYOUT | DirtyFlags::PAINT,
            );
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
                runtime
                    .borrow_mut()
                    .push_observer(Observer::Subscriber(sub));
            }
            // The container names itself as the list its children belong to, for the length of the
            // flatten: a keyed row's identity is `(this container, its key)`, so two lists of the
            // same item ids are two owners instead of one, and this list rebuilt is still the same
            // owner because the node outlives the rebuild.
            let _list_owner = crate::reactive::hooks::enter_list_owner(id.packed());
            let built = crate::reactive::Cx::new(Rc::clone(runtime))
                .enter(|| flatten_segments(&self.child_segments));
            if any_sub.is_some() {
                runtime.borrow_mut().pop_observer();
            }
            built
        } else {
            flatten_segments(&self.child_segments)
        };
        let _descent = (!provided.is_empty())
            .then(|| crate::reactive::context_scope::enter_descent(&provided));
        // The layout-motion answer travels the same way a grant does, and for the same reason: the
        // subtree is constructed and reconciled from here, so "inside this container" is a fact only
        // this call site knows.
        let motion = arena.get(id).style.layout_motion;
        let _motion = crate::tree::style::enter_layout_motion(motion);
        reconcile_children(runtime, arena, router, id, children);
        id
    }
}

impl ContainerDef {
    /// Publishes this box's contexts to its subtree — the viewport's `ScrollArea`.
    ///
    /// The same three moves `ProviderElement` makes, on the node that already exists, so publishing
    /// costs no wrapper node and cannot re-parent an absolutely positioned child. Returns the entries
    /// for the caller to hold as a descent guard while the children reconcile.
    fn publish_providers(&self, id: NodeId, arena: &mut TreeArena) -> Vec<(CtxId, ProviderValue)> {
        let provided: Vec<(CtxId, ProviderValue)> = self
            .providers
            .iter()
            .map(|grant| (grant.id(), grant.reader()))
            .collect();
        if !provided.is_empty() {
            arena.get_mut(id).state.core.provided = Some(provided.clone());
        }
        provided
    }
}

impl ElementNode for ContainerDef {
    #[inline(always)]
    fn key(&self) -> Option<Key> {
        self.key.clone()
    }
    #[inline(always)]
    fn core_props(&self) -> &CoreProps {
        &self.core
    }
    fn reconcile(&self, ctx: &mut ReconcileCtx<'_>, existing: Option<NodeId>) -> NodeId {
        self.reconcile(ctx, existing)
    }
}

impl IntoElement for ContainerDef {
    #[inline(always)]
    fn into_element(self) -> Element {
        Element::new(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::{LayoutPresence, Position, Transform};
    use crate::reactive::prop::Prop;
    use crate::reactive::{ReactiveRuntime, Signal};
    use crate::runtime::Engine;
    use std::cell::RefCell;

    /// Re-reconciling the same group must not duplicate router entries: every
    /// reconcile re-registers, and `measure_sub`/`scroll_sub` must return the
    /// same subscriber. Growth here would make every re-rendered group leak
    /// a subscriber and double-fire every later write.
    #[test]
    fn re_reconcile_does_not_multiply_subscribers() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let mut arena = TreeArena::new();
        let mut router = SubscriberRouter::new();

        // Build the def through the DSL the app uses: an element whose
        // reconcile is the one under test. `ContainerDef` is core's element
        // node; construct one directly (core has no `group()` shorthand —
        // that lives in elements above).
        let offset = Signal::new(Rc::clone(&runtime), 4.0f32);
        let build_def = || {
            let dy = Prop::Dynamic(Rc::new({
                let offset = offset;
                move || offset.get()
            }));
            ContainerDef {
                camera: None,
                self_align: None,
                self_justify: None,
                sharing: Default::default(),
                slot: Default::default(),
                #[cfg(feature = "devtools")]
                props: Vec::new(),
                key: None,
                exit: None,
                enter: None,
                scroll_timeline: None,
                layout_id: None,
                layout_motion: None,
                core: Default::default(),
                providers: Vec::new(),
                width: None,
                height: None,
                transform: Transform::IDENTITY,
                paint: Default::default(),
                layout: Default::default(),
                padding: Default::default(),
                clip: ClipAxes::NONE,
                is_overlay: false,
                has_layer: false,
                scrollable: false,
                overscroll: 0.0,
                isolate_children: false,
                disabled: false,
                selected: false,
                aspect_ratio: None,
                presence: LayoutPresence::Present,
                visible: true,
                hit_test: Default::default(),
                activation: Default::default(),
                cursor: None,
                accessibility: crate::a11y::Accessibility::default(),
                handlers: Default::default(),
                element_ref: None,
                portal_ref: None,
                bindings: DynamicBindings {
                    scroll_offset_y: dy.dynamic_closure(),
                    ..Default::default()
                },
                child_segments: Vec::new(),
                axes: None,
                placement: crate::dsl::placement::Placement {
                    position: Position::Absolute,
                    reserve: false,
                    anchor: None,
                    ..Default::default()
                },
            }
        };

        let id = {
            let mut ctx = ReconcileCtx::new(&runtime, &mut arena, &mut router);
            build_def().reconcile(&mut ctx, None)
        };
        let subs_after_first = router.subscribers_of(id).len();

        {
            let mut ctx = ReconcileCtx::new(&runtime, &mut arena, &mut router);
            build_def().reconcile(&mut ctx, Some(id));
        }
        let subs_after_second = router.subscribers_of(id).len();

        runtime.borrow_mut().end_build_window(true);

        assert_eq!(
            subs_after_first, subs_after_second,
            "re-reconcile multiplied subscribers"
        );
        assert!(subs_after_first >= 1, "no subscriber registered at all");
    }

    // Offline probe of the reactive engine: no window, frame-by-frame
    // stepping. Not a visual verdict — it validates that clock ticks
    // propagate to group-bound properties at all (the regression this
    // module caught: groups never registered subscribers, so every
    // group-attached dynamic prop froze at its initial value).
    mod reactive_probe {
        use super::*;
        use crate::prelude::*;

        /// The element under test: a group whose vertical offset is bound to
        /// the frame clock through a dynamic prop — the exact wiring the
        /// demos use for drift/auto-scroll motion. The mover is the group
        /// itself; the probe reads its composed `transform.ty`.
        #[component]
        fn ProbePage() -> impl IntoElement {
            let clock = use_frame_clock();
            let dy = Prop::Dynamic(Rc::new(move || {
                let secs = clock.get();
                let phase = ((secs % 2.0) / 2.0) as f32;
                let tri = if phase < 0.5 {
                    phase * 2.0
                } else {
                    2.0 - phase * 2.0
                };
                tri * 120.0
            }));
            Element::new(ContainerDef {
                camera: None,
                self_align: None,
                self_justify: None,
                sharing: Default::default(),
                slot: Default::default(),
                #[cfg(feature = "devtools")]
                props: Vec::new(),
                key: Some(Key::from("mover")),
                exit: None,
                enter: None,
                scroll_timeline: None,
                layout_id: None,
                layout_motion: None,
                core: Default::default(),
                providers: Vec::new(),
                width: None,
                height: None,
                transform: Transform::IDENTITY,
                paint: Default::default(),
                layout: Default::default(),
                padding: Default::default(),
                clip: ClipAxes::NONE,
                is_overlay: false,
                has_layer: false,
                scrollable: false,
                overscroll: 0.0,
                isolate_children: false,
                disabled: false,
                selected: false,
                aspect_ratio: None,
                presence: LayoutPresence::Present,
                visible: true,
                hit_test: Default::default(),
                activation: Default::default(),
                cursor: None,
                accessibility: crate::a11y::Accessibility::default(),
                handlers: Default::default(),
                element_ref: None,
                portal_ref: None,
                bindings: DynamicBindings {
                    scroll_offset_y: dy.dynamic_closure(),
                    ..Default::default()
                },
                child_segments: Vec::new(),
                axes: None,
                placement: crate::dsl::placement::Placement {
                    position: Position::Absolute,
                    reserve: false,
                    anchor: None,
                    ..Default::default()
                },
            })
        }

        fn mover_offset(engine: &Engine) -> Option<f32> {
            engine.with_arena(|arena, root| {
                let mut stack = vec![root];
                while let Some(id) = stack.pop() {
                    if arena.get(id).key().is_some_and(|k| k.as_str() == "mover") {
                        return Some(arena.get(id).transform.ty);
                    }
                    for child in arena.children(id) {
                        stack.push(child);
                    }
                }
                None
            })
        }

        /// A second probe: the transform family bound dynamically (the
        /// X+Y-drift-row class — a `Computed<Transform>` on `transform`).
        /// Must register in the PAINT domain: the drain recomposes the
        /// transform only under PAINT|SCROLL flags.
        #[component]
        fn ProbeTransformPage() -> impl IntoElement {
            let clock = use_frame_clock();
            let dy = Prop::Dynamic(Rc::new(move || {
                let secs = clock.get();
                let phase = ((secs % 2.0) / 2.0) as f32;
                let tri = if phase < 0.5 {
                    phase * 2.0
                } else {
                    2.0 - phase * 2.0
                };
                Transform::from_translation(0.0, tri * 120.0)
            }));
            Element::new(ContainerDef {
                camera: None,
                self_align: None,
                self_justify: None,
                sharing: Default::default(),
                slot: Default::default(),
                #[cfg(feature = "devtools")]
                props: Vec::new(),
                key: Some(Key::from("mover")),
                exit: None,
                enter: None,
                scroll_timeline: None,
                layout_id: None,
                layout_motion: None,
                core: Default::default(),
                providers: Vec::new(),
                width: None,
                height: None,
                transform: Transform::IDENTITY,
                paint: Default::default(),
                layout: Default::default(),
                padding: Default::default(),
                clip: ClipAxes::NONE,
                is_overlay: false,
                has_layer: false,
                scrollable: false,
                overscroll: 0.0,
                isolate_children: false,
                disabled: false,
                selected: false,
                aspect_ratio: None,
                presence: LayoutPresence::Present,
                visible: true,
                hit_test: Default::default(),
                activation: Default::default(),
                cursor: None,
                accessibility: crate::a11y::Accessibility::default(),
                handlers: Default::default(),
                element_ref: None,
                portal_ref: None,
                bindings: DynamicBindings {
                    transform: dy.dynamic_closure(),
                    ..Default::default()
                },
                child_segments: Vec::new(),
                axes: None,
                placement: crate::dsl::placement::Placement {
                    position: Position::Absolute,
                    reserve: false,
                    anchor: None,
                    ..Default::default()
                },
            })
        }

        #[test]
        fn transform_binding_advances_bound_properties() {
            let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
            runtime.borrow_mut().begin_build_window();
            let cx = Cx::new(Rc::clone(&runtime));
            let root = cx.enter_keyed("root", || ProbeTransformPage().into_element());
            let mut engine = Engine::with_runtime()
                .runtime(Rc::clone(&runtime))
                .root(root)
                .width(300)
                .height(400)
                .call();
            runtime.borrow_mut().end_build_window(true);

            engine.advance(1.0 / 60.0);
            engine.frame();
            let y1 = mover_offset(&engine).expect("mover mounted");

            for _ in 0..30 {
                engine.advance(1.0 / 60.0);
                engine.frame();
            }
            let y2 = mover_offset(&engine).expect("mover still mounted");
            assert!(
                (y2 - y1).abs() > 1.0,
                "transform-bound offset did not move: {y1} -> {y2}"
            );
        }

        #[test]
        fn frame_clock_advances_bound_properties() {
            let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
            runtime.borrow_mut().begin_build_window();
            let cx = Cx::new(Rc::clone(&runtime));
            let root = cx.enter_keyed("root", || ProbePage().into_element());
            let mut engine = Engine::with_runtime()
                .runtime(Rc::clone(&runtime))
                .root(root)
                .width(300)
                .height(400)
                .call();
            runtime.borrow_mut().end_build_window(true);

            // Link 1: the frame clock's ticker actually registered.
            let t0 = runtime.borrow().ticker_count();
            assert!(t0 >= 1, "no tickers registered after root build ({t0})");

            engine.advance(1.0 / 60.0);
            engine.frame();
            let y1 = mover_offset(&engine).expect("mover mounted");

            for _ in 0..30 {
                engine.advance(1.0 / 60.0);
                engine.frame();
            }

            // Link 2: the reactive tick ran (frame_seconds advances per tick call).
            let secs = runtime.borrow().frame_seconds();
            assert!(secs > 0.3, "reactive::tick never ran: frame_seconds={secs}");

            // Link 3: the tickers survived (not retired mid-run).
            let t1 = runtime.borrow().ticker_count();
            assert!(t1 >= 1, "tickers vanished during the run: {t0} -> {t1}");

            // Link 4: the bound property followed.
            let y2 = mover_offset(&engine).expect("mover still mounted");
            assert!(
                (y2 - y1).abs() > 1.0,
                "bound offset did not move: {y1} -> {y2}"
            );
        }
    }
}
