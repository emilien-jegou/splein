// Responsibility: Untracked single-signal subscription — `Signal::watch`, the motion event callback.

use crate::reactive::observer::Observer;
use crate::reactive::signal::Signal;
use std::rc::Rc;

impl<T: Clone + 'static> Signal<T> {
    /// Subscribes to this signal's writes without joining any outer tracking.
    ///
    /// `on_change` runs once per write — including a write of an equal value,
    /// matching `set`'s semantics; `set_if_changed` exists for callers that
    /// want the duplicate filtered at the source — and does not fire on
    /// subscribe: a motion event, not an effect replay. Reads the callback
    /// performs are not dependencies (the observer is popped before it runs).
    /// Teardown follows the effect lifecycle: the subscription is tagged to
    /// the build that created it, so a rebuild that re-runs the creating body
    /// sweeps it instead of running beside it.
    ///
    /// This is deliberately *not* [`crate::reactive::Effect`]: an effect is
    /// body-scoped and tracked (its reads re-run it), while a watch is
    /// signal-scoped and untracked — the distinction the motion layer's event
    /// callbacks need.
    pub fn watch(&self, on_change: impl Fn(&T) + 'static) {
        let runtime = self.runtime();
        let id = self.id();
        let subscriber = runtime.borrow_mut().alloc_subscriber();
        let action: Rc<dyn Fn()> = {
            let runtime = Rc::clone(&runtime);
            Rc::new(move || {
                // Track under this subscriber, then pop before the callback:
                // whatever the callback reads must not widen the dependency set.
                runtime.borrow_mut().push_observer(Observer::Effect(subscriber));
                runtime.borrow_mut().track_read(id);
                let value = runtime.borrow().read_signal::<T>(id).clone();
                runtime.borrow_mut().pop_observer();
                crate::runtime::callback_budget::measure("watch", || on_change(&value));
            })
        };
        {
            let mut rt = runtime.borrow_mut();
            // Arm before storing: the dependency link is what makes later
            // writes dispatch here, and the callback must not fire on
            // subscribe — the arm performs the tracked read alone.
            rt.push_observer(Observer::Effect(subscriber));
            rt.track_read(id);
            rt.pop_observer();
            rt.effects.insert(subscriber, Rc::clone(&action));
            rt.tag_effect(subscriber);
        }
    }
}
