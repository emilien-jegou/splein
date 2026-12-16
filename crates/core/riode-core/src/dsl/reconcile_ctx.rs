// Responsibility: The one handle an element gets while it reconciles — narrow verbs that keep the
// tree's invariants, instead of the whole arena and router.

//! `roadmap/audit.md` C1: reconciliation used to hand every element author `&mut TreeArena` and
//! `&mut SubscriberRouter`, so `arena.get_mut(any_node)` could rewrite styles, dirty flags,
//! `NodeState`, presence signals and subscriptions for nodes the caller does not own. The
//! dirty-flag discipline, cache coherency and presence purge held by convention only.
//!
//! The ctx replaces that pair. Its constructor is `pub(crate)` — downstream code receives one, it
//! cannot mint one — and its public verbs are purpose-shaped: each does one thing an element
//! legitimately needs *and* the bookkeeping that thing implies (`mark_dirty` is what makes a style
//! write visible; `remove_subtree` is the purge, not a raw remove). The tree's own element kinds
//! still need to rebuild a node wholesale, so [`ReconcileCtx::parts_mut`] exists beside them, at
//! `pub(crate)`: privileged access, not public reach-in.

use std::cell::RefCell;
use std::rc::Rc;

use super::element::Element;
use super::imports::*;

/// What an element may do to the tree while it reconciles.
pub struct ReconcileCtx<'a> {
    runtime: &'a Rc<RefCell<ReactiveRuntime>>,
    arena: &'a mut TreeArena,
    router: &'a mut SubscriberRouter,
}

impl<'a> ReconcileCtx<'a> {
    /// Built by the reconciler alone: an element receives one, it never mints one.
    pub(crate) fn new(
        runtime: &'a Rc<RefCell<ReactiveRuntime>>,
        arena: &'a mut TreeArena,
        router: &'a mut SubscriberRouter,
    ) -> Self {
        Self {
            runtime,
            arena,
            router,
        }
    }

    /// The reactive runtime, for an element that must read or observe a signal while it builds.
    pub fn runtime(&self) -> &Rc<RefCell<ReactiveRuntime>> {
        self.runtime
    }

    /// Mounts a fresh node at the end of the arena and returns its id.
    pub fn insert(&mut self, node: LayoutNode) -> NodeId {
        self.arena.insert(node)
    }

    /// Whether an id still names a live node — the check before reusing an `existing` slot.
    pub fn is_valid(&self, id: NodeId) -> bool {
        self.arena.is_valid(id)
    }

    /// The key a node is filed under, if it has one.
    pub fn key_of(&self, id: NodeId) -> Option<Key> {
        self.arena.get(id).key.clone()
    }

    /// Files a node under a key, or clears it. The one writer of tree identity.
    pub fn set_key(&mut self, key: Option<Key>, id: NodeId) {
        self.arena.bind_key(key, id);
    }

    /// A node's children, in order, as an owned list.
    pub fn children(&self, id: NodeId) -> Vec<NodeId> {
        self.arena.children(id).into_iter().collect()
    }

    /// Replaces a node's child list.
    pub fn set_children(&mut self, parent: NodeId, children: Vec<NodeId>) {
        self.arena.set_children(parent, children);
    }

    /// Marks a node dirty. Every style write an element makes goes through this, which is what
    /// keeps the flag discipline from being a convention.
    pub fn mark_dirty(&mut self, id: NodeId, flags: DirtyFlags) {
        self.arena.mark_dirty(id, flags);
    }

    /// Subscribes a node to measure-domain invalidation, returning the subscriber id.
    pub fn subscribe_measure(&mut self, id: NodeId) -> SubscriberId {
        self.router.measure_sub(id, &mut self.runtime.borrow_mut())
    }

    /// Subscribes a node to paint-domain invalidation, returning the subscriber id.
    pub fn subscribe_paint(&mut self, id: NodeId) -> SubscriberId {
        self.router.paint_sub(id, &mut self.runtime.borrow_mut())
    }

    /// Removes a node and its subtree: subscribers disposed, spans filed for their key, presence
    /// and layout bookkeeping settled. The only removal an element may perform.
    pub fn remove_subtree(&mut self, id: NodeId) {
        let (runtime, arena, router) = self.parts_mut();
        super::cleanup::purge_node(runtime, arena, router, id);
    }

    /// Detaches every child of a node and purges them — a leaf or an empty element that is about to
    /// install its own content.
    pub fn clear_children(&mut self, id: NodeId) {
        let (runtime, arena, router) = self.parts_mut();
        super::cleanup::clean_orphaned_children(runtime, arena, router, id);
    }

    /// Reconciles a child list against what the node already holds: the diff, the presence runs and
    /// the order all land here.
    pub fn reconcile_children(&mut self, parent: NodeId, children: Vec<Element>) {
        let (runtime, arena, router) = self.parts_mut();
        super::reconcile_children::reconcile_children(runtime, arena, router, parent, children);
    }

    /// Reconciles one element into a slot, with the panic boundary around it.
    pub fn reconcile(&mut self, existing: Option<NodeId>, element: Element) -> NodeId {
        let (runtime, arena, router) = self.parts_mut();
        super::reconcile_children::reconcile_guarded(runtime, arena, router, existing, element)
    }

    // --- privileged: the tree's own element kinds ---
    //
    // A group or a leaf rebuilds its node field by field — style, kind, leaf state, bindings,
    // presence — and that is the tree's own business, not an extension point. These are
    // `pub(crate)` so an element outside this crate sees the verbs above and nothing else.

    /// The arena and router as the pair they are, for an element kind that rebuilds its node.
    pub(crate) fn parts_mut(
        &mut self,
    ) -> (
        &Rc<RefCell<ReactiveRuntime>>,
        &mut TreeArena,
        &mut SubscriberRouter,
    ) {
        (self.runtime, self.arena, self.router)
    }

    /// One node, read-only.
    pub(crate) fn arena(&self) -> &TreeArena {
        self.arena
    }

    /// One node, for an element kind that owns the node it is rebuilding.
    pub(crate) fn node_mut(&mut self, id: NodeId) -> &mut LayoutNode {
        self.arena.get_mut(id)
    }

    /// Records the hook scope the node's body ran in, or clears it.
    ///
    /// The only writer of [`LayoutNode::owner_scope`], and it keeps the runtime's node count in
    /// step: a scope's state is dropped exactly when its last retained node stops naming it, which
    /// is what makes "unmounting releases its resources" a rule rather than a hope. Re-stamping the
    /// same scope — a component reconciling in place, the common case — is a no-op, because
    /// otherwise every rebuild would release and re-retain the live state it is trying to keep.
    ///
    /// Disposal runs here rather than at the call site so every element kind gets it: the runtime
    /// borrow is released first, because dropping a hook cell runs its teardown, which reads and
    /// writes signals through this same runtime.
    ///
    /// One hand-over is *not* a disposal: a node whose owner becomes a scope inside the one it
    /// named, or the other way round. That pair is how nested components reconcile — a component
    /// boundary stamps the scope its body ran in on the node its body produced, then the boundary
    /// above it stamps its own on that same node — so the inner scope names the node for the length
    /// of one call and then hands it back. Judged as an unmount, that transient zero dropped the
    /// state a build had just recalled: the reload committed, the sweep saw an instance whose hook
    /// state was gone, released the signals it had re-filed, and the retained props read a stale
    /// `SignalId` on the next frame (`stale SignalId: slot 3 is at generation 1, handle names 0`,
    /// from `Mark::holds`). Nested state is only ever dropped with the outermost scope's subtree —
    /// which is what `drop_instance_subtree_state` already sweeps — so a hand-over inside one
    /// subtree releases the node count and nothing else.
    pub(crate) fn set_owner_scope(
        &mut self,
        id: NodeId,
        scope: Option<crate::reactive::scope_identity::ScopeIdentity>,
    ) {
        let previous = self.arena.get(id).owner_scope.clone();
        if previous == scope {
            return;
        }
        let released = previous
            .clone()
            .filter(|old| self.runtime.borrow_mut().release_scope(old))
            .filter(|old| !handed_over(old, scope.as_ref()));
        self.arena.get_mut(id).owner_scope = scope.clone();
        if let Some(scope) = &scope {
            self.runtime.borrow_mut().retain_scope(scope);
        }
        if let Some(scope) = released {
            self.runtime.borrow_mut().clear_departure(&scope);
            self.runtime.borrow_mut().clear_arrival(&scope);
            crate::reactive::hooks::drop_instance_subtree_state(self.runtime, &scope);
        }
    }
}

/// Whether a node passing between two scopes stays inside one subtree.
///
/// Either direction counts, because a component boundary does both: the body's scope takes the node
/// first and the boundary's own scope takes it back. Equal scopes never reach here — re-stamping one
/// is the early return above.
fn handed_over(
    previous: &crate::reactive::scope_identity::ScopeIdentity,
    next: Option<&crate::reactive::scope_identity::ScopeIdentity>,
) -> bool {
    next.is_some_and(|scope| scope.is_descendant_of(previous) || previous.is_descendant_of(scope))
}
