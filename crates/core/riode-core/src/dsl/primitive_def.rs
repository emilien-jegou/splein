// Responsibility: Erased leaf element definition, constructors, dirty tracking, and reconciliation.

use crate::dsl::cleanup::clean_orphaned_children;
use crate::dsl::core_props::{CoreElement, CoreProps, HasCoreProps};
use crate::dsl::reconcile_ctx::ReconcileCtx;
use crate::dsl::element::IntoElement;
use crate::dsl::element::{Element, ElementNode};
use crate::dsl::primitive::{PrimitiveBuilder, PrimitiveProps};
use crate::foundation::{Size, Sizing, Transform, ZIndex};
use crate::reactive::Observer;
use crate::tree::binding::{DynamicBindings, NodeBindings};
use crate::tree::kind::LeafChange;
use crate::tree::{
    DirtyFlags, LayoutNode, NodeId, NodeKind, Primitive, TreeArena,
};
use std::rc::Rc;

#[derive(Clone)]
pub struct PrimitiveDef {
    pub props: PrimitiveProps,
    pub primitive: Rc<dyn Primitive>,
    pub bindings: DynamicBindings,
    /// Whether a leaf-owned binding must be evaluated in the paint domain.
    pub paint_dynamic: bool,
    pub dynamic: bool,
}

impl PrimitiveDef {
    pub fn new<P: Primitive + 'static>(primitive: P) -> Self {
        Self {
            props: PrimitiveProps::default(),
            primitive: Rc::new(primitive),
            bindings: DynamicBindings::default(),
            paint_dynamic: false,
            dynamic: false,
        }
    }

    pub fn from_rc(primitive: Rc<dyn Primitive>) -> Self {
        Self {
            props: PrimitiveProps::default(),
            primitive,
            bindings: DynamicBindings::default(),
            paint_dynamic: false,
            dynamic: false,
        }
    }
}

impl HasCoreProps for PrimitiveDef {
    #[inline(always)]
    fn core_props(&self) -> &CoreProps {
        &self.props.core
    }
}

impl CoreElement for PrimitiveDef {
    #[inline(always)]
    fn core_props_mut(&mut self) -> &mut CoreProps {
        &mut self.props.core
    }
}

impl PrimitiveBuilder for PrimitiveDef {
    fn leaf(&mut self) -> &mut PrimitiveProps {
        &mut self.props
    }
}

impl ElementNode for PrimitiveDef {
    fn key(&self) -> Option<crate::foundation::Key> {
        self.props.key.clone()
    }
    fn core_props(&self) -> &CoreProps {
        &self.props.core
    }
    fn reconcile(&self, ctx: &mut ReconcileCtx<'_>, existing: Option<NodeId>) -> NodeId {
        // A leaf rebuilds its node field by field — kind, leaf state, selection, typed channel —
        // which is the tree's own business. The privileged accessors exist for this, not for
        // extension code.
        let (runtime, arena, router) = ctx.parts_mut();
        let id = existing.unwrap_or_else(|| arena.insert(LayoutNode::default()));
        clean_orphaned_children(runtime, arena, router, id);
        let _eval_node = crate::reactive::context::enter_node(id, arena);

        // A paint prop whose value is read installs the rule the *node style* already takes: the
        // bundle is `style.paint` on a leaf exactly as on a box, so a live `rounded`/`mask`/`shadow`
        // is one binding and no per-leaf plumbing. A leaf whose paint props were all values keeps
        // carrying none.
        let paint_rule = self.props.paint_rule();
        let paint_dynamic = self.paint_dynamic || paint_rule.is_some();
        let m_sub = self
            .dynamic
            .then(|| router.measure_sub(id, &mut runtime.borrow_mut()));
        let p_sub = paint_dynamic.then(|| router.paint_sub(id, &mut runtime.borrow_mut()));
        let mut store = self.bindings.clone();
        if let Some(rule) = paint_rule.clone() {
            store.paint = Some(rule);
        }
        let bindings = NodeBindings::from_store(store);
        arena.get_mut(id).state.core.bindings = bindings.clone();

        let fresh = Rc::clone(&self.primitive);
        if let Some(sub) = m_sub {
            runtime
                .borrow_mut()
                .push_observer(Observer::Subscriber(sub));
        }
        fresh.update_bindings(&bindings);
        if m_sub.is_some() {
            runtime.borrow_mut().pop_observer();
        }
        if let Some(sub) = p_sub {
            runtime
                .borrow_mut()
                .push_observer(Observer::Subscriber(sub));
            fresh.update_paint_bindings(&bindings);
            runtime.borrow_mut().pop_observer();
        }

        let old = arena.get(id).kind.primitive_rc();
        let (change, same_type): (LeafChange, bool) = match old.as_ref() {
            Some(prev) => match prev.reconcile(&*fresh) {
                Some(c) => (c, true),
                None => (
                    LeafChange {
                        dirty: DirtyFlags::MEASURE | DirtyFlags::LAYOUT | DirtyFlags::PAINT,
                        clear_selection: true,
                    },
                    false,
                ),
            },
            None => (
                LeafChange {
                    dirty: DirtyFlags::MEASURE | DirtyFlags::LAYOUT | DirtyFlags::PAINT,
                    clear_selection: true,
                },
                false,
            ),
        };

        if change.clear_selection && same_type {
            fresh.set_selected_span(&mut arena.get_mut(id).state, None);
        }
        // A leaf-type change invalidates the previous leaf's opaque state
        // outright: the slot is typed by the leaf implementation, and the
        // fresh instance starts from a clean state exactly as the old one
        // did (selection included).
        if !same_type {
            arena.get_mut(id).state.leaf_state = None;
        }
        apply_leaf_style(arena, id, &self.props, change.dirty);
        // The live half of the bundle, read under the paint subscriber so the first value is on the
        // node *and* the reads are registered: a rule evaluated outside an observer would paint the
        // right pixels once and never hear about the next write.
        if let (Some(sub), Some(rule)) = (p_sub, paint_rule) {
            runtime
                .borrow_mut()
                .push_observer(Observer::Subscriber(sub));
            let paint = rule();
            runtime.borrow_mut().pop_observer();
            let node = arena.get_mut(id);
            if node.style.paint != paint {
                node.style.paint = paint;
            }
        }
        arena.get_mut(id).kind = NodeKind::Leaf(fresh);
        // A keyed leaf that comes back is the same row, not a new one, so a selection that was
        // destroyed with it belongs here again. The memory is scoped to the live selection (it is
        // emptied whenever a new gesture starts), which is what keeps this from resurrecting a
        // selection the user already abandoned.
        if let Some(key) = arena.get(id).key.clone() {
            if let Some(span) = arena.selection_memory_mut().take(&key) {
                if let Some(restore) = arena.get(id).kind.primitive_rc() {
                    restore.set_selected_span(&mut arena.get_mut(id).state, Some(span));
                }
            }
        }
        // A leaf is a node, so a ref bound to it binds here exactly as it does on a group: the
        // handle learns its id, and its listener table becomes the node's typed channel. Skipping
        // the second half is what made a `<text ref=r>` subscribe into a void.
        if let Some(handle) = &self.props.element_ref {
            handle.bind(arena, id);
            arena.get_mut(id).state.input.typed = handle.listeners().clone();
        }
        id
    }
}

impl IntoElement for PrimitiveDef {
    fn into_element(self) -> Element {
        Element::new(self)
    }
}

fn apply_leaf_style(arena: &mut TreeArena, id: NodeId, props: &PrimitiveProps, extra: DirtyFlags) {
    // `x`/`y` on a leaf are a translate. The builders wrote these fields and nothing read them, so
    // an `<svg x=8 y=4>` sat at the origin: the same failure mode as a prop that changes nothing.
    let transform = Transform::from_translation(props.x.unwrap_or(0.0), props.y.unwrap_or(0.0));
    let width = props.width.unwrap_or(Sizing::of(Size::Auto));
    let height = props.height.unwrap_or(Sizing::of(Size::Auto));
    let (w, min_w, max_w) = width.fold();
    let (h, min_h, max_h) = height.fold();
    let node = arena.get(id);
    let changed = node.transform != transform
        || node.style.width != w
        || node.style.height != h
        || node.style.min_width != min_w.or(props.core.flex.min_width)
        || node.style.max_width != max_w.or(props.core.flex.max_width)
        || node.style.min_height != min_h.or(props.core.flex.min_height)
        || node.style.max_height != max_h.or(props.core.flex.max_height)
        || node.style.aspect_ratio != props.aspect_ratio
        || node.style.padding != props.padding
        || node.style.anchor != props.anchor
        || node.style.position != props.position
        || node.style.is_overlay != props.is_overlay
        || node.style.has_layer != props.has_layer
        || node.style.visible != props.visible
        || node.style.clip != props.clip.into()
        || node.style.paint != props.paint
        || node.style.margin != props.core.margin
        || node.style.z_index != ZIndex::from(props.core.z);

    let node_mut = arena.get_mut(id);
    // Leaf handlers (`<text on:click>`), the same write path a group uses.
    node_mut.state.input.handlers =
        crate::input::handlers::NodeHandlers::from_store(props.handlers.clone());
    node_mut.transform = transform;
    node_mut.style.width = w;
    node_mut.style.height = h;
    node_mut.style.aspect_ratio = props.aspect_ratio;
    node_mut.style.padding = props.padding;
    node_mut.style.anchor = props.anchor;
    node_mut.style.position = props.position;
    node_mut.style.is_overlay = props.is_overlay;
    node_mut.style.has_layer = props.has_layer;
    node_mut.style.visible = props.visible;
    node_mut.style.clip = props.clip.into();
    node_mut.style.paint = props.paint.clone();
    // A leaf declares nothing about motion, so it inherits: a run of text inside an animating list
    // travels with the box that holds it instead of jumping out of it on every reorder.
    node_mut.style.layout_motion = crate::tree::style::inherited_layout_motion();
    // The verdict is already `changed` above: the leaf compares the same four facts before it
    // writes them, so the report here is the one this function does not need twice.
    let _ = props.core.apply_to_node(node_mut);
    // A `clamp(...)` bound is the more specific statement of the two, so it lands last: `w=clamp(..)`
    // and `w=.. min_w=.. max_w=..` reach the same node.
    crate::dsl::prop::apply_sizing(&mut node_mut.style, true, width);
    crate::dsl::prop::apply_sizing(&mut node_mut.style, false, height);

    if changed || extra != DirtyFlags::NONE {
        arena.mark_dirty(
            id,
            DirtyFlags::MEASURE | DirtyFlags::LAYOUT | DirtyFlags::PAINT | extra,
        );
    }
}
