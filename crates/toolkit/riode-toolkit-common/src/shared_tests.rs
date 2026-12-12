// Responsibility: What `set` does to a handle taken before it — pinned, because the alternative is a
// misunderstanding that only shows up as "my injected clock is ignored".

use super::*;
use riode_core::reactive::ReactiveRuntime;
use std::cell::RefCell;

fn runtime() -> Runtime {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

#[test]
fn a_swap_installs_the_new_value_for_later_lookups() {
    let runtime = runtime();
    let first = Shared::<String>::with(&runtime, || "first".to_string());
    assert_eq!(&*first, "first");

    set(&runtime, "second".to_string());
    let later = Shared::<String>::of(&runtime).expect("installed");
    assert_eq!(&*later, "second");
}

#[test]
fn a_handle_taken_before_a_swap_keeps_the_old_value() {
    let runtime = runtime();
    let held = Shared::<String>::with(&runtime, || "first".to_string());

    set(&runtime, "second".to_string());

    // Pinned, not lamented: this is why `set_clock` writes *through* a `ClockSlot` and why every
    // configuration hook is first-wins. If this assertion ever changes, those docs are wrong.
    assert_eq!(&*held, "first", "a handle is a snapshot, not a lookup");
    assert_eq!(
        &*Shared::<String>::of(&runtime).expect("installed"),
        "second",
        "and the slot itself did move"
    );
}

#[test]
fn a_second_with_does_not_replace_what_the_first_one_built() {
    let runtime = runtime();
    let first = Shared::<u32>::with(&runtime, || 7);
    let second = Shared::<u32>::with(&runtime, || 9);
    assert_eq!(*first, 7);
    assert_eq!(*second, 7, "`with` is first-wins");
}
