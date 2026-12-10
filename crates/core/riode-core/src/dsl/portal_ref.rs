// Responsibility: The portal handle — an anchor an app renders into from elsewhere, and the drain that applies queued content.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::element::{Element, IntoElement};
use super::imports::*;
use super::reconcile_children::reconcile_children;

/// The shared state behind one or more [`PortalRef`] handles.
struct PortalInner {
    /// The anchor node, once reconciliation has bound it.
    node: Cell<Option<NodeId>>,
    /// The desired child list of the anchor. `mount` appends, `replace`
    /// replaces, `unmount` clears; the drain reconciles this list into the
    /// anchor exactly as if it were the anchor's declared children.
    content: RefCell<Vec<Element>>,
    /// Whether `content` changed since the last drain. Set on every write and
    /// on every (re)bind, so a rebound anchor re-applies its content.
    dirty: Cell<bool>,
    /// The node id of the `<portal>` that currently owns the declarative
    /// content, if any. A second declarative writer is rejected: two owners
    /// of one child list would each see the other's nodes as unkeyed strays.
    owner: Cell<Option<NodeId>>,
    /// Which arena `node` and `owner` belong to. Node ids are unique only within
    /// one arena, so a handle outliving its engine must not be read against a
    /// different arena's ids — an index and generation can be re-issued.
    arena: Cell<Option<u64>>,
    /// Frames this handle has held content with no anchor bound, and whether the
    /// one diagnostic for that has been logged. Buffering is deliberate (the
    /// anchor may arrive later); buffering forever silently is not.
    unbound_frames: Cell<u32>,
    unbound_logged: Cell<bool>,
    /// One log per handle per kind of refusal, cleared when the handle binds
    /// cleanly again. A broken tree reconciles every frame; the point of the
    /// message is that it is read once, not that it is repeated.
    refused: Cell<bool>,
}

impl PortalInner {
    fn mark(&self) {
        self.dirty.set(true);
    }

    /// Whether this handle's ids belong to `arena`.
    fn in_arena(&self, arena: &TreeArena) -> bool {
        self.arena.get() == Some(arena.arena_id())
    }

    /// Logs `message` unless this handle already logged a refusal since its last
    /// clean bind. The alternative is the same line once per reconcile, which is
    /// noise, not information.
    fn log_once(&self, message: &str) {
        if self.refused.get() {
            return;
        }
        self.refused.set(true);
        tracing::error!("{message}");
    }
}

/// A handle to a portal anchor: an element whose children are driven from
/// outside its subtree.
///
/// The anchor is an ordinary element — a group with `ref={...}` bound to this
/// handle. Content written here becomes that element's children: it positions
/// in the anchor's coordinate space, paints with the anchor's layer, and takes
/// hits through the anchor's ancestors. Reactivity is unchanged: signals and
/// effects run in the scope where the content was written.
///
/// Writes are queued, not applied: `mount`, `replace`, and `unmount` update
/// the desired child list and mark the handle dirty; the drain at the top of
/// the next frame reconciles the list into the anchor through the same keyed
/// diff declarative children take. A mount queued before the anchor exists is
/// buffered and applied on the first frame the anchor is bound.
#[derive(Clone)]
pub struct PortalRef {
    inner: Rc<PortalInner>,
}

impl PortalRef {
    /// Creates an unbound handle and registers it with the portal registry.
    /// Prefer [`use_portal`], which also files the handle in the component's
    /// hook scope so a rebuild reuses it.
    pub fn new() -> Self {
        let inner = Rc::new(PortalInner {
            node: Cell::new(None),
            content: RefCell::new(Vec::new()),
            dirty: Cell::new(false),
            owner: Cell::new(None),
            arena: Cell::new(None),
            unbound_frames: Cell::new(0),
            unbound_logged: Cell::new(false),
            refused: Cell::new(false),
        });
        register(&inner);
        Self { inner }
    }

    /// Binds this handle to an anchor node. Called by the reconciler, not by
    /// client code. Re-binding (a rebuilt anchor) re-applies the content.
    ///
    /// A rebind to a node that sits inside the content this handle already
    /// owns is refused: that is an anchor nested in its own portal, where each
    /// drain mounts the content into its own subtree and grows a level.
    pub(crate) fn bind(&self, arena: &TreeArena, node: NodeId) {
        // An id from another arena is not "a previous anchor", it is a
        // different arena's node: drop it rather than compare it.
        if self.inner.arena.get() != Some(arena.arena_id()) {
            self.inner.node.set(None);
            self.inner.owner.set(None);
            self.inner.arena.set(Some(arena.arena_id()));
        }
        if let Some(prev) = self.inner.node.get() {
            if prev != node && arena.is_valid(prev) && is_descendant(arena, node, prev) {
                self.inner.log_once(
                    "riode: portal anchor re-bound inside its own portaled content (cycle); \
                     keeping the earlier anchor",
                );
                return;
            }
        }
        self.inner.node.set(Some(node));
        // A clean bind is the situation healing: the next refusal deserves its
        // own line again.
        self.inner.refused.set(false);
        self.inner.mark();
    }


    /// Says once, per handle, that an anchor declaring its own children was
    /// given a portal handle: the bind was refused, so the portal cannot mount.
    pub(crate) fn note_childless_anchor(&self) {
        self.inner.log_once(
            "riode: a portal anchor must be a childless element; this group declares children, so \
             `ref=` binds no portal (give the portal its own `<g ref=…>`)",
        );
    }

    /// Appends one element to the anchor's content.
    ///
    /// Takes anything that renders: `mount(view! { … })` is the imperative
    /// half of the portal, written at the site that owns the content.
    pub fn mount(&self, element: impl IntoElement) {
        self.inner
            .content
            .borrow_mut()
            .push(element.into_element());
        self.inner.mark();
    }

    /// Replaces the anchor's content with `elements`. Keys decide reuse, so a
    /// surviving key keeps its node, state, and running exit animations.
    pub fn replace(&self, elements: Vec<Element>) {
        *self.inner.content.borrow_mut() = elements;
        self.inner.mark();
    }

    /// Removes all content from the anchor.
    pub fn unmount(&self) {
        self.inner.content.borrow_mut().clear();
        self.inner.mark();
    }

    /// Claims declarative ownership for the `<portal>` whose marker node is
    /// `owner`, and installs its children as the content.
    ///
    /// A second live declarative writer is refused: two owners of one child list
    /// would each see the other's nodes as unkeyed strays. A stale owner (its
    /// marker node gone, or from an arena this handle no longer lives in) is
    /// replaced — that is the same portal re-mounting, not a rival.
    ///
    /// Returns whether the claim landed. Refusal is a log, not a panic: the
    /// rival `<portal>` renders nothing of its own, so the honest outcome is the
    /// first owner's content standing unchanged, and a panic here would blank
    /// the rival's *parent* for a mistake the user can read in the console.
    pub(crate) fn claim_declarative(
        &self,
        owner: NodeId,
        arena: &TreeArena,
        children: Vec<Element>,
    ) -> bool {
        let same_arena = self.inner.arena.get() == Some(arena.arena_id());
        if let Some(prev) = self.inner.owner.get() {
            if same_arena && prev != owner && arena.is_valid(prev) {
                self.inner.log_once(
                    "riode: a portal anchor is claimed by two <portal>s; the first one keeps it \
                     (give each its own anchor)",
                );
                return false;
            }
        }
        self.inner.arena.set(Some(arena.arena_id()));
        self.inner.owner.set(Some(owner));
        self.inner.unbound_frames.set(0);
        *self.inner.content.borrow_mut() = children;
        self.inner.mark();
        true
    }
}

impl PartialEq for PortalRef {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

impl Default for PortalRef {
    fn default() -> Self {
        Self::new()
    }
}

thread_local! {
    /// Every live portal handle. The engine is single-threaded by construction
    /// (the whole reactive graph is `Rc`/`RefCell`), so one thread-local is the
    /// whole registry.
    ///
    /// It holds the handles *strongly*, and that is load-bearing: an `Element`
    /// tree is dropped once it has been reconciled into the arena, so a
    /// `<portal on=handle>` is not a place a handle can live. If the registry
    /// were weak, a handle its portal element alone referred to would die
    /// between the reconcile that claimed it and the drain that mounts it, and
    /// the portal would mount nothing — silently. The entry is released when
    /// nobody can reach the handle and no anchor owns it (see `drain`).
    static REGISTRY: RefCell<Vec<Rc<PortalInner>>> = const { RefCell::new(Vec::new()) };
}

/// How long content may sit with no anchor before the drain says so, counted in
/// drain passes — at least one per frame, and up to four when the scheduler is
/// alternating with the reactive drain.
const UNBOUND_DRAIN_LIMIT: u32 = 120;

/// Releases every handle bound to a tree that is going away.
///
/// The registry is a rendezvous, not an owner: it holds handles strongly because a `<portal on=…>`
/// element is dropped once reconciled, so nothing else keeps them alive between the claim and the
/// drain. What it is *not* allowed to be is a place where a finished session's handles accumulate —
/// the drain cannot tell a live anchor from a dead one in an arena nobody will empty again, so the
/// arena says so itself, on the way out.
pub(crate) fn forget_arena(arena_id: u64) {
    REGISTRY.with(|registry| {
        registry.borrow_mut().retain(|inner| {
            if inner.arena.get() != Some(arena_id) {
                return true;
            }
            inner.arena.set(None);
            inner.node.set(None);
            inner.owner.set(None);
            inner.content.borrow_mut().clear();
            inner.dirty.set(false);
            // Dropped from the registry: it owns no anchor and the session that could have bound one
            // is gone, so the entry is unreachable state.
            false
        });
    });
}

/// How many handles the registry holds. Tests and diagnostics only.
#[cfg(test)]
pub(crate) fn live_count() -> usize {
    REGISTRY.with(|registry| registry.borrow().len())
}

fn register(inner: &Rc<PortalInner>) {
    REGISTRY.with(|registry| registry.borrow_mut().push(Rc::clone(inner)));
}

/// Whether `node` sits below `ancestor` in the arena. False for `ancestor`
/// itself: a node is not its own descendant.
fn is_descendant(arena: &TreeArena, node: NodeId, ancestor: NodeId) -> bool {
    let mut cursor = arena.is_valid(node).then(|| arena.parent(node)).flatten();
    while let Some(parent) = cursor {
        if parent == ancestor {
            return true;
        }
        cursor = arena.is_valid(parent).then(|| arena.parent(parent)).flatten();
    }
    false
}

/// A fresh portal handle, filed in the component's hook scope so a rebuild
/// reuses it — the same lifecycle [`crate::dsl::use_ref`] gives `ElementRef`.
pub fn use_portal() -> PortalRef {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);
    if scope.is_stable() {
        if let Some(existing) = recall_value::<PortalRef>(&scope, slot) {
            return existing;
        }
    }
    let fresh = PortalRef::new();
    if scope.is_stable() {
        remember_value(&scope, slot, &fresh);
    }
    fresh
}

/// Applies every dirty portal's content to its anchor.
///
/// Called by the frame scheduler after the reactive drain: builders and
/// signal writes have settled, so the content lists are final for this frame.
/// Returns the anchors that were reconciled; the scheduler re-runs the
/// reactive drain, because a mount's builders may have written signals.
pub(crate) fn drain(
    runtime: &Rc<RefCell<ReactiveRuntime>>,
    arena: &mut TreeArena,
    router: &mut SubscriberRouter,
) -> Vec<NodeId> {
    let mut reconciled: Vec<NodeId> = Vec::new();
    // A handle nobody can reach and no anchor owns is finished: it is an unused
    // handle, or a portal whose element and owner are both gone. Everything
    // else stays — including a handle only this registry still holds, because
    // that is exactly the handle a live `<portal>` claimed.
    REGISTRY.with(|registry| {
        registry
            .borrow_mut()
            .retain(|inner| Rc::strong_count(inner) > 1 || inner.owner.get().is_some());
    });
    let live: Vec<Rc<PortalInner>> = REGISTRY.with(|registry| registry.borrow().clone());
    for inner in live {
        // A handle bound to a different arena: its ids mean nothing here, and an
        // index plus generation can be re-issued, so reading them would write
        // into an unrelated node. Forget the binding rather than interpret it.
        // A handle bound to a different arena is not this drain's business — not to write, and not
        // to *clear* either. Clearing it was a cross-session write: one window's frame released
        // another window's anchor, and the handle's own teardown then found nothing to mount.
        if inner.arena.get().is_some() && !inner.in_arena(arena) {
            continue;
        }
        // Teardown: the `<portal>` that claimed this anchor is gone, so the
        // content goes with it. The owner's node id is generational, so a
        // recycled slot never looks like a live owner. Imperative mounts
        // survive: they have no owner node, only the handle.
        if let Some(owner) = inner.owner.get() {
            if !arena.is_valid(owner) {
                inner.owner.set(None);
                inner.content.borrow_mut().clear();
                inner.mark();
            }
        }
        // Buffering content until an anchor appears is deliberate — the anchor
        // may be declared later in the same frame. Buffering it forever without
        // a word is the failure this counts.
        let bound = inner.node.get().is_some_and(|n| arena.is_valid(n));
        if !bound {
            if inner.content.borrow().is_empty() {
                inner.unbound_frames.set(0);
                inner.unbound_logged.set(false);
            } else {
                let frames = inner.unbound_frames.get().saturating_add(1);
                inner.unbound_frames.set(frames);
                if frames == UNBOUND_DRAIN_LIMIT && !inner.unbound_logged.get() {
                    inner.unbound_logged.set(true);
                    tracing::error!(
                        "riode: a portal handle has carried content across {frames} drains with no \
                         anchor bound; nothing renders until some element binds `ref={{…}}` to it"
                    );
                }
            }
            continue;
        }
        inner.unbound_frames.set(0);
        inner.unbound_logged.set(false);
        if !inner.dirty.get() {
            continue;
        }
        inner.dirty.set(false);
        let node = inner.node.get().expect("bound above");
        let content = inner.content.borrow().clone();
        reconcile_children(runtime, arena, router, node, content);
        // A content group may have bound this same handle: the anchor would move
        // into its own subtree and grow a level per drain. The check belongs
        // here rather than in `bind`, because a parent link exists only once the
        // reconcile that mounts the child has written it.
        if let Some(current) = inner.node.get() {
            if current != node {
                inner.log_once(
                    "riode: portal anchor re-bound inside its own portaled content (cycle); \
                     keeping the anchor it was drained into",
                );
                inner.node.set(Some(node));
            }
        }
        arena.mark_dirty(node, DirtyFlags::MEASURE | DirtyFlags::LAYOUT);
        reconciled.push(node);
    }
    reconciled
}

