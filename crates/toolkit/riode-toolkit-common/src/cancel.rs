// Responsibility: Cooperatively cancellable work tokens shared with backend threads.

// `TaskHandle::cancel` sets a flag after the work is queued; a request already
// inside a socket read never notices. The token therefore travels *into* the
// work, and completion hooks let a transport be interrupted rather than polled.

use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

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
        let mut hooks = self.inner.hooks.lock();
        hooks.push(Box::new(hook));
        drop(hooks);
        // The race with `cancel()`: it may have fired between the check and the
        // push, so re-check and drain rather than leave the hook parked.
        if self.is_cancelled() {
            let hooks = std::mem::take(
                &mut *self.inner.hooks.lock(),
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

/// A reusable wait on a token: register once, wait any number of times.
///
/// A loop that sleeps in fixed steps cannot be stopped early, and a loop that
/// registers an `on_cancel` hook per step grows the hook list until it is
/// cancelled. One waiter, held by the loop, is neither.
pub struct Waiter {
    wake: std::sync::mpsc::Receiver<()>,
    cancel: Cancel,
}

impl Cancel {
    /// A waiter that reports cancellation instead of sleeping through it.
    pub fn waiter(&self) -> Waiter {
        let (send, wake) = std::sync::mpsc::channel();
        let cancel = self.clone();
        self.on_cancel(move || {
            // A gone receiver means the loop already stopped: nothing to wake.
            send.send(()).ok();
        });
        Waiter { wake, cancel }
    }
}

impl Waiter {
    /// Waits up to `timeout`; `true` means the token was cancelled.
    ///
    /// The pump is drained by the receiver being woken, and a token already
    /// cancelled returns at once (its hook ran during registration).
    pub fn wait(&self, timeout: std::time::Duration) -> bool {
        if self.cancel.is_cancelled() {
            return true;
        }
        match self.wake.recv_timeout(timeout) {
            Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => self.cancel.is_cancelled(),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => false,
        }
    }
}

impl Canceller {
    /// Requests cancellation; hooks run exactly once, on this thread.
    pub fn cancel(&self) {
        if self.inner.cancelled.swap(true, Ordering::AcqRel) {
            return;
        }
        let hooks = std::mem::take(&mut *self.inner.hooks.lock());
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
