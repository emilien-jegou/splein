// Responsibility: Probes for hook diagnostics — a slot that changed kind, a hook that moved, and a
// duplicate keyed claim.

use std::cell::RefCell;
use std::rc::Rc;

use super::hooks::{use_signal, Cx};
use super::signal::Signal;
use super::use_hook::use_hook;
use super::{ambient_guard, ReactiveRuntime};

fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

#[test]
fn a_changed_hook_kind_is_a_located_error() {
    // Ordinal recall used to treat this as a miss: the component silently started over. The
    // diagnostic now names the instance, the slot, both types and both sites.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    cx.enter_named("Panel", || use_signal(0_i32));

    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        cx.enter_named("Panel", || use_hook(|| String::from("not a signal")));
    }));

    let payload = outcome.err().expect("a changed hook kind must stop the build");
    let message = payload
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_else(|| String::from("<not a string>"));
    assert!(message.contains("changed kind"), "got: {message}");
    assert!(message.contains("Panel"), "the message must name the owner");
    assert!(message.contains("Signal"), "the message must name the old type");
    assert!(message.contains("String"), "the message must name the new type");
    assert!(message.contains("hook #0"), "the message must name the slot");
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
fn one_key_claimed_twice_names_the_key_and_the_site() {
    // The copy-paste collision, or a hook in a loop: the second claim is refused by name rather
    // than aliasing the first hook's slot.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        cx.enter_named("Panel", || {
            let _first = super::hooks::use_signal_keyed("same", 1_i32);
            let _second = super::hooks::use_signal_keyed("same", 2_i32);
        });
    }));

    let payload = outcome.err().expect("a duplicate key must stop the build");
    let message = payload
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_else(|| String::from("<not a string>"));
    assert!(message.contains("`same`"), "got: {message}");
    assert!(message.contains("Panel"), "the message must name the owner");
    assert!(
        message.contains("hook_diagnostic_tests.rs"),
        "the message must name the claim site: {message}"
    );
    assert!(
        message.contains("keyed list"),
        "the message must offer the remedy: {message}"
    );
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
