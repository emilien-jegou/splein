// Responsibility: Cooperatively cancellable work tokens shared with backend threads.

// `TaskHandle::cancel` sets a flag after the work is queued; a request already
// inside a socket read never notices. The token therefore travels *into* the
// work, and completion hooks let a transport be interrupted rather than polled.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Inner {
    cancelled: AtomicBool,
    hooks: Mutex<Vec<Box<dyn FnOnce() + Send>>>,
}

/// The reader half: handed to backend work.
#[derive(Clone, Default)]
pub struct Cancel {
    inner: Arc<Inner>,
}

/// The writer half: held by whoever may abandon the work.
#[derive(Clone, Default)]
pub struct Canceller {
    inner: Arc<Inner>,
}

/// A fresh pair. Every unit of cancellable work gets one.
pub fn channel() -> (Cancel, Canceller) {
    let inner = Arc::new(Inner::default());
    (
        Cancel {
            inner: Arc::clone(&inner),
        },
        Canceller { inner },
    )
}

impl Cancel {
    /// A token that never cancels — for callers with nothing to cancel with.
    pub fn never() -> Self {
        Self::default()
    }

    /// Whether cancellation was already requested.
    pub fn is_cancelled(&self) -> bool {
        self.inner.cancelled.load(Ordering::Acquire)
    }

    /// Runs `hook` once when cancellation is requested.
    ///
    /// If the token is already cancelled the hook runs immediately rather than
    /// never — a late registration must not leak the resource it guards.
    pub fn on_cancel(&self, hook: impl FnOnce() + Send + 'static) {
        if self.is_cancelled() {
            hook();
            return;
        }
        let mut hooks = self.inner.hooks.lock().expect("cancel hooks poisoned");
        hooks.push(Box::new(hook));
        drop(hooks);
        // The race with `cancel()`: it may have fired between the check and the
        // push, so re-check and drain rather than leave the hook parked.
        if self.is_cancelled() {
            let hooks = std::mem::take(
                &mut *self.inner.hooks.lock().expect("cancel hooks poisoned"),
            );
            for hook in hooks {
                hook();
            }
        }
    }

    /// Reports cancellation as a `Result` so callers can `?` it.
    pub fn check(&self) -> crate::error::HookResult<()> {
        if self.is_cancelled() {
            Err(crate::error::HookError::Cancelled)
        } else {
            Ok(())
        }
    }
}

impl Canceller {
    /// Requests cancellation; hooks run exactly once, on this thread.
    pub fn cancel(&self) {
        if self.inner.cancelled.swap(true, Ordering::AcqRel) {
            return;
        }
        let hooks = std::mem::take(&mut *self.inner.hooks.lock().expect("cancel hooks poisoned"));
        for hook in hooks {
            hook();
        }
    }

    /// The reader half, for handing to work.
    pub fn token(&self) -> Cancel {
        Cancel {
            inner: Arc::clone(&self.inner),
        }
    }
}
