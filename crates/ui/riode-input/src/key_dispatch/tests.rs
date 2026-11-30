// Responsibility: Tests for key dispatch — typing suppression, sequences, capture, repeat, and fallthrough.

use super::*;
use riode_core::input::keyboard::{KeyCode, Mods};
use std::cell::Cell;
use std::rc::Rc;

fn press(code: KeyCode) -> KeyEvent {
    let mut event = KeyEvent::new(code);
    event.ctrl = !Mods::PRIMARY_IS_META;
    event.meta = Mods::PRIMARY_IS_META;
    event
}

fn plain(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code)
}

fn counter() -> (Rc<Cell<u32>>, impl Fn() + 'static) {
    let hits = Rc::new(Cell::new(0));
    let bump = Rc::clone(&hits);
    (hits, move || bump.set(bump.get() + 1))
}

#[test]
fn a_matching_chord_runs_its_action() {
    let mut keymap = Keymap::new();
    let (hits, handler) = counter();
    keymap.bind("Primary+A", "select-all", handler);
    let dispatcher = KeyDispatcher::new();
    assert_eq!(
        dispatcher.dispatch(&keymap, &press(KeyCode::Char('a')), &[]),
        Outcome::Handled
    );
    assert_eq!(hits.get(), 1);
    // An unmodified letter is a different chord.
    assert_eq!(
        dispatcher.dispatch(&keymap, &plain(KeyCode::Char('a')), &[]),
        Outcome::Ignored
    );
    assert_eq!(hits.get(), 1);
}

#[test]
fn typing_suppression_blocks_bare_letters_but_not_commands() {
    let mut keymap = Keymap::new();
    let (hits, bare) = counter();
    let (open_hits, open) = counter();
    keymap.bind("J", "next-item", bare);
    let dispatcher = KeyDispatcher::new();
    dispatcher.set_suppress_printables(true);
    assert_eq!(
        dispatcher.dispatch(&keymap, &plain(KeyCode::Char('j')), &[]),
        Outcome::Ignored
    );
    assert_eq!(hits.get(), 0);
    // A shortcut is not typing, so it survives the suppression.
    keymap.bind("Primary+J", "open", open);
    assert_eq!(
        dispatcher.dispatch(&keymap, &press(KeyCode::Char('j')), &[]),
        Outcome::Handled
    );
    assert_eq!((hits.get(), open_hits.get()), (0, 1));
}

#[test]
fn an_inner_scope_wins_and_a_capture_binding_overrides_it() {
    let mut keymap = Keymap::new();
    let (root_hits, root) = counter();
    let (inner_hits, inner) = counter();
    let (capture_hits, capture) = counter();
    keymap.bind("Escape", "root-dismiss", root);
    keymap.bind("Escape", "inner-dismiss", inner).in_scope(1);
    let dispatcher = KeyDispatcher::new();
    assert_eq!(
        dispatcher.dispatch(&keymap, &plain(KeyCode::Escape), &[1]),
        Outcome::Handled
    );
    assert_eq!((root_hits.get(), inner_hits.get()), (0, 1));
    keymap
        .bind("Escape", "global-dismiss", capture)
        .capture()
        .in_scope(1);
    dispatcher.dispatch(&keymap, &plain(KeyCode::Escape), &[1]);
    assert_eq!((inner_hits.get(), capture_hits.get()), (1, 1));
}

#[test]
fn a_false_condition_falls_through_to_the_next_candidate() {
    let mut keymap = Keymap::new();
    let (disabled_hits, disabled) = counter();
    let (enabled_hits, enabled) = counter();
    keymap
        .bind("Primary+S", "save", disabled)
        .when(|| false)
        .in_scope(1);
    keymap.bind("Primary+S", "save-as", enabled);
    let dispatcher = KeyDispatcher::new();
    assert_eq!(
        dispatcher.dispatch(&keymap, &press(KeyCode::Char('s')), &[1]),
        Outcome::Handled
    );
    assert_eq!((disabled_hits.get(), enabled_hits.get()), (0, 1));
}

#[test]
fn a_repeat_consumes_the_press_without_running_the_action() {
    let mut keymap = Keymap::new();
    let (hits, quit) = counter();
    let (tab_hits, tab) = counter();
    keymap.bind("Primary+Q", "quit", quit);
    let dispatcher = KeyDispatcher::new();
    let mut repeating = press(KeyCode::Char('q'));
    repeating.repeat = true;
    assert_eq!(
        dispatcher.dispatch(&keymap, &repeating, &[]),
        Outcome::Handled
    );
    assert_eq!(hits.get(), 0);
    // A movement binding that opts in does run again.
    keymap.bind("Tab", "focus-next", tab).allow_repeat(true);
    let mut repeating_tab = plain(KeyCode::Tab);
    repeating_tab.repeat = true;
    dispatcher.dispatch(&keymap, &repeating_tab, &[]);
    assert_eq!((hits.get(), tab_hits.get()), (0, 1));
}

#[test]
fn a_two_chord_sequence_holds_its_prefix_and_then_fires() {
    let mut keymap = Keymap::new();
    let (hits, handler) = counter();
    keymap.bind("Primary+K Primary+C", "compile", handler);
    let dispatcher = KeyDispatcher::new();
    assert_eq!(
        dispatcher.dispatch(&keymap, &press(KeyCode::Char('k')), &[]),
        Outcome::Handled
    );
    assert_eq!(hits.get(), 0);
    assert_eq!(dispatcher.pending().len(), 1);
    assert_eq!(
        dispatcher.dispatch(&keymap, &press(KeyCode::Char('c')), &[]),
        Outcome::Handled
    );
    assert_eq!(hits.get(), 1);
    assert!(dispatcher.pending().is_empty());
}

#[test]
fn a_prefix_that_times_out_costs_one_press() {
    let mut keymap = Keymap::new();
    let (sequence_hits, sequence) = counter();
    let (plain_hits, plain_handler) = counter();
    keymap.bind("Primary+K Primary+C", "compile", sequence);
    keymap.bind("Primary+C", "copy", plain_handler);
    let dispatcher = KeyDispatcher::new();
    dispatcher.dispatch(&keymap, &press(KeyCode::Char('k')), &[]);
    dispatcher.tick(DEFAULT_SEQUENCE_TIMEOUT_MS + 1.0);
    assert!(dispatcher.pending().is_empty());
    // The press after the timeout resolves as if no prefix were pending.
    assert_eq!(
        dispatcher.dispatch(&keymap, &press(KeyCode::Char('c')), &[]),
        Outcome::Handled
    );
    assert_eq!((sequence_hits.get(), plain_hits.get()), (0, 1));
}

#[test]
fn a_chord_that_completes_nothing_dies_but_the_press_still_counts() {
    let mut keymap = Keymap::new();
    let (sequence_hits, sequence) = counter();
    let (plain_hits, plain_handler) = counter();
    keymap.bind("Primary+K Primary+C", "compile", sequence);
    keymap.bind("Primary+X", "cut", plain_handler);
    let dispatcher = KeyDispatcher::new();
    dispatcher.dispatch(&keymap, &press(KeyCode::Char('k')), &[]);
    // Not the second chord of the sequence, but a bound chord in its own right.
    assert_eq!(
        dispatcher.dispatch(&keymap, &press(KeyCode::Char('x')), &[]),
        Outcome::Handled
    );
    assert_eq!((sequence_hits.get(), plain_hits.get()), (0, 1));
    assert!(dispatcher.pending().is_empty());
}

#[test]
fn a_stale_prefix_is_abandoned_when_the_next_chord_is_unbound() {
    let mut keymap = Keymap::new();
    let (hits, handler) = counter();
    keymap.bind("Primary+K Primary+C", "compile", handler);
    let dispatcher = KeyDispatcher::new();
    dispatcher.dispatch(&keymap, &press(KeyCode::Char('k')), &[]);
    assert_eq!(
        dispatcher.dispatch(&keymap, &press(KeyCode::Char('z')), &[]),
        Outcome::Ignored
    );
    assert!(dispatcher.pending().is_empty());
    assert_eq!(hits.get(), 0);
}
