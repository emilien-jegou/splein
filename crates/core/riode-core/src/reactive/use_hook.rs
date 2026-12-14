// Responsibility: `use_hook` — the supported door for a custom hook that owns a non-signal value.
//
// Every built-in hook is a thin layer over the same three calls: take the next slot, try to recall
// what this instance filed there, and either hand it back or build the value and file it. Those
// three are `#[doc(hidden)]` plumbing, published only so `riode-dsl` and the primitives can allocate
// their own cells — which left an application author writing a custom hook with no supported way to
// keep a controller, a connection or a cache across rebuilds. This is that way, and it is the same
// three calls, so a custom hook and a built-in one behave identically on rebuild, reorder, removal
// and re-insertion.

use super::hooks::{current_scope, next_slot, no_scope, recall_value, remember_value};

/// Initializes a value once per component instance and hands it back on every rebuild.
///
/// ```ignore
/// fn use_connection(endpoint: String) -> Rc<Connection> {
///     use_hook(|| Rc::new(Connection::new(&endpoint)))
/// }
/// ```
///
/// The initializer runs on the first build of an instance and never again — a rebuild recalls what
/// the instance filed, exactly as `use_signal` does. That is the whole contract, and it is why this
/// is a *hook* rather than a `let`: identity is the instance's, so a removal drops the value and a
/// re-insertion builds a fresh one.
///
/// The value is cloned out of its slot, so `T: Clone`; store a handle (`Rc<T>`) for anything that
/// is not cheap to duplicate. A keyed row that leaves the tree takes its value with it
/// (`drop_instance_subtree_state`), so a connection is closed by its owner's death rather than by a
/// bookkeeping list.
///
/// The initializer's arguments are *this build's* — a rebuild does not re-run it, so a value that
/// must follow a changed prop has to be a signal (or re-read through one), not a captured argument.
/// Anything else is the stale-capture bug the hook is meant to prevent.
#[track_caller]
pub fn use_hook<T: Clone + 'static>(init: impl FnOnce() -> T) -> T {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);
    if scope.is_stable() {
        if let Some(existing) = recall_value::<T>(&scope, slot) {
            return existing;
        }
    }
    let value = init();
    if scope.is_stable() {
        remember_value(&scope, slot, &value);
    }
    value
}
