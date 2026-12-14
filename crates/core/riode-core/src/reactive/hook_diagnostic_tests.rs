// Responsibility: Probes for hook diagnostics — a slot that changed kind, a hook that moved, and a
// duplicate keyed claim.
//
// The three are the paths where a hook's identity does not hold. None of them may stop the build:
// each reports once and degrades (that slot starts over, or stops being recalled), because the
// component is otherwise healthy and the engine's catch would replace the whole subtree with a
// blank node to say the same thing.

use std::cell::RefCell;
use std::rc::Rc;

use super::hooks::{use_signal, Cx};
use super::signal::Signal;
use super::use_hook::use_hook;
use super::{ambient_guard, ReactiveRuntime};

fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

/// The hook incidents filed so far: one per distinct misuse, not one per frame.
fn hook_incidents() -> Vec<String> {
    crate::runtime::incident::incidents()
        .into_iter()
        .filter(|incident| incident.kind == crate::runtime::incident::IncidentKind::Hook)
        .map(|incident| incident.message)
        .collect()
}

#[test]
fn a_changed_hook_kind_starts_that_slot_over_instead_of_stopping_the_build() {
    // Ordinal recall used to treat this as a miss and reset in silence; it then became a panic,
    // which cost the component its place in the window. It is neither: the slot is named, the hook
    // gets a fresh initial value, and the rest of the component keeps rendering.
    let _serial = crate::runtime::incident::serial();
    crate::runtime::incident::default_registry().clear();
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let first = cx.enter_named("Panel", || use_signal(0_i32));
    first.set(7);

    let text = cx.enter_named("Panel", || use_hook(|| String::from("not a signal")));

    assert_eq!(text, "not a signal", "the slot starts over at this build");
    let reported = hook_incidents();
    assert_eq!(reported.len(), 1, "one changed kind, one report: {reported:?}");
    let message = &reported[0];
    for expected in ["changed kind", "Panel", "Signal", "String", "hook #0"] {
        assert!(message.contains(expected), "the report must name {expected}: {message}");
    }
}

#[test]
fn a_reset_slot_is_recalled_by_the_kind_that_replaced_it() {
    // Self-healing matters more than the report: `remember_value` overwrites the slot as the build
    // leaves, so the build after the change recalls the new kind and the report is written once
    // rather than every frame.
    let _serial = crate::runtime::incident::serial();
    crate::runtime::incident::default_registry().clear();
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    cx.enter_named("Panel", || use_signal(0_i32));
    let first = cx.enter_named("Panel", || use_hook(|| String::from("a")));
    let second = cx.enter_named("Panel", || use_hook(|| String::from("b")));

    assert_eq!(first, "a");
    assert_eq!(second, "a", "the new kind owns the slot from the next build on");
    let changes = hook_incidents()
        .iter()
        .filter(|message| message.contains("changed kind"))
        .count();
    assert_eq!(changes, 1, "the change is reported once, not per frame");
}

#[test]
fn a_moved_hook_is_reported_without_stopping_the_app() {
    // Same type, different call site: the value is the right shape, so this is filed rather than
    // raised. Two functions, so the two builds genuinely allocate from different places.
    fn at_first_site() -> Signal<i32> {
        use_signal(0)
    }
    fn at_second_site() -> Signal<i32> {
        use_signal(0)
    }

    let _serial = crate::runtime::incident::serial();
    crate::runtime::incident::default_registry().clear();
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let first = cx.enter_named("Panel", at_first_site);
    first.set(7);
    let moved = cx.enter_named("Panel", at_second_site);

    let hooks: Vec<_> = crate::runtime::incident::incidents()
        .into_iter()
        .filter(|incident| incident.kind == crate::runtime::incident::IncidentKind::Hook)
        .collect();
    assert_eq!(hooks.len(), 1, "one shift, one report");
    assert!(
        hooks[0].message.contains("hook #0"),
        "the report must name the slot: {}",
        hooks[0].message
    );
    // Still the same state, and still usable: a report is not a stop.
    assert_eq!(moved.get(), 7);
}

#[test]
fn an_unchanged_hook_is_never_reported() {
    let _serial = crate::runtime::incident::serial();
    crate::runtime::incident::default_registry().clear();
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    for _ in 0..4 {
        cx.enter_named("Panel", || use_signal(1_i32));
    }

    let hooks = crate::runtime::incident::incidents()
        .into_iter()
        .filter(|incident| incident.kind == crate::runtime::incident::IncidentKind::Hook)
        .count();
    assert_eq!(hooks, 0, "a rebuild from the same code must stay quiet");
}

#[test]
fn one_key_claimed_twice_reports_and_refuses_to_alias() {
    // The copy-paste collision, or a hook in a loop: the second claim is reported by name, and it
    // does not recall or file under the first claim's key. Losing state every build is the honest
    // outcome — one slot, two callers — and it is what the report is asking the author to fix.
    let _serial = crate::runtime::incident::serial();
    crate::runtime::incident::default_registry().clear();
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    // One call site, built twice: the collision is the same collision, so it is reported once.
    fn twice() -> (Signal<i32>, Signal<i32>) {
        (
            super::hooks::use_signal_keyed("same", 1_i32),
            super::hooks::use_signal_keyed("same", 2_i32),
        )
    }

    let (first, second) = cx.enter_named("Panel", twice);
    first.set(10);
    assert_eq!(second.get(), 2, "the second claim does not adopt the first one's state");

    let (recalled, again) = cx.enter_named("Panel", twice);
    assert_eq!(recalled.get(), 10, "the first claim keeps the key's state");
    assert_eq!(again.get(), 2, "the refused claim allocates fresh, every build");

    let reported = hook_incidents();
    assert_eq!(reported.len(), 1, "one collision, one report: {reported:?}");
    let message = &reported[0];
    for expected in ["`same`", "Panel", "hook_diagnostic_tests.rs", "keyed list"] {
        assert!(message.contains(expected), "the report must name {expected}: {message}");
    }
}

#[test]
fn one_key_in_two_instances_is_two_hooks() {
    // The same key is not a collision across instances: a helper used by two rows is two hooks,
    // which is what makes a keyed list the remedy for repeatable behaviour.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let first = cx.enter_keyed("a", || super::hooks::use_signal_keyed("same", 1_i32));
    let second = cx.enter_keyed("b", || super::hooks::use_signal_keyed("same", 2_i32));

    first.set(10);
    assert_eq!(first.get(), 10);
    assert_eq!(second.get(), 2, "each instance owns its own slot");
}

#[test]
fn a_keyed_hook_survives_a_conditional_above_it() {
    // The reason keyed identity exists: an earlier hook that is absent on one build must not shift
    // the later one, and must not be reported as a move either.
    let _serial = crate::runtime::incident::serial();
    crate::runtime::incident::default_registry().clear();
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    for build in 0..3 {
        let with_extra = build == 1;
        cx.enter_named("Panel", move || {
            let _extra = with_extra.then(|| super::hooks::use_signal_keyed("extra", 0_i64));
            super::hooks::use_signal_keyed("stable", 5_i32)
        });
    }

    let hooks = crate::runtime::incident::incidents()
        .into_iter()
        .filter(|incident| incident.kind == crate::runtime::incident::IncidentKind::Hook)
        .count();
    assert_eq!(hooks, 0, "a keyed hook does not move when a neighbour is skipped");
}
