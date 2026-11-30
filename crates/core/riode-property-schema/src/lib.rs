// Responsibility: Shares canonical property metadata across Riode macro crates.

mod group;
pub mod holes;
mod sizes;

pub use group::{
    conditional_group_property, group_builtin, group_literal_property, ConditionalGroupProperty,
    GroupProperty, GROUP_PROPERTIES,
};
pub use sizes::SizeProperty;

pub fn size_property(name: &str) -> Option<SizeProperty> {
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
pub fn color_property(name: &str) -> bool {
    matches!(
        name,
        "fill" | "color" | "text_color" | "caret_fill" | "selection_fill" | "tint"
    )
}

pub fn removed_longhand(target: &str, name: &str) -> Option<&'static str> {
    match (target, name) {
        ("g" | "group" | "text" | "img" | "image" | "svg", "width") => Some("w"),
        ("g" | "group" | "text" | "img" | "image" | "svg", "height") => Some("h"),
        ("g" | "group", "direction") => Some("col or row"),
        ("g" | "group", "alignment") => Some("align_v"),
        ("g" | "group", "distribution") => Some("align_h"),
        ("g" | "group", "margin") => Some("m"),
        ("g" | "group", "padding") => Some("p"),
        ("g" | "group", "z_index") => Some("z"),
        ("text", "size") => Some("s"),
        ("text", "line_height") => Some("lh"),
        _ => None,
    }
}

#[doc(hidden)]
#[macro_export]
macro_rules! for_each_size_property {
    ($callback:ident) => {
        $callback! {
            w => W => true,
            h => H => true,
        }
    };
}
