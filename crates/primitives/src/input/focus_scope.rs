// Responsibility: The `FocusScope` component — a subtree that owns a scope id and installs its modality policy while mounted.

use super::controller::InputController;
use super::keymap::ScopeId;
use super::scope::ScopePolicy;
use riode_primitives_macros::view;
use riode_core::dsl::{Element, IntoElement};
use riode_core::reactive::hooks::use_effect;
use riode_macros::component;
use std::rc::Rc;

/// Marks a subtree as a focus scope.
///
/// The component is a *marker*, not a container: it pushes the policy on mount, pops it on unmount,
/// and wraps its children in a plain group so it imposes no layout of its own. Which stops belong to
/// the scope is declared on them ([`Focusable`](super::Focusable)'s `scope` prop), because a riode
/// component body builds before its parent and therefore has no ambient scope to inherit.
///
/// ```ignore
/// <FocusScope scope=DIALOG trap restore autofocus on_dismiss=close>
///     <Focusable input=input name="ok" scope={Some(DIALOG)}>…</Focusable>
/// </FocusScope>
/// ```
#[component]
#[allow(clippy::too_many_arguments)] // Generated prop constructor: one parameter per attribute, named by the DSL.
pub fn FocusScope(
    input: Rc<InputController>,
    // Stable identity for this scope. Two scopes sharing an id are one scope.
    scope: ScopeId,
    // Tab wraps inside the scope; stops outside it are not visited.
    #[prop(default = false)]
    trap: bool,
    // Focus returns to whoever owned it when the scope closes.
    #[prop(default = false)]
    restore: bool,
    // Focus moves to the scope's first stop when it opens and focus is elsewhere.
    #[prop(default = false)]
    autofocus: bool,
    // The scope models an opaque overlay: presses behind it are not the page's.
    #[prop(default = false)]
    opaque: bool,
    // What Escape does while this scope is open. Bound as a capture binding, so it wins over
    // anything the page bound.
    on_dismiss: Option<Rc<dyn Fn()>>,
    children: Vec<Element>,
) -> impl IntoElement {
    let policy = ScopePolicy {
        trap,
        restore,
        autofocus,
        opaque,
    };
    {
        let input = Rc::clone(&input);
        let dismiss = on_dismiss.clone();
        use_effect(move || {
            input.push_scope(scope, policy);
            if let Some(dismiss) = dismiss.as_ref() {
                let dismiss = Rc::clone(dismiss);
                input
                    .bind("Escape", DISMISS_ACTION, move || dismiss())
                    .expect("the literal Escape spelling")
                    .capture()
                    .in_scope(scope);
            }
            let input = Rc::clone(&input);
            let had_dismiss = dismiss.is_some();
            move || {
                input.pop_scope(scope);
                if had_dismiss {
                    input.unbind_in(DISMISS_ACTION, scope);
                }
            }
        });
    }
    view! { <g>{children}</g> }
}

/// Action label for a scope's Escape binding. One label for every scope, disambiguated by scope.
const DISMISS_ACTION: &str = "scope-dismiss";