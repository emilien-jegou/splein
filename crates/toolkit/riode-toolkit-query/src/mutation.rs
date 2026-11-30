// Responsibility: use_mutation — one write, serialized, with its state exposed.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use riode_core::reactive::hooks::use_signal;
use riode_core::reactive::signal::Signal;
use riode_core::reactive::spawn_task_with;
use riode_toolkit_common::{cancel, use_cell, use_runtime, Cancel, Canceller, HookError, HookResult};

use crate::status::MutationState;

/// The work a mutation performs, shared with the worker that runs it.
type Work<I, O> = Arc<dyn Fn(I, &Cancel) -> HookResult<O> + Send + Sync>;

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
        // Bumped by `cancel`, compared by the apply step: a run whose token fired
        // but whose body never polled it must not publish a result over the
        // `Idle` a cancel just wrote, and must not be mistaken for the next run.
        let generation: Rc<RefCell<u64>> = use_cell(|| 0u64);
        let work: Work<I, O> = Arc::new(work);

        let start: Rc<dyn Fn(I)> = {
            let runtime = Rc::clone(&runtime);
            let cancel_slot = Rc::clone(&cancel_slot);
            let generation = Rc::clone(&generation);
            Rc::new(move |input: I| {
                // Serialized per mutation: a double-click on "save" must not
                // race itself into two writes with one winner.
                if matches!(state.get(), MutationState::Pending) {
                    return;
                }
                let run_id = {
                    let mut generation = generation.borrow_mut();
                    *generation += 1;
                    *generation
                };
                let (token, canceller) = cancel::channel();
                *cancel_slot.borrow_mut() = Some(canceller);
                state.set(MutationState::Pending);

                let work = Arc::clone(&work);
                let apply_slot = Rc::clone(&cancel_slot);
                let apply_generation = Rc::clone(&generation);
                spawn_task_with(
                    &runtime,
                    move || work(input, &token),
                    move |outcome: HookResult<O>| {
                        // A superseded or cancelled run: its outcome is not this
                        // mutation's news any more.
                        if *apply_generation.borrow() != run_id {
                            return;
                        }
                        *apply_slot.borrow_mut() = None;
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
            generation,
        }
    }
}

/// A write: `run` triggers it, `state` reports it.
pub struct Mutation<I, O: Clone + 'static> {
    state: Signal<MutationState<O>>,
    start: Rc<dyn Fn(I)>,
    cancel_slot: Rc<RefCell<Option<Canceller>>>,
    generation: Rc<RefCell<u64>>,
}

impl<I, O: Clone + 'static> Clone for Mutation<I, O> {
    fn clone(&self) -> Self {
        Self {
            state: self.state,
            start: Rc::clone(&self.start),
            cancel_slot: Rc::clone(&self.cancel_slot),
            generation: Rc::clone(&self.generation),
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
    /// Both halves matter. The token asks the work to stop; the bumped
    /// generation makes the outcome void, because a blocking body may finish
    /// anyway. And the state returns to `Idle` rather than staying `Pending`:
    /// `run` ignores input while pending, so a stuck `Pending` would turn every
    /// later save into a silent no-op.
    pub fn cancel(&self) {
        *self.generation.borrow_mut() += 1;
        if let Some(canceller) = self.cancel_slot.borrow_mut().take() {
            canceller.cancel();
        }
        self.state.set(MutationState::Idle);
    }

    /// Returns to `Idle`, dropping any result on hand.
    pub fn reset(&self) {
        self.state.set(MutationState::Idle)
    }
}
