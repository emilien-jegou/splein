// Responsibility: Hermetic tests for the DBus property-group reactive state — no engine, no bus.
//
// Events are fed directly through `PropertyGroup::handle`, so the tests pin
// the reactive contract (sync buffering, change merge, degradation) without a
// bus daemon or a backend thread.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_common::HookError;
use riode_toolkit_dbus::{BusKind, DBusObject, PropertyEvent, PropertyGroup};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use zbus::zvariant::{OwnedValue, Value};

fn detached_group() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop, PropertyGroup) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    let group = PropertyGroup::detached(Rc::clone(&runtime));
    (runtime, ambient, group)
}

fn map(entries: &[(&str, Value)]) -> HashMap<String, OwnedValue> {
    entries
        .iter()
        .map(|(name, value)| (name.to_string(), value.try_to_owned().expect("owned")))
        .collect()
}

#[test]
fn a_missing_bus_degrades_to_the_inert_head() {
    // `use_signal`-style ambient guard is held; no bus daemon exists in tests.
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let group = PropertyGroup::subscribe(
        Rc::clone(&runtime),
        BusKind::Session,
        DBusObject::new("org.kiode.Absent", "/org/kiode/Absent").interface("org.kiode.Test"),
    );
    // With no bus, the hook degrades: unavailable, and the collector reports
    // Gone. The head is inert by construction — availability is false.
    assert!(!group.availability().available().get());
}

#[test]
fn pre_sync_changes_are_buffered_and_override_the_older_snapshot() {
    let (_runtime, _ambient, group) = detached_group();
    // Nothing is visible before GetAll, but its older snapshot must not erase
    // a change that arrived while synchronization was in flight.
    group.handle(&PropertyEvent::Changed(map(&[("late", Value::I64(1))])));
    assert!(!group.availability().ready().get());
    assert!(group.properties().get().is_none());
    assert_eq!(group.get::<i64>("late"), None);
    group.handle(&PropertyEvent::Sync(map(&[("late", Value::I64(0))])));
    assert_eq!(group.get::<i64>("late"), Some(1));
}

#[test]
fn sync_lands_as_available_and_ready() {
    let (_runtime, _ambient, group) = detached_group();
    group.handle(&PropertyEvent::Sync(map(&[("percentage", Value::I64(42))])));
    assert!(group.availability().available().get());
    assert!(group.availability().ready().get());
    assert_eq!(group.get::<i64>("percentage"), Some(42));
}

#[test]
fn changes_merge_over_the_synced_state() {
    let (_runtime, _ambient, group) = detached_group();
    group.handle(&PropertyEvent::Sync(map(&[
        ("percentage", Value::I64(42)),
        ("state", Value::I64(1)),
    ])));
    group.handle(&PropertyEvent::Changed(map(&[("percentage", Value::I64(50))])));
    assert_eq!(group.get::<i64>("percentage"), Some(50));
    assert_eq!(group.get::<i64>("state"), Some(1), "untouched props survive");
}

#[test]
fn failed_invalidated_property_reread_removes_the_stale_value() {
    let (_runtime, _ambient, group) = detached_group();
    group.handle(&PropertyEvent::Sync(map(&[("percentage", Value::I64(42))])));

    group.handle(&PropertyEvent::Invalidated(vec!["percentage".to_string()]));

    assert_eq!(group.get::<i64>("percentage"), None);
}

#[test]
fn gone_reverts_to_the_degraded_head() {
    let (_runtime, _ambient, group) = detached_group();
    group.handle(&PropertyEvent::Sync(map(&[("percentage", Value::I64(42))])));
    group.handle(&PropertyEvent::Gone);
    assert!(!group.availability().available().get());
    assert!(!group.availability().ready().get());
}

#[test]
fn a_change_after_gone_is_buffered_until_the_next_sync() {
    let (_runtime, _ambient, group) = detached_group();
    group.handle(&PropertyEvent::Sync(map(&[("percentage", Value::I64(42))])));
    group.handle(&PropertyEvent::Gone);
    group.handle(&PropertyEvent::Changed(map(&[("percentage", Value::I64(90))])));
    assert!(
        group.get::<i64>("percentage").is_none(),
        "stale state stays gone"
    );
    group.handle(&PropertyEvent::Sync(map(&[("percentage", Value::I64(90))])));
    assert_eq!(group.get::<i64>("percentage"), Some(90));
}

#[test]
fn property_reads_deserialize_from_dbus_values() {
    let (_runtime, _ambient, group) = detached_group();
    let mut sync = HashMap::new();
    sync.insert("text".to_string(), Value::from("hello").try_to_owned().unwrap());
    sync.insert("count".to_string(), Value::U32(7).try_to_owned().unwrap());
    group.handle(&PropertyEvent::Sync(sync));
    assert_eq!(group.get::<String>("text"), Some("hello".to_string()));
    assert_eq!(group.get::<u32>("count"), Some(7));
}

#[test]
fn hook_error_vocabulary_is_stable() {
    // The error vocabulary the doc pins: availability, disconnect, backend.
    let unavailable = HookError::Unavailable;
    assert!(unavailable.to_string().contains("unavailable"));
}

#[test]
fn dispose_degrades_the_head_and_is_idempotent() {
    let (_runtime, _ambient, group) = detached_group();
    group.handle(&PropertyEvent::Sync(map(&[("percentage", Value::I64(42))])));
    assert!(group.availability().available().get());

    group.dispose();
    assert!(!group.availability().available().get());
    assert!(!group.availability().ready().get());
    assert_eq!(group.properties().get(), None);

    // Idempotent: a second dispose (via a clone, as a sibling scope would)
    // must not panic or resurrect anything.
    let clone = group.clone();
    clone.dispose();
    assert!(!group.availability().available().get());
}
