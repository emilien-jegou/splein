// Responsibility: Proof that an engine's destruction runs behind the teardown boundary.

use super::incident::{default_registry, incidents, serial};
use super::Engine;

#[test]
fn dropping_a_mounted_engine_completes_and_files_nothing() {
    let _serial = serial();
    default_registry().clear();
    let mut engine = Engine::headless(120, 80);
    engine.mount(super::super::dsl::Element::empty());
    engine.advance(1.0 / 60.0);
    engine.frame();
    // The tree, its handlers and the hot-reload watcher are torn down behind
    // `boundary("teardown", …)`; a clean one leaves no incident.
    drop(engine);
    assert!(
        incidents().is_empty(),
        "a clean teardown files nothing: {:?}",
        incidents()
    );
}

#[test]
fn an_engine_can_be_dropped_without_ever_running_a_frame() {
    let _serial = serial();
    default_registry().clear();
    let engine = Engine::headless(64, 64);
    drop(engine);
    assert!(incidents().is_empty());
}

#[test]
fn incidents_are_attributed_to_the_engine_that_swallowed_them() {
    let _serial = serial();
    default_registry().clear();
    let mut first = Engine::headless(64, 64);
    let second = Engine::headless(64, 64);
    let run = first.run_id();
    assert_ne!(run, second.run_id(), "two engines are two runs");

    // The boundary files the panic while `first`'s run is in scope — which is what
    // `Engine::frame` establishes around everything a frame runs.
    {
        let _scope = super::incident::RunScope::new(run);
        drop(super::panic::boundary("test_run_scope", || -> u8 {
            panic!("run scope boom")
        }));
    }
    first.frame();

    assert!(
        first
            .incidents()
            .iter()
            .any(|incident| incident.message.contains("run scope boom")),
        "the engine whose run was in scope reports it"
    );
    assert!(
        !second
            .incidents()
            .iter()
            .any(|incident| incident.message.contains("run scope boom")),
        "an unrelated engine in the same process does not"
    );
}
