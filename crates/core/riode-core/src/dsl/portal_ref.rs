// Responsibility: The portal handle — an anchor an app renders into from elsewhere, and the drain that applies queued content.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use super::element::Element;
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
}

impl PortalInner {
    fn mark(&self) {
        self.dirty.set(true);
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
        });
        register(&inner);
        Self { inner }
    }

    /// Binds this handle to an anchor node. Called by the reconciler, not by
    /// client code. Re-binding (a rebuilt anchor) re-applies the content.
    pub(crate) fn bind(&self, node: NodeId) {
        self.inner.node.set(Some(node));
        self.inner.mark();
    }

    /// Appends one element to the anchor's content.
    pub fn mount(&self, element: impl Into<Element>) {
        self.inner.content.borrow_mut().push(element.into());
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
    /// A second live declarative writer is rejected: two owners of one child
    /// list would each see the other's nodes as unkeyed strays. A stale owner
    /// (its marker node no longer in the arena) is replaced silently — that
    /// is the same portal re-mounting, not a rival.
    pub(crate) fn claim_declarative(
        &self,
        owner: NodeId,
        arena: &TreeArena,
        children: Vec<Element>,
    ) {
        if let Some(prev) = self.inner.owner.get() {
            if prev != owner && arena.is_valid(prev) {
                panic!("portal: anchor already claimed by another <portal>");
            }
        }
        self.inner.owner.set(Some(owner));
        *self.inner.content.borrow_mut() = children;
        self.inner.mark();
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
    /// Every live portal handle, weakly. The engine is single-threaded by
    /// construction (the whole reactive graph is `Rc`/`RefCell`), so one
    /// thread-local is the whole registry; dropped handles drop out here.
    static REGISTRY: RefCell<Vec<Weak<PortalInner>>> = const { RefCell::new(Vec::new()) };
}

fn register(inner: &Rc<PortalInner>) {
    REGISTRY.with(|registry| registry.borrow_mut().push(Rc::downgrade(inner)));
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
    let live: Vec<Rc<PortalInner>> = REGISTRY.with(|registry| {
        registry
            .borrow_mut()
            .retain(|weak| weak.upgrade().is_some());
        registry
            .borrow()
            .iter()
            .filter_map(|weak| weak.upgrade())
            .collect()
    });
    for inner in live {
        if !inner.dirty.get() {
            continue;
        }
        inner.dirty.set(false);
        let Some(node) = inner.node.get() else {
            continue; // unbound: content stays buffered for the first bind
        };
        if !arena.is_valid(node) {
            continue; // anchor is gone; content waits for a re-bind
        }
        let content = inner.content.borrow().clone();
        reconcile_children(runtime, arena, router, node, content);
        arena.mark_dirty(node, DirtyFlags::MEASURE | DirtyFlags::LAYOUT);
        reconciled.push(node);
    }
    reconciled
}

