// Responsibility: A blocking worker pool with a bounded queue: `pending`
// counts submitted-but-unfinished work (queued *or* running), a panicking job
// costs the worker nothing, and a closed pool refuses work.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};

use thiserror::Error;

/// One unit of work.
type Job = Box<dyn FnOnce() + Send>;

/// Why a submit failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum PoolError {
    /// The pool was closed; the job was refused, not dropped silently.
    #[error("pool closed")]
    Closed,
    /// The bounded queue was full; the job was refused.
    #[error("queue full ({capacity} slots)")]
    Full {
        /// The queue capacity that was hit.
        capacity: usize,
    },
}

/// Shared state between the pool handle and its workers.
struct Shared {
    sender: Mutex<Option<SyncSender<Job>>>,
    pending: AtomicUsize,
    closed: AtomicBool,
}

impl Shared {
    /// Counts the job as submitted *before* enqueueing, so queued work is
    /// visible in `pending` and saturation is observable while a worker is
    /// still busy; a refused job is uncounted again.
    fn submit(&self, job: Job, capacity: usize) -> Result<(), PoolError> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(PoolError::Closed);
        }
        self.pending.fetch_add(1, Ordering::SeqCst);
        let refused = {
            let sender = self.sender.lock().expect("pool sender poisoned");
            match sender.as_ref() {
                Some(sender) => match sender.try_send(job) {
                    Ok(()) => None,
                    Err(TrySendError::Full(_)) => Some(PoolError::Full { capacity }),
                    Err(TrySendError::Disconnected(_)) => Some(PoolError::Closed),
                },
                None => Some(PoolError::Closed),
            }
        };
        if refused.is_some() {
            self.pending.fetch_sub(1, Ordering::SeqCst);
        }
        refused.map_or(Ok(()), Err)
    }
}

/// A fixed-size pool of blocking workers with a bounded queue.
///
/// `pending()` counts submitted-but-unfinished jobs — queued work included,
/// because the counter is bumped on submit and decremented only after the
/// job (or its panic) completes.
pub struct Pool {
    shared: Arc<Shared>,
    queue_cap: usize,
}

impl Pool {
    /// A pool with `threads` workers and a queue of `queue_cap` slots.
    pub fn new(threads: usize, queue_cap: usize) -> Pool {
        let (sender, receiver) = sync_channel::<Job>(queue_cap);
        let shared = Arc::new(Shared {
            sender: Mutex::new(Some(sender)),
            pending: AtomicUsize::new(0),
            closed: AtomicBool::new(false),
        });
        let receiver = Arc::new(Mutex::new(receiver));
        for _ in 0..threads {
            let shared = Arc::clone(&shared);
            let receiver = Arc::clone(&receiver);
            std::thread::spawn(move || worker_loop(shared, receiver));
        }
        Pool {
            shared,
            queue_cap: queue_cap.max(1),
        }
    }

    /// Submits a job. `Err(Full)` when the queue is full, `Err(Closed)` after
    /// [`Pool::close`] — the job is refused, never dropped silently.
    pub fn submit(&self, job: impl FnOnce() + Send + 'static) -> Result<(), PoolError> {
        self.shared.submit(Box::new(job), self.queue_cap)
    }

    /// Submitted-but-unfinished jobs: queued or currently running.
    pub fn pending(&self) -> usize {
        self.shared.pending.load(Ordering::SeqCst)
    }

    /// Stops accepting work; workers drain whatever was accepted.
    pub fn close(&self) {
        self.shared.closed.store(true, Ordering::SeqCst);
        *self.sender_guard() = None;
    }

    fn sender_guard(&self) -> std::sync::MutexGuard<'_, Option<SyncSender<Job>>> {
        self.shared.sender.lock().expect("pool sender poisoned")
    }
}

fn worker_loop(shared: Arc<Shared>, receiver: Arc<Mutex<Receiver<Job>>>) {
    loop {
        let job = {
            let guard = receiver.lock().expect("pool receiver poisoned");
            guard.recv()
        };
        match job {
            Ok(job) => {
                // A panicking job must not kill the worker or leak its count:
                // catch, account, continue.
                let panicked = catch_unwind(AssertUnwindSafe(job)).is_err();
                if panicked {
                    tracing::warn!(target: "riode::net::pool", "job panicked; worker continues");
                }
                shared.pending.fetch_sub(1, Ordering::SeqCst);
            }
            Err(_) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::thread;

    #[test]
    fn pending_counts_a_queued_job_while_the_worker_is_gated() {
        let pool = Pool::new(1, 1);
        let (gate_tx, gate_rx) = mpsc::channel::<()>();
        let (started_tx, started_rx) = mpsc::channel::<()>();
        let (done_tx, done_rx) = mpsc::channel::<()>();
        // The gated job signals it started and then blocks on the gate, so the
        // next submit is deterministically queued behind it (no racing on
        // worker timing).
        pool.submit(move || {
            started_tx.send(()).expect("started channel open");
            drop(gate_rx.recv());
        })
        .expect("fits the queue");
        started_rx.recv().expect("the worker popped and is gated");
        pool.submit(move || done_tx.send(()).expect("done channel open"))
            .expect("queued while the worker is gated");
        assert_eq!(pool.pending(), 2, "running + queued, none finished yet");
        gate_tx.send(()).expect("opening the gate starts the drain");
        while pool.pending() != 0 {
            thread::yield_now();
        }
        done_rx.recv().expect("the queued job ran to completion");
    }

    #[test]
    fn full_queue_reports_queue_full_deterministically() {
        let pool = Pool::new(1, 1);
        let (gate_tx, gate_rx) = mpsc::channel::<()>();
        let (started_tx, started_rx) = mpsc::channel::<()>();
        pool.submit(move || {
            started_tx.send(()).expect("started channel open");
            drop(gate_rx.recv());
        })
        .expect("the gated job occupies the single worker");
        started_rx.recv().expect("the worker is gated on the first job");
        // The worker is gated; the single queue slot is free, fill it.
        pool.submit(|| {}).expect("the queue takes one queued job");
        let error = pool.submit(|| {}).expect_err("the queue is now full");
        assert_eq!(error, PoolError::Full { capacity: 1 });
        gate_tx.send(()).expect("opening the gate drains the queue");
        while pool.pending() != 0 {
            thread::yield_now();
        }
    }

    #[test]
    fn a_panicking_job_does_not_shrink_the_pool_or_leak_pending() {
        let pool = Pool::new(2, 4);
        pool.submit(|| panic!("boom")).expect("the panic is contained");
        let (done_tx, done_rx) = mpsc::channel::<()>();
        pool.submit(move || done_tx.send(()).expect("done channel open"))
            .expect("the pool still accepts work after a panic");
        done_rx.recv().expect("a worker survived and ran the next job");
        while pool.pending() != 0 {
            thread::yield_now();
        }
        assert_eq!(pool.pending(), 0, "the panicked job was accounted for");
    }

    #[test]
    fn push_on_a_closed_pool_returns_closed() {
        let pool = Pool::new(1, 2);
        pool.close();
        let error = pool.submit(|| {}).expect_err("a closed pool refuses work");
        assert_eq!(error, PoolError::Closed);
        assert_eq!(pool.pending(), 0, "refused work was never counted");
    }
}
