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
use std::panic::AssertUnwindSafe;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};

use crate::counter::Counter;

/// Cap per pump, so a flooding backend yields to the frame loop.
const PUMP_CAP: usize = 256;

type Handler<E> = Rc<dyn Fn(&E)>;
type HandlerRegistry<E> = Rc<RefCell<Vec<(WatcherId, Handler<E>)>>>;

/// The reactive-thread handle of an event bridge. Not `Send`: handlers capture
/// signal handles, which resolve only on the reactive thread.
pub struct Bridge<E: Send + 'static> {
    receiver: Rc<RefCell<Receiver<E>>>,
    /// A live sender clone, kept so [`Bridge::sender`] works for the bridge's
    /// whole life and so a dropped `BridgeSender` never closes the channel.
    sender: Sender<E>,
    handlers: HandlerRegistry<E>,
    /// Shared across clones, so two clones never issue the same `WatcherId`.
    watchers: Rc<Cell<u64>>,
    pending: Counter,
}

/// The backend-thread end of a [`Bridge`]. `Send` + `Clone`: it only emits events.
#[derive(Clone)]
pub struct BridgeSender<E: Send + 'static> {
    sender: Sender<E>,
    pending: Counter,
}

/// Identifies one registered event handler, for removal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WatcherId(u64);

impl<E: Send + 'static> Clone for Bridge<E> {
    fn clone(&self) -> Self {
        Self {
            receiver: Rc::clone(&self.receiver),
            sender: self.sender.clone(),
            handlers: Rc::clone(&self.handlers),
            watchers: Rc::clone(&self.watchers),
            pending: self.pending.clone(),
        }
    }
}

impl<E: Send + 'static> Bridge<E> {
    /// Opens a bridge: the reactive-thread handle plus the thread-safe sender.
    pub fn channel() -> (Self, BridgeSender<E>) {
        let (sender, receiver) = std::sync::mpsc::channel();
        let pending = Counter::new();
        let bridge = Self {
            receiver: Rc::new(RefCell::new(receiver)),
            sender: sender.clone(),
            handlers: Rc::new(RefCell::new(Vec::new())),
            watchers: Rc::new(Cell::new(0)),
            pending: pending.clone(),
        };
        (bridge, BridgeSender { sender, pending })
    }

    /// A fresh backend-thread sender for this bridge. Backends that spawn
    /// their own threads take one sender each; emit order is per-sender.
    pub fn sender(&self) -> BridgeSender<E> {
        BridgeSender {
            sender: self.sender.clone(),
            pending: self.pending.clone(),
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
        loop {
            if applied >= PUMP_CAP {
                break;
            }
            let event = match self.receiver.borrow_mut().try_recv() {
                Ok(event) => event,
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            };
            self.deliver(&event);
            applied += 1;
        }
        applied
    }

    /// Whether at least one event is queued (a hint for work sizing).
    pub fn has_pending(&self) -> bool {
        self.pending.count() > 0
    }

    fn deliver(&self, event: &E) {
        self.pending.release_floored();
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
        // A closed bridge means the shell is gone; the event dies with it, by
        // the same graceful-degradation contract as every toolkit command.
        // The depth is raised only when the event is really queued, and the
        // counter refuses past its ceiling instead of wrapping.
        if self.sender.send(event).is_ok() {
            self.pending.increment();
        }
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
