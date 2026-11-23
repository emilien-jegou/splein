// Responsibility: Shares canonical property metadata across Riode macro crates.

mod group;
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
