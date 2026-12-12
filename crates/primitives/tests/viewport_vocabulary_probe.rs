// Responsibility: Proof that a viewport states its own vocabularies on the tag — the words parse while
// compiling, the typed doors take what they say, and one box is a viewport and nothing else.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::IntoElement;
use riode_core::dsl::element::Element;
use riode_core::foundation::Chain;
use riode_core::reactive::{Cx, ReactiveRuntime, Signal};
use riode_primitives::scroll::{use_scroll, OnScroll};

use riode_primitives_macros::view;

#[test]
fn the_viewport_vocabularies_are_words() {
    // Each of these is parsed by `group::syntax::<name>::__prop!` before it reaches the box, so the
    // style never meets a `&str` and a wrong word is a diagnostic at the call site. `scrollbar` and
    // `snap` are what a viewport says about itself, and the same tag is the one that draws them.
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let roots: Vec<Element> = vec![
        cx.enter_keyed("auto", || {
            view! { <scroll axis="y" w=100.0 h=100.0 scrollbar="automatic" snap="start"><g w=10.0 h=10.0 /></scroll> }
                .into_element()
        }),
        cx.enter_keyed("always", || {
            view! { <scroll axis="both" w=100.0 h=100.0 scrollbar="always" snap="center"><g w=10.0 h=10.0 /></scroll> }
                .into_element()
        }),
        cx.enter_keyed("hidden", || {
            view! { <scroll axis="x" w=100.0 h=100.0 scrollbar="hidden" snap="none"><g w=10.0 h=10.0 /></scroll> }
                .into_element()
        }),
        // The aliases the previous enum used still read: `overlay` is "when scrolling", `visible` is
        // "always".
        cx.enter_keyed("overlay", || {
            view! { <scroll axis="y" w=100.0 h=100.0 scrollbar="overlay" snap="end"><g w=10.0 h=10.0 /></scroll> }
                .into_element()
        }),
        cx.enter_keyed("visible", || {
            view! { <scroll axis="y" w=100.0 h=100.0 scrollbar="visible"><g w=10.0 h=10.0 /></scroll> }.into_element()
        }),
    ];
    assert_eq!(roots.len(), 5);
    runtime.borrow_mut().end_build_window(true);
}

/// The machine's own doors: a handle, the app's signals, the callback, a pinned row, the thumb's ink
/// and the two bare flags — all on the tag, none of them a second name for the viewport.
#[test]
fn the_machine_is_stated_on_the_tag() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("machine", || {
        let handle = use_scroll(0.0);
        let offset = Signal::new(Rc::clone(&runtime), 0.0);
        let pair = (offset, Signal::new(Rc::clone(&runtime), 0.0));
        view! {
            <scroll
                axis="both"
                w=100.0
                h=100.0
                handle={handle.clone()}
                offsets=pair
                on:scroll={OnScroll::from(|_| {})}
                sticky={view! { <g w=10.0 h=10.0 /> }}
                thumb-fill={Chain::empty()}
                snap="start"
                snap-offset=8.0
                no-keybinds
                no-bounce
            >
                <g w=10.0 h=10.0 />
            </scroll>
        }
        .into_element()
    });
    assert_eq!(root.key(), None);
    runtime.borrow_mut().end_build_window(true);
}
