// Responsibility: The default key table — the bindings a fresh controller answers to before an app adds any.

use super::controller::InputController;
use std::rc::Rc;

/// Installs the table every controller starts with.
///
/// These are bindings rather than hardcoded branches so that the same code path resolves them as
/// resolves an app's bindings: an app can rebind `focus-next` to `Ctrl+N`, add a condition, or
/// shadow `Enter` in a scope, and nothing about focus handling has to change.
///
/// Handlers hold a `Weak`, not an `Rc`. A binding that captured the controller would close a
/// reference cycle — controller → keymap → binding → handler → controller — and a hot reload would
/// leak the whole previous runtime. Upgrading at call time costs nothing and keeps teardown honest.
pub(crate) fn install(input: &Rc<InputController>) {
    let weak = Rc::downgrade(input);
    let tab = weak.clone();
    input
        .bind("Tab", "focus-next", move || {
            if let Some(input) = tab.upgrade() {
                input.focus_next();
            }
        })
        .expect("the built-in Tab spelling")
        // A held Tab is how a keyboard user crosses a long form: the repeat is the feature.
        .allow_repeat(true);
    let back_tab = weak.clone();
    input
        .bind("Shift+Tab", "focus-prev", move || {
            if let Some(input) = back_tab.upgrade() {
                input.focus_prev();
            }
        })
        .expect("the built-in Shift+Tab spelling")
        .allow_repeat(true);
    let enter = weak.clone();
    input
        .bind("Enter", "activate", move || {
            if let Some(input) = enter.upgrade() {
                input.activate();
            }
        })
        .expect("the built-in Enter spelling");
    input
        .bind("Space", "activate", move || {
            if let Some(input) = weak.upgrade() {
                input.activate();
            }
        })
        .expect("the built-in Space spelling");
}
