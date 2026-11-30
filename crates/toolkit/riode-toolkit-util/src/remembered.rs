// Responsibility: The previous value, "am I mounted", and N-input derivations.

use riode_core::reactive::hooks::{
    current_scope, next_slot, no_scope, recall_value, remember_value, use_effect, use_signal,
    Teardown,
};
use riode_core::reactive::computed::Computed;
use riode_core::reactive::readable::Readable;
use riode_core::reactive::signal::Signal;

use riode_toolkit_common::use_runtime;

/// The value `source` held during the previous build of this body.
///
/// `None` on the first build. Read as a build-time fact rather than a signal:
/// "what was it before" is only meaningful while building.
pub fn use_previous<T: Clone + 'static>(source: &Signal<T>) -> Option<T> {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);
    let previous = if scope.is_stable() {
        recall_value::<T>(&scope, slot)
    } else {
        None
    };
    let current = source.get();
    remember_value(&scope, slot, &current);
    previous
}

/// `false` during the first build of this body, `true` from the next one on.
///
/// What an entrance animation and a "don't fetch twice on mount" guard read.
pub fn use_mounted() -> Signal<bool> {
    let mounted = use_signal(false);
    use_effect(move || {
        // `set_if_changed`, not `set`: this effect re-runs on every rebuild of a
        // stable body, and an unconditional write would re-notify every reader
        // once per build for a value that cannot change after the first one.
        mounted.set_if_changed(true);
        Box::new(|| {}) as Teardown
    });
    mounted
}

/// A derivation over two inputs.
///
/// `b` is anything readable — a `Signal` or a `Computed` — so a projection can
/// join a local signal to a query field without an adapter.
pub fn use_computed<A, B2, B, U>(
    a: &Signal<A>,
    b: B,
    f: impl Fn(A, B2) -> U + 'static,
) -> Computed<U>
where
    A: Clone + 'static,
    B2: Clone + 'static,
    B: Readable<B2> + Clone + 'static,
    U: Clone + 'static,
{
    a.combine(b, f)
}

/// A derivation over any number of inputs, from a closure that reads them.
///
/// The general form `use_computed` specializes: prefer it for two, this for
/// three or more.
pub fn use_derived<T: Clone + 'static>(f: impl Fn() -> T + 'static) -> Computed<T> {
    Computed::new(use_runtime(), f)
}
