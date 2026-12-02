// Responsibility: Element attribute classification — the `<g>` property
// table, the size literal props, and the lookup fns the `view!` engine's
// name resolution reads. The vocabulary is this layer's own: no other macro
// crate consults it.

mod group;
mod sizes;

pub(super) use group::{
    conditional_group_property, group_builtin, group_literal_property,
};
pub(super) use sizes::SizeProperty;

pub(super) fn size_property(name: &str) -> Option<SizeProperty> {
    SizeProperty::ALL
        .iter()
        .copied()
        .find(|property| property.name() == name)
}

/// Whether a property's value is a colour, and therefore whether its literal grammar is `color`.
///
/// The list is short because colour is: what it protects is the *integer* spelling, which never
/// reaches the grammar (`fill=0x101014` lowers to `Color::from(0x101014)` and works). An integer
/// above `0xFFFFFF` cannot mean what it looks like — `Color::from` reads 24 bits and forces
/// `a = 1.0` — so the macro refuses it and names the string form instead.
pub(super) fn color_property(name: &str) -> bool {
    matches!(
        name,
        "fill" | "color" | "text_color" | "caret_fill" | "selection_fill" | "tint"
    )
}

pub(super) fn removed_longhand(target: &str, name: &str) -> Option<&'static str> {
    match (target, name) {
        ("g" | "group" | "text" | "img" | "image" | "svg", "width") => Some("w"),
        ("g" | "group" | "text" | "img" | "image" | "svg", "height") => Some("h"),
        ("g" | "group", "direction") => Some("col or row"),
        ("g" | "group", "alignment") => Some("items"),
        ("g" | "group", "distribution") => Some("justify"),
        ("g" | "group", "margin") => Some("m"),
        ("g" | "group", "padding") => Some("p"),
        ("g" | "group", "z_index") => Some("z"),
        ("text", "size") => Some("s"),
        ("text", "line_height") => Some("lh"),
        _ => None,
    }
}
