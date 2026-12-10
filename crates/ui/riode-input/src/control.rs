// Responsibility: The identity a focusable control carries, and the handle its owner holds.
//
// Identity used to be the `name` the call site wrote. That made two copies of the same reusable
// widget in one window one control: they shared a tab slot, focusing one ringed both, and
// activating either ran whichever registered last. The only escape was inventing a unique string per
// instance, which is exactly the global naming convention a reusable component must not need.
//
// So identity is *minted*: one `ControlKey` per mounted instance, recalled across rebuilds through
// hook memory (the same mechanism `use_ref` uses for its geometry handle). The declared `name` stays
// as a diagnostic label — it reads well in a panic, a log line or a test — and nothing compares it.

use crate::controller::InputController;
use riode_core::reactive::hooks::{current_scope, next_slot, no_scope, recall_value, remember_value};
use std::sync::atomic::{AtomicU64, Ordering};

/// The identity of one focusable control.
///
/// Opaque and minted rather than authored: two controls cannot share it, and no string in the app
/// can spell one, so there is no by-name door to accidentally focus "the" save button. A key is
/// never reused, so a recycled row cannot inherit the tab slot — or the focus — of the control that
/// used to live in its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ControlKey(u64);

/// Mints identities. Process-wide because a key is only ever compared for equality: uniqueness is
/// all it owes, and a counter that restarts per session would let two windows' keys collide in a
/// log line.
static NEXT_KEY: AtomicU64 = AtomicU64::new(1);

impl ControlKey {
    /// A key no other control holds.
    pub(crate) fn mint() -> Self {
        Self(NEXT_KEY.fetch_add(1, Ordering::Relaxed))
    }
}

impl std::fmt::Display for ControlKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// A handle on one control — what the caller that declared it holds.
///
/// The property that matters is that it is *the caller's*: a view that wants to focus its own field
/// keeps this beside its signals, and nothing else in the process can name that field. Two copies of
/// the same component each mint their own, which is the whole point.
#[derive(Clone, Copy, Debug)]
pub struct ControlRef {
    key: ControlKey,
    label: &'static str,
}

impl ControlRef {
    /// Mints a fresh identity with its diagnostic label.
    ///
    /// The door for tests and for code outside a component body. Inside one, [`use_control`] is the
    /// door: a plain mint on every build would hand the control a new identity each time it was
    /// rebuilt, losing its tab slot and its focus.
    pub fn mint(label: &'static str) -> Self {
        Self {
            key: ControlKey::mint(),
            label,
        }
    }

    /// The identity, for the controller's verbs.
    pub fn key(&self) -> ControlKey {
        self.key
    }

    /// The diagnostic label this control was minted with.
    pub fn label(&self) -> &'static str {
        self.label
    }

    /// Moves focus here, exactly as a press would. False when the control is not a live stop.
    pub fn focus(&self, input: &InputController) -> bool {
        input.focus(self.key)
    }

    /// Whether this control owns focus.
    pub fn is_focused(&self, input: &InputController) -> bool {
        input.is_focused(self.key)
    }
}

impl std::fmt::Display for ControlRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.label, self.key)
    }
}

/// Mints (or recalls) the identity of the control being built here.
///
/// Filed in hook memory, so a rebuild finds the key it minted last time and the control keeps its
/// place in the walk. Two calls in two component bodies mint two keys even under the same label:
/// identity is the instance, not the name. A row that unmounts and returns mounts a *fresh*
/// instance, as it should — its old key went with its old state.
pub fn use_control(label: &'static str) -> ControlRef {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);
    if scope.is_stable() {
        if let Some(existing) = recall_value::<ControlRef>(&scope, slot) {
            return existing;
        }
    }
    let fresh = ControlRef::mint(label);
    if scope.is_stable() {
        remember_value(&scope, slot, &fresh);
    }
    fresh
}

#[cfg(test)]
mod tests {
    use super::*;
    use riode_core::reactive::{Cx, ReactiveRuntime};
    use std::cell::RefCell;
    use std::rc::Rc;

    fn cx() -> Cx {
        Cx::new(Rc::new(RefCell::new(ReactiveRuntime::new())))
    }

    #[test]
    fn two_mints_are_two_identities() {
        let first = ControlRef::mint("save");
        let second = ControlRef::mint("save");
        assert_ne!(first.key(), second.key(), "the label is not the identity");
    }

    /// A rebuild re-runs the body, and the control must come back as itself: a fresh key would
    /// re-register at the end of the walk and silently drop whatever it owned.
    #[test]
    fn a_rebuild_recalls_the_key_it_minted() {
        let cx = cx();
        let first = cx.enter_keyed("field", || use_control("save").key());
        let second = cx.enter_keyed("field", || use_control("save").key());
        assert_eq!(first, second, "the instance kept its identity");
    }

    /// The defect this module exists for: the same label in two places is two controls.
    #[test]
    fn the_same_label_under_two_keys_is_two_controls() {
        let cx = cx();
        let first = cx.enter_keyed("field-a", || use_control("save").key());
        let second = cx.enter_keyed("field-b", || use_control("save").key());
        assert_ne!(first, second, "a reusable component needs no invented name");
    }
}
