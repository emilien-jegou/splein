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

    pub fn dispose(&mut self) {
        if !self.is_disposed {
            self.runtime.borrow_mut().dispose_effect(self.id);
            self.is_disposed = true;
        }
    }
}

impl Drop for Effect {
    fn drop(&mut self) {
        self.dispose();
    }
}
