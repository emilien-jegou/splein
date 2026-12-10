// Responsibility: Polymorphic element contract, erased UI node handle, and child list conversion.

use crate::dsl::core_props::{CoreProps, HasCoreProps};
use crate::dsl::reconcile_ctx::ReconcileCtx;
use crate::foundation::Key;
use crate::tree::{LayoutNode, NodeId};
use std::rc::Rc;

pub trait ElementNode {
    fn key(&self) -> Option<Key>;
    fn core_props(&self) -> &CoreProps;
    /// The presence mode this element asks the engine to mount under, if any.
    /// Carried by wrappers (a `<if presence=…>` control tag's transport); the
    /// default is `None` — mount under the engine default (`Wait`).
    fn presence_mode(&self) -> Option<crate::dsl::presence::PresenceMode> {
        None
    }
    /// Reconciles this element into `existing` (or a fresh slot) through the ctx, which is the only
    /// handle it gets on the tree.
    fn reconcile(&self, ctx: &mut ReconcileCtx<'_>, existing: Option<NodeId>) -> NodeId;
}

/// Anything that renders into an `Element`.
pub trait IntoElement {
    fn into_element(self) -> Element;
}

impl IntoElement for Element {
    #[inline(always)]
    fn into_element(self) -> Element {
        self
    }
}

#[derive(Clone)]
pub struct Element(pub Rc<dyn ElementNode>);

impl Element {
    #[inline(always)]
    pub fn new<E: ElementNode + 'static>(node: E) -> Self {
        Self(Rc::new(node))
    }
    #[inline(always)]
    pub fn empty() -> Self {
        Self::new(EmptyElement)
    }
    #[inline(always)]
    pub fn key(&self) -> Option<Key> {
        self.0.key()
    }

    /// The presence mode this element asks the engine to mount under, if any.
    #[inline(always)]
    pub fn presence_mode(&self) -> Option<crate::dsl::presence::PresenceMode> {
        self.0.presence_mode()
    }

    #[inline(always)]
    pub fn reconcile(&self, ctx: &mut ReconcileCtx<'_>, existing: Option<NodeId>) -> NodeId {
        if let Some(id) = existing.filter(|id| ctx.is_valid(*id)) {
            // Component roots can be reconciled into a different element kind;
            // clear the previous boundary before the new element establishes
            // its own ownership (if any). The hook scope is *not* cleared here:
            // a component reconciling in place re-stamps the same scope a line
            // later, and releasing it first would drop the state the rebuild
            // exists to keep. A node that stops being a component keeps its
            // scope until the node leaves the tree, which is when the state is
            // dropped anyway.
            ctx.node_mut(id).component_owner = None;
        }
        self.0.reconcile(ctx, existing)
    }

    pub fn with_key(self, key: impl Into<Key>) -> Self {
        Self::new(KeyedElement {
            key: key.into(),
            inner: self.0,
        })
    }

    /// Names the hook scope that owns this element, for a node built by a row rather than by a
    /// `#[component]`.
    ///
    /// A keyed row's hooks are filed under the scope `enter_keyed` minted, and nothing on the node
    /// says so — a component stamps itself, a row cannot. Wrapping is how the list hands the
    /// identity to the reconciler without inventing a second registry keyed by element key.
    pub(crate) fn with_owner_scope(
        self,
        scope: crate::reactive::scope_identity::ScopeIdentity,
    ) -> Self {
        Self::new(OwnedByScope {
            scope,
            inner: self.0,
        })
    }

    pub fn summarize(&self) -> String {
        format!("Element key={:?}", self.key())
    }
}

/// Reading a finished element's props stays available; configuring them does not.
/// See [`HasCorePropsMut`]: without an implementation here, a fluent modifier on an
/// `Element` cannot compile.
impl HasCoreProps for Element {
    #[inline(always)]
    fn core_props(&self) -> &CoreProps {
        self.0.core_props()
    }
}

struct EmptyElement;
impl ElementNode for EmptyElement {
    fn key(&self) -> Option<Key> {
        None
    }
    fn core_props(&self) -> &CoreProps {
        &CoreProps::ZERO
    }
    fn reconcile(&self, ctx: &mut ReconcileCtx<'_>, existing: Option<NodeId>) -> NodeId {
        let Some(id) = existing.filter(|id| ctx.is_valid(*id)) else {
            return ctx.insert(LayoutNode::default());
        };
        ctx.clear_children(id);
        let key = ctx.key_of(id);
        let (rt, arena, router) = ctx.parts_mut();
        let component_owner = arena.get(id).component_owner.clone();
        // The reset replaces the node wholesale, so the two facts that belong to
        // the *instance* rather than to the element are carried across by hand:
        // its name, and the hook scope that owns the state it filed. Losing the
        // scope here would leave the runtime counting a node that no longer
        // names it, and nothing would ever dispose that scope.
        let owner_scope = arena.get(id).owner_scope.clone();
        let orphaned = router.unbind_node(id);
        {
            let mut runtime = rt.borrow_mut();
            for subscriber in orphaned {
                runtime.dispose_subscriber(subscriber);
            }
        }
        let node = arena.get_mut(id);
        *node = LayoutNode::default();
        node.key = key;
        node.component_owner = component_owner;
        node.owner_scope = owner_scope;
        id
    }
}

struct KeyedElement {
    key: Key,
    inner: Rc<dyn ElementNode>,
}

impl ElementNode for KeyedElement {
    fn key(&self) -> Option<Key> {
        Some(self.key.clone())
    }
    fn core_props(&self) -> &CoreProps {
        self.inner.core_props()
    }
    fn reconcile(&self, ctx: &mut ReconcileCtx<'_>, existing: Option<NodeId>) -> NodeId {
        if let Some(id) = existing.filter(|id| ctx.is_valid(*id)) {
            ctx.node_mut(id).component_owner = None;
        }
        let id = self.inner.reconcile(ctx, existing);
        ctx.set_key(Some(self.key.clone()), id);
        id
    }
}

/// A row's element, carrying the hook scope the row ran in.
///
/// See [`Element::with_owner_scope`]. It forwards the presence mode because a row may well be an
/// `<if presence=…>`; dropping it here would change how that row mounts purely because it is in a
/// list.
struct OwnedByScope {
    scope: crate::reactive::scope_identity::ScopeIdentity,
    inner: Rc<dyn ElementNode>,
}

impl ElementNode for OwnedByScope {
    fn key(&self) -> Option<Key> {
        self.inner.key()
    }

    fn core_props(&self) -> &CoreProps {
        self.inner.core_props()
    }

    fn presence_mode(&self) -> Option<crate::dsl::presence::PresenceMode> {
        self.inner.presence_mode()
    }

    fn reconcile(&self, ctx: &mut ReconcileCtx<'_>, existing: Option<NodeId>) -> NodeId {
        let id = self.inner.reconcile(ctx, existing);
        ctx.set_owner_scope(id, Some(self.scope.clone()));
        id
    }
}
