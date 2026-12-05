// Responsibility: Proof that a boundary catches, attributes, files, counts and pops — the
// contract every caller relies on.

use super::super::incident::{default_registry, incidents, Incident, IncidentKind, Site};
use super::surface::{install_surface, placeholder, PanicSurface};
use super::super::super::dsl::Element;
use super::capture::Capture;
use super::hook::{self, UNCAUGHT};
use super::{boundary, boundary_or, inside_boundary, install, install_then, repeat};

/// The registry is process-wide, so tests that read it take turns.
fn serial() -> parking_lot::MutexGuard<'static, ()> {
    super::super::incident::serial()
}

#[test]
fn a_clean_body_passes_through_and_files_nothing() {
    let _serial = serial();
    install();
    default_registry().clear();
    assert_eq!(boundary("test_clean", || 7).ok(), Some(7));
    assert!(
        !incidents()
            .iter()
            .any(|incident| incident.site.boundary == "test_clean"),
        "a clean run records nothing"
    );
}

/// One panicking body, so both calls below raise from the *same* line — repeats
/// are keyed by site, and two different lines are two different failures.
fn boom() -> u8 {
    panic!("boundary test boom")
}

/// The same, for the test that counts repeats: one line, called twice.
fn boom_once() -> u8 {
    panic!("once boom")
}

#[test]
fn a_panicking_body_is_caught_named_and_counted() {
    let _serial = serial();
    install();
    default_registry().clear();
    let tripped = boundary("test_caught", boom);
    let incident = tripped.err().expect("the panic must not propagate");
    assert_eq!(incident.kind, IncidentKind::Panic);
    assert_eq!(incident.site.boundary, "test_caught");
    assert!(
        incident.message.contains("boundary test boom"),
        "payload text: {}",
        incident.message
    );
    assert!(
        incident.site.location.contains("panic_tests.rs"),
        "the hook records where the panic fired, got {}",
        incident.site.location
    );
    assert!(
        incident.site.origin.contains("panic_tests.rs"),
        "the boundary records its own caller, got {}",
        incident.site.origin
    );
    assert!(incident.detail.is_some(), "a first occurrence keeps its stack");
    assert_eq!(incident.count, 1);

    assert!(boundary("test_caught", boom).is_err());
    let held: Vec<_> = incidents()
        .into_iter()
        .filter(|incident| incident.site.boundary == "test_caught")
        .collect();
    assert_eq!(held.len(), 1, "one entry per distinct failure");
    assert_eq!(held[0].count, 2, "the repeat is counted, not appended");
}

/// The repeat above is narrated once: the block is rendered from the incident, and
/// only the first occurrence of a key has `count == 1`.
///
/// Asserted on the value the renderer would be given rather than on stderr, which
/// a test harness owns.
#[test]
fn only_the_first_occurrence_is_a_first_occurrence() {
    let _serial = serial();
    install();
    default_registry().clear();
    let first = boundary("test_once", boom_once).err().expect("caught");
    let second = boundary("test_once", boom_once).err().expect("caught");
    assert_eq!(first.count, 1, "the first filing renders");
    assert_eq!(second.count, 2, "the repeat only counts");
}

#[test]
fn a_nested_boundary_names_the_whole_chain() {    let _serial = serial();
    install();
    default_registry().clear();
    let outer = boundary("test_outer", || {
        boundary_or("test_inner", || (), || panic!("nested boom"));
    });
    assert!(outer.is_ok(), "the inner boundary contains the panic");
    let incident = incidents()
        .into_iter()
        .find(|incident| incident.site.boundary == "test_inner")
        .expect("the inner boundary filed it");
    assert_eq!(incident.site.chain, "test_outer > test_inner");
}

#[test]
fn the_label_stack_is_empty_again_after_a_caught_panic() {
    install();
    assert!(!inside_boundary());
    assert!(boundary("test_pop", || panic!("pop boom")).is_err());
    assert!(
        !inside_boundary(),
        "a caught panic must not leave a label behind"
    );
}

#[test]
fn the_fallback_stands_in_for_a_failed_body() {
    install();
    assert_eq!(boundary_or("test_fallback", || 0, || panic!("x")), 0);
    assert_eq!(boundary_or("test_fallback_ok", || 0, || 3), 3);
}

#[test]
fn an_application_hook_composes_with_the_engines_own() {
    use std::panic::PanicHookInfo;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let _serial = serial();
    install();
    default_registry().clear();

    static SEEN: AtomicUsize = AtomicUsize::new(0);
    install_then(|info: &PanicHookInfo<'_>| {
        // Count *our* panic only: the guest list is process-wide and other tests
        // panic in parallel threads, so a bare counter would be order-dependent.
        let ours = info
            .payload()
            .downcast_ref::<&str>()
            .is_some_and(|text| text.contains("boundary test boom"));
        if ours {
            SEEN.fetch_add(1, Ordering::SeqCst);
        }
    });

    let incident = boundary("test_composed", boom)
        .err()
        .expect("the panic must not propagate");

    assert_eq!(
        SEEN.load(Ordering::SeqCst),
        1,
        "the application's hook runs, whether it registered before or after the engine"
    );
    assert!(
        incident.site.location.contains("panic_tests.rs"),
        "the engine still names the panic's own line, got {}",
        incident.site.location
    );
    assert_eq!(incident.site.boundary, "test_composed");
}

/// A panic no boundary catches is still a record: the process is dying, and a sink
/// forwarding to telemetry is the last reader that can see it.
#[test]
fn an_uncaught_panic_is_filed_under_its_own_name() {
    let _serial = serial();
    install();
    default_registry().clear();
    hook::file_uncaught(
        Capture::new("src/main.rs:12:5".to_string(), "main".to_string()),
        "uncaught boom".to_string(),
    );
    let incident = incidents()
        .into_iter()
        .find(|incident| incident.site.boundary == UNCAUGHT)
        .expect("the hook files what took the process down");
    assert_eq!(incident.kind, IncidentKind::Panic);
    assert_eq!(incident.site.chain, UNCAUGHT);
    assert!(
        incident.site.origin.is_empty(),
        "no boundary ran, so there is no entry site to name"
    );
    assert_eq!(incident.site.location, "src/main.rs:12:5");
    assert_eq!(incident.site.thread, "main");
    assert_eq!(incident.message, "uncaught boom");
}

/// The print decision is the ledger's, not the sink's — a sink that reports
/// `count: 1` for everything must still narrate a per-frame panic once — and a
/// repeat gets a floor rather than silence forever.
#[test]
fn the_ledger_narrates_once_then_at_milestones() {
    let incident = Incident::panic(
        Site {
            boundary: "test_ledger",
            chain: "test_ledger".to_string(),
            origin: String::new(),
            location: "src/ledger.rs:7:7".to_string(),
            thread: "main".to_string(),
        },
        "ledger boom",
    );
    let mut narrated = Vec::new();
    for _ in 0..12 {
        match repeat::occasion(&incident) {
            repeat::Occasion::First => narrated.push(1),
            repeat::Occasion::Milestone(total) => narrated.push(total),
            repeat::Occasion::Silent => {}
        }
    }
    assert_eq!(
        narrated,
        vec![1, 2, 10],
        "the block, then a line at every milestone, and silence between"
    );
}

/// The seam: what a failed element mounts is the installed surface's answer, and
/// nothing when nobody installed one.
#[test]
fn a_failed_element_mounts_the_installed_surface() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    static CALLS: AtomicUsize = AtomicUsize::new(0);

    struct Probe;
    impl PanicSurface for Probe {
        fn render(&self, _incident: &Incident) -> Option<Element> {
            CALLS.fetch_add(1, Ordering::SeqCst);
            None
        }
    }

    let previous = install_surface(Arc::new(Probe));
    let incident = Incident::panic(Site::direct("surface"), "surface boom");
    let _mounted = placeholder(&incident);
    install_surface(previous);

    assert_eq!(
        CALLS.load(Ordering::SeqCst),
        1,
        "the installed surface decides what a failed slot mounts"
    );
}
