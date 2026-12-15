// Responsibility: Pins that a `Prop<T>` component argument is a binding, not a snapshot.

//! A component body is a `FnOnce` run once per run of its caller, and every generated setter used to
//! evaluate its value on the way in — so a prop was a snapshot by construction: `<Card label={name} />`
//! with a signal in it either froze (no read in the expression) or forced the caller to subscribe and
//! rebuild the whole subtree (a `.get()` in the caller's body). Neither is visible at the call site.
//!
//! `Prop<T>` is the escape: the record stores the binding, and whoever consumes the prop reads it
//! where it is used. This probe holds the two halves that make that real — the setter takes
//! `IntoProp<T>` and keeps the `Prop`, and the body sees the new value without the caller re-running.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use riode_core::dsl::IntoElement;
use riode_core::reactive::prop::Prop;
use riode_core::reactive::{Cx, ReactiveRuntime, Signal};
use riode_macros::component;
use riode_primitives_macros::view;

thread_local! {
    /// Every value the card's body saw, in order of consumption.
    static SOLVED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

mod card {
    use super::*;

    /// A live label: the body consumes the prop where it paints, so the read belongs to the box.
    #[component]
    pub fn Card(label: Prop<String>) -> impl IntoElement {
        let seen = move || {
            let value = label.evaluate();
            SOLVED.with(|log| log.borrow_mut().push(value.clone()));
            value
        };
        view! { <text>{seen}</text> }
    }
}

use card::CardProps;

fn seen() -> Vec<String> {
    SOLVED.with(|log| log.borrow().clone())
}

#[test]
fn a_live_prop_reads_the_new_value_without_the_caller_rerunning() {
    SOLVED.with(|log| log.borrow_mut().clear());

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let name = cx.enter(|| riode_core::reactive::use_signal(String::from("first")));

    // The caller's own body reads nothing: it passes the handle.
    let caller_runs = Rc::new(Cell::new(0));
    let counter = Rc::clone(&caller_runs);
    let root = cx.enter_keyed("root", || {
        counter.set(counter.get() + 1);
        IntoElement::into_element(view! { <Card label={name} /> })
    });
    assert_eq!(caller_runs.get(), 1);

    let mut engine = riode_core::runtime::Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(80)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert!(
        seen().contains(&String::from("first")),
        "the body consumed the initial value: {:?}",
        seen()
    );

    name.set(String::from("second"));
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine.advance(1.0 / 60.0);
    engine.frame();

    assert!(
        seen().contains(&String::from("second")),
        "the same component instance consumed the new value: {:?}",
        seen()
    );
    assert_eq!(
        caller_runs.get(),
        1,
        "the caller never re-ran, so nothing was rebuilt to see it"
    );
}

#[test]
fn the_record_stores_the_binding() {
    // The setter half, without a tree: a handle stays a handle, a value is constant.
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let live = cx.enter(|| riode_core::reactive::use_signal(String::from("a")));

    let from_handle: Prop<String> = riode_core::reactive::prop::IntoProp::into_prop(live);
    assert!(from_handle.is_dynamic(), "a handle is a binding");
    live.set(String::from("b"));
    assert_eq!(from_handle.evaluate(), "b");

    let from_value: Prop<String> =
        riode_core::reactive::prop::IntoProp::into_prop(String::from("c"));
    assert!(!from_value.is_dynamic(), "a value is a constant");
    assert_eq!(from_value.evaluate(), "c");
}

// A `Signal<String>` must satisfy the same setter bound as a literal, or the spelling in the probe
// above would be the only one that works.
fn _one_bound(handle: Signal<String>, value: &'static str) {
    let _: Prop<String> = riode_core::reactive::prop::IntoProp::into_prop(handle);
    let _: Prop<String> = riode_core::reactive::prop::IntoProp::into_prop(value);
}
