// Responsibility: Untracked single-signal subscription — `Signal::watch`, the motion event callback.

use super::id::SubscriberId;
use super::observer::Observer;
use super::runtime::ReactiveRuntime;
use super::Signal;
use std::cell::RefCell;
use std::rc::Rc;

/// A live `watch` subscription, once its creating build has been swept.
///
/// Dropping this handle does **not** unsubscribe: most watches are made inside a
/// build and live exactly as long as it, and a handle dropped at the end of the
/// registering statement would silently unhook a subscription the author expected
/// to persist. Call [`Watch::dispose`] when you actually want the callback gone —
/// the case that needs it is a watch registered *outside* a build, which nothing
/// else can sweep.
pub struct Watch {
    id: SubscriberId,
    runtime: Rc<RefCell<ReactiveRuntime>>,
    disposed: bool,
}

impl Watch {
    /// Stops the callback. Idempotent.
    pub fn dispose(&mut self) {
        if !self.disposed {
            self.runtime.borrow_mut().dispose_effect(self.id);
            self.disposed = true;
        }
    }
}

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
    /// Returns a [`Watch`] handle: an untagged subscription is not swept by any
    /// rebuild, so the handle is the only way to stop it.
    pub fn watch(&self, on_change: impl Fn(&T) + 'static) -> Watch {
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
            if rt.current_build_tag().is_none() {
                // Nothing owns this subscription: no build will sweep it, and
                // dropping the handle does not unsubscribe. Say so once per site,
                // because a watch made in an event handler or a task leaks a
                // callback that keeps running after its component is gone.
                warn_unswept();
            }
        }
        Watch {
            id: subscriber,
            runtime,
            disposed: false,
        }
    }
}

/// Warns, once per process, that a watch was registered outside a build.
fn warn_unswept() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static WARNED: AtomicBool = AtomicBool::new(false);
    if WARNED.swap(true, Ordering::Relaxed) {
        return;
    }
    tracing::warn!(
        target: "riode::reactive",
        "a Signal::watch was registered outside a build, so no rebuild will sweep it; \
         keep the returned Watch and call dispose() when the subscriber dies"
    );
}
