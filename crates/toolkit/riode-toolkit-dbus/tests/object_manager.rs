// Responsibility: Hermetic tests for the ObjectManager reactive state — no engine, no bus.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_dbus::{ObjectEvent, ObjectManager};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

fn detached_manager() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop, ObjectManager) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    let manager = ObjectManager::detached(Rc::clone(&runtime));
    (runtime, ambient, manager)
}

fn path(p: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(p.to_string()).expect("object path")
}

fn props(entries: &[(&str, Value)]) -> HashMap<String, OwnedValue> {
    entries
        .iter()
        .map(|(name, value)| (name.to_string(), value.try_to_owned().expect("owned")))
        .collect()
}

#[test]
fn a_property_change_merges_instead_of_replacing() {
    let (_runtime, _ambient, manager) = detached_manager();
    manager.handle(&ObjectEvent::Sync(HashMap::from([(
        path("/org/example/dev0"),
        HashMap::from([
            ("org.example.Battery".to_string(), props(&[("level", Value::U8(50))])),
            ("org.example.Info".to_string(), props(&[("model", Value::Str("x".into()))])),
        ]),
    )])));

    // A PropertiesChanged relay for one interface must not touch the other
    // interface, nor the unchanged properties of its own interface.
    manager.handle(&ObjectEvent::Changed(
        path("/org/example/dev0"),
        "org.example.Battery".to_string(),
        props(&[("level", Value::U8(90))]),
    ));

    let tree = manager.objects().get();
    let object = &tree[&path("/org/example/dev0")];
    assert_eq!(
        object["org.example.Battery"].get("level"),
        Some(&Value::U8(90).try_to_owned().expect("owned"))
    );
    assert!(!object["org.example.Battery"].contains_key("model"));
    assert!(
        object.contains_key("org.example.Info"),
        "a property change wiped the object's other interface"
    );
}

#[test]
fn failed_invalidated_property_reread_removes_stale_tree_value() {
    let (_runtime, _ambient, manager) = detached_manager();
    let object_path = path("/org/example/dev0");
    let interface = "org.example.Battery".to_string();
    manager.handle(&ObjectEvent::Sync(HashMap::from([(
        object_path.clone(),
        HashMap::from([(interface.clone(), props(&[("level", Value::U8(50))]))]),
    )])));

    manager.handle(&ObjectEvent::Invalidated(
        object_path.clone(),
        interface.clone(),
        vec!["level".to_string()],
    ));

    assert!(!manager.objects().get()[&object_path][&interface].contains_key("level"));
}

#[test]
fn a_change_on_an_unknown_object_adds_it() {
    let (_runtime, _ambient, manager) = detached_manager();
    manager.handle(&ObjectEvent::Changed(
        path("/org/example/late"),
        "org.example.Battery".to_string(),
        props(&[("level", Value::U8(10))]),
    ));
    assert!(manager.objects().get().contains_key(&path("/org/example/late")));
}

#[test]
fn readiness_tracks_initial_sync_and_daemon_loss() {
    let (_runtime, _ambient, manager) = detached_manager();
    assert!(!manager.availability().ready().get());

    manager.handle(&ObjectEvent::Sync(HashMap::new()));
    assert!(manager.availability().available().get());
    assert!(manager.availability().ready().get());

    manager.handle(&ObjectEvent::Gone);
    assert!(!manager.availability().available().get());
    assert!(!manager.availability().ready().get());
}

#[test]
fn an_added_interface_merges_into_a_known_object() {
    // InterfacesAdded can name a path that already exists (BlueZ attaches a
    // new interface to a live object): the existing interfaces must survive.
    let (_runtime, _ambient, manager) = detached_manager();
    manager.handle(&ObjectEvent::Sync(HashMap::from([(
        path("/org/example/dev0"),
        HashMap::from([(
            "org.example.Device1".to_string(),
            props(&[("name", Value::Str("dev".into()))]),
        )]),
    )])));

    manager.handle(&ObjectEvent::Added(
        path("/org/example/dev0"),
        HashMap::from([(
            "org.example.Battery1".to_string(),
            props(&[("level", Value::U8(77))]),
        )]),
    ));

    let object = &manager.objects().get()[&path("/org/example/dev0")];
    assert!(
        object.contains_key("org.example.Device1"),
        "the pre-existing interface was wiped by the Added event"
    );
    assert!(object.contains_key("org.example.Battery1"));
}

#[test]
fn dispose_degrades_the_head_and_is_idempotent() {
    let (_runtime, _ambient, manager) = detached_manager();
    manager.handle(&ObjectEvent::Sync(HashMap::from([(
        path("/org/example/dev0"),
        HashMap::from([(
            "org.example.Device1".to_string(),
            props(&[("name", Value::Str("dev".into()))]),
        )]),
    )])));
    assert!(manager.availability().available().get());

    manager.dispose();
    assert!(!manager.availability().available().get());
    assert!(manager.objects().get().is_empty(), "stale state is cleared");

    // Idempotent: a second dispose (via a clone, as a sibling scope would)
    // must not panic or resurrect anything.
    let clone = manager.clone();
    clone.dispose();
    assert!(!manager.availability().available().get());
}
