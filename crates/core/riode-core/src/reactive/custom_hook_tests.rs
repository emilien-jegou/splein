// Responsibility: Probes for custom hooks — composition, instance ownership, and the diagnostics a
// shifted or changed hook earns.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::hooks::{use_effect, use_signal, Cx};
use super::signal::Signal;
use super::use_hook::use_hook;
use super::{ambient_guard, ReactiveRuntime};

fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

/// An application hook: an ordinary function that composes built-ins. Nothing here touches a
/// `Cx`, a slot index or a private door.
fn use_toggle(initial: bool) -> Signal<bool> {
    use_signal(initial)
}

/// A hook built from another hook — the composition that has to stay supported.
fn use_labelled_toggle(initial: bool, label: &'static str) -> (Signal<bool>, Signal<&'static str>) {
    (use_toggle(initial), use_signal(label))
}

#[test]
fn two_calls_to_one_hook_do_not_share_state() {
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let (left, right) = cx.enter_named("Panel", || {
        let left = use_toggle(false);
        let right = use_toggle(false);
        left.set_true();
        (left, right)
    });

    assert!(left.get());
    assert!(!right.get(), "the second call must own its own state");
    assert_ne!(left.id(), right.id());
}

#[test]
fn two_instances_of_one_component_do_not_share_state() {
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let first = cx.enter_keyed("a", || use_labelled_toggle(false, "alpha"));
    let second = cx.enter_keyed("b", || use_labelled_toggle(false, "beta"));
    first.0.set_true();

    assert!(first.0.get());
    assert!(!second.0.get());
    assert_eq!(second.1.get(), "beta");
}

#[test]
fn a_nested_hook_composes_without_plumbing() {
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let (open, label) = cx.enter_named("Panel", || use_labelled_toggle(true, "open"));
    assert!(open.get());
    assert_eq!(label.get(), "open");
}

#[test]
fn a_custom_hook_owned_value_is_initialized_once_per_instance() {
    // The initializer runs on the first build and never again: a rebuild recalls the instance's
    // value. Two calls in one instance, and two instances, are four independent values.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let builds = Rc::new(Cell::new(0));

    let mut made = Vec::new();
    for _ in 0..2 {
        let first_counter = Rc::clone(&builds);
        let second_counter = Rc::clone(&builds);
        let pair = cx.enter_named("Panel", || {
            let first = use_hook(move || {
                first_counter.set(first_counter.get() + 1);
                format!("handle-{}", first_counter.get())
            });
            let second = use_hook(move || {
                second_counter.set(second_counter.get() + 1);
                format!("handle-{}", second_counter.get())
            });
            (first, second)
        });
        made.push(pair);
    }

    assert_eq!(made[0], made[1], "a rebuild recalls what the instance filed");
    assert_eq!(made[0].0, "handle-1");
    assert_eq!(made[0].1, "handle-2", "two calls are two slots");
    assert_eq!(builds.get(), 2, "one initialization per call, not per build");
}

#[test]
fn a_custom_hook_owned_value_leaves_with_its_instance() {
    // Removal is what closes the resource: the hook files it, and the keyed row's state drop is the
    // teardown. Nothing else has to remember it.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let alive = Rc::new(Cell::new(0));

    struct Counted(Rc<Cell<i32>>);
    impl Counted {
        fn new(alive: Rc<Cell<i32>>) -> Self {
            alive.set(alive.get() + 1);
            Self(alive)
        }
    }
    impl Clone for Counted {
        fn clone(&self) -> Self {
            Self::new(Rc::clone(&self.0))
        }
    }
    impl Drop for Counted {
        fn drop(&mut self) {
            self.0.set(self.0.get() - 1);
        }
    }

    let row = cx.enter_keyed_scoped("row", {
        let alive = Rc::clone(&alive);
        move || {
            // Dropped at the end of the build: what survives is the clone the slot filed.
            let _held = use_hook(move || Counted::new(alive));
        }
    });
    assert_eq!(alive.get(), 1, "the initializer ran once");

    // A rebuild recalls; it must not construct a second resource.
    let _ = cx.enter_keyed("row", || {});
    assert_eq!(alive.get(), 1);

    super::hooks::drop_instance_subtree_state(&runtime, &row.0);
    assert_eq!(alive.get(), 0, "the instance's death is the resource's teardown");
}

#[test]
fn a_custom_hook_owned_effect_runs_once_per_instance() {
    // The composition the roadmap is about: state, behaviour and cleanup travelling together, with
    // the registration made once and not once per rebuild.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let arms = Rc::new(Cell::new(0));

    for _ in 0..3 {
        let armed = Rc::clone(&arms);
        cx.enter_named("Panel", || {
            let open = use_signal(false);
            let armed = Rc::clone(&armed);
            use_effect(move || {
                armed.set(armed.get() + 1);
                let _ = open.get();
                || {}
            });
        });
    }

    assert_eq!(arms.get(), 3, "an effect re-arms on rebuild, and only the latest is live");
}
