// Responsibility: Marshals backend-thread events onto the reactive runtime thread, in order.
//
// A toolkit backend owns threads that must not touch signals (`Signal` handles resolve through
// the ambient runtime, which is thread-local). This is the marshal: backends `emit` typed events
// from any thread; the reactive thread `pump`s, which drains in order and invokes the handlers
// registered there — handlers may capture signal handles because they only ever run on the
// reactive thread. The same marshal pattern as quickshell's engine context, minus the engine:
// the pump is a plain call — the host pumps it (the engine at frame seams; a test or a
// standalone daemon in its own wait loop).

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::panic::AssertUnwindSafe;
use std::rc::Rc;
use std::sync::Arc;

use parking_lot::Mutex;

/// Cap per pump, so a flooding backend yields to the frame loop.
const PUMP_CAP: usize = 256;

type Handler<E> = Rc<dyn Fn(&E)>;
type HandlerRegistry<E> = Rc<RefCell<Vec<(WatcherId, Handler<E>)>>>;

/// The reactive-thread handle of an event bridge. Not `Send`: handlers capture
/// signal handles, which resolve only on the reactive thread.
pub struct Bridge<E: Send + 'static> {
    handlers: HandlerRegistry<E>,
    /// Shared across clones, so two clones never issue the same `WatcherId`.
    watchers: Rc<Cell<u64>>,
    queue: Queue<E>,
}

/// The event queue itself, behind one lock and shared by both ends.
///
/// The queue *is* the length: a separate tally was a second representation of
/// the same fact, and a second representation is what can disagree — a pump that
/// dequeued before the emit's tally was raised left the count one too high
/// forever, or one too low, depending on the interleaving. Here there is nothing
/// to keep in step.
type Queue<E> = Arc<Mutex<VecDeque<E>>>;

/// The backend-thread end of a [`Bridge`]. `Send` + `Clone`: it only emits events.
#[derive(Clone)]
pub struct BridgeSender<E: Send + 'static> {
    queue: Queue<E>,
}

/// Identifies one registered event handler, for removal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WatcherId(u64);

impl<E: Send + 'static> Clone for Bridge<E> {
    fn clone(&self) -> Self {
        Self {
            handlers: Rc::clone(&self.handlers),
            watchers: Rc::clone(&self.watchers),
            queue: Arc::clone(&self.queue),
        }
    }
}

impl<E: Send + 'static> Bridge<E> {
    /// Opens a bridge: the reactive-thread handle plus the thread-safe sender.
    pub fn channel() -> (Self, BridgeSender<E>) {
        let queue: Queue<E> = Arc::new(Mutex::new(VecDeque::new()));
        let bridge = Self {
            handlers: Rc::new(RefCell::new(Vec::new())),
            watchers: Rc::new(Cell::new(0)),
            queue: Arc::clone(&queue),
        };
        (bridge, BridgeSender { queue })
    }

    /// A fresh backend-thread sender for this bridge. Backends that spawn
    /// their own threads take one sender each; emit order is per-sender.
    pub fn sender(&self) -> BridgeSender<E> {
        BridgeSender {
            queue: Arc::clone(&self.queue),
        }
    }

    /// Registers an event handler, run on the reactive thread during [`Bridge::pump`].
    ///
    /// The handler may capture signal handles — it only ever runs on the reactive
    /// thread. Returns an id for [`Bridge::off_event`].
    pub fn on_event(&self, handler: impl Fn(&E) + 'static) -> WatcherId {
        let id = WatcherId(self.watchers.get());
        self.watchers.set(id.0 + 1);
        self.handlers.borrow_mut().push((id, Rc::new(handler)));
        id
    }

    /// Removes a handler registered with [`Bridge::on_event`].
    pub fn off_event(&self, id: WatcherId) {
        self.handlers
            .borrow_mut()
            .retain(|(registered, _)| *registered != id);
    }

    /// Drains queued events, invoking handlers in order. Returns the count applied.
    ///
    /// Must run on the reactive thread. A panicking handler is logged and skipped;
    /// it never takes the pump or the remaining queue down.
    pub fn pump(&self) -> usize {
        let mut applied = 0;
        while applied < PUMP_CAP {
            // One event at a time, dequeued under the lock and delivered outside
            // it: a handler may emit, and a handler that held the queue while
            // emitting would deadlock against itself.
            let event = self.queue.lock().pop_front();
            let Some(event) = event else { break };
            self.deliver(&event);
            applied += 1;
        }
        applied
    }

    /// Whether at least one event is queued (a hint for work sizing).
    pub fn has_pending(&self) -> bool {
        !self.queue.lock().is_empty()
    }

    fn deliver(&self, event: &E) {
        let handlers = self.handlers.borrow().clone();
        for (_, handler) in handlers {
            let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| handler(event)));
            if let Err(panic) = outcome {
                tracing::warn!(target: "riode::toolkit", "bridge handler panicked: {panic:?}");
            }
        }
    }
}

impl<E: Send + 'static> BridgeSender<E> {
    /// Emits an event to the reactive thread. Never blocks; a bridge whose
    /// reactive side is gone drops the event silently (the shell is gone).
    pub fn emit(&self, event: E) {
        // A gone reactive side is a `Bridge` nobody pumps: the event waits in the
        // queue and dies with the bridge, which is the same graceful degradation
        // every toolkit command has. The lock is held for a push only — never
        // across a handler — so emitting from a handler is safe.
        self.queue.lock().push_back(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_never_issue_the_same_watcher_id() {
        let bridge = Bridge::<u8>::channel().0;
        let clone = bridge.clone();
        let first = bridge.on_event(|_| ());
        let second = clone.on_event(|_| ());
        assert_ne!(first, second, "a shared id lets one teardown kill another's handler");

        clone.off_event(first);
        assert_eq!(bridge.handlers.borrow().len(), 1);
    }
}
