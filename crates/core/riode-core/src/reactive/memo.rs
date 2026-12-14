// Responsibility: The `use_memo` component hook — one derived value owned by a component instance.
//
// A memo is a [`Computed`] whose source closure is *swapped* on every rebuild rather than
// re-created. The distinction is the whole point of the hook: a rebuilt body captures this
// build's props, while the derivation itself — and every observer already subscribed to it —
// keeps its identity, so a value shared between text, conditions and child props is computed
// once and read many times.
//
// The policy, stated once here because it is observable:
//
// - **Initial evaluation is eager.** The first build computes the value immediately, like
//   [`Computed::new`]; a memo read later in the same body never finds it empty.
// - **There is no equality filter.** Any change to a dependency re-derives, and dependents
//   re-read. That keeps `T: PartialEq` off the signature, so a memo over a type without
//   equality compiles; a caller who needs "notify only when different" writes that comparison
//   in the closure.
// - **A rebuild re-arms, it does not recompute immediately.** The new closure replaces the old
//   one, the recorded dependencies are dropped, and the derivation is marked dirty; the next
//   read (which a rebuild always causes) recomputes with the new captures and records the
//   dependencies *that* closure reads.
//
// Like every hook, it is a component-body call: outside one there is no instance to own the
// value, and the panic names the missing body rather than silently building one nobody recalls.

use std::cell::RefCell;
use std::rc::Rc;

use super::computed::Computed;
use super::hooks::{current_scope, next_slot, no_scope, recall_value, remember_value};

/// The settable half of a memo: the closure the derivation calls.
///
/// Shared with the derivation's compute closure, which reads whatever is installed at the
/// moment it runs. `Rc<dyn Fn>` is cloned out before the call so no borrow is held across user
/// code — a compute closure is free to allocate hooks or read a signal that writes.
struct Source<T: 'static> {
    compute: RefCell<Rc<dyn Fn() -> T>>,
}

impl<T: 'static> Source<T> {
    fn read(&self) -> T {
        let compute = self.compute.borrow().clone();
        compute()
    }
}

/// What a component instance files: the derivation, and the source a rebuild replaces.
struct MemoCell<T: 'static> {
    source: Rc<Source<T>>,
    computed: Computed<T>,
}

impl<T: Clone + 'static> Clone for MemoCell<T> {
    fn clone(&self) -> Self {
        Self {
            source: Rc::clone(&self.source),
            computed: self.computed.clone(),
        }
    }
}

/// A component-scoped derived value: [`use_memo`] returns this.
///
/// Reads and calls like a `Computed` — `doubled()` or `doubled.get()` — because it *is* one;
/// the handle is returned directly rather than wrapped so a memo can be passed to any position
/// that takes a derivation.
pub type Memo<T> = Computed<T>;

/// Derives a value from the ambient component instance, re-deriving when its reads change.
///
/// ```ignore
/// let doubled = use_memo(move || count.get() * 2);
/// ```
///
/// The body runs once per rebuild (to read this build's captures), but the derivation it feeds
/// is created once. Prefer this over a bare `Computed` in a component: a bare derivation is
/// re-created by every rebuild, which re-registers it on every signal it reads and leaves the
/// previous one to be dropped — invisible for one memo, quadratic for a readiness board.
///
/// What it tracks is signal reads, and only signal reads. A read of geometry
/// ([`ElementRef::rect`](crate::dsl::element_ref::ElementRef::rect)) records no subscription, so a
/// memo over one samples the frame it was created in and stays at that answer until something it
/// *does* read changes it. Following geometry is a per-frame sample, not a memo.
#[track_caller]
pub fn use_memo<T: Clone + 'static>(compute: impl Fn() -> T + 'static) -> Memo<T> {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);
    let runtime = scope.runtime();
    let compute: Rc<dyn Fn() -> T> = Rc::new(compute);

    if scope.is_stable() {
        if let Some(cell) = recall_value::<MemoCell<T>>(&scope, slot) {
            *cell.source.compute.borrow_mut() = compute;
            // The dependencies the *previous* closure read are not this closure's; drop them
            // and let the recompute record its own. Marking dirty walks dependents too, so a
            // receiver that already read the memo re-reads after a rebuild it did not cause.
            super::runtime::rearm_computed(&runtime, cell.computed.id());
            return cell.computed;
        }
    }

    let source = Rc::new(Source {
        compute: RefCell::new(compute),
    });
    let reader = Rc::clone(&source);
    let computed = Computed::new(runtime, move || reader.read());
    if scope.is_stable() {
        remember_value(
            &scope,
            slot,
            &MemoCell {
                source,
                computed: computed.clone(),
            },
        );
    }
    computed
}
