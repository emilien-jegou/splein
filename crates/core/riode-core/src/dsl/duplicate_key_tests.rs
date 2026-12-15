// Responsibility: Proof that a child list with two children of one key is diagnosed rather than
// silently collapsed by the diff.

#[cfg(test)]
mod duplicate_key_tests {
    use super::super::super::runtime::incident::with_run;
    use super::super::element::Element;
    use super::super::imports::{ambient_guard, Cx, Engine, IncidentKind, ReactiveRuntime};
    use super::super::unmount_disposal_tests::container;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Run ids no engine in this binary claims, so each test reads only its own incidents.
    const DUPLICATE_RUN: u64 = 9_004;
    const DISTINCT_RUN: u64 = 9_005;

    /// A keyed child, so one list can carry two of one key.
    fn page(key: &'static str) -> Element {
        container(key, Vec::new())
    }

    /// Builds one frame of `children` under a root container.
    fn frame(children: Vec<Element>) {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        let _ambient = ambient_guard(&runtime);
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root = cx.enter_keyed("root", || container("root", children));
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(200)
            .height(120)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
    }

    fn placements_filed_by(run: u64) -> usize {
        crate::runtime::incident::incidents()
            .into_iter()
            .filter(|incident| incident.run == run && incident.kind == IncidentKind::Placement)
            .count()
    }

    #[test]
    fn two_children_with_one_key_are_reported() {
        let _serial = crate::runtime::incident::serial();
        crate::runtime::incident::default_registry().clear();
        with_run(DUPLICATE_RUN, || frame(vec![page("row"), page("row")]));

        assert!(
            placements_filed_by(DUPLICATE_RUN) > 0,
            "two children sharing one key must file a placement incident"
        );
    }

    #[test]
    fn distinct_keys_are_quiet() {
        let _serial = crate::runtime::incident::serial();
        crate::runtime::incident::default_registry().clear();
        with_run(DISTINCT_RUN, || frame(vec![page("one"), page("two")]));

        assert_eq!(
            placements_filed_by(DISTINCT_RUN),
            0,
            "distinct keys file nothing"
        );
    }
}
