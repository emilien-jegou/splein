// Responsibility: The host-driven drain that runs every bridge on one runtime.

// Existing toolkit crates expose `pump()` and the host calls it: the engine at
// frame seams, a test in its own loop. That is the rule this registry makes
// single-spelled — a hook never grows a driver of its own, and a test drives the
// same function the engine drives.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use riode_core::reactive::ReactiveRuntime;

use crate::shared::Runtime;

thread_local! {
    static PUMPS: RefCell<Vec<PumpSlot>> = const { RefCell::new(Vec::new()) };
    /// Monotonic, so an id is never re-issued. Deriving it from the live pumps
    /// would reuse an unregistered id, and a teardown that runs twice would then
    /// remove the pump that took the number over.
    static NEXT_PUMP: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

struct PumpSlot {
    owner: Weak<RefCell<ReactiveRuntime>>,
    id: u64,
    pump: Rc<dyn Fn() -> usize>,
}

/// Identifies one registered pump, for [`unregister`].
///
/// Crate-private on purpose: a `Copy` id is the easiest thing in the tree to
/// lose, so what a head holds is a [`Subscription`](crate::Subscription) — the
/// lease — and nothing outside this crate can own a registration it cannot free.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PumpId(u64);

/// Registers a drain for `runtime`, run by [`pump_all`] in registration order.
///
/// The pump is a closure rather than a `Bridge` because `Bridge<E>` is generic
/// over its event type; a hook registers `Rc::new(move || bridge.pump())`.
pub(crate) fn register(runtime: &Runtime, pump: Rc<dyn Fn() -> usize>) -> PumpId {
    let owner = Rc::downgrade(runtime);
    let id = NEXT_PUMP
        .try_with(|next| {
            let id = next.get();
            next.set(id.wrapping_add(1));
            id
        })
        .unwrap_or_default();
    // `try_with`, not `with`: during thread teardown the registry is being
    // destroyed, and a registration that arrives then has no list to join. It
    // must not abort the process on its way out.
    if PUMPS
        .try_with(|pumps| {
            let mut pumps = pumps.borrow_mut();
            pumps.retain(|slot| slot.owner.strong_count() > 0);
            pumps.push(PumpSlot {
                owner,
                id,
                pump: Rc::clone(&pump),
            });
        })
        .is_err()
    {
        tracing::debug!(target: "riode::toolkit", "pump registered while its thread is teardown");
    }
    PumpId(id)
}

/// Removes a pump (a hook that unmounted).
pub(crate) fn unregister(runtime: &Runtime, id: PumpId) {
    let owner = Rc::downgrade(runtime);
    // A lease dropped during thread teardown has no registry left to be freed
    // from — the list is going away with it. `try_with` keeps that a no-op
    // instead of an abort in a `Drop`.
    if PUMPS
        .try_with(|pumps| {
            pumps
                .borrow_mut()
                .retain(|slot| !(slot.id == id.0 && Weak::ptr_eq(&slot.owner, &owner)));
        })
        .is_err()
    {
        tracing::debug!(target: "riode::toolkit", "a pump lease outlived its thread's registry");
    }
}

/// Drains every pump registered on `runtime`, returning the total events applied.
///
/// The registered closures are cloned out before any runs, so a pump that
/// registers another pump (a query whose fetch mounts a socket) cannot deadlock
/// on the registry borrow; the new one is picked up on the next call.
pub fn pump_all(runtime: &Runtime) -> usize {
    let owner = Rc::downgrade(runtime);
    let drains: Vec<Rc<dyn Fn() -> usize>> = PUMPS
        .try_with(|pumps| {
            let pumps = pumps.borrow();
            pumps
                .iter()
                .filter(|slot| Weak::ptr_eq(&slot.owner, &owner))
                .map(|slot| Rc::clone(&slot.pump))
                .collect()
        })
        .unwrap_or_default();
    drains.iter().map(|drain| drain()).sum()
}

/// How many pumps are registered on `runtime` (tests, devtools).
pub fn count(runtime: &Runtime) -> usize {
    let owner = Rc::downgrade(runtime);
    PUMPS
        .try_with(|pumps| {
            pumps
                .borrow()
                .iter()
                .filter(|slot| Weak::ptr_eq(&slot.owner, &owner))
                .count()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn runtime() -> Runtime {
        Rc::new(RefCell::new(ReactiveRuntime::new()))
    }

    #[test]
    fn an_id_is_never_reissued() {
        let rt = runtime();
        let first = register(&rt, Rc::new(|| 0));
        unregister(&rt, first);
        let second = register(&rt, Rc::new(|| 0));
        assert_ne!(first, second, "a reused id lets a stale teardown kill a live pump");

        // The stale handle must not remove its successor.
        unregister(&rt, first);
        assert_eq!(count(&rt), 1);
        unregister(&rt, second);
        assert_eq!(count(&rt), 0);
    }
}
