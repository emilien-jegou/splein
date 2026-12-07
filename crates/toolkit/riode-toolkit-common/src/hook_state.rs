// Responsibility: The two scope helpers every hook-shaped toolkit needs.

// `use_signal` covers a value that is itself the state. A hook whose state is an
// `Rc<RefCell<_>>` (a pending debounce, an in-flight cancel token, a queue) has
// nothing in core to reach for: the slot API is `#[doc(hidden)]` plumbing, and
// re-deriving it per crate is how two crates end up disagreeing about recall.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::hooks::{
    current_scope, next_slot, no_scope, recall_value, remember_value, use_interval, Cx,
};

use crate::shared::Runtime;

/// The runtime the current component body runs on.
///
/// Panics outside a component body, with the same message core uses — a hook
/// called from a handler or an effect is a bug, not a degradation. The read goes
/// through `Cx`, the one type that owns the ambient contract, so a head never
/// consults a thread-local of its own.
pub fn use_runtime() -> Runtime {
    Cx::expect_current().runtime()
}

/// Whether the current body's identity is reproducible, so state can be recalled.
pub fn is_stable() -> bool {
    match current_scope() {
        Some(scope) => scope.is_stable(),
        None => false,
    }
}

/// A hook-scoped `Rc<RefCell<T>>`, recalled across rebuilds of the same body.
///
/// `initial` runs only when the slot is empty, so a cell that holds a queue, a
/// pending write or a token is not quietly reset by a rebuild.
pub fn use_cell<T: Clone + 'static>(initial: impl FnOnce() -> T) -> Rc<RefCell<T>> {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);
    if scope.is_stable() {
        if let Some(existing) = recall_value::<Rc<RefCell<T>>>(&scope, slot) {
            return existing;
        }
    }
    let cell = Rc::new(RefCell::new(initial()));
    remember_value(&scope, slot, &cell);
    cell
}

/// Runs `action` every `seconds`, registering the ticker once per component
/// instance.
///
/// `use_interval` in core registers an untethered ticker: no hook slot, no
/// teardown, no owner. Calling it straight from a body therefore adds a ticker on
/// *every rebuild* — a settings view open all day ends up with hundreds, all
/// firing, all waking the same readers. This wraps it in a hook-cell flag so a
/// rebuild is a no-op.
///
/// The remaining leak is not fixable from here and is named rather than hidden: a
/// component that unmounts leaves its ticker behind, because core owns no
/// unregister for timers. Everything that arms through this function at least
/// costs one ticker per instance instead of one per frame.
pub fn use_interval_once(seconds: f32, action: impl Fn() + 'static) {
    let armed = use_cell(|| false);
    if *armed.borrow() {
        return;
    }
    *armed.borrow_mut() = true;
    use_interval(seconds, action);
}
