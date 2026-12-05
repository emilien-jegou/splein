// Responsibility: Proof of the registry's contract — dedupe, counts, ids, capacity, and
// the sink seam doing what it promises.

use super::registry::INCIDENT_LIMIT;
use super::{default_registry, incidents, install_sink, record, Incident, IncidentKind, Registry, Site, Sink};
use parking_lot::Mutex;
use std::sync::Arc;

/// Files a panic the way a boundary does, into a registry of the caller's choosing.
fn panic_at(registry: &Registry, location: &str, message: &str) -> Incident {
    let site = Site {
        boundary: "test_registry",
        chain: "outer > test_registry".to_string(),
        origin: "tests.rs:1".to_string(),
        location: location.to_string(),
        thread: "test".to_string(),
    };
    registry.record(Incident::panic(site, message))
}

#[test]
fn a_repeat_is_counted_not_appended() {
    let registry = Registry::new();
    let first = panic_at(&registry, "file.rs:10", "registry repeat boom");
    let second = panic_at(&registry, "file.rs:10", "registry repeat boom");
    assert_eq!(first.count, 1);
    assert_eq!(second.count, 2, "the repeat reports the new count");
    assert_eq!(second.id, first.id, "a repeat keeps the original id");
    assert_eq!(registry.len(), 1);
}

#[test]
fn a_different_message_is_a_different_incident() {
    let registry = Registry::new();
    panic_at(&registry, "file.rs:11", "registry distinct one");
    panic_at(&registry, "file.rs:11", "registry distinct two");
    assert_eq!(registry.len(), 2);
}

#[test]
fn kinds_share_the_registry_without_colliding() {
    let registry = Registry::new();
    let panic = registry.record(Incident::new(
        IncidentKind::Panic,
        Site::direct("frame"),
        "same words",
    ));
    let io = registry.record(Incident::new(
        IncidentKind::Io,
        Site::direct("frame"),
        "same words",
    ));
    assert_ne!(
        panic.id, io.id,
        "the kind is part of the identity, so the second is new"
    );
    assert_eq!(registry.len(), 2);
}

#[test]
fn the_registry_stays_bounded_and_counts_what_it_drops() {
    let registry = Registry::new();
    for index in 0..(INCIDENT_LIMIT + 3) {
        panic_at(&registry, "file.rs:12", &format!("bounded {index}"));
    }
    assert!(registry.len() <= INCIDENT_LIMIT);
    assert!(
        registry.suppressed() >= 3,
        "dropped incidents are counted, got {}",
        registry.suppressed()
    );
}

#[test]
fn note_files_a_non_panic_failure_in_the_same_registry() {
    let _serial = super::serial();
    default_registry().clear();
    let filed = super::note(IncidentKind::Gpu, "present", "device lost");
    assert_eq!(filed.kind, IncidentKind::Gpu, "the kind tags the source");
    assert_eq!(filed.site.boundary, "present");
    assert!(
        incidents()
            .iter()
            .any(|incident| incident.kind == IncidentKind::Gpu
                && incident.message == "device lost"),
        "a GPU failure sits in the registry next to the panics"
    );
    default_registry().clear();
}

/// A sink that keeps nothing: proof the seam really is a seam.
struct Spy {
    seen: Mutex<Vec<String>>,
}

impl Sink for Spy {
    fn record(&self, incident: Incident) -> Incident {
        self.seen.lock().push(incident.headline());
        incident
    }

    fn incidents(&self) -> Vec<Incident> {
        Vec::new()
    }
}

#[test]
fn an_installed_sink_replaces_the_default_for_capturing_code() {
    let _serial = super::serial();
    let spy = Arc::new(Spy {
        seen: Mutex::new(Vec::new()),
    });
    let previous = install_sink(Arc::clone(&spy) as Arc<dyn Sink>);
    record(Incident::new(
        IncidentKind::Gpu,
        Site::direct("test_seam"),
        "seam boom",
    ));
    // Restore before asserting, so a failed assertion cannot leave the process on the spy.
    install_sink(previous);
    let seen = spy.seen.lock();
    assert_eq!(seen.len(), 1, "the seam routed one incident");
    assert!(seen[0].starts_with("gpu@#"), "headline: {}", seen[0]);
}

#[test]
fn the_default_registry_is_reachable_without_the_seam() {
    let _serial = super::serial();
    default_registry().clear();
    default_registry().record(Incident::new(
        IncidentKind::Parse,
        Site::direct("test_default"),
        "default boom",
    ));
    assert!(
        incidents()
            .iter()
            .any(|incident| incident.message == "default boom"),
        "the default registry is what capturing code falls back to"
    );
    default_registry().clear();
}
