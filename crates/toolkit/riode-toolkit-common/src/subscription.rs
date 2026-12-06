// Responsibility: The lease on a registered pump — the registration ends when its owner does.

// `pump::register` hands back a `Copy` id, and an id is the easiest thing in the
// tree to lose: twelve heads discard it, and a head that cannot hold it can
// never unregister. So there is one registration per pump and one lease on it,
// `Rc`-shared because the registry is thread-local to the reactive thread: the
// unregistration has to run there, and `Drop` is the only place a call site
// cannot forget.

use std::rc::Rc;

use crate::cancel::{channel, Cancel, Canceller};
use crate::pump::{register, unregister, PumpId};
use crate::shared::Runtime;

/// A registered pump, leased.
///
/// `Clone` is another lease on the *same* registration, not a second pump: the
/// registration ends when the last clone drops. `dispose()` on a head therefore
/// does not stop the pump its other clones still drain — it stops the work
/// behind it, and ownership ends the registration.
#[derive(Clone)]
pub struct Subscription {
    inner: Rc<Inner>,
}

struct Inner {
    runtime: Runtime,
    pump: PumpId,
    /// Cancelled when the last lease drops: the thread a head started learns
    /// that its head is gone through the same drop that ends its registration.
    canceller: Option<Canceller>,
}

impl Subscription {
    /// Registers `pump` on `runtime`, leased until the last clone drops.
    ///
    /// The pump is a closure rather than a `Bridge` because `Bridge<E>` is
    /// generic over its event type; a hook leases `Rc::new(move || bridge.pump())`.
    pub fn new(runtime: &Runtime, pump: Rc<dyn Fn() -> usize>) -> Self {
        let id = register(runtime, pump);
        Self {
            inner: Rc::new(Inner {
                runtime: Rc::clone(runtime),
                pump: id,
                canceller: None,
            }),
        }
    }

    /// The same lease, plus a token to hand the thread the head started.
    ///
    /// The token is cancelled when the last lease drops — so a backend loop can
    /// wait on it instead of sleeping through the knowledge that its head is
    /// gone. `Cancel::waiter` is the wait.
    pub fn cancellable(
        runtime: &Runtime,
        pump: Rc<dyn Fn() -> usize>,
    ) -> (Self, Cancel) {
        let (cancel, canceller) = channel();
        let id = register(runtime, pump);
        let lease = Self {
            inner: Rc::new(Inner {
                runtime: Rc::clone(runtime),
                pump: id,
                canceller: Some(canceller),
            }),
        };
        (lease, cancel)
    }

    /// How many leases share this registration (tests, devtools).
    pub fn leases(&self) -> usize {
        Rc::strong_count(&self.inner)
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        unregister(&self.runtime, self.pump);
        if let Some(canceller) = &self.canceller {
            canceller.cancel();
        }
    }
}

impl std::fmt::Debug for Subscription {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Subscription")
            .field("leases", &self.leases())
            .finish()
    }
}

#[cfg(test)]
#[path = "subscription_tests.rs"]
mod tests;
