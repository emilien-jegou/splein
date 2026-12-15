// Responsibility: Pins what a text leaf's content slot accepts — a value, a handle, or an expression.

//! `<text>` took exactly `String` while the container's passthrough took numbers, `bool`, `Option`,
//! `Prop<String>` and `Signal<T: Display>`. The pages wrote the second set and got "expected
//! `String`", which reads as "wrap it in `<text>`" — the wrapper the passthrough exists to remove.
//!
//! `IntoText` is one door with explicit impls, so a signal is live, an `Option` is an empty run when
//! it is `None`, and a scalar is its own text.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_primitives::text::IntoText;
use riode_primitives_macros::view;

fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

#[test]
fn a_scalar_an_option_and_a_handle_are_all_content() {
    let count = 7usize;
    assert_eq!(count.into_text().evaluate(), "7");

    let missing: Option<String> = None;
    assert_eq!(
        missing.into_text().evaluate(),
        "",
        "None is an empty run, not a missing child"
    );

    let present = Some(3u32);
    assert_eq!(present.into_text().evaluate(), "3");

    assert_eq!(true.into_text().evaluate(), "true");
    assert_eq!("literal".into_text().evaluate(), "literal");
    assert_eq!(String::from("owned").into_text().evaluate(), "owned");
}

#[test]
fn a_signal_is_read_where_the_leaf_reads_it() {
    let runtime = runtime();
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let count = cx.enter(|| riode_core::reactive::use_signal(41usize));

    let content = count.into_text();
    assert_eq!(content.evaluate(), "41");
    assert!(content.is_dynamic(), "a handle makes the content live");
    count.set(42);
    assert_eq!(content.evaluate(), "42", "the run follows the value");
}

#[test]
fn the_view_spelling_compiles_and_builds() {
    // The spelling the pages use: no `.to_string()`, no wrapper, a scalar and an `Option` body.
    let runtime = runtime();
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let count = cx.enter(|| riode_core::reactive::use_signal(12usize));
    let label: Option<String> = None;

    let root = cx.enter_keyed("root", || {
        riode_core::dsl::IntoElement::into_element({
            view! {
                <col>
                    <text>{count}</text>
                    <text>{label}</text>
                    <g>{count}</g>
                </col>
            }
        })
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(200)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
}
