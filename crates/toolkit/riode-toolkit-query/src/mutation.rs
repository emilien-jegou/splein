// Responsibility: use_mutation — one write, serialized, with its state exposed.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use riode_core::reactive::hooks::use_signal;
use riode_core::reactive::signal::Signal;
use riode_core::reactive::spawn_task_with;
use riode_toolkit_common::{cancel, use_cell, use_runtime, Cancel, Canceller, HookError, HookResult};

use crate::status::MutationState;

/// The work a mutation performs, shared with the worker that runs it.
type Work<I, O> = Arc<dyn Fn(I, &Cancel) -> HookResult<O> + Send + Sync>;

/// One run's right to publish its outcome.
///
/// A run does not publish because it finished; it publishes because it still
/// holds the ticket. The slot below holds the live one, so `cancel` and `reset`
/// retire a run by voiding its ticket — and a body that was already past its
/// token check has nothing left to write with.
///
/// This replaces a generation counter compared by the apply step: a number
/// every future writer had to remember to bump, which `reset` forgot, so the run
/// it was hiding published `Success` over the `Idle` a frame later.
#[derive(Clone)]
struct RunTicket {
    /// Whether this run may still publish. Shared, because retiring a run and
    /// publishing its outcome happen on different threads.
    alive: Rc<Cell<bool>>,
}

impl RunTicket {
    /// A fresh ticket, live from the moment it is made.
    fn new() -> Self {
        Self {
            alive: Rc::new(Cell::new(true)),
        }
    }

    /// Whether this run may still publish.
    fn is_live(&self) -> bool {
        self.alive.get()
    }

    /// Retires the run, for good.
    fn void(&self) {
        self.alive.set(false);
    }
}

/// A write's builder.
pub struct UseMutation;

/// Starts a mutation: `.run(work)` supplies it.
pub fn use_mutation() -> UseMutation {
    UseMutation
}

impl UseMutation {
    /// Attaches the work and returns the handle to trigger it with.
    pub fn run<I, O, F>(self, work: F) -> Mutation<I, O>
    where
        I: Send + 'static,
        O: Clone + Send + 'static,
        F: Fn(I, &Cancel) -> HookResult<O> + Send + Sync + 'static,
    {
        let runtime = use_runtime();
        let state = use_signal(MutationState::<O>::Idle);
        // Hook-scoped, so a rebuild keeps the token of a run already in flight.
        let cancel_slot: Rc<RefCell<Option<Canceller>>> = use_cell(|| None);
        // The run in flight, held so `cancel` and `reset` can retire it. Hook
        // scoped: a rebuild must find the live ticket, or it would leave a run
        // that can still publish with nobody able to void it.
        let live: Rc<RefCell<Option<RunTicket>>> = use_cell(|| None);
        let work: Work<I, O> = Arc::new(work);

        let start: Rc<dyn Fn(I)> = {
            let runtime = Rc::clone(&runtime);
            let cancel_slot = Rc::clone(&cancel_slot);
            let live = Rc::clone(&live);
            Rc::new(move |input: I| {
                // Serialized per mutation: a double-click on "save" must not
                // race itself into two writes with one winner.
                if matches!(state.get(), MutationState::Pending) {
                    return;
                }
                let ticket = RunTicket::new();
                *live.borrow_mut() = Some(ticket.clone());
                let (token, canceller) = cancel::channel();
                *cancel_slot.borrow_mut() = Some(canceller);
                state.set(MutationState::Pending);

                let work = Arc::clone(&work);
                let apply_slot = Rc::clone(&cancel_slot);
                let apply_live = Rc::clone(&live);
                let apply_ticket = ticket;
                spawn_task_with(
                    &runtime,
                    move || work(input, &token),
                    move |outcome: HookResult<O>| {
                        // A retired run — superseded, cancelled or reset: its
                        // outcome is not this mutation's news any more.
                        if !apply_ticket.is_live() {
                            return;
                        }
                        *apply_slot.borrow_mut() = None;
                        *apply_live.borrow_mut() = None;
                        match outcome {
                            Ok(value) => state.set(MutationState::Success(value)),
                            // Cancelled is not a failure state: it means this
                            // run was replaced, so the mutation is idle again.
                            Err(HookError::Cancelled) => state.set(MutationState::Idle),
                            Err(failure) => state.set(MutationState::Error(failure)),
                        }
                    },
                );
            })
        };

        Mutation {
            state,
            start,
            cancel_slot,
            live,
        }
    }
}

/// A write: `run` triggers it, `state` reports it.
pub struct Mutation<I, O: Clone + 'static> {
    state: Signal<MutationState<O>>,
    start: Rc<dyn Fn(I)>,
    cancel_slot: Rc<RefCell<Option<Canceller>>>,
    /// The run in flight, as the right to publish.
    live: Rc<RefCell<Option<RunTicket>>>,
}

impl<I, O: Clone + 'static> Clone for Mutation<I, O> {
    fn clone(&self) -> Self {
        Self {
            state: self.state,
            start: Rc::clone(&self.start),
            cancel_slot: Rc::clone(&self.cancel_slot),
            live: Rc::clone(&self.live),
        }
    }
}

impl<I, O: Clone + 'static> Mutation<I, O> {
    /// Submits an input. Ignored while a run is already in flight.
    pub fn run(&self, input: I) {
        (self.start)(input)
    }

    /// Where the last run stands.
    pub fn state(&self) -> Signal<MutationState<O>> {
        self.state
    }

    /// Whether a run is in flight.
    pub fn is_pending(&self) -> bool {
        matches!(self.state.get(), MutationState::Pending)
    }

    /// Abandons the in-flight run, leaving the mutation `Idle`.
    ///
    /// Both halves matter. The ticket is voided first, so the outcome has
    /// nowhere to land even though a blocking body may finish anyway; the token
    /// then asks the work to stop. And the state returns to `Idle` rather than
    /// staying `Pending`: `run` ignores input while pending, so a stuck
    /// `Pending` would turn every later save into a silent no-op.
    pub fn cancel(&self) {
        if let Some(ticket) = self.live.borrow_mut().take() {
            ticket.void();
        }
        if let Some(canceller) = self.cancel_slot.borrow_mut().take() {
            canceller.cancel();
        }
        self.state.set(MutationState::Idle);
    }

    /// Returns to `Idle`, dropping any result on hand.
    ///
    /// The same supersession [`Self::cancel`] performs, because a result nobody
    /// is waiting for is not a result: `reset` used to write `Idle` and nothing
    /// else, so the run it was hiding published `Success` over it — and left an
    /// orphan the next `run` started on top of. The two names are the caller's
    /// intent, not two behaviours: `cancel` says "stop this", `reset` says
    /// "forget it".
    pub fn reset(&self) {
        self.cancel();
    }
}
