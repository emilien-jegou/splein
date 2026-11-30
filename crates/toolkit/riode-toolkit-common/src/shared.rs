// Responsibility: Values allocated once per reactive runtime, reachable without a component scope.

// A React-style module singleton is wrong here twice over: reactivity is
// thread-local, and one process holds several runtimes (every test builds one).
// So the value lives in a registry keyed by the runtime's allocation identity
// plus its type. The key is a `Weak`, not a pointer cast: a dropped runtime's
// weak stops upgrading, so a new runtime that happens to reuse the address can
// never inherit the dead one's value.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::ops::Deref;
use std::rc::{Rc, Weak};

use riode_core::reactive::ReactiveRuntime;

/// The runtime handle every toolkit backend already takes.
pub type Runtime = Rc<RefCell<ReactiveRuntime>>;

thread_local! {
    static SLOTS: RefCell<Vec<Slot>> = const { RefCell::new(Vec::new()) };
}

struct Slot {
    owner: Weak<RefCell<ReactiveRuntime>>,
    type_id: TypeId,
    value: Rc<dyn Any>,
}

fn find<T: 'static>(runtime: &Runtime) -> Option<Rc<T>> {
    let candidate = Rc::downgrade(runtime);
    SLOTS.with(|slots| {
        let slots = slots.borrow();
        slots
            .iter()
            .find(|slot| slot.type_id == TypeId::of::<T>() && Weak::ptr_eq(&slot.owner, &candidate))
            .and_then(|slot| Rc::clone(&slot.value).downcast::<T>().ok())
    })
}

fn insert<T: 'static>(runtime: &Runtime, value: Rc<T>, replace: bool) -> Rc<T> {
    let candidate = Rc::downgrade(runtime);
    SLOTS.with(|slots| {
        let mut slots = slots.borrow_mut();
        slots.retain(|slot| slot.owner.strong_count() > 0);
        if replace {
            slots.retain(|slot| {
                !(slot.type_id == TypeId::of::<T>() && Weak::ptr_eq(&slot.owner, &candidate))
            });
        }
        slots.push(Slot {
            owner: candidate,
            type_id: TypeId::of::<T>(),
            value: Rc::clone(&value) as Rc<dyn Any>,
        });
        value
    })
}

/// The value of type `T` for `runtime`, built by `init` on first use.
///
/// `init` runs *outside* the registry borrow, so a value whose constructor
/// itself allocates another shared value (a query client that wants a clock)
/// cannot re-enter the registry and panic.
pub fn shared<T: 'static>(runtime: &Runtime, init: impl FnOnce() -> T) -> Rc<T> {
    if let Some(existing) = find::<T>(runtime) {
        return existing;
    }
    let value = Rc::new(init());
    // Single-threaded by construction (the runtime is `!Send`), so no race can
    // insert between `find` and `insert`.
    insert(runtime, value, false)
}

/// Replaces (or installs) the value of type `T` for `runtime`.
///
/// This is the injection seam: a test swaps in a `ManualClock`, a shell swaps
/// in its own `QueryClient` configuration before anything mounts.
pub fn set<T: 'static>(runtime: &Runtime, value: T) -> Rc<T> {
    insert(runtime, Rc::new(value), true)
}

/// Drops every recorded slot whose runtime is gone, returning how many died.
///
/// Not required for correctness — `find` ignores dead slots and every insert
/// prunes — but a long-lived process that builds many short-lived runtimes
/// (a test suite) can call it to make the bound explicit.
pub fn prune() -> usize {
    SLOTS.with(|slots| {
        let mut slots = slots.borrow_mut();
        let before = slots.len();
        slots.retain(|slot| slot.owner.strong_count() > 0);
        before - slots.len()
    })
}

/// How many values are currently shared on `runtime` (tests, devtools).
pub fn count(runtime: &Runtime) -> usize {
    let candidate = Rc::downgrade(runtime);
    SLOTS.with(|slots| {
        slots
            .borrow()
            .iter()
            .filter(|slot| Weak::ptr_eq(&slot.owner, &candidate))
            .count()
    })
}

/// A cheap handle over a runtime-owned value.
///
/// `Clone` is a refcount bump; `Deref` reads the value. Obtained from
/// [`Shared::with`] or [`Shared::of`].
pub struct Shared<T: 'static> {
    value: Rc<T>,
}

impl<T: 'static> Shared<T> {
    /// The value for `runtime`, built by `init` on first use.
    pub fn with(runtime: &Runtime, init: impl FnOnce() -> T) -> Self {
        Self {
            value: shared(runtime, init),
        }
    }

    /// The value for `runtime` if it was already allocated.
    pub fn of(runtime: &Runtime) -> Option<Self> {
        find::<T>(runtime).map(|value| Self { value })
    }

    /// The underlying refcounted value.
    pub fn rc(&self) -> Rc<T> {
        Rc::clone(&self.value)
    }
}

impl<T: 'static> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self {
            value: Rc::clone(&self.value),
        }
    }
}

impl<T: 'static> Deref for Shared<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

/// A value that survives a hot reload by migrating into the next runtime.
///
/// Component-scoped hook state is deliberately *not* reloadable — that is the
/// documented reload semantics. Caches, stores, pools and router history are.
pub trait Reloadable: Clone + 'static {
    /// Copies the state that must survive: cache entries, pending writes, history.
    fn carry_over(&mut self, previous: &Self);
}

/// Re-installs `previous`'s reloadable value on `runtime` (or reports `None`
/// when the old runtime never allocated one).
pub fn carry_over<T: Reloadable>(previous: &Runtime, runtime: &Runtime) -> Option<Rc<T>> {
    let old = find::<T>(previous)?;
    let mut next = (*old).clone();
    next.carry_over(&old);
    Some(set(runtime, next))
}
