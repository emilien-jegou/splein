// Responsibility: Hermetic tests for the tray item's typed view — no engine, no bus.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_dbus::{PropertyEvent, PropertyGroup};
use riode_toolkit_tray::{TrayCategory, TrayItem, TrayStatus};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use zbus::zvariant::{OwnedValue, Value};

fn owned(value: Value) -> OwnedValue {
    value.try_to_owned().expect("owned")
}

fn item_with(entries: &[(&str, Value)]) -> (Rc<RefCell<ReactiveRuntime>>, impl Drop, TrayItem) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    let group = PropertyGroup::detached(Rc::clone(&runtime));
    let item = TrayItem::builder()
        .runtime(Rc::clone(&runtime))
        .group(group)
        .address("org.kde.StatusNotifierItem-1-1/StatusNotifierItem".into())
        .bus("org.kde.StatusNotifierItem-1-1".into())
        .path("/StatusNotifierItem".into())
        .build();
    let mut map = HashMap::new();
    for (key, value) in entries {
        map.insert(key.to_string(), owned(value.clone()));
    }
    item.group().handle(&PropertyEvent::Sync(map));
    (runtime, ambient, item)
}

#[test]
fn an_item_reads_its_identity() {
    let (_rt, _ambient, item) = item_with(&[
        ("Id", Value::from("nm-applet")),
        ("Title", Value::from("Network")),
    ]);
    assert_eq!(item.id().get(), "nm-applet");
    assert_eq!(item.title().get(), "Network");
    assert_eq!(
        item.address(),
        "org.kde.StatusNotifierItem-1-1/StatusNotifierItem"
    );
    assert_eq!(item.bus(), "org.kde.StatusNotifierItem-1-1");
    assert_eq!(item.path(), "/StatusNotifierItem");
}

#[test]
fn status_and_category_read_the_wire_strings() {
    let (_rt, _ambient, item) = item_with(&[
        ("Status", Value::from("NeedsAttention")),
        ("Category", Value::from("Hardware")),
    ]);
    assert_eq!(item.status().get(), TrayStatus::NeedsAttention);
    assert_eq!(item.category().get(), TrayCategory::Hardware);
}

#[test]
fn defaults_degrade_quietly() {
    let (_rt, _ambient, item) = item_with(&[]);
    assert_eq!(item.id().get(), "");
    assert_eq!(item.status().get(), TrayStatus::Passive);
    assert!(!item.item_is_menu().get());
    assert!(item.icon_pixmap().get().is_empty());
    assert_eq!(item.tooltip().get().title, "");
}

#[test]
fn a_changed_status_flows_through_the_group() {
    let (_rt, _ambient, item) = item_with(&[("Status", Value::from("Active"))]);
    assert_eq!(item.status().get(), TrayStatus::Active);
    let mut map = HashMap::new();
    map.insert("Status".to_string(), owned(Value::from("Passive")));
    item.group().handle(&PropertyEvent::Changed(map));
    assert_eq!(item.status().get(), TrayStatus::Passive);
}

#[test]
fn addresses_parse_both_spec_shapes() {
    let (bus, path) = riode_toolkit_tray::parse_address("nm-applet/MenuBar");
    assert_eq!(bus, "nm-applet");
    assert_eq!(path, "/MenuBar");
    let (bus, path) = riode_toolkit_tray::parse_address("nm-applet");
    assert_eq!(bus, "nm-applet");
    assert_eq!(path, "/StatusNotifierItem");
}
