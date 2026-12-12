// Responsibility: What a node the engine is still animating is doing, and how far it has to go — the
// report the devtools inspector reads, and the only public door onto a run's own state.

//! A departure and an arrival are both "the node is still on screen for a reason", and until now that
//! reason was only visible in the trace log: a slow exit and a hang look identical from outside, which
//! is exactly what the inspector exists to tell apart. This is the fact, stated once for both phases.
//!
//! Read-only and cheap: every field is copied off the run the engine already holds, so sampling a
//! whole tree costs one `Option` read per node.

use crate::tree::NodeId;

/// Which direction a node is being animated in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresencePhase {
    /// Removed, and kept mounted until the run lands.
    Leaving,
    /// Mounted, and settling into place.
    Entering,
}

/// What the run is waiting for — the two ways a presence run can be timed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresenceCompletion {
    /// An `exit=` / `enter=` declaration: the axes keep moving until every one of them has landed.
    Axes,
    /// A hook's clock (`use_exit` / `use_enter`): the component paints itself, and the run is a
    /// lifetime rather than a trajectory.
    Clock,
}

/// One node the engine is still animating, as a reader of the tree sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PendingPresence {
    /// Leaving or entering.
    pub phase: PresencePhase,
    /// What it is timed by.
    pub completion: PresenceCompletion,
    /// Seconds left before it lands. `0.0` on the frame it lands.
    pub remaining: f32,
    /// Whether the replacement is waiting for this departure (`use_exit_block`).
    ///
    /// Always `false` for an entering run: an arrival holds nothing back, which is why there is no
    /// blocking twin of `use_enter`.
    pub blocks: bool,
}

impl PendingPresence {
    /// The run's own state as the report reads it.
    pub(crate) fn of(
        phase: PresencePhase,
        run: &crate::dsl::presence_exit::ExitRun,
    ) -> PendingPresence {
        PendingPresence {
            phase,
            // The clock flavour is the one with a `settle`; an axes run states its length per axis
            // and `settle` is `None`. `departure`/`arrival` say the same thing about which hook filed
            // it, and this reads the run rather than the handle so a run whose handle was cleared
            // still reports what it is.
            completion: match run.settle {
                Some(_) => PresenceCompletion::Clock,
                None => PresenceCompletion::Axes,
            },
            remaining: run.remaining(),
            blocks: run.departure.as_ref().is_some_and(|departure| departure.blocks),
        }
    }
}

impl crate::tree::TreeArena {
    /// What `id` is still animating, or `None` for a node at rest.
    ///
    /// A node is in one phase or the other, never both: a removal starts the exit run on a node that
    /// has already landed its arrival.
    pub fn pending_presence(&self, id: NodeId) -> Option<PendingPresence> {
        let node = self.get(id);
        if let Some(run) = &node.state.core.leaving {
            return Some(PendingPresence::of(PresencePhase::Leaving, run));
        }
        node.state
            .core
            .entering
            .as_ref()
            .map(|run| PendingPresence::of(PresencePhase::Entering, run))
    }
}

#[cfg(test)]
#[path = "presence_report_tests.rs"]
mod presence_report_tests;
