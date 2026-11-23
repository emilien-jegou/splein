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

#[doc(hidden)]
#[macro_export]
macro_rules! for_each_size_property {
    ($callback:ident) => {
        $callback! {
            width => Width => true,
            height => Height => true,
            w => W => false,
            h => H => false,
        }
    };
}
