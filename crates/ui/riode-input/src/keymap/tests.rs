// Responsibility: Tests for the keymap table — binding, introspection, conflicts, and the order candidates resolve in.

use super::*;
use std::cell::Cell;

fn counter() -> (Rc<Cell<u32>>, impl Fn() + 'static) {
    let hits = Rc::new(Cell::new(0));
    let bump = Rc::clone(&hits);
    (hits, move || bump.set(bump.get() + 1))
}

#[test]
fn a_bound_action_answers_to_its_chord_and_label() {
    let mut keymap = Keymap::new();
    let (_hits, handler) = counter();
    keymap.bind("Primary+A", "select-all", handler);
    assert_eq!(keymap.chord_for("select-all").as_deref(), Some("Primary+A"));
    assert_eq!(
        keymap.label_for(&parse_sequence("Primary+A").unwrap()),
        Some("select-all")
    );
    assert_eq!(keymap.chord_for("missing"), None);
    assert!(keymap.unbind("select-all"));
    assert!(keymap.chord_for("select-all").is_none());
}

#[test]
fn rebinding_keeps_the_policy_and_replaces_the_chord() {
    let mut keymap = Keymap::new();
    let (_hits, handler) = counter();
    keymap
        .bind("Primary+Q", "quit", handler)
        .in_scope(7)
        .allow_repeat(false);
    // Shift on a letter folds away, so the stored chord is the plain one.
    keymap.rebind("quit", "Primary+Shift+W").unwrap();
    assert_eq!(keymap.chord_for("quit").as_deref(), Some("Primary+W"));
    assert_eq!(keymap.bindings()[0].scope_id(), Some(7));
    assert!(keymap.rebind("missing", "A").is_err());
    assert!(keymap.rebind("quit", "NotAKey").is_err());
}

#[test]
fn two_unconditional_bindings_on_one_chord_conflict() {
    let mut keymap = Keymap::new();
    let (_a, first) = counter();
    let (_b, second) = counter();
    keymap.bind("Escape", "dismiss", first);
    keymap.bind("Escape", "cancel", second);
    let conflicts = keymap.conflicts();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].first, "dismiss");
    assert_eq!(conflicts[0].second, "cancel");
    assert!(conflicts[0].to_string().contains("can never win"));
}

#[test]
fn a_different_scope_or_tier_is_not_a_conflict() {
    let mut keymap = Keymap::new();
    let (_a, first) = counter();
    let (_b, second) = counter();
    let (_c, third) = counter();
    keymap.bind("Escape", "dismiss", first);
    keymap.bind("Escape", "cancel-dialog", second).in_scope(1);
    keymap.bind("Escape", "capture-all", third).capture();
    assert!(keymap.conflicts().is_empty());
}

#[test]
fn a_conditional_pair_is_not_reported_as_a_conflict() {
    let mut keymap = Keymap::new();
    let (_a, first) = counter();
    let (_b, second) = counter();
    keymap.bind("Escape", "dismiss", first).when(|| true);
    keymap.bind("Escape", "cancel", second);
    assert!(keymap.conflicts().is_empty());
}

#[test]
fn capture_outranks_scopes_and_the_stack_is_walked_both_ways() {
    let mut keymap = Keymap::new();
    let (_a, root) = counter();
    let (_b, inner) = counter();
    let (_c, outer) = counter();
    let (_d, captured) = counter();
    keymap.bind("Tab", "root", root);
    keymap.bind("Tab", "inner", inner).in_scope(2);
    keymap.bind("Tab", "outer-scope", outer).in_scope(1);
    keymap.bind("Tab", "captured", captured).capture().in_scope(1);

    let order: Vec<&str> = keymap
        .candidates(&[1, 2])
        .into_iter()
        .map(Binding::action)
        .collect();
    // Capture first (outermost scope first), then ordinary innermost-first, root last.
    assert_eq!(order, ["captured", "inner", "outer-scope", "root"]);
}

#[test]
fn a_scope_that_is_not_on_the_stack_answers_nothing() {
    let mut keymap = Keymap::new();
    let (_a, handler) = counter();
    keymap.bind("Tab", "popped", handler).in_scope(9);
    assert!(keymap.candidates(&[]).is_empty());
}
