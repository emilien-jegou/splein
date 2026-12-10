// Responsibility: The jobs this session could not hand to the pool yet, and the bound on waiting.

//! The pool refuses admission rather than running user work on the submitting thread (see
//! `pool.rs`). The refusal arrives here because the session — not the pool — owns the work: it holds
//! the task slots, it knows which frame will try again, and it is the thing that must not be
//! left reporting work forever.

use super::pool::{self, Deferred, QUEUE_CAP};
use super::TaskId;

/// How many frames a job the pool refused may wait for admission.
///
/// A bound rather than an unbounded retry: a saturated pool that never drains must end in a named
/// refusal, not in a job that is still "pending" minutes later and a session that never goes idle.
pub(crate) const DEFER_FRAMES: u8 = 120;

/// The jobs this session could not hand to the pool yet.
///
/// The pool refuses admission when its queue is full or no worker could start; the refusal comes
/// back here because the alternative — running user work on the UI thread — changes what a program
/// does under load. A parked job keeps its slot, so `has_pending_tasks` stays true and frames keep
/// coming; each frame offers it again, and after [`DEFER_FRAMES`] the session gives up on it out
/// loud rather than silently.
#[derive(Default)]
pub(crate) struct DeferredJobs {
    parked: Vec<(TaskId, pool::Deferred, u8)>,
}

impl DeferredJobs {
    /// Parks `job` for `id`. False when the backlog is already at the pool's cap: the session does
    /// not become a second unbounded queue.
    pub(crate) fn park(&mut self, id: TaskId, job: pool::Deferred) -> bool {
        if self.parked.len() >= QUEUE_CAP {
            return false;
        }
        self.parked.push((id, job, DEFER_FRAMES));
        true
    }

    pub(crate) fn len(&self) -> usize {
        self.parked.len()
    }

    /// Offers every parked job to the pool again, returning the tasks it gave up on.
    pub(crate) fn retry(&mut self) -> Vec<TaskId> {
        let mut rejected = Vec::new();
        let mut still = Vec::with_capacity(self.parked.len());
        for (id, job, budget) in self.parked.drain(..) {
            match pool::admit(job) {
                Ok(()) => {}
                Err(job) if budget > 1 => still.push((id, job, budget - 1)),
                Err(_) => rejected.push(id),
            }
        }
        self.parked = still;
        rejected
    }
}

impl std::fmt::Debug for DeferredJobs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeferredJobs")
            .field("parked", &self.parked.len())
            .finish()
    }
}
