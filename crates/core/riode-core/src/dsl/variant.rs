// Single responsibility: the `use_variants` hook — a named-state machine
// recalled across rebuilds, bound to a state signal.
//
// A variant set maps names to timeline factories; the state signal picks the
// active name. See `anim::variant::VariantMachine` for the semantics: the
// same name re-activates as a no-op, switching pauses and rewinds the
// outgoing timeline, an unknown name deactivates.
//
// Inside a hook scope the machine recalls its slot across rebuilds, so a
// component whose body re-runs keeps the same factories and the active
// timeline survives. The binding effect is re-created per build, but
// activating the current name is a no-op, so a re-bind cannot restart a
// variant; the stale build's effect dies with its scope.

use std::rc::Rc;

use super::imports::*;

/// Builds a variant machine bound to `state`, recalled across rebuilds.
///
/// `entries` are `(name, factory)` pairs; a factory builds the timeline one
/// activation plays. Returns the machine for imperative control
/// (`activate`); the signal binding is owned by this build.
pub(crate) fn use_variants<K>(
    state: impl Readable<K> + Clone + 'static,
    entries: impl IntoIterator<Item = (K, impl Fn() -> TimelineBuilder + 'static)>,
) -> Rc<VariantMachine<K>>
where
    K: Eq + Clone + 'static,
{
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);
    let machine = match scope
        .is_stable()
        .then(|| recall_value::<Rc<VariantMachine<K>>>(&scope, slot))
        .flatten()
    {
        Some(existing) => existing,
        None => {
            let entries: Vec<(K, VariantFactory)> = entries
                .into_iter()
                .map(|(name, make)| (name, Box::new(make) as VariantFactory))
                .collect();
            let fresh = Rc::new(VariantMachine::new(entries));
            if scope.is_stable() {
                remember_value(&scope, slot, &fresh);
            }
            fresh
        }
    };
    {
        let runtime = state.owner();
        bind_variants(runtime, &machine, state);
    }
    machine
}

/// `.variants(entries)` on a readable state — [`use_variants`] with the state as the receiver.
///
/// The state signal is the subject of the sentence ("this machine follows that state"), so it is
/// the receiver: `mode.variants([("open", || timeline().to(…))])`.
pub trait VariantsExt<K: Eq + Clone + 'static> {
    /// Builds the variant machine bound to this state.
    fn variants(
        self,
        entries: impl IntoIterator<Item = (K, impl Fn() -> TimelineBuilder + 'static)>,
    ) -> Rc<VariantMachine<K>>;
}

impl<K, S> VariantsExt<K> for S
where
    K: Eq + Clone + 'static,
    S: Readable<K> + Clone + 'static,
{
    fn variants(
        self,
        entries: impl IntoIterator<Item = (K, impl Fn() -> TimelineBuilder + 'static)>,
    ) -> Rc<VariantMachine<K>> {
        use_variants(self, entries)
    }
}
