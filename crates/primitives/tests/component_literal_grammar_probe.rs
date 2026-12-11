// Responsibility: Proof that a component's literal props read the same vocabulary table an element
// does — the compiles-because-it-parses witness for `<Dial axis="vertical">`.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::IntoElement;
use riode_core::dsl::element::Element;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_primitives::scroll::ScrollAxis;
use riode_primitives_macros::view;
use riode_macros::component;

mod probe {
    use super::*;

    /// A component whose one prop the table already routes: `axis` is a `ScrollAxis` literal grammar,
    /// so the value is parsed by `group::syntax::axis::__prop!` instead of reaching a `From<&str>`.
    #[component]
    fn Dial(axis: ScrollAxis) -> impl IntoElement {
        let _ = axis;
        view! { <g w=10.0 h=10.0 /> }
    }

    #[test]
    fn a_component_prop_reads_the_literal_table() {
        // The words are the ones `<scroll>` answers, and a typo is a diagnostic rather than a log
        // line. What this test buys is the two lines compiling at all: the literal is parsed by
        // `group::syntax::axis::__prop!` at expansion, so it never meets a `From<&str>`.
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let _: Element = cx.enter_keyed("vertical", || {
            view! { <Dial axis="vertical" /> }.into_element()
        });
        let _: Element = cx.enter_keyed("both", || view! { <Dial axis="both" /> }.into_element());
        runtime.borrow_mut().end_build_window(true);
    }
}
