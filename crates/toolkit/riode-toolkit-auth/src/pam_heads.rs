// Responsibility: The reactive heads one conversation event may change, and the prompt tickets.

use riode_core::reactive::{ReactiveRuntime, Signal};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::wire::{PamEvent, PamMessage, PamResult};

/// The reactive heads one conversation event may change, plus the prompt ticket.
pub(crate) struct Heads {
    pub(crate) active: Signal<bool>,
    pub(crate) message: Signal<Option<PamMessage>>,
    pub(crate) response_required: Signal<bool>,
    pub(crate) result: Signal<Option<PamResult>>,
    /// The ticket of the prompt awaiting an answer, if any.
    prompt_ticket: Signal<Option<u64>>,
    /// The next ticket to issue. Monotonic, so a token held from an earlier
    /// prompt can never match a later one.
    tickets: Cell<u64>,
}

impl Heads {
    pub(crate) fn new(runtime: &Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            active: Signal::new(Rc::clone(runtime), false),
            message: Signal::new(Rc::clone(runtime), None),
            response_required: Signal::new(Rc::clone(runtime), false),
            result: Signal::new(Rc::clone(runtime), None),
            prompt_ticket: Signal::new(Rc::clone(runtime), None),
            tickets: Cell::new(0),
        }
    }

    pub(crate) fn apply(&self, event: &PamEvent) {
        match event {
            PamEvent::Message(message) => {
                self.message.set(Some(message.clone()));
                self.response_required.set(message.response_required);
                // A prompt that waits gets a ticket; an informational message
                // clears it, because there is nothing to answer.
                self.prompt_ticket.set(match message.response_required {
                    true => Some(self.issue()),
                    false => None,
                });
            }
            PamEvent::Response(_) => {} // child→parent only
            PamEvent::Exit(result) => {
                self.reset();
                self.result.set(Some(*result));
            }
        }
    }

    /// Clears the interaction surface without publishing a result.
    ///
    /// The half of [`PamEvent::Exit`]'s response that is about *this conversation*, and the whole
    /// of a superseded one: a caller replacing a conversation with another has nobody to answer, so
    /// it must not tell the previous session's observers that it was cancelled.
    pub(crate) fn reset(&self) {
        self.active.set(false);
        self.response_required.set(false);
        self.prompt_ticket.set(None);
        self.message.set(None);
    }

    /// Issues the next prompt ticket.
    fn issue(&self) -> u64 {
        let next = self.tickets.get().wrapping_add(1);
        self.tickets.set(next);
        next
    }
}

impl Heads {
    /// The ticket of the prompt awaiting an answer, if any.
    pub(crate) fn prompt_ticket(&self) -> Option<u64> {
        self.prompt_ticket.get()
    }

    /// Clears the prompt ticket, closing the window in which a reply is legal.
    pub(crate) fn clear_prompt(&self) {
        self.prompt_ticket.set(None);
    }
}
