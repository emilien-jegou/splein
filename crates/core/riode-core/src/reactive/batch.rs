// Single responsibility: Panic-safe RAII transactional batch scopes.

use crate::reactive::computed::drain_deferred_disposals;
use crate::reactive::runtime::ReactiveRuntime;
use std::cell::RefCell;
use std::rc::Rc;

struct BatchGuard<'a>(&'a Rc<RefCell<ReactiveRuntime>>);

impl<'a> Drop for BatchGuard<'a> {
    /// Closes the batch, running its effects only when nobody is unwinding.
    ///
    /// Two hazards live in the unwinding case. Effects are user callbacks: one that panics while the
    /// thread is already unwinding aborts the process, which no recovery story survives. And
    /// disposals drop user state, which is the same work by another name. The batch is still
    /// *closed* either way — a stuck `batch_depth` would swallow every later write — but the effects
    /// it produced are dropped rather than run, and whatever they would have recomputed is
    /// recomputed on the next write because the roots were already folded into the dirty set.
    ///
    /// `try_borrow_mut` for the same reason: a panic here instead of the original one is worse than
    /// either.
    fn drop(&mut self) {
        let Ok(mut runtime) = self.0.try_borrow_mut() else {
            return;
        };
        let effects = runtime.end_batch();
        drop(runtime);
        if std::thread::panicking() {
            drop(effects);
            return;
        }
        for effect in effects {
            effect();
        }
        drain_deferred_disposals();
    }
}

/// Executes closure inside atomic batch, flushing subscriber updates upon completion.
pub fn batch<F: FnOnce() -> R, R>(runtime: &Rc<RefCell<ReactiveRuntime>>, f: F) -> R {
    runtime.borrow_mut().begin_batch();
    let _guard = BatchGuard(runtime);
    f()
}
