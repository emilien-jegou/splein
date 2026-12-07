// Responsibility: Key dispatch — the resolution order for one press: typing suppression, sequences, capture, scoped bindings, then decline.
//
// Separate from the table because the two have different lifetimes: a `Keymap` is built once and
// read many times, while a dispatcher holds the state of the *conversation* — a half-typed
// sequence, a deadline, whether text has the keyboard. Keeping that state out of the table is what
// lets a test install a table and drive presses through it with no runtime at all.

use crate::chord::Chord;
use crate::clock::{Clock, SystemClock};
use crate::keymap::{Binding, Keymap, ScopeId};
use riode_core::input::keyboard::KeyEvent;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What happened to a press.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A binding ran, a sequence is pending, or the press was consumed by policy.
    Handled,
    /// Nothing in the table claimed it: the event should continue to the engine chain.
    Ignored,
}

/// The default window in which the second chord of a sequence must arrive.
pub const DEFAULT_SEQUENCE_TIMEOUT_MS: f64 = 400.0;

/// The live state of sequence resolution.
pub struct KeyDispatcher {
    pending: RefCell<Vec<Chord>>,
    /// When the pending prefix stops counting. `None` means no prefix is waiting, which is why the
    /// deadline is one field rather than a countdown beside a flag that could disagree with it.
    expires_at: Cell<Option<f64>>,
    /// Where "now" comes from. The dispatcher does not run a clock of its own any more: a client
    /// that forgot to tick it used to keep a prefix alive forever (see [`crate::clock`]).
    clock: Rc<dyn Clock>,
    timeout_ms: Cell<f64>,
    suppress_printables: Cell<bool>,
}

impl Default for KeyDispatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyDispatcher {
    pub fn new() -> Self {
        Self::with_clock(Rc::new(SystemClock))
    }

    /// A dispatcher reading `clock` — what a test hands a [`ManualClock`](crate::clock::ManualClock)
    /// to, so sequence expiry is one `advance` instead of a frame loop.
    pub fn with_clock(clock: Rc<dyn Clock>) -> Self {
        Self {
            pending: RefCell::new(Vec::new()),
            expires_at: Cell::new(None),
            clock,
            timeout_ms: Cell::new(DEFAULT_SEQUENCE_TIMEOUT_MS),
            suppress_printables: Cell::new(false),
        }
    }

    /// Turns the typing rule on: while it is set, an unmodified printable never resolves to a
    /// binding.
    ///
    /// This is the rule that keeps a future editor usable — with it off, a single-letter global
    /// shortcut would fire while the user types into a field. The client sets it from "does a text
    /// node own the keyboard", which is why it is a flag here rather than a query.
    pub fn set_suppress_printables(&self, suppress: bool) {
        self.suppress_printables.set(suppress);
    }

    /// Sets the window in which a sequence's second chord must arrive.
    ///
    /// The clamp is the whole normalization: a negative or NaN window means "expires at once", and
    /// never "expires never". Nothing accumulates from it — the window is added to the clock once,
    /// when a prefix is held.
    pub fn set_sequence_timeout_ms(&self, timeout_ms: f64) {
        self.timeout_ms.set(timeout_ms.max(0.0));
    }

    /// Expires a stale prefix, if one has run out.
    ///
    /// The client drives this from its frame loop so a "pending" indicator can clear without a
    /// press. Nothing depends on it being called: [`Self::dispatch`] and [`Self::pending`] both ask
    /// the deadline themselves, so a prefix cannot outlive its window because a frame was missed.
    pub fn tick(&self) {
        self.expire_if_stale();
    }

    /// Drops the pending prefix once its window has passed.
    fn expire_if_stale(&self) {
        let Some(deadline) = self.expires_at.get() else {
            return;
        };
        if self.clock.now_ms() >= deadline {
            self.expires_at.set(None);
            self.pending.borrow_mut().clear();
        }
    }

    /// The prefix waiting for its next chord — what a "pending" indicator paints.
    pub fn pending(&self) -> Vec<Chord> {
        self.expire_if_stale();
        self.pending.borrow().clone()
    }

    /// Forgets a pending prefix. What a click or a focus change does before the next press.
    pub fn cancel(&self) {
        self.expires_at.set(None);
        self.pending.borrow_mut().clear();
    }

    /// Resolves one press against the table.
    ///
    /// Order, and the reason for each step:
    ///
    /// 1. **Typing suppression.** An unmodified printable is the user typing; a global single-letter
    ///    binding must never see it. Skipped while a prefix is pending, because the second chord of
    ///    a sequence is allowed to be a bare letter.
    /// 2. **Sequences.** A prefix that is still alive is prepended, so `Ctrl+K` followed by `Ctrl+C`
    ///    reaches a two-chord binding. A live prefix reports `Handled`: the press was *consumed*,
    ///    even though nothing ran yet, which is what keeps the engine from also acting on it.
    /// 3. **Capture, then scopes.** [`Keymap::candidates`] hands back the order; the first binding
    ///    whose condition holds wins.
    /// 4. **Repeat policy.** A matched binding that disallows repeat still consumes the press — its
    ///    absence of a second action is the point.
    /// 5. **`Ignored`.** Nothing claimed it, so the event continues to the engine's own chain.
    ///
    /// A chord that completes nothing and starts nothing is not lost: a stale prefix dies and the
    /// press is retried on its own, so a mistyped prefix costs one press rather than swallowing the
    /// next one.
    pub fn dispatch(&self, keymap: &Keymap, event: &KeyEvent, scopes: &[ScopeId]) -> Outcome {
        let ordered = keymap.candidates(scopes);
        let press = Chord::from_event(event);
        self.expire_if_stale();
        let continuing = !self.pending.borrow().is_empty();
        if !continuing && self.suppress_printables.get() && press.is_typing() {
            return Outcome::Ignored;
        }
        let mut buffer = self.pending.borrow().clone();
        buffer.push(press.clone());
        if self.feed(&ordered, &buffer, event) {
            return Outcome::Handled;
        }
        if !continuing {
            return Outcome::Ignored;
        }
        // The prefix led nowhere. Drop it and give the press its own chance.
        self.cancel();
        if self.feed(&ordered, std::slice::from_ref(&press), event) {
            return Outcome::Handled;
        }
        Outcome::Ignored
    }

    /// Tries `buffer` against the ordered candidates: fires an exact match, holds a live prefix, or
    /// reports that nothing was claimed.
    fn feed(&self, ordered: &[&Binding], buffer: &[Chord], event: &KeyEvent) -> bool {
        for binding in ordered {
            if binding.sequence.len() != buffer.len() || binding.sequence != buffer {
                continue;
            }
            if !binding.applies() {
                continue;
            }
            self.cancel();
            if binding.accepts_repeat(event.repeat) {
                (binding.handler)();
            }
            return true;
        }
        let holds_prefix = ordered.iter().any(|binding| {
            binding.sequence.len() > buffer.len()
                && binding.sequence.starts_with(buffer)
                && binding.applies()
        });
        if holds_prefix {
            *self.pending.borrow_mut() = buffer.to_vec();
            self.expires_at
                .set(Some(self.clock.now_ms() + self.timeout_ms.get()));
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests;
