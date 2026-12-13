// Responsibility: Proof that one element description mounted twice owns two independent mounts, and
// that a content placement's identity follows its position rather than the site that wrote it.

//! The two invariants `docs/research/dsl-children-edges.md` ranks as CRITICAL/HIGH, asserted against
//! what the tree does today rather than against what it should do. Both are claims about *identity*,
//! so both are read from the runtime's own bookkeeping: how many hook instances exist, and which
//! scope each belongs to.
//!
//! Written before `ContentElement` lands, so a later change has something to regress against.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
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
    let mut engine = Engine::with_runtime(Rc::clone(runtime), root, 240, 120);
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine
}

mod placement {
    use super::*;

    /// A child whose mount is observable: one hook instance per mount.
    #[component]
    fn Counted() -> impl IntoElement {
        let _stamp = riode_core::reactive::hooks::use_signal(1u32);
        view! { <text fs=12>"counted"</text> }
    }

    /// Two placements of the same element description.
    #[component]
    fn Host(children: Vec<Element>) -> impl IntoElement {
        view! { <col gap=4>{children.clone()}{children}</col> }
    }

    #[test]
    #[ignore = "known defect: one description mounted twice yields two nodes and one hook scope"]
    fn one_description_mounted_twice_is_two_mounts() {
        let runtime = runtime();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("root", || {
            view! { <Host><Counted /></Host> }.into_element()
        });
        let engine = engine(&runtime, root);
        let kids = engine.with_arena(|arena, root| arena.children(root).len());

        // A description is not an instance: the same `Rc` reconciled into two parents should be two
        // mounts, so two sets of hooks. The pair is asserted so a failure says which half broke.
        assert_eq!(
            (kids, runtime.borrow().hook_instance_count()),
            (2, 2),
            "two placements: two nodes in the parent, two independent mounts"
        );
    }

    /// The same two placements, from a recipe instead of a description.
    #[component]
    fn Pair(content: Children) -> impl IntoElement {
        view! { <col gap=4>{content.build()}{content.build()}</col> }
    }

    /// The fix, measured: a recipe built twice seats two scopes.
    #[test]
    fn a_recipe_built_twice_is_two_mounts() {
        let runtime = runtime();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("root", || {
            let kids = Children::new(|| vec![view! { <Counted /> }.into_element()]);
            view! { <Pair content={kids} /> }.into_element()
        });
        let engine = engine(&runtime, root);
        let nodes = engine.with_arena(|arena, root| arena.children(root).len());
        assert_eq!(
            (nodes, runtime.borrow().hook_instance_count()),
            (2, 2),
            "two builds of one recipe are two descriptions, so two mounts"
        );
    }

    /// The control for the test above: two *distinct* descriptions, same parent, same component.
    ///
    /// If this reads two scopes and the clone case reads one, the collision is caused by sharing the
    /// description; if both read one, sibling identity is broken for every component and the finding
    /// is much larger than children.
    #[test]
    fn two_distinct_siblings_are_two_mounts() {
        let runtime = runtime();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("root", || {
            view! { <col gap=4><Counted /><Counted /></col> }.into_element()
        });
        let _engine = engine(&runtime, root);
        assert_eq!(
            runtime.borrow().hook_instance_count(),
            2,
            "two sibling instances of one component own two scopes"
        );
    }

    /// The placement case: a conditional site before a fixed one.
    #[component]
    fn Gated(children: Vec<Element>, first: Signal<bool>) -> impl IntoElement {
        // A branch body is a re-runnable closure, so *every* value it uses must be cloneable at the
        // use site — the binding has to exist before the view, because the closure also takes it by
        // move. The second placement then needs a value of its own.
        let gated = children.clone();
        view! {
            <col gap=4>
                if first.get() {
                    {gated.clone()}
                }
                {children}
            </col>
        }
    }

    #[test]
    #[ignore = "known defect: same as above, reached through a branch"]
    fn a_conditional_first_placement_does_not_take_the_second_with_it() {
        let runtime = runtime();
        let cx = Cx::new(Rc::clone(&runtime));
        let first = cx.signal(true);
        let root: Element = cx.enter_keyed("root", || {
            view! { <Gated first={first}><Counted /></Gated> }.into_element()
        });
        let mut engine = engine(&runtime, root);
        assert_eq!(
            runtime.borrow().hook_instance_count(),
            2,
            "both placements are live to begin with"
        );

        first.set(false);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            runtime.borrow().hook_instance_count(),
            1,
            "the fixed placement is still mounted after the conditional one goes"
        );

        first.set(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            runtime.borrow().hook_instance_count(),
            2,
            "the conditional placement mounts beside the retained one"
        );
    }
}
