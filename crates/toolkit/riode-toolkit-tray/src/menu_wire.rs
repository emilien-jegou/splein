// Responsibility: The DBusMenu wire — layout parsing, tolerant by design.

use crate::menu::MenuEntry;

/// /// Parses the layout node `(ia{sv}v)`: id, properties, children (an array of
/// variant-wrapped nodes). Tolerant: an unparsable property is a default.
pub fn parse_layout(value: &zbus::zvariant::OwnedValue) -> Option<Vec<MenuEntry>> {
    let value = zbus::zvariant::Value::from(value.clone());
    let structure = as_structure(&value)?;
    let fields = structure.fields();
    // GetLayout returns the ROOT NODE; its children are the top entries.
    let children_field = fields.get(2)?;
    Some(parse_children(children_field))
}

fn as_structure(
    value: &zbus::zvariant::Value<'_>,
) -> Option<zbus::zvariant::Structure<'static>> {
    if let zbus::zvariant::Value::Value(inner) = value {
        return as_structure(inner);
    }
    let owned: zbus::zvariant::OwnedValue = value.try_to_owned().ok()?;
    let owned_value: zbus::zvariant::Value<'_> = owned.into();
    zbus::zvariant::Structure::try_from(owned_value).ok()
}

fn parse_entry(field: &zbus::zvariant::Value<'_>) -> Option<MenuEntry> {
    let node = as_structure(field)?;
    let fields = node.fields();
    let id = i32::try_from(fields.first()?.clone()).ok()?;
    let props = props_of(fields.get(1)?)?;
    let mut entry = MenuEntry {
        id,
        label: prop_string(&props, "label"),
        enabled: prop_bool(&props, "enabled").unwrap_or(true),
        visible: prop_bool(&props, "visible").unwrap_or(true),
        is_separator: prop_string(&props, "type") == "separator",
        icon_name: prop_string(&props, "icon-name"),
        toggle: toggle_of(
            &prop_string(&props, "toggle-type"),
            prop_i32(&props, "toggle-state"),
        ),
        submenu: Vec::new(),
    };
    if let Some(children) = fields.get(2) {
        entry.submenu = parse_children(children);
    }
    Some(entry)
}

fn parse_children(field: &zbus::zvariant::Value<'_>) -> Vec<MenuEntry> {
    // The children field is a variant wrapping the array (spec quirk); accept
    // the bare array too — daemons disagree.
    let value = match field {
        zbus::zvariant::Value::Value(inner) => inner,
        other => other,
    };
    let Ok(array) = value.clone().try_into().map(|a: zbus::zvariant::Array<'_>| a) else {
        return Vec::new();
    };
    array.iter().filter_map(parse_entry).collect()
}

type MenuProps = Vec<(String, zbus::zvariant::OwnedValue)>;

fn props_of(field: &zbus::zvariant::Value<'_>) -> Option<MenuProps> {
    let value = match field {
        zbus::zvariant::Value::Dict(_) => field.clone(),
        zbus::zvariant::Value::Value(inner) => *inner.clone(),
        _ => return None,
    };
    let dict = zbus::zvariant::Dict::try_from(value).ok()?;
    let mut props = Vec::new();
    for (key, value) in dict.iter() {
        let Ok(key) = String::try_from(key.clone()) else { continue };
        if let Ok(value) = zbus::zvariant::OwnedValue::try_from(value) {
            props.push((key, value));
        }
    }
    Some(props)
}

fn unwrap_variant(value: &zbus::zvariant::OwnedValue) -> Option<zbus::zvariant::OwnedValue> {
    let mut current = zbus::zvariant::Value::from(value.clone());
    while let zbus::zvariant::Value::Value(inner) = current {
        current = *inner;
    }
    current.try_to_owned().ok()
}

fn prop_string(props: &[(String, zbus::zvariant::OwnedValue)], key: &str) -> String {
    props
        .iter()
        .find(|(name, _)| name == key)
        .and_then(|(_, value)| unwrap_variant(value).and_then(|v| String::try_from(v).ok()))
        .unwrap_or_default()
}

fn prop_bool(props: &[(String, zbus::zvariant::OwnedValue)], key: &str) -> Option<bool> {
    props
        .iter()
        .find(|(name, _)| name == key)
        .and_then(|(_, value)| unwrap_variant(value).and_then(|v| bool::try_from(v).ok()))
}

fn prop_i32(props: &[(String, zbus::zvariant::OwnedValue)], key: &str) -> Option<i32> {
    props
        .iter()
        .find(|(name, _)| name == key)
        .and_then(|(_, value)| unwrap_variant(value).and_then(|v| i32::try_from(v).ok()))
}

fn toggle_of(wire_type: &str, state: Option<i32>) -> Option<Option<bool>> {
    match wire_type {
        "checkmark" | "radio" => Some(match state {
            Some(1) => Some(true),
            Some(0) => Some(false),
            _ => None,
        }),
        _ => None,
    }
}
