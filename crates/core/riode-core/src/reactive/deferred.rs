// Responsibility: The queue for registrations whose destructor found the runtime borrowed, and the
// one door that retires them once it is not.

//! A reactive handle disposes itself in `Drop`, and `Drop` is called from places that hold the
//! runtime's `borrow_mut` — a hook sweep editing the hook table, a batch closing, a build walking the
//! tree. `borrow_mut` there panics with `RefCell already borrowed`, so every such destructor asks
//! twice: dispose now if the runtime is free, and otherwise leave the id here for the next door.
//!
//! One queue, not one per kind. A computed and an effect are retired by different tables but by the
//! same bargain, and a second queue would be a second set of call sites to remember — the shape of a
//! disposal that works for one handle and panics for the other.
//!
//! The queue is thread-local because the runtime is `Rc`-based and single-threaded: a worker thread
//! disposing a handle it owns must not be able to reach another thread's borrow state.

use super::id::{SignalId, SubscriberId};
use super::runtime::ReactiveRuntime;
use std::cell::RefCell;
use std::rc::Rc;

/// One registration waiting for a runtime that can take it.
enum Deferred {
    /// A derived signal, by the table it files its edges under.
    Computed(SignalId),
    /// An effect observer, by its subscriber identity.
    Effect(SubscriberId),
}

thread_local! {
    static DEFERRED_DISPOSALS: RefCell<Vec<(Rc<RefCell<ReactiveRuntime>>, Deferred)>> =
        const { RefCell::new(Vec::new()) };
}

/// Queues a derived signal whose `Drop` ran under an active borrow.
pub(crate) fn defer_computed(runtime: Rc<RefCell<ReactiveRuntime>>, id: SignalId) {
    DEFERRED_DISPOSALS.with(|q| q.borrow_mut().push((runtime, Deferred::Computed(id))));
}

/// Queues an effect whose `Drop` ran under an active borrow.
pub(crate) fn defer_effect(runtime: Rc<RefCell<ReactiveRuntime>>, id: SubscriberId) {
    DEFERRED_DISPOSALS.with(|q| q.borrow_mut().push((runtime, Deferred::Effect(id))));
}

/// Flushes and disposes any derived signals or effects deferred during active runtime borrows.
///
/// Pops one entry at a time and releases the queue borrow before disposing: disposal drops
/// recompute closures that own further handles, and a nested handle drop must find this queue
/// unborrowed (it re-queues itself here when the runtime is busy). Holding the borrow across
/// `dispose_computed` would panic on the nested re-borrow instead.
pub fn drain_deferred_disposals() {
    loop {
        let item = DEFERRED_DISPOSALS.with(|q| q.borrow_mut().pop());
        let Some((runtime, deferred)) = item else {
            break;
        };
        // Scoped so the guard (and its borrow of `runtime`) ends before either branch below moves
        // `runtime` again.
        let done = match runtime.try_borrow_mut() {
            Ok(mut rt) => {
                match deferred {
                    Deferred::Computed(id) => rt.dispose_computed(id),
                    Deferred::Effect(id) => rt.dispose_effect(id),
                }
                true
            }
            Err(_) => false,
        };
        if !done {
            DEFERRED_DISPOSALS.with(|q| q.borrow_mut().push((runtime, deferred)));
            break;
        }
    }
}
