// Responsibility: Bounded shared worker pool for off-thread user tasks.

//! Contract: a submitted job runs on a pool worker, or it does not run yet. It never runs on the
//! thread that submitted it.
//!
//! A submission is an *admission request*, and the pool answers it: admitted, or not admitted and
//! here is the job back. The caller owns the refusal. That split is the whole contract — an earlier
//! version ran the job on the caller's thread when the queue was full or no worker could start,
//! which meant load changed program semantics: a blocking read, a computation, or a job waiting on a
//! UI-thread response became UI-thread work, and a UI handler that submitted under pressure froze or
//! deadlocked. A warning does not restore the boundary.
//!
//! The session parks what the pool refused and asks again on the next frame (see
//! `DeferredJobs` in the parent module), so a task is still never lost and the queue is still
//! bounded — the backlog now lives in the session it belongs to, where a frame will retry it, and
//! where it can be given up on with a name.

use super::super::imports::boundary;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, OnceLock};

pub(super) type Job = Box<dyn FnOnce() + Send>;

/// A job plus the engine run that submitted it.
///
/// The run travels with the job because a worker thread has no idea which engine
/// queued the work, and an incident filed there must land on that engine's list —
/// otherwise `Engine::incidents` reports the failures of a component it never ran.
pub(super) type Tagged = (u64, Job);

/// A job the pool refused, in the form its owner keeps it: it already knows its run.
pub(super) type Deferred = Tagged;

/// How many jobs may wait before the pool refuses admission.
///
/// A worker count bounds concurrency, not backlog: an unbounded channel turns a burst — or a slow
/// job ahead of a fast one — into heap growth, and it does it under load, when the process is least
/// able to report it. At the cap the pool says no, and the session parks the job (\(the same cap\))
/// until a frame can admit it.
pub(super) const QUEUE_CAP: usize = 256;

struct Pool {
    sender: mpsc::SyncSender<Tagged>,
    receiver: Arc<Mutex<mpsc::Receiver<Tagged>>>,
    live: Arc<AtomicUsize>,
    warned: AtomicBool,
}

static POOL: OnceLock<Pool> = OnceLock::new();

fn pool() -> &'static Pool {
    POOL.get_or_init(|| {
        let (sender, receiver) = mpsc::sync_channel::<Tagged>(QUEUE_CAP);
        let pool = Pool {
            sender,
            receiver: Arc::new(Mutex::new(receiver)),
            live: Arc::new(AtomicUsize::new(0)),
            warned: AtomicBool::new(false),
        };
        let workers =
            std::thread::available_parallelism().map_or(2, |count| count.get().clamp(1, 4));
        for _ in 0..workers {
            if !spawn_worker(&pool) {
                break;
            }
        }
        pool
    })
}

/// Starts one worker, reporting whether the process let us have a thread.
///
/// A refused spawn is an environment condition (thread, fd or memory limits),
/// not a bug: the pool degrades to fewer workers, and [`submit`] falls back to
/// the caller's thread when none can start, so a task is never lost and never
/// aborts the process.
fn spawn_worker(pool: &Pool) -> bool {
    let receiver = Arc::clone(&pool.receiver);
    let live = Arc::clone(&pool.live);
    let index = live.fetch_add(1, Ordering::Relaxed);
    let spawned = std::thread::Builder::new()
        .name(format!("riode-task-{index}"))
        .spawn(move || {
            loop {
                let job = {
                    let guard = receiver.lock();
                    guard.recv()
                };
                match job {
                    // A panicking job is a boundary away from the frame: it is
                    // filed and counted like any other, and the worker lives on to
                    // run the next job.
                    Ok((run, job)) => drop(crate::runtime::incident::with_run(
                        run,
                        || boundary("task", job),
                    )),
                    Err(_) => break,
                }
            }
            live.fetch_sub(1, Ordering::Relaxed);
        })
        .is_ok();
    if !spawned {
        pool.live.fetch_sub(1, Ordering::Relaxed);
        if !pool.warned.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                "riode: cannot start a task worker; tasks will run on the thread that \
                 submits them"
            );
        }
    }
    spawned
}

/// Refuses every admission *from this thread*, so the refusal's contract is asserted rather than
/// hoped for: a test cannot fill the real queue reliably, but it can ask for the same decision a
/// full queue produces.
///
/// Per-thread, not global: the tests share one process and one pool, and a refusal that outlived its
/// test would park another test's job and read as a scheduling bug.
#[cfg(test)]
thread_local! {
    pub(super) static REFUSE_ALL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A job with the engine run that submitted it.
fn tagged(job: Job) -> Tagged {
    (crate::runtime::incident::current_run(), job)
}

/// Requests admission for `job`, handing it back when the pool has no room for it.
///
/// Never runs `job`. The caller decides what a refusal means — for a task, parking it in the
/// session so the next frame asks again.
pub(super) fn submit(job: Job) -> Result<(), Tagged> {
    admit(tagged(job))
}

/// [`submit`] for a job that already carries its run, so a parked job can be re-offered.
pub(super) fn admit(job: Tagged) -> Result<(), Tagged> {
    let pool = pool();
    #[cfg(test)]
    if REFUSE_ALL.with(std::cell::Cell::get) {
        return Err(job);
    }
    if pool.live.load(Ordering::Relaxed) == 0 && !spawn_worker(pool) {
        // No thread could be started: an environment condition, and still not a reason to run
        // user work on the caller's thread. The refusal travels back like a full queue's.
        return Err(job);
    }
    match pool.sender.try_send(job) {
        Ok(()) => Ok(()),
        Err(mpsc::TrySendError::Full(job)) | Err(mpsc::TrySendError::Disconnected(job)) => Err(job),
    }
}
