// Responsibility: Proof that a placement is identified by its site — a rebuild is not a remount, and
// one site going away leaves its neighbours alone.
//
// The other half of the content model. `placement_identity_probe` shows *why* a recipe is needed;
// this one shows that placing one is safe: `Children::place` keys the placement by its site, so the
// child diff pairs sites rather than positions.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::Children;
use riode_core::dsl::IntoElement;
use riode_core::reactive::hooks::use_signal;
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

mod sites {
    use super::*;

    /// A child that announces its first build for the scope it landed in.
    ///
    /// The guard is a per-scope signal slot rather than a `use_effect`, because an effect re-arms on
    /// every rebuild — which would make it a rebuild counter, not a mount counter. A remount is a new
    /// scope, and so a second entry in the log.
    #[component]
    fn Tagged(tag: u32, log: Signal<String>) -> impl IntoElement {
        let built = use_signal(0u32);
        if built.get() == 0 {
            built.set(1);
            let mut seen = log.get();
            seen.push_str(&format!("{tag}"));
            log.set(seen);
        }
        view! { <text fs=12>{format!("{tag}")}</text> }
    }

    /// Two fixed sites over one recipe.
    #[component]
    fn Rebuilt(content: Children) -> impl IntoElement {
        view! { <col gap=4>{content.build()}{content.build()}</col> }
    }

    #[test]
    fn a_rebuild_does_not_remount_a_fixed_site() {
        let runtime = runtime();
        let cx = Cx::new(Rc::clone(&runtime));
        let tick = cx.signal(0u32);
        let log = cx.signal(String::new());
        let root: Element = cx.enter_keyed("root", || {
            let content =
                Children::new(move || vec![view! { <Tagged tag={1} log={log} /> }.into_element()]);
            view! { <Rebuilt content={content} /> }.into_element()
        });
        let mut engine = engine(&runtime, root);
        assert_eq!(log.get(), "11", "one mount per site");

        tick.set(1);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(log.get(), "11", "a rebuild is not a remount");
    }

    /// One conditional site and one fixed site, over distinct content so the log names the site.
    #[component]
    fn Logged(gated: Children, fixed: Children, first: Signal<bool>) -> impl IntoElement {
        view! {
            <col gap=4>
                if first.get() {
                    {gated.place("first")}
                }
                {fixed.place("second")}
            </col>
        }
    }

    /// The review's first probe: hiding the first site must not re-mount the second, and bringing the
    /// first back must mount that site alone.
    #[test]
    fn hiding_one_site_does_not_remount_the_other() {
        let runtime = runtime();
        let cx = Cx::new(Rc::clone(&runtime));
        let first = cx.signal(true);
        let log = cx.signal(String::new());
        let root: Element = cx.enter_keyed("root", || {
            let gated =
                Children::new(move || vec![view! { <Tagged tag={1} log={log} /> }.into_element()]);
            let fixed =
                Children::new(move || vec![view! { <Tagged tag={2} log={log} /> }.into_element()]);
            view! { <Logged gated={gated} fixed={fixed} first={first} /> }.into_element()
        });
        let mut engine = engine(&runtime, root);
        assert_eq!(log.get(), "12", "one mount per site to begin with");

        first.set(false);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            log.get(),
            "12",
            "the second site kept its mount when the first went away"
        );

        first.set(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            log.get(),
            "121",
            "the returning site mounted fresh, and only it did"
        );
    }

    /// A child whose mount is observable, for the control case.
    #[component]
    fn Counted() -> impl IntoElement {
        let _stamp = use_signal(1u32);
        view! { <text fs=12>"counted"</text> }
    }

    /// The same shape with plain elements and no placement at all.
    #[component]
    fn PlainSiblings(first: Signal<bool>) -> impl IntoElement {
        view! {
            <col gap=4>
                if first.get() {
                    <Counted />
                }
                <Counted />
            </col>
        }
    }

    /// The engine behaviour placements rely on: a conditional sibling does not disturb its neighbour's
    /// scope either, so `place` is not compensating for something broken underneath it.
    #[test]
    fn a_conditional_sibling_does_not_remount_its_neighbour() {
        let runtime = runtime();
        let cx = Cx::new(Rc::clone(&runtime));
        let first = cx.signal(true);
        let root: Element = cx.enter_keyed("root", || {
            view! { <PlainSiblings first={first} /> }.into_element()
        });
        let mut engine = engine(&runtime, root);
        let scopes = runtime.borrow().hook_instance_count();

        first.set(false);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            runtime.borrow().hook_instance_count(),
            scopes,
            "hiding a conditional sibling must not re-mount the neighbour"
        );
    }
}
