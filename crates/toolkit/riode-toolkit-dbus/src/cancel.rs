// Responsibility: A shared stop flag between a hook head and its collector thread.

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// A shared stop flag: `cancel()` sets it; the collector checks it at every
/// stage and races every message wait against it, so disposing a head ends
/// its thread, bus match rule, and event stream instead of leaking them for
/// the connection's lifetime (a removed BlueZ device, a closed logind session).
#[derive(Clone, Default)]
pub(crate) struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub(crate) fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    /// Requests the collector stop. Idempotent; shared across clones of the head.
    pub(crate) fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    /// Waits for `wait`'s output, re-checking the flag every 100 ms
    /// (timer-driven, no bus traffic). `Err(Cancelled)` — the collector must
    /// stop; the wait is abandoned (queued bus messages stay buffered in the
    /// stream, so a re-poll never loses one).
    pub(crate) fn race<T>(&self, wait: impl Future<Output = T>) -> Result<T, Cancelled> {
        zbus::block_on(async {
            futures_lite::pin!(wait);
            loop {
                if self.is_cancelled() {
                    return Err(Cancelled);
                }
                let tick: Result<T, ()> = futures_lite::future::race(
                    async { Ok(wait.as_mut().await) },
                    async {
                        async_io::Timer::after(Duration::from_millis(100)).await;
                        Err(())
                    },
                )
                .await;
                if let Ok(value) = tick {
                    return Ok(value);
                } // timer tick: loop re-checks the flag
            }
        })
    }
}

/// The collector's stop signal.
pub(crate) struct Cancelled;
