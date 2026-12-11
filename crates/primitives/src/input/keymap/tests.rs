// Responsibility: Tests for the keymap table — binding, introspection, conflicts, and the order candidates resolve in.

use super::*;
use std::cell::Cell;

/// Binds a literal chord, failing the *test* on a typo rather than the process: the same door an app
/// uses, so the spelling under test is the spelling a caller writes.
fn bind_on<'a>(
    keymap: &'a mut Keymap,
    sequence: &str,
    action: &'static str,
    handler: impl Fn() + 'static,
) -> &'a mut Binding {
    keymap.bind(sequence, action, handler).expect("the test's own literal chord")
}

fn counter() -> (Rc<Cell<u32>>, impl Fn() + 'static) {
    let hits = Rc::new(Cell::new(0));
    let bump = Rc::clone(&hits);
    (hits, move || bump.set(bump.get() + 1))
}

/// The gate for D8: an unreadable spelling is the caller's error, and it installs nothing. The old
/// arm panicked in debug and installed an inert binding in release, so a typo in a remapping file
/// was a key that silently did nothing.
#[test]
fn an_unreadable_spelling_is_an_error_and_installs_nothing() {
    let mut keymap = Keymap::new();
    let (_hits, handler) = counter();
    let Err(error) = keymap.bind("Primary+", "save", handler) else {
        panic!("a trailing modifier is not a chord");
    };
    assert!(error.0.contains("Primary+"), "the error names the spelling: {error}");
    assert!(keymap.is_empty(), "a refused spelling leaves the table untouched");
}

#[test]
fn a_bound_action_answers_to_its_chord_and_label() {
    let mut keymap = Keymap::new();
    let (_hits, handler) = counter();
    bind_on(&mut keymap, "Primary+A", "select-all", handler);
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
    bind_on(&mut keymap, "Primary+Q", "quit", handler)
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
    bind_on(&mut keymap, "Escape", "dismiss", first);
    bind_on(&mut keymap, "Escape", "cancel", second);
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
    bind_on(&mut keymap, "Escape", "dismiss", first);
    bind_on(&mut keymap, "Escape", "cancel-dialog", second).in_scope(1);
    bind_on(&mut keymap, "Escape", "capture-all", third).capture();
    assert!(keymap.conflicts().is_empty());
}

#[test]
fn a_conditional_pair_is_not_reported_as_a_conflict() {
    let mut keymap = Keymap::new();
    let (_a, first) = counter();
    let (_b, second) = counter();
    bind_on(&mut keymap, "Escape", "dismiss", first).when(|| true);
    bind_on(&mut keymap, "Escape", "cancel", second);
    assert!(keymap.conflicts().is_empty());
}

#[test]
fn capture_outranks_scopes_and_the_stack_is_walked_both_ways() {
    let mut keymap = Keymap::new();
    let (_a, root) = counter();
    let (_b, inner) = counter();
    let (_c, outer) = counter();
    let (_d, captured) = counter();
    bind_on(&mut keymap, "Tab", "root", root);
    bind_on(&mut keymap, "Tab", "inner", inner).in_scope(2);
    bind_on(&mut keymap, "Tab", "outer-scope", outer).in_scope(1);
    bind_on(&mut keymap, "Tab", "captured", captured).capture().in_scope(1);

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
    bind_on(&mut keymap, "Tab", "popped", handler).in_scope(9);
    assert!(keymap.candidates(&[]).is_empty());
}
