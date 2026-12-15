// Single responsibility: Proof of the component contract — a panicking body costs the
// component and its children, never the app.

#[cfg(test)]
mod component_boundary_tests {
    use super::super::super::runtime::incident::with_run;
    use super::super::component::{component_scope, component_scope_named};
    use super::super::element::Element;
    use super::super::imports::{
        ambient_guard, default_registry, incidents, serial, Cx, Engine, IncidentKind,
        ReactiveRuntime,
    };
    use std::rc::Rc;

    /// A run id no engine in this binary claims, so a test reads *its own* incidents.
    ///
    /// The ledger is process-wide on purpose — it is what a devtools panel polls — so a test that
    /// asserted `incidents().is_empty()` was asserting a fact about every other test in the binary,
    /// including the ones that panic on purpose. Attribution is per run, so a test takes a run id and
    /// asks about that one; the serial lock and the clear stay for the tests that read the whole
    /// ledger.
    const THIS_TEST_RUN: u64 = 9_001;

    /// The incidents this test filed, and no one else's.
    fn own_incidents() -> Vec<crate::runtime::incident::Incident> {
        incidents()
            .into_iter()
            .filter(|incident| incident.run == THIS_TEST_RUN)
            .collect()
    }

    /// Clears the process-wide registry, serialised against the other tests that
    /// read it.
    fn fresh_registry() -> parking_lot::MutexGuard<'static, ()> {
        let guard = serial();
        default_registry().clear();
        guard
    }

    #[test]
    fn a_panicking_component_body_mounts_a_blank_element() {
        let _serial = fresh_registry();
        let runtime = Rc::new(std::cell::RefCell::new(ReactiveRuntime::new()));
        let _ambient = ambient_guard(&runtime);
        let cx = Cx::new(Rc::clone(&runtime));

        let element: Element = with_run(THIS_TEST_RUN, || {
            cx.enter_keyed("boom", || {
                component_scope(|| -> Element { panic!("component boundary boom") })
            })
        });

        assert_eq!(
            element.summarize(),
            Element::empty().summarize(),
            "the component and everything under it must not mount"
        );
        let incident = own_incidents()
            .into_iter()
            .find(|incident| incident.message.contains("component boundary boom"))
            .expect("the panic is filed, not swallowed");
        assert_eq!(incident.kind, IncidentKind::Panic);
        assert_eq!(incident.site.boundary, "component");
        assert!(
            incident
                .site
                .location
                .contains("component_boundary_tests.rs"),
            "the incident names the panicking line, got {}",
            incident.site.location
        );
    }

    #[test]
    fn a_named_component_names_itself_in_the_chain() {
        let _serial = fresh_registry();
        let runtime = Rc::new(std::cell::RefCell::new(ReactiveRuntime::new()));
        let _ambient = ambient_guard(&runtime);
        let cx = Cx::new(Rc::clone(&runtime));

        let element: Element = with_run(THIS_TEST_RUN, || {
            cx.enter_keyed("card", || {
                component_scope_named()
                    .path("Card")
                    .source_file("component_boundary_tests.rs")
                    .manifest(&[])
                    .body(|| -> Element { panic!("named component boom") })
                    .call()
            })
        });

        assert_eq!(element.summarize(), Element::empty().summarize());
        let incident = own_incidents()
            .into_iter()
            .find(|incident| incident.message.contains("named component boom"))
            .expect("filed");
        assert_eq!(
            incident.site.boundary, "Card",
            "the label is the component's own name"
        );
        assert!(
            incident.site.chain.contains("Card"),
            "chain: {}",
            incident.site.chain
        );
    }

    #[test]
    fn a_clean_component_is_untouched_by_the_boundary() {
        let _serial = fresh_registry();
        let runtime = Rc::new(std::cell::RefCell::new(ReactiveRuntime::new()));
        let _ambient = ambient_guard(&runtime);
        let cx = Cx::new(Rc::clone(&runtime));

        let element: Element = with_run(THIS_TEST_RUN, || {
            cx.enter_keyed("fine", || {
                component_scope_named()
                    .path("Fine")
                    .source_file("component_boundary_tests.rs")
                    .manifest(&[])
                    .body(Element::empty)
                    .call()
            })
        });
        assert_eq!(element.summarize(), Element::empty().summarize());
        assert!(
            own_incidents().is_empty(),
            "a clean build files nothing: {:?}",
            own_incidents()
        );
    }

    /// The manifest a component publishes rides its node. The props type's `MANIFEST` is in scope at
    /// the boundary the wrapper creates, so the reader asks the node what the component's arguments
    /// are — no name → manifest registry, and no per-component code in the tool.
    #[test]
    fn a_component_node_carries_its_manifest() {
        use super::super::component_manifest::ComponentArg;

        const ARGS: &[ComponentArg] = &[ComponentArg {
            name: "volume",
            ty: "f32",
            default: Some("0.8"),
            children: false,
            expand: false,
            grammar: Some("number"),
        }];

        let _serial = fresh_registry();
        let runtime = Rc::new(std::cell::RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let root: Element = {
            let cx = Cx::new(Rc::clone(&runtime));
            cx.enter_keyed("root", || {
                component_scope_named()
                    .path("Mixer")
                    .source_file("component_boundary_tests.rs")
                    .manifest(ARGS)
                    .body(|| -> Element {
                        Element::new(super::super::portal_teardown_tests::group(
                            "mixer", 40.0, 20.0,
                        ))
                    })
                    .call()
            })
        };
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(100)
            .height(100)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();

        let (name, manifest) = engine.with_arena(|arena, root| {
            let mut stack = vec![root];
            while let Some(id) = stack.pop() {
                if let Some(owner) = arena.component_owner(id) {
                    return (owner.type_name, owner.manifest);
                }
                stack.extend(arena.children(id));
            }
            panic!("the boundary stowed no component owner");
        });
        assert_eq!(name, "Mixer");
        assert_eq!(
            manifest.len(),
            1,
            "the whole manifest travels: {manifest:?}"
        );
        assert_eq!(manifest[0].name, "volume");
        assert_eq!(manifest[0].default, Some("0.8"));
    }
}
