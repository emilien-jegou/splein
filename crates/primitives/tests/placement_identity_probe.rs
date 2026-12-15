// Responsibility: Proof that content is described, placed by name, and mounted once.
//
// Three claims from `docs/research/dsl-children-edges.md`, measured rather than argued: a description
// seats its hook scope when it is built, so sharing one shares state; a `Children` recipe built per
// placement does not; and a placement is identified by a site, so hiding one does not disturb another.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::Children;
use riode_core::dsl::IntoElement;
use riode_core::reactive::hooks::use_signal;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::incident::{incidents, with_run, IncidentKind};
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

mod description {
    use super::*;

    /// A child whose mount is observable: one hook instance per mount.
    #[component]
    fn Counted() -> impl IntoElement {
        let _stamp = use_signal(1u32);
        view! { <text fs=12>"counted"</text> }
    }

    /// Two placements of one description.
    #[component]
    fn Host(children: Vec<Element>) -> impl IntoElement {
        view! { <col gap=4>{children.clone()}{children}</col> }
    }

    /// The defect: two nodes, one hook scope, so the two placements share their signals.
    #[test]
    #[ignore = "known defect: one description mounted twice yields two nodes and one hook scope"]
    fn one_description_mounted_twice_is_two_mounts() {
        let runtime = runtime();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element =
            cx.enter_keyed("root", || view! { <Host><Counted /></Host> }.into_element());
        let engine = engine(&runtime, root);
        let kids = engine.with_arena(|arena, root| arena.children(root).len());

        assert_eq!(
            (kids, runtime.borrow().hook_instance_count()),
            (2, 2),
            "two placements: two nodes in the parent, two independent mounts"
        );
    }

    /// The control: two *distinct* descriptions of one component, same parent.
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

    /// The fix: a recipe built per placement is two descriptions, so two mounts.
    #[component]
    fn Pair(content: Children) -> impl IntoElement {
        view! { <col gap=4>{content.build()}{content.build()}</col> }
    }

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

    /// The defect, made loud: one description mounted twice files a placement incident naming the
    /// component, because the two placements share one hook scope and nothing else would say so.
    /// A run id no engine in this binary claims, so each probe reads only its own incidents.
    const SHARED_RUN: u64 = 9_101;
    const DISTINCT_DESCRIPTIONS_RUN: u64 = 9_102;

    fn placement_reports(run: u64) -> usize {
        incidents()
            .into_iter()
            .filter(|incident| {
                incident.run == run
                    && incident.kind == IncidentKind::Placement
                    && incident.message.contains("Counted")
            })
            .count()
    }

    #[test]
    fn mounting_one_description_twice_is_reported() {
        let runtime = runtime();
        with_run(SHARED_RUN, || {
            let cx = Cx::new(Rc::clone(&runtime));
            let root: Element =
                cx.enter_keyed("root", || view! { <Host><Counted /></Host> }.into_element());
            let _engine = engine(&runtime, root);
        });
        assert!(
            placement_reports(SHARED_RUN) > 0,
            "a shared description must name itself"
        );
    }

    /// The control: two built descriptions are two mounts and file nothing.
    #[test]
    fn two_distinct_descriptions_are_quiet() {
        let runtime = runtime();
        with_run(DISTINCT_DESCRIPTIONS_RUN, || {
            let cx = Cx::new(Rc::clone(&runtime));
            let root: Element = cx.enter_keyed("root", || {
                view! { <col gap=4><Counted /><Counted /></col> }.into_element()
            });
            let _engine = engine(&runtime, root);
        });
        assert_eq!(
            placement_reports(DISTINCT_DESCRIPTIONS_RUN),
            0,
            "distinct descriptions share nothing"
        );
    }
}
