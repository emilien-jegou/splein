// Responsibility: Proof that a placement obeys its content's departure — a placed subtree that leaves
// stays on screen until its `use_exit` run lands, exactly as it would in a branch.

//! The last gate `docs/research/dsl-children-edges.md` owed on content placement: presence composes
//! with a placement rather than around it. The leaver is a component inside the placed content, so this
//! also covers "the departure is filed by the content, not by the thing that placed it".

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::anim::Transition;
use riode_core::dsl::element::Element;
use riode_core::dsl::presence::use_exit;
use riode_core::dsl::Children;
use riode_core::dsl::IntoElement;
use riode_core::reactive::{Cx, ReactiveRuntime, Signal};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
    let runtime: Rc<RefCell<ReactiveRuntime>> = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    runtime
}

fn engine(runtime: &Rc<RefCell<ReactiveRuntime>>, root: Element) -> Engine {
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(runtime))
        .root(root)
        .width(240)
        .height(120)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine
}

mod presence {
    use super::*;

    /// A component that paints itself out over a quarter second and declares it.
    #[component]
    fn Leaver() -> impl IntoElement {
        let exit = use_exit(Transition::ease(0.25));
        let _painted = exit.progress();
        view! { <g key="leaver" w=40 h=20 fill="#1C1C22" /> }
    }

    /// One conditional placement over content that leaves deliberately.
    #[component]
    fn Tip(content: Children, open: Signal<bool>) -> impl IntoElement {
        view! {
            <col gap=4>
                if open.get() {
                    {content.place("tip")}
                }
                <g w=40 h=8 />
            </col>
        }
    }

    /// The claim: the placement holds its content on screen until the run lands, and purges it after.
    #[test]
    fn a_placed_subtree_leaves_on_its_own_departure() {
        let runtime = runtime();
        let cx = Cx::new(Rc::clone(&runtime));
        let open = cx.signal(true);
        let root: Element = cx.enter_keyed("root", || {
            let content = Children::new(|| vec![view! { <Leaver /> }.into_element()]);
            view! { <Tip content={content} open={open} /> }.into_element()
        });
        let mut engine = engine(&runtime, root);
        assert!(
            engine.rect("leaver").is_some(),
            "the placed content mounted"
        );

        // The site goes away. Its content declared a departure, so it is still laid out.
        open.set(false);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert!(
            engine.rect("leaver").is_some(),
            "a declared departure holds a placed subtree past its removal"
        );

        // A quarter second at 60 Hz is fifteen frames; run past it.
        for _ in 0..40 {
            engine.advance(1.0 / 60.0);
            engine.frame();
        }
        assert!(
            engine.rect("leaver").is_none(),
            "the run lands and the placement is purged"
        );
    }
}
