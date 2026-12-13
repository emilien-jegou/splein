// Single responsibility: A live handle to a mounted element, for reading the geometry it was given.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::axis::{Axes, Axis};
use super::super::event::{EventStream, TypedListeners};
use super::super::foundation::snapshot::GeometrySnapshot;
use super::super::foundation::ResolvedRect;
use super::super::input::handlers::Propagation;
use super::super::reactive::ReactiveRuntime;
use super::super::tree::NodeId;

mod geometry;

/// A handle to an element in the tree, created before that element exists.
///
/// The alternative to this is pushing measurements into signals: declare a sink, have layout
/// write it, subscribe, derive from the subscription. That is the right shape when a value
/// *changes* and something downstream has to follow — a row's height feeding its neighbour's
/// layout. It is the wrong shape for a client that simply wants to know where a thing is, because
/// it turns a read into a reaction: the reader has to predict that it will need the number,
/// subscribe in advance, and then invalidate whatever it derived. Reading geometry should not be
/// able to schedule a frame.
///
/// So this is a pull handle. `bind_ref` attaches it during reconciliation, when the node id is
/// finally known, and `rect` reads the frame's published geometry directly. Nothing here is
/// reactive, so asking a question cannot dirty a node, cannot feed back into the layout pass
/// that produced the answer, and cannot loop.
///
/// The trade is explicit and worth stating: because a read is not a notification, *nothing
/// re-runs when the geometry changes*. A caller that wants to react must sample — from a ticker,
/// or from a gesture, or after a layout it already knows happened. That is the correct default
/// (most geometry reads are one-off comparisons) but it is a real constraint, not a free win.
#[derive(Clone)]
pub struct ElementRef {
    /// The generational identity of the bound element, once reconciliation has run.
    node: Rc<Cell<Option<NodeId>>>,
    /// Shared view of the runtime's geometry table. Cloning the view is a refcount bump, so
    /// every handle on a runtime reads the same frame.
    snapshot: GeometrySnapshot,
    /// Kept so the handle can register its interest at bind time, which it can only do through
    /// the runtime that owns the table.
    runtime: Rc<RefCell<ReactiveRuntime>>,
    /// The typed events this element listens for, shared with its node at bind time.
    ///
    /// Created with the handle rather than at bind, so a subscription made before the element exists
    /// (the normal case — a body runs once, before reconciliation) is waiting for it.
    listeners: TypedListeners,
    /// The session-owned queue installed when this reference binds to a node.
    event_queue: Rc<RefCell<Option<crate::event::queue::EventQueue>>>,
    /// The session's deferred node work, installed at the same bind: a box to forget, a field to
    /// focus. Both are queues the *tree* drains, so the handle only needs somewhere to put the id.
    forget_queue: Rc<RefCell<Option<crate::runtime::DeferredNodes>>>,
    focus_queue: Rc<RefCell<Option<crate::runtime::DeferredNodes>>>,
    /// The axes of the element this handle names, deferred until the element binds.
    ///
    /// Geometry and events are pulled from an instance; its *state* was not reachable at all, which
    /// is why two `Input`s in one body had two `focused` axes and a sibling could read neither. The
    /// handle resolves when reconciliation installs the element's store, so a condition written
    /// beside the element can already read it.
    axes: Axes,
}

impl ElementRef {
    /// Creates an unbound handle on a runtime.
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        // Read first, then move: the borrow has to end before the runtime can be moved in.
        let snapshot = runtime.borrow().snapshot();
        Self {
            node: Rc::new(Cell::new(None)),
            snapshot,
            runtime,
            listeners: TypedListeners::default(),
            event_queue: Rc::new(RefCell::new(None)),
            forget_queue: Rc::new(RefCell::new(None)),
            focus_queue: Rc::new(RefCell::new(None)),
            axes: Axes::deferred(),
        }
    }

    /// Binds this handle to a node. Called by the reconciler, not by client code.
    pub(crate) fn bind(&self, arena: &crate::tree::TreeArena, node: NodeId) {
        self.node.set(Some(node));
        *self.event_queue.borrow_mut() = Some(arena.event_queue());
        *self.forget_queue.borrow_mut() = Some(arena.forget_queue());
        *self.focus_queue.borrow_mut() = Some(arena.focus_queue());
        // Asked for once, at bind time, rather than on every read: the publish pass walks a set,
        // so a handle that is bound and rebuilt stays one entry.
        self.runtime.borrow_mut().watch_geometry(node.packed());
    }

    /// Queues this handle's box for the next layout pass to read as new.
    ///
    /// `None` for an unbound handle: layout cannot forget a box that is not on screen, and dropping
    /// the request is more honest than replaying it against wherever the handle lands later.
    pub(crate) fn queue_forget(&self) -> bool {
        let Some(node) = self.node.get() else {
            return false;
        };
        let queue = self.forget_queue.borrow();
        let Some(queue) = queue.as_ref() else {
            return false;
        };
        queue.push(node);
        true
    }

    /// Queues this handle's box for a content focus at the end of the current dispatch.
    pub(crate) fn queue_focus(&self) -> bool {
        let Some(node) = self.node.get() else {
            return false;
        };
        let queue = self.focus_queue.borrow();
        let Some(queue) = queue.as_ref() else {
            return false;
        };
        queue.push(node);
        true
    }

    /// Whether `other` is this same handle, rather than another handle on the same node.
    ///
    /// The distinction a caller needs when one shared object can be handed several handles: a clone
    /// of this handle answers `true`, and a second `use_ref()` bound to the same element — a different
    /// box that is laid out at the same place — answers `false`. Both read identical geometry, so
    /// nothing about *what it says* separates them; only their identity does.
    pub fn same_target(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.node, &other.node)
    }

    /// The runtime this handle reads from.
    pub fn runtime(&self) -> Rc<RefCell<ReactiveRuntime>> {
        Rc::clone(&self.runtime)
    }

    /// The axes of the element this handle names, as a deferred handle: readable now, live once the
    /// element mounts.
    ///
    /// A read made before the bind answers "nothing publishes this", which is the truth at that
    /// instant — the element does not exist. Cloning is a refcount bump, so a condition can hold one
    /// copy and the reconciler another.
    pub fn axes(&self) -> Axes {
        self.axes.clone()
    }

    /// One named axis of the element this handle names: `user.axis::<bool>("valid")`.
    ///
    /// The typed form of [`ElementRef::axes`], so a sibling's prop can be
    /// `disabled={move || !user.axis::<bool>("valid").is_set()}` without naming the store.
    pub fn axis<T: Clone + 'static>(&self, name: &'static str) -> Axis<T> {
        self.axes.axis(name)
    }

    /// Points this handle's axes at the store the element owns. Called by reconciliation, not by
    /// client code.
    pub(crate) fn bind_axes(&self, axes: &Axes) {
        self.axes.bind_to(axes);
    }

    /// The node this handle is bound to, once reconciliation has run.
    ///
    /// The identity, not a rect: a caller that has to name the node in another vocabulary — the focus
    /// router publishing into the accessibility record, devtools naming a box — needs exactly this,
    /// and reading it off the rect table would be guessing which node a rect belongs to.
    #[must_use]
    pub fn node_id(&self) -> Option<NodeId> {
        self.node.get()
    }

    /// Whether the handle has been bound to a live element yet.
    pub fn is_bound(&self) -> bool {
        self.node.get().is_some()
    }

    /// Where the element landed this frame, in window coordinates.
    ///
    /// `None` before the first layout of a frame, and `None` again for an element that was
    /// unmounted. Both are honest answers: the alternative — a zero rect — would let a caller
    /// measure a delta against nothing and animate out of the origin.
    pub fn rect(&self) -> Option<ResolvedRect> {
        self.snapshot.get(self.node.get()?.packed())
    }

    // The named edges, extents and points are in `geometry.rs`: same answer, one name per fact
    // (`top_left()` is what `position()` used to be, and `width()`/`height()` replace `size()`).

    /// The boxes of this element's children this frame, in child order.
    ///
    /// The read side of a container's geometry, and the reason a list does not have to declare a
    /// pitch. Rows that fill a list share whatever space is left over, but each is clamped at its
    /// own min-content floor, so the gaps between them are neither a constant nor derivable from
    /// the list's height. Reading them settles the question instead of assuming an answer.
    pub fn child_rects(&self) -> Vec<ResolvedRect> {
        let Some(node) = self.node.get() else {
            return Vec::new();
        };
        self.snapshot
            .with_children(node.packed(), |children| children.to_vec())
            .unwrap_or_default()
    }

    /// The typed listeners this element carries. Read by reconciliation, not by client code.
    pub(crate) fn listeners(&self) -> &TypedListeners {
        &self.listeners
    }

    /// Subscribes to `T` events bubbling through this element, as a stream.
    ///
    /// "Through" is the tree's parent chain: an event emitted on this element or on any descendant
    /// reaches this listener, and one emitted on a sibling never does. The stream observes — it
    /// always bubbles — so a subscriber cannot swallow an event another part of the page needs;
    /// [`ElementRef::on`] is the interceptor.
    ///
    /// ```ignore
    /// let tasks = use_ref();
    /// let stream = tasks.subscribe::<TaskEvent>();
    /// // read it like any other signal pair:
    /// let count = stream.count();
    /// let last = stream.latest();
    /// ```
    pub fn subscribe<T: Clone + 'static>(&self) -> EventStream<T> {
        let stream = EventStream::new(Rc::clone(&self.runtime));
        let sink = stream.clone();
        self.listeners.on(move |event: &T| {
            sink.push(event);
            Propagation::Bubble
        });
        stream
    }

    /// Intercepts `T` events bubbling through this element.
    ///
    /// Returning [`Propagation::Stop`] claims the event: no further ancestor sees it, and — for the
    /// built-in events — the element's own handler does not run either. That is the same contract the
    /// `on_*_handled` attributes keep, one layer up.
    pub fn on<T: 'static>(&self, listener: impl Fn(&T) -> Propagation + 'static) {
        self.listeners.on(listener);
    }

    /// Emits `event` from this element, upward.
    ///
    /// Queued, not delivered on the spot: an emit usually happens inside a handler, while the arena is
    /// borrowed for the length of that dispatch. The frame drains the queue once the arena is free, so
    /// an emit from inside a listener is an "after this", never a re-entrant walk.
    ///
    /// Returns whether it was queued: an unbound handle has nowhere to emit from, and dropping the
    /// event is more honest than replaying it against wherever the handle lands later.
    pub fn emit<T: 'static>(&self, event: T) -> bool {
        let Some(node) = self.node.get() else {
            return false;
        };
        let queue = self.event_queue.borrow();
        let Some(queue) = queue.as_ref() else {
            return false;
        };
        crate::event::emit_from(queue, node, event)
    }
}

#[cfg(test)]
#[path = "element_ref_tests.rs"]
mod element_ref_tests;
