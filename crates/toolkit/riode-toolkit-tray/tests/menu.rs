// Responsibility: Hermetic tests for the DBusMenu parser and head — no engine, no bus.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_tray::{DBusMenu, MenuEntry, MenuEvent};
use std::cell::RefCell;
use std::rc::Rc;
use zbus::zvariant::{Dict, OwnedValue, Signature, Value};

/// Builds the wire layout node `(ia{sv}v)`: id, properties, variant-wrapped
/// children array.
fn wire_node(
    id: i32,
    props: &[(&str, Value)],
    children: Vec<Value>,
) -> Value<'static> {
    let key_signature = Signature::try_from("s").expect("signature");
    let value_signature = Signature::try_from("v").expect("signature");
    let mut dict = Dict::new(&key_signature, &value_signature);
    for (key, value) in props {
        let value: Value = Value::Value(Box::new(value.clone()));
        dict.add(*key, value).expect("add");
    }
    let wrapped = Value::Array(
        children
            .into_iter()
            .map(|child| Value::Value(Box::new(child)))
            .collect::<Vec<_>>()
            .into(),
    );
    let structure = zbus::zvariant::StructureBuilder::new()
        .add_field(id)
        .append_field(Value::Dict(dict))
        .append_field(Value::Value(Box::new(wrapped)))
        .build()
        .expect("build");
    let value = Value::from(structure);
    let owned = value.try_to_owned().expect("owned");
    owned.into()
}

#[test]
fn a_layout_parses_into_entries() {
    let layout = wire_node(
        0,
        &[("label", Value::from("root"))],
        vec![
            wire_node(
                1,
                &[
                    ("label", Value::from("Open")),
                    ("enabled", Value::from(true)),
                ],
                Vec::new(),
            ),
            wire_node(2, &[("type", Value::from("separator"))], Vec::new()),
            wire_node(
                3,
                &[
                    ("label", Value::from("Check")),
                    ("toggle-type", Value::from("checkmark")),
                    ("toggle-state", Value::from(1i32)),
                ],
                Vec::new(),
            ),
        ],
    );
    let owned: OwnedValue = layout.try_to_owned().expect("owned");
    let entries = riode_toolkit_tray::parse_layout(&owned).expect("layout");
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].label, "Open");
    assert!(entries[0].enabled);
    assert!(entries[1].is_separator);
    assert_eq!(entries[2].toggle, Some(Some(true)));
}

#[test]
fn defaults_hold_when_properties_are_missing() {
    let layout = wire_node(0, &[], vec![wire_node(7, &[], Vec::new())]);
    let owned: OwnedValue = layout.try_to_owned().expect("owned");
    let entries = riode_toolkit_tray::parse_layout(&owned).expect("layout");
    let entry = &entries[0];
    assert_eq!(entry.id, 7);
    assert!(entry.enabled && entry.visible);
    assert_eq!(entry.label, "");
    assert_eq!(entry.toggle, None);
}

#[test]
fn find_walks_the_tree() {
    let root = MenuEntry {
        id: 0,
        submenu: vec![MenuEntry {
            id: 5,
            label: "child".into(),
            visible: true,
            submenu: vec![MenuEntry {
                id: 9,
                label: "grandchild".into(),
                visible: true,
                ..MenuEntry::default()
            }],
            ..MenuEntry::default()
        }],
        ..MenuEntry::default()
    };
    assert_eq!(root.find(9).expect("found").label, "grandchild");
    assert!(root.find(6).is_none());
    assert_eq!(root.visible_items().len(), 2);
}

#[test]
fn a_layout_deeper_than_the_limit_is_rejected() {
    // A peer picks the content of its menu, never the cost of reading it: a chain
    // of nodes past the depth budget is refused whole, not parsed as deep as the
    // stack happens to go.
    let mut node = wire_node(1, &[], Vec::new());
    for id in 2..64 {
        node = wire_node(id, &[], vec![node]);
    }
    let owned: OwnedValue = node.try_to_owned().expect("owned");
    assert!(
        riode_toolkit_tray::parse_layout(&owned).is_none(),
        "deeper than the budget"
    );
}

#[test]
fn a_layout_wider_than_the_node_limit_is_rejected() {
    let children = (1..2048).map(|id| wire_node(id, &[], Vec::new())).collect();
    let owned: OwnedValue = wire_node(0, &[], children).try_to_owned().expect("owned");
    assert!(
        riode_toolkit_tray::parse_layout(&owned).is_none(),
        "more nodes than the budget"
    );

    // And a menu that fits still parses: the budget is a ceiling, not a filter.
    let fits: OwnedValue = wire_node(0, &[], vec![wire_node(1, &[], Vec::new())])
        .try_to_owned()
        .expect("owned");
    assert_eq!(riode_toolkit_tray::parse_layout(&fits).expect("layout").len(), 1);
}

#[test]
fn the_head_lands_a_layout_and_degrades() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let menu = DBusMenu::new(runtime);
    assert!(menu.root().get().is_none());
    assert!(!menu.availability().ready().get());
    menu.handle(&MenuEvent::Layout(vec![MenuEntry {
        id: 1,
        label: "one".into(),
        visible: true,
        ..MenuEntry::default()
    }]));
    let root = menu.root().get().expect("root");
    assert_eq!(root.id, 0);
    assert_eq!(root.submenu[0].label, "one");
    assert!(menu.availability().available().get());
    assert!(menu.availability().ready().get());
    menu.handle(&MenuEvent::Gone);
    assert!(!menu.availability().available().get());
    assert!(!menu.availability().ready().get());
    assert!(menu.root().get().is_none());
}

#[test]
fn verbs_are_inert_on_a_detached_head() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let menu = DBusMenu::new(runtime);
    menu.trigger(1);
    menu.about_to_show(0);
    // no bus, no panic — the point of the test
}
