// Responsibility: The deferred emission queue — a handle asks, the frame drains it up the chain.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::rc::Rc;

use super::imports::*;
use super::typed::dispatch_erased;

/// One queued emission: where it starts, what it is, and its type.
type Pending = (NodeId, Rc<dyn Any>, TypeId);

#[derive(Default)]
struct QueueState {
    events: Vec<Pending>,
    closed: bool,
}

/// Deferred emissions owned by one retained tree/session.
///
/// Clones are handles to the same queue, handed to element references when they bind.
#[derive(Clone, Default)]
pub(crate) struct EventQueue(Rc<RefCell<QueueState>>);

impl EventQueue {
    pub(crate) fn emit<T: 'static>(&self, node: NodeId, event: T) -> bool {
        let mut state = self.0.borrow_mut();
        if state.closed {
            return false;
        }
        let erased: Rc<dyn Any> = Rc::new(event);
        state.events.push((node, erased, TypeId::of::<T>()));
        true
    }

    fn take(&self) -> Vec<Pending> {
        std::mem::take(&mut self.0.borrow_mut().events)
    }

    pub(crate) fn clear(&self) {
        let mut state = self.0.borrow_mut();
        state.events.clear();
        state.closed = true;
    }
}

/// Emits `event` from `node`, to be delivered up the chain on the next drain.
///
/// Queued rather than dispatched on the spot: an emitter is usually inside a handler, and the arena
/// is mutably borrowed for the length of that dispatch. The frame drains the queue once the arena is
/// free, so an emit from inside a listener is a real "after this", never a re-entrant walk.
pub(crate) fn emit_from<T: 'static>(queue: &EventQueue, node: NodeId, event: T) -> bool {
    queue.emit(node, event)
}

/// Drains every queued emission against the arena, reporting whether any reached a listener.
///
/// An emission whose origin has since unmounted is dropped: an event is a fact about a live tree, not
/// a message to remember. The return value is "something was delivered", which is what a caller needs
/// to decide whether the listeners' writes still have to be drained — not whether a listener claimed
/// the event, because a claim changes who sees the event, never whether the frame is still busy.
pub(crate) fn drain(arena: &TreeArena) -> bool {
    let events = arena.event_queue().take();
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
