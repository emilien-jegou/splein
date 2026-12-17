// Reactive effect observer executing upon dependency changes.

use crate::reactive::id::SubscriberId;
use crate::reactive::observer::Observer;
use crate::reactive::runtime::{ObserverGuard, ReactiveRuntime};
use std::cell::RefCell;
use std::rc::Rc;

pub struct Effect {
    id: SubscriberId,
    runtime: Rc<RefCell<ReactiveRuntime>>,
    is_disposed: bool,
}

impl Effect {
    pub fn new<F: Fn() + 'static>(runtime: Rc<RefCell<ReactiveRuntime>>, action: F) -> Self {
        let id = runtime.borrow_mut().alloc_subscriber();
        let action_rc = Rc::new(action);
        let action_for_sub: Rc<dyn Fn()> = {
            let act = Rc::clone(&action_rc);
            let rt = Rc::clone(&runtime);
            Rc::new(move || {
                let _observer = ObserverGuard::push(&rt, Observer::Effect(id));
                crate::runtime::callback_budget::measure("effect", || act());
            })
        };

        runtime.borrow_mut().effects.insert(id, action_for_sub);
        // Owned by the reload build running now, if any, so a rebuild that re-runs the
        // creating body sweeps the twin instead of running beside it.
        runtime.borrow_mut().tag_effect(id);
        let _observer = ObserverGuard::push(&runtime, Observer::Effect(id));
        crate::runtime::callback_budget::measure("effect", || action_rc());

        Self {
            id,
            runtime,
            is_disposed: false,
        }
    }

    /// The observer identity this effect files its dependency edges under.
    ///
    /// Crate-visible: a driver that runs work *between* effect runs — a resource polling its future
    /// each frame — has to publish its reads into the same edge, or a dependency it reads after an
    /// await would never restart the work.
    pub(crate) fn id(&self) -> SubscriberId {
        self.id
    }

    /// Disposes the subscriber, or queues it when this runtime is already borrowed.
    ///
    /// The second half is not a nicety: an effect lives inside its hook cell, so the sweep that drops
    /// the cell runs under the runtime's own `borrow_mut` — a hook table cannot be edited without one.
    /// `Drop` cannot wait for a release, and a `borrow_mut` there panicked with `RefCell already
    /// borrowed` on the first hot reload that retired a component holding an effect
    /// (`examples/draw`: `Page > Board`). The id goes on the runtime's retirement queue instead, and
    /// the next drain pass disposes it — before any user code runs, because that pass is where the
    /// frame starts.
    pub fn dispose(&mut self) {
        if self.is_disposed {
            return;
        }
        self.is_disposed = true;
        match self.runtime.try_borrow_mut() {
            Ok(mut runtime) => runtime.dispose_effect(self.id),
            Err(_) => crate::reactive::deferred::defer_effect(Rc::clone(&self.runtime), self.id),
        }
    }
}

impl Drop for Effect {
    fn drop(&mut self) {
        self.dispose();
    }
}
