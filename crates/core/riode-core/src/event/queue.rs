// Responsibility: The deferred emission queue — a handle asks, the frame drains it up the chain.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::rc::Rc;

use super::imports::*;
use super::typed::dispatch_erased;

/// One queued emission: where it starts, what it is, and its type.
type Pending = (NodeId, Rc<dyn Any>, TypeId);

thread_local! {
    /// Emissions queued since the last drain.
    ///
    /// A `RefCell`, not a channel: the engine is single-threaded by construction — the whole reactive
    /// graph is `Rc`/`RefCell` and never crosses threads — so one thread-local is the whole queue.
    static PENDING: RefCell<Vec<Pending>> = const { RefCell::new(Vec::new()) };
}

/// Emits `event` from `node`, to be delivered up the chain on the next drain.
///
/// Queued rather than dispatched on the spot: an emitter is usually inside a handler, and the arena
/// is mutably borrowed for the length of that dispatch. The frame drains the queue once the arena is
/// free, so an emit from inside a listener is a real "after this", never a re-entrant walk.
pub(crate) fn emit_from<T: 'static>(node: NodeId, event: T) {
    let erased: Rc<dyn Any> = Rc::new(event);
    PENDING.with(|pending| {
        pending
            .borrow_mut()
            .push((node, erased, TypeId::of::<T>()));
    });
}

/// Drains every queued emission against the arena, reporting whether any reached a listener.
///
/// An emission whose origin has since unmounted is dropped: an event is a fact about a live tree, not
/// a message to remember. The return value is "something was delivered", which is what a caller needs
/// to decide whether the listeners' writes still have to be drained — not whether a listener claimed
/// the event, because a claim changes who sees the event, never whether the frame is still busy.
pub(crate) fn drain(arena: &TreeArena) -> bool {
    let events = PENDING.with(|pending| std::mem::take(&mut *pending.borrow_mut()));
    let mut delivered = false;
    for (node, event, ty) in events {
        if !arena.is_valid(node) {
            continue;
        }
        dispatch_erased(arena, node, event.as_ref(), ty);
        delivered = true;
    }
    delivered
}

#[cfg(test)]
#[path = "queue_tests.rs"]
mod queue_tests;
