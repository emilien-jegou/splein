// Responsibility: `use_service` — a context value read while the component builds and released with it.
//
// A *service* is the kind of value a component body must hold: an input controller, a focus scope, a
// theme handle it hands to children, anything with an identity and a lifetime. It cannot ride a
// marker (resolved by a later node evaluation, after the body returned) and it must not be threaded
// through every intermediate component as a prop.
//
// Two facts make this a hook rather than a plain read. The value is captured **once**, at mount, and
// served from the hook slot on every rebuild — a rebuild runs outside the scope that mounted the
// component, so re-reading would either panic or hand back a different handle mid-life. And the slot
// is what releases it: the hook state of a component is dropped when the component unmounts, so
// dropping the slot drops the service with it.

use super::context::Ctx;
use super::hooks::{current_scope, no_scope, next_slot, recall_value, remember_value};

/// Reads the channel for `T` from the nearest enclosing scope ([`scoped`](crate::dsl::component::scoped)
/// or [`in_scope`](crate::reactive::context_scope::in_scope)) and keeps the value for this
/// component's lifetime.
///
/// The value is read when the component first mounts and recalled from the hook slot afterwards, so
/// a rebuild sees the same service instead of re-resolving a scope that is no longer open. A value
/// that must *follow* a signal is a marker (`Ctx::new` bound into a prop), not a service: a service is an identity,
/// and an identity that changes under a running component is a bug rather than a feature.
///
/// # Panics
///
/// When nothing provides `T` where the component is built. See [`Ctx::get_now`].
pub fn use_service<T: Clone + 'static>() -> T {
    let scope = current_scope().unwrap_or_else(|| no_scope());
    let slot = next_slot(&scope);
    if let Some(filed) = recall_value::<T>(&scope, slot) {
        return filed;
    }
    let value = Ctx::<T>::new().get_now();
    remember_value(&scope, slot, &value);
    value
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
