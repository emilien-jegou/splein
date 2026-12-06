// Responsibility: The DBusMenu wire — layout parsing, tolerant but budgeted.

use crate::menu_entry::MenuEntry;

/// What one layout may cost us.
///
/// A `&mut` parameter of the descent, not a constant the top of the parse
/// consults: there is no recursive call without it, so the cost is charged by
/// construction rather than by a check somebody has to remember at each level.
/// `depth` is restored on the way out, because nesting is a property of a branch;
/// `nodes`, `properties` and `string` are cumulative, because they are the whole
/// tree's bill.
#[derive(Debug)]
struct Budget {
    depth: u32,
    nodes: u32,
    properties: u32,
    string: u32,
}

/// The layout was past its budget: the parse is abandoned, not truncated, so a
/// peer cannot earn a partial menu by spending one field too much.
struct Over;

type Attempt<T> = Result<T, Over>;

impl Budget {
    /// A whole layout's allowance.
    fn layout() -> Self {
        Self {
            depth: 16,
            nodes: 1024,
            properties: 4096,
            string: 64 * 1024,
        }
    }

    /// Charges `cost` against one counter, or gives up.
    fn charge(left: &mut u32, cost: u32) -> Attempt<()> {
        *left = left.checked_sub(cost).ok_or(Over)?;
        Ok(())
    }

    /// Runs `body` one level deeper, then restores the depth it lent.
    fn within<T>(&mut self, body: impl FnOnce(&mut Self) -> Attempt<T>) -> Attempt<T> {
        Self::charge(&mut self.depth, 1)?;
        let result = body(self);
        self.depth += 1;
        result
    }
}

/// Parses the layout node `(ia{sv}v)`: id, properties, children (an array of
/// variant-wrapped nodes).
///
/// Tolerant about *content* — an unparsable property is a default, a malformed
/// node is skipped — and strict about cost: a layout deeper, wider, or more
/// verbose than [`Budget::layout`] is `None`.
pub fn parse_layout(value: &zbus::zvariant::OwnedValue) -> Option<Vec<MenuEntry>> {
    let value = zbus::zvariant::Value::from(value.clone());
    let structure = as_structure(&value)?;
    let fields = structure.fields();
    // GetLayout returns the ROOT NODE; its children are the top entries.
    let children_field = fields.get(2)?;
    parse_children(children_field, &mut Budget::layout()).ok()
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

fn parse_entry(field: &zbus::zvariant::Value<'_>, budget: &mut Budget) -> Attempt<Option<MenuEntry>> {
    let Some(node) = as_structure(field) else {
        return Ok(None);
    };
    let fields = node.fields();
    // Malformed content is skipped; an exhausted property budget is not — the
    // `?` keeps the two apart, so an over-budget dict abandons the layout
    // instead of quietly turning into "an entry with no properties".
    let Some(id) = fields.first().and_then(|field| i32::try_from(field.clone()).ok()) else {
        return Ok(None);
    };
    let Some(Some(props)) = fields.get(1).map(|field| props_of(field, budget)).transpose()? else {
        return Ok(None);
    };
    Budget::charge(&mut budget.string, label_cost(&props))?;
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
        entry.submenu = budget.within(|budget| parse_children(children, budget))?;
    }
    Ok(Some(entry))
}

fn parse_children(field: &zbus::zvariant::Value<'_>, budget: &mut Budget) -> Attempt<Vec<MenuEntry>> {
    // The children field is a variant wrapping the array (spec quirk); accept
    // the bare array too — daemons disagree.
    let value = match field {
        zbus::zvariant::Value::Value(inner) => inner,
        other => other,
    };
    let Ok(array) = value.clone().try_into().map(|a: zbus::zvariant::Array<'_>| a) else {
        return Ok(Vec::new());
    };
    let mut entries = Vec::new();
    for item in array.iter() {
        Budget::charge(&mut budget.nodes, 1)?;
        if let Some(entry) = parse_entry(item, budget)? {
            entries.push(entry);
        }
    }
    Ok(entries)
}

type MenuProps = Vec<(String, zbus::zvariant::OwnedValue)>;

fn props_of(field: &zbus::zvariant::Value<'_>, budget: &mut Budget) -> Attempt<Option<MenuProps>> {
    let value = match field {
        zbus::zvariant::Value::Dict(_) => field.clone(),
        zbus::zvariant::Value::Value(inner) => *inner.clone(),
        _ => return Ok(None),
    };
    let Ok(dict) = zbus::zvariant::Dict::try_from(value) else {
        return Ok(None);
    };
    let mut props = Vec::new();
    for (key, value) in dict.iter() {
        Budget::charge(&mut budget.properties, 1)?;
        let Ok(key) = String::try_from(key.clone()) else { continue };
        if let Ok(value) = zbus::zvariant::OwnedValue::try_from(value) {
            props.push((key, value));
        }
    }
    Ok(Some(props))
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

/// What one entry's text costs against the string budget: its label and icon
/// name, counted in chars so a multi-byte label is not charged by accident.
fn label_cost(props: &[(String, zbus::zvariant::OwnedValue)]) -> u32 {
    let label = prop_string(props, "label").chars().count();
    let icon = prop_string(props, "icon-name").chars().count();
    u32::try_from(label.saturating_add(icon)).unwrap_or(u32::MAX)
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
