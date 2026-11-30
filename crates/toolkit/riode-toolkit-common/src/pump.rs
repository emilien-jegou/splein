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
}

struct PumpSlot {
    owner: Weak<RefCell<ReactiveRuntime>>,
    id: u64,
    pump: Rc<dyn Fn() -> usize>,
}

/// Identifies one registered pump, for [`unregister`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PumpId(u64);

/// Registers a drain for `runtime`, run by [`pump_all`] in registration order.
///
/// The pump is a closure rather than a `Bridge` because `Bridge<E>` is generic
/// over its event type; a hook registers `Rc::new(move || bridge.pump())`.
pub fn register(runtime: &Runtime, pump: Rc<dyn Fn() -> usize>) -> PumpId {
    let owner = Rc::downgrade(runtime);
    PUMPS.with(|pumps| {
        let mut pumps = pumps.borrow_mut();
        pumps.retain(|slot| slot.owner.strong_count() > 0);
        let id = pumps
            .iter()
            .filter(|slot| Weak::ptr_eq(&slot.owner, &owner))
            .map(|slot| slot.id + 1)
            .max()
            .unwrap_or(0);
        pumps.push(PumpSlot { owner, id, pump });
        PumpId(id)
    })
}

/// Removes a pump (a hook that unmounted).
pub fn unregister(runtime: &Runtime, id: PumpId) {
    let owner = Rc::downgrade(runtime);
    PUMPS.with(|pumps| {
        pumps.borrow_mut().retain(|slot| {
            !(slot.id == id.0 && Weak::ptr_eq(&slot.owner, &owner))
        });
    });
}

/// Drains every pump registered on `runtime`, returning the total events applied.
///
/// The registered closures are cloned out before any runs, so a pump that
/// registers another pump (a query whose fetch mounts a socket) cannot deadlock
/// on the registry borrow; the new one is picked up on the next call.
pub fn pump_all(runtime: &Runtime) -> usize {
    let owner = Rc::downgrade(runtime);
    let drains: Vec<Rc<dyn Fn() -> usize>> = PUMPS.with(|pumps| {
        let pumps = pumps.borrow();
        pumps
            .iter()
            .filter(|slot| Weak::ptr_eq(&slot.owner, &owner))
            .map(|slot| Rc::clone(&slot.pump))
            .collect()
    });
    drains.iter().map(|drain| drain()).sum()
}

/// How many pumps are registered on `runtime` (tests, devtools).
pub fn count(runtime: &Runtime) -> usize {
    let owner = Rc::downgrade(runtime);
    PUMPS.with(|pumps| {
        pumps
            .borrow()
            .iter()
            .filter(|slot| Weak::ptr_eq(&slot.owner, &owner))
            .count()
    })
}
