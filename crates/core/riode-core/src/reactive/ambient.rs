// Single responsibility: Ambient runtime resolution for `Copy` signal handles.
//
// A `Copy` handle carries an id and an epoch, not an `Rc`: nothing keeps its
// runtime alive and nothing says which runtime it belongs to. This module is
// both answers. The stack says which runtime is *current* (nested engines push
// and pop around driven regions); the last-active record says which runtime to
// use *outside* driven regions (tests asserting, setup code writing), as long
// as its epoch matches the handle. Every mismatch panics loudly — resolution
// here never guesses silently.
//
// # The contract, in one place
//
// One thread, one ambient engine. Handles are values but their *meaning* is
// ambient: a `Signal<T>` read under a different engine is not a different
// signal, it is an error. So the rule is stated once, here, and the rest of the
// reactive API inherits it:
//
// - Inside a driven region (a frame, a dispatch, an `engine.guard`), the stack
//   top resolves every handle. Nesting is fine; the innermost wins, and popping
//   restores the outer engine.
// - Outside one, the last runtime created or guarded *on that thread* resolves
//   handles whose epoch matches, which is what lets setup code and assertions
//   touch a signal without wrapping everything.
// - Every other case panics, naming both epochs and the remedy: foreign engine,
//   engine already dropped, or no runtime ever seen on this thread. There is no
//   fallback that "just works" under the wrong engine.
//
// Threading falls out of this: the records are thread-locals, so a handle moved
// to another thread finds no runtime there and panics deterministically rather
// than resolving against an engine on the wrong thread. Multi-engine use is a
// probe, not a silent second meaning — `ambient_tests.rs` pins each arm.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::reactive::runtime::ReactiveRuntime;

thread_local! {
    /// Driven regions, innermost last. Pushed by [`AmbientGuard`], popped on drop.
    static STACK: RefCell<Vec<Rc<RefCell<ReactiveRuntime>>>> = const { RefCell::new(Vec::new()) };
    /// Most recently pushed or created runtime, for access outside driven regions.
    ///
    /// Single-engine programs (and tests) never notice it: creation records it,
    /// every frame re-records it, and external reads/writes just work. With two
    /// live engines the wrong-engine case fails loudly (see [`resolve`]).
    static LAST: RefCell<Option<(u64, Weak<RefCell<ReactiveRuntime>>)>> =
        const { RefCell::new(None) };
}

/// RAII ambient scope: pushes the runtime on creation, pops on drop.
///
/// Dropping runs on unwind too, so a panicking component body cannot leave a
/// stale runtime installed for whatever runs next. Nesting the same runtime
/// (frame guard around dispatch guard) is harmless: resolution only reads the top.
#[must_use = "dropping the guard immediately pops the runtime it just pushed"]
pub struct AmbientGuard {
    _private: (),
}

impl Drop for AmbientGuard {
    fn drop(&mut self) {
        let outer = STACK.with(|stack| {
            let mut stack = stack.borrow_mut();
            stack.pop();
            stack.last().cloned()
        });
        // Nesting restores the engine that was outer; a region that empties the
        // stack leaves its own engine recorded, which is what keeps handles
        // usable outside a frame (`Engine` drives in short guards, and code
        // between frames still reads its signals).
        if let Some(outer) = outer {
            let epoch = outer.borrow().epoch;
            LAST.with(|last| {
                *last.borrow_mut() = Some((epoch, Rc::downgrade(&outer)));
            });
        }
    }
}

/// Pushes a runtime as ambient for the guard's lifetime. Also records it as
/// last-active, so external access after the region keeps working.
pub fn guard(runtime: &Rc<RefCell<ReactiveRuntime>>) -> AmbientGuard {
    let epoch = runtime.borrow().epoch;
    STACK.with(|stack| stack.borrow_mut().push(Rc::clone(runtime)));
    LAST.with(|last| {
        *last.borrow_mut() = Some((epoch, Rc::downgrade(runtime)));
    });
    AmbientGuard { _private: () }
}

/// Records a freshly created runtime as last-active, so handles allocated from
/// it work before any frame or dispatch has run (setup code, test prologues).
pub(crate) fn record_creation(runtime: &Rc<RefCell<ReactiveRuntime>>) {
    let epoch = runtime.borrow().epoch;
    LAST.with(|last| {
        *last.borrow_mut() = Some((epoch, Rc::downgrade(runtime)));
    });
}

/// Resolves the runtime a `Copy` handle's epoch names.
///
/// Stack top wins when present (driven regions); otherwise the last-active
/// record serves external access. Every failure mode panics with the remedy:
/// cross-engine use names both epochs, dropped runtimes name the drop, and a
/// missing record means no runtime was ever created on this thread.
/// Returns the current ambient runtime, if any.
///
/// Used by APIs that run outside a driven region but still need to attach work
/// to the active engine (task spawning from an event handler).
pub(crate) fn current_runtime() -> Option<Rc<RefCell<ReactiveRuntime>>> {
    if let Some(top) = STACK.with(|stack| stack.borrow().last().cloned()) {
        return Some(top);
    }
    LAST.with(|last| last.borrow().as_ref().and_then(|(_, weak)| weak.upgrade()))
}

pub(crate) fn resolve(epoch: u64) -> Rc<RefCell<ReactiveRuntime>> {
    // Fast path first and short: the stack is almost always non-empty inside
    // driven regions, which is where the overwhelming majority of accesses land.
    if let Some(top) = STACK.with(|stack| stack.borrow().last().cloned()) {
        let top_epoch = top.borrow().epoch;
        assert!(
            top_epoch == epoch,
            "signal used under the wrong engine (ambient epoch {top_epoch}, handle epoch {epoch}); \
             signals cannot cross engines — allocate from the engine that owns them"
        );
        return top;
    }
    match LAST.with(|last| last.borrow().clone()) {
        Some((last_epoch, weak)) if last_epoch == epoch => weak.upgrade().expect(
            "signal used after its runtime was dropped; \
             Copy handles do not keep their engine alive",
        ),
        Some((last_epoch, _)) => panic!(
            "signal used outside its engine's driven region (last-active epoch {last_epoch}, \
             handle epoch {epoch}); wrap the access in engine.guard(|| ...)"
        ),
        None => panic!(
            "signal used with no ambient runtime and no recorded runtime on this thread; \
             create the runtime through Engine (which records it) or push one with a guard"
        ),
    }
}

#[cfg(test)]
#[path = "ambient_tests.rs"]
mod tests;
