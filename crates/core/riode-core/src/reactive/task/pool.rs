// Responsibility: Bounded shared worker pool for off-thread user tasks.

use super::super::imports::boundary;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, OnceLock};

type Job = Box<dyn FnOnce() + Send>;

/// A job plus the engine run that submitted it.
///
/// The run travels with the job because a worker thread has no idea which engine
/// queued the work, and an incident filed there must land on that engine's list —
/// otherwise `Engine::incidents` reports the failures of a component it never ran.
type Tagged = (u64, Job);

/// How many jobs may wait before the submitter becomes a worker.
///
/// A worker count bounds concurrency, not backlog: an unbounded channel turns a
/// burst — or a slow job ahead of a fast one — into heap growth, and it does it
/// under load, when the process is least able to report it. At the cap the
/// submitter runs the job itself, which is the same rule the no-worker fallback
/// already uses: a task is never lost, and the queue is never unbounded.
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

pub(super) fn submit(job: Job) {
    let pool = pool();
    let run = crate::runtime::incident::current_run();
    if pool.live.load(Ordering::Relaxed) == 0 && !spawn_worker(pool) {
        inline(run, job);
        return;
    }
    match pool.sender.try_send((run, job)) {
        Ok(()) => {}
        // Full is backpressure and disconnected is a pool with no receiver; both
        // mean there is no room, so the submitter does the work. Same outcome as
        // the fallback above: run, never drop, never grow without bound.
        Err(mpsc::TrySendError::Full((run, job)))
        | Err(mpsc::TrySendError::Disconnected((run, job))) => inline(run, job),
    }
}

/// Runs one job on whatever thread is asking, inside its run's incident list.
fn inline(run: u64, job: Job) {
    drop(crate::runtime::incident::with_run(run, || boundary("task", job)));
}
