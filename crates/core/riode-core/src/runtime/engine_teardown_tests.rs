// Responsibility: Proof that an engine's destruction runs behind the teardown boundary.

use super::incident::{default_registry, incidents, serial};
use super::Engine;

/// Every incident filed against one engine's run.
///
/// The registry is process-wide, so a test that asks "did *this* drop file anything" has to ask
/// about its own run: `incidents().is_empty()` reads every other test's panics too, which is how
/// this file became order-dependent — it passed alone and failed under a full run whenever a
/// concurrent test filed an incident of its own.
fn incidents_of(run: u64) -> Vec<String> {
    incidents()
        .into_iter()
        .filter(|incident| incident.run == run)
        .map(|incident| incident.message)
        .collect()
}

#[test]
fn dropping_a_mounted_engine_completes_and_files_nothing() {
    let _serial = serial();
    default_registry().clear();
    let mut engine = Engine::headless(120, 80);
    engine.mount(super::super::dsl::Element::empty());
    engine.advance(1.0 / 60.0);
    engine.frame();
    let run = engine.run_id();
    // The tree, its handlers and the hot-reload watcher are torn down behind
    // `boundary("teardown", …)`; a clean one leaves no incident.
    drop(engine);
    let filed = incidents_of(run);
    assert!(filed.is_empty(), "a clean teardown files nothing: {filed:?}");
}

#[test]
fn an_engine_can_be_dropped_without_ever_running_a_frame() {
    let _serial = serial();
    default_registry().clear();
    let engine = Engine::headless(64, 64);
    let run = engine.run_id();
    drop(engine);
    assert!(incidents_of(run).is_empty());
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
