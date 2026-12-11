// Responsibility: Tests for the scope stack — push/pop identity, the trap and opaque queries, and focus restoration.

use super::*;

/// A minted control identity — a name is no longer one.
fn control() -> ControlKey {
    ControlKey::mint()
}

#[test]
fn pushing_twice_is_a_no_op_so_a_rebuild_does_not_double_a_scope() {
    let mut stack = ScopeStack::new();
    let a = control();
    assert!(stack.push(1, ScopePolicy::modal(), Some(a)));
    assert!(!stack.push(1, ScopePolicy::modal(), Some(a)));
    assert_eq!(stack.len(), 1);
    assert_eq!(stack.ids(), [1]);
}

#[test]
fn the_innermost_trapping_scope_owns_tab() {
    let mut stack = ScopeStack::new();
    assert_eq!(stack.trap_scope(), None);
    stack.push(1, ScopePolicy::passive(), None);
    assert_eq!(stack.trap_scope(), None, "a passive scope does not trap");
    stack.push(2, ScopePolicy::modal(), None);
    assert_eq!(stack.trap_scope(), Some(2), "the dialog over the page owns Tab");
    stack.push(3, ScopePolicy::modal(), None);
    assert_eq!(stack.trap_scope(), Some(3), "innermost wins");
    stack.pop(3);
    assert_eq!(stack.trap_scope(), Some(2));
}

#[test]
fn an_opaque_scope_above_blocks_a_press_below_it() {
    let mut stack = ScopeStack::new();
    stack.push(1, ScopePolicy::passive(), None);
    stack.push(2, ScopePolicy::passive(), None);
    assert!(!stack.blocks_press_from(Some(1)), "nothing opaque above yet");
    stack.push(3, ScopePolicy::modal(), None);
    assert!(stack.blocks_press_from(Some(1)), "the dialog claims the press");
    assert!(stack.blocks_press_from(None), "and it claims a press on the page");
    assert!(
        !stack.blocks_press_from(Some(3)),
        "a press inside the dialog is the dialog's"
    );
}

#[test]
fn a_restoring_scope_remembers_who_had_focus() {
    let mut stack = ScopeStack::new();
    let save = control();
    stack.push(1, ScopePolicy::modal(), Some(save));
    let popped = stack.pop(1).expect("the scope was on the stack");
    assert_eq!(popped.restore_to, Some(save));
    assert!(!stack.contains(1));
    // Popping what is not there is not an error, it is "nothing to restore".
    assert!(stack.pop(1).is_none());
}

#[test]
fn a_passive_scope_records_no_restore_target() {
    let mut stack = ScopeStack::new();
    stack.push(1, ScopePolicy::passive(), Some(control()));
    assert_eq!(
        stack.pop(1).expect("pushed").restore_to,
        None,
        "only a restoring scope keeps the old owner"
    );
}

#[test]
fn entries_are_ordered_outermost_first_and_pop_keeps_the_rest() {
    let mut stack = ScopeStack::new();
    stack.push(1, ScopePolicy::passive(), None);
    stack.push(2, ScopePolicy::passive(), None);
    stack.push(3, ScopePolicy::passive(), None);
    stack.pop(2);
    assert_eq!(stack.ids(), [1, 3]);
    assert_eq!(stack.entries().len(), 2);
    assert!(!stack.is_empty());
}
