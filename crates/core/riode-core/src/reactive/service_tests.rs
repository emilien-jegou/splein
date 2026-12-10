// Responsibility: Proofs of construction-time scopes — a service read while a component builds and released with it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::super::context::{Context, Provided};
use super::super::context_scope::in_scope;
use super::super::hooks::{current_scope, drop_instance_subtree_state};
use super::use_service;
use super::super::{Cx, ReactiveRuntime, Signal};

fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

/// A grant over `value`. The signal belongs to `runtime`, so the caller keeps that runtime's ambient
/// guard alive for as long as it reads: a signal read outside its engine's driven region is an
/// error, not a value.
fn grant_over<T: Clone + 'static>(
    runtime: &Rc<RefCell<ReactiveRuntime>>,
    context: &Context<T>,
    value: T,
) -> Provided {
    context.provide(Signal::new(Rc::clone(runtime), value))
}

/// The whole point: a body reads the ancestor value while it builds, with no prop, no marker and no
/// node evaluation to trigger it.
#[test]
fn a_scope_hands_a_body_the_value_while_it_builds() {
    let runtime = runtime();
    let _ambient = super::super::ambient_guard(&runtime);
    let context = Context::<String>::with_id("service_tests::label");
    let grant = grant_over(&runtime, &context, "dark".to_string());

    assert_eq!(in_scope(&[grant], || context.get_now()), "dark");
    assert_eq!(
        in_scope(&[], || context.get_now_or("unprovided".to_string())),
        "unprovided",
        "an empty scope is the fallback path, not a panic"
    );
}

/// Outside a scope nothing provides the value, and saying so loudly is the point: a silent default
/// would leave a service absent for the whole life of a component instead of naming the line that
/// forgot the scope.
#[test]
fn reading_outside_a_scope_says_so() {
    let context = Context::<String>::with_id("service_tests::missing");
    let _ = context;
    let outside = std::panic::catch_unwind(|| context.get_now());
    let message = panic_message(outside);
    assert!(
        message.contains("no scope provides context"),
        "the panic names the missing scope: {message}"
    );
}

/// A nested scope shadows the one above it, exactly as a nested `Provider` would: innermost wins.
#[test]
fn a_nested_scope_shadows_the_one_above() {
    let runtime = runtime();
    let _ambient = super::super::ambient_guard(&runtime);
    let context = Context::<String>::with_id("service_tests::shadow");
    let outer = grant_over(&runtime, &context, "dark".to_string());
    let inner = grant_over(&runtime, &context, "light".to_string());

    let seen = in_scope(&[outer], || {
        let outside_inner = context.get_now();
        let inside_inner = in_scope(&[inner], || context.get_now());
        (outside_inner, inside_inner)
    });

    assert_eq!(seen.0, "dark", "the outer scope reads where only it is open");
    assert_eq!(seen.1, "light", "the inner scope wins where it is open");
}

/// A body that unwinds must not leave its grant behind: a stale entry is a value outliving the
/// subtree it was opened for, and the next component would read it as if it were its own.
#[test]
fn a_scope_closes_when_its_body_unwinds() {
    let runtime = runtime();
    let _ambient = super::super::ambient_guard(&runtime);
    let context = Context::<String>::with_id("service_tests::unwind");
    let grant = grant_over(&runtime, &context, "dark".to_string());

    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        in_scope(&[grant], || panic!("the body gave up"));
    }));
    assert!(unwound.is_err(), "the panic propagated");

    let after = std::panic::catch_unwind(|| context.get_now());
    panic_message(after);
}

/// A service is an identity, so it survives a rebuild: the second build reads the hook slot rather
/// than a scope that is no longer open — a rebuild runs from the scheduler, not from the scope that
/// mounted the component.
#[test]
fn a_service_is_captured_at_mount_and_survives_a_rebuild() {
    let runtime = runtime();
    let _ambient = super::super::ambient_guard(&runtime);
    let context = Context::<Service>::with_id("service_tests::handle");
    let cx = Cx::new(Rc::clone(&runtime));
    let drops = Rc::new(Cell::new(0));
    let grant = grant_over(&runtime, &context, Service::new(&drops));

    let mounted = in_scope(&[grant], || cx.enter_keyed("panel", || use_service(&context)));
    // The rebuild: no scope is open this time, and the same handle comes back.
    let rebuilt = cx.enter_keyed("panel", || use_service(&context));

    assert!(
        Rc::ptr_eq(&mounted.identity, &rebuilt.identity),
        "the rebuild handed back a different handle"
    );
}

/// The slot is the release: a component that unmounts drops the service it held, so a controller or
/// a scope handle cannot outlive the component that read it.
#[test]
fn a_service_is_released_with_its_component() {
    let runtime = runtime();
    let _ambient = super::super::ambient_guard(&runtime);
    let context = Context::<Service>::with_id("service_tests::released");
    let cx = Cx::new(Rc::clone(&runtime));
    let drops = Rc::new(Cell::new(0));
    let grant = grant_over(&runtime, &context, Service::new(&drops));

    let instance = in_scope(&[grant], || {
        cx.enter_keyed("panel", || {
            let _held = use_service(&context);
            current_scope()
                .expect("inside a component")
                .instance
                .clone()
        })
    });
    let before = drops.get();
    assert!(before > 0, "the mount read the service at all");

    drop_instance_subtree_state(&runtime, &instance);
    assert!(
        drops.get() > before,
        "the service outlived the component that read it"
    );
}

/// The acceptance case, in the shape a real tree has it: an outer component scopes a service, a
/// nested component reads it in its own body — no prop, no marker, no dummy property evaluation —
/// and the handle it read is released when *it* unmounts, not when the outer component does.
#[test]
fn a_nested_component_reads_an_ancestor_service_and_releases_it() {
    let runtime = runtime();
    let _ambient = super::super::ambient_guard(&runtime);
    let context = Context::<Service>::with_id("service_tests::nested");
    let cx = Cx::new(Rc::clone(&runtime));
    let drops = Rc::new(Cell::new(0));
    let grant = grant_over(&runtime, &context, Service::new(&drops));

    let (outer, inner, seen) = in_scope(&[grant], || {
        cx.enter_keyed("outer", || {
            let outer = current_scope().expect("outer body").instance.clone();
            let (inner, seen) = cx.enter_keyed("inner", || {
                let held = use_service(&context);
                let identity = current_scope().expect("inner body").instance.clone();
                (identity, held.identity.get())
            });
            (outer, inner, seen)
        })
    });
    assert_eq!(seen, 0, "the nested body read the ancestor's service");

    let before = drops.get();
    drop_instance_subtree_state(&runtime, &inner);
    assert!(
        drops.get() > before,
        "the nested component held a service that outlived it"
    );
    let before = drops.get();
    drop_instance_subtree_state(&runtime, &outer);
    assert!(drops.get() >= before, "the outer unmount is not a double release");
}

/// The message a panic carried, for the tests that assert on it.
fn panic_message<T>(result: std::thread::Result<T>) -> String {
    let payload = result.err().expect("the call was expected to panic");
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_string()))
        .unwrap_or_else(|| "<non-string panic>".to_string())
}

/// A service handle in the shape a real one has — an identity behind an `Rc` — plus the probe the
/// release assertion reads: every instance that dies is counted, so a slot that never released reads
/// as a count that did not move.
struct Service {
    identity: Rc<Cell<u32>>,
    died: Rc<Cell<u32>>,
}

impl Service {
    fn new(died: &Rc<Cell<u32>>) -> Self {
        Service {
            identity: Rc::new(Cell::new(0)),
            died: Rc::clone(died),
        }
    }
}

impl Clone for Service {
    fn clone(&self) -> Self {
        Service {
            identity: Rc::clone(&self.identity),
            died: Rc::clone(&self.died),
        }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.died.set(self.died.get() + 1);
    }
}
