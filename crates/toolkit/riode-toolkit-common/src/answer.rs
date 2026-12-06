// Responsibility: A question asked off the reactive thread, answered once onto a signal.

// A blocking backend call has one legal shape when a view needs its answer: hand
// the work out, publish the result back. Written per call site, that shape grows
// a thread per question, an ad-hoc channel, and a pump nobody owns — so a view
// that asks twice a second grows two threads a second, and the answer's lifetime
// is whatever the call site remembered to do. This is the shape as a value:
// `ask` submits the question to the runtime's executor and returns the signal the
// answer lands on. The registration frees itself — a refused or failed question
// closes its channel, and the next pump unregisters it.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{channel, TryRecvError};

use riode_core::reactive::Signal;

use crate::executor::executor_of;
use crate::shared::Runtime;
use crate::subscription::Subscription;

/// Asks one question off the reactive thread; the answer lands once, on the
/// returned signal.
///
/// The signal reads `None` until the answer arrives, and keeps reading `None`
/// when the question fails or the executor refuses it: "not answered yet" and
/// "no answer" are the same reading, which is the safe one for a caller holding
/// a resource. Never blocks — the question is one job on the runtime's executor
/// and the answer is published by the host's pump (`pump_all`), on the reactive
/// thread, where a signal may be written.
pub fn ask<T: Clone + Send + 'static>(
    runtime: &Runtime,
    question: impl FnOnce() -> Option<T> + Send + 'static,
) -> Signal<Option<T>> {
    let answer: Signal<Option<T>> = Signal::new(Rc::clone(runtime), None);
    let (sender, receiver) = channel::<Option<T>>();
    let receiver = Rc::new(RefCell::new(receiver));
    // The lease is held by the pump itself, so the registration ends with the
    // answer instead of with the runtime: one pump per live question, not one
    // more per question ever asked.
    let lease: Rc<RefCell<Option<Subscription>>> = Rc::new(RefCell::new(None));
    let pump = {
        let lease = Rc::clone(&lease);
        Rc::new(move || -> usize {
            // One question, one answer: a single read, then the registration
            // is over — a value, a failure, a refused job, or a dead thread all
            // end it.
            let applied = match receiver.borrow_mut().try_recv() {
                Ok(Some(value)) => {
                    answer.set(Some(value));
                    1
                }
                Ok(None) | Err(TryRecvError::Disconnected) => {
                    // The question answered with nothing, or it will never
                    // answer because it was refused — either way, "not held".
                    0
                }
                Err(TryRecvError::Empty) => return 0,
            };
            lease.borrow_mut().take();
            applied
        })
    };
    // Leased before the question is submitted: an answer that arrives before the
    // first pump must still have a registration to land on.
    *lease.borrow_mut() = Some(Subscription::new(runtime, pump));
    if let Err(error) = executor_of(runtime).submit(move || {
        if sender.send(question()).is_err() {
            // Nobody is listening: the caller dropped the signal's owner.
            tracing::debug!(target: "riode::toolkit", "answer dropped before it was pumped");
        }
    }) {
        tracing::warn!(target: "riode::toolkit", "question refused: {error}");
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;
    use riode_core::reactive::ReactiveRuntime;
    use std::rc::Rc;

    fn runtime() -> (Runtime, impl Drop) {
        let runtime: Runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        let guard = riode_core::reactive::ambient_guard(&runtime);
        (runtime, guard)
    }

    #[test]
    fn the_answer_lands_on_the_pump_and_not_before() {
        let (runtime, _ambient) = runtime();
        let answer = ask(&runtime, || Some(7u8));
        assert_eq!(answer.get(), None, "a question is not an answer");
        assert!(pump_until_answered(&runtime, &answer), "the answer never landed");
        assert_eq!(answer.get(), Some(7));
    }

    /// Pumps until the answer lands, or the deadline says it never will.
    fn pump_until_answered(runtime: &Runtime, answer: &Signal<Option<u8>>) -> bool {
        for _ in 0..200 {
            crate::pump_all(runtime);
            if answer.get().is_some() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        false
    }

    #[test]
    fn an_answered_question_leaves_no_registration() {
        let (runtime, _ambient) = runtime();
        let before = crate::pump::count(&runtime);
        let answer = ask(&runtime, || Some(1u8));
        assert_eq!(crate::pump::count(&runtime), before + 1, "one pump per question");
        assert!(pump_until_answered(&runtime, &answer), "the answer never landed");
        crate::pump_all(&runtime);
        assert_eq!(
            crate::pump::count(&runtime),
            before,
            "an answered question leaves no registration behind"
        );
    }

    #[test]
    fn a_refused_question_leaves_no_registration() {
        let (runtime, _ambient) = runtime();
        // One worker gated, one queue slot filled: the next question is refused,
        // so its sender drops unanswered and the pump must notice.
        let (release, gated) = channel::<()>();
        let executor = crate::set_executor(&runtime, crate::Executor::new(1, 1));
        executor
            .submit(move || {
                gated.recv().ok();
            })
            .expect("the gate");
        // The slot frees once the worker has taken the gate; until then the
        // filler is the one being refused.
        for _ in 0..500 {
            if executor.submit(|| {}).is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let before = crate::pump::count(&runtime);
        let answer = ask(&runtime, || Some(2u8));
        assert_eq!(answer.get(), None, "a refused question is not an answer");
        crate::pump_all(&runtime);
        assert_eq!(
            crate::pump::count(&runtime),
            before,
            "a refused question must not keep its registration for the runtime's life"
        );
        release.send(()).ok();
    }
}
