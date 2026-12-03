// Responsibility: Declares group accessibility literal props (T4.4) — role, label, tab position.

use super::imports::*;


enum_prop!(
    role,
    __riode_group_role_prop,
    "role",
    "Use `button`, `text_input`, `checkbox`, `radio`, `link`, `image`, `static_text`, or `toggle`.",
    {
        "button" => ::riode::a11y::Role::Button,
        "text_input" => ::riode::a11y::Role::TextInput,
        "text-input" => ::riode::a11y::Role::TextInput,
        "checkbox" => ::riode::a11y::Role::Checkbox,
        "radio" => ::riode::a11y::Role::RadioButton,
        "radio_button" => ::riode::a11y::Role::RadioButton,
        "link" => ::riode::a11y::Role::Link,
        "image" => ::riode::a11y::Role::Image,
        "static_text" => ::riode::a11y::Role::StaticText,
        "static-text" => ::riode::a11y::Role::StaticText,
        "toggle" => ::riode::a11y::Role::Toggle,
    }
);

crate::__riode_define_literal_prop!(
    tab_index,
    __riode_group_tab_index_prop,
    integer { "tab_index", "i32", -32768, 32767, }
);

/// The accessible name: any string literal is the label, verbatim — there is
/// no grammar to parse, so the macro hands the literal straight to `String`.
#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_label_prop {
    ($value:literal) => {
        ::std::string::String::from($value)
    };
}

crate::__riode_define_prop_module!(label, __riode_group_label_prop);

/// The paint layer, by name (T2.3): `layer="overlay"` raises the box above
/// its siblings. The literal names the builder, which owns the grammar —
/// anything but `overlay` is the base layer.
#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_layer_prop {
    ($value:literal) => {
        ::std::string::String::from($value)
    };
}

crate::__riode_define_prop_module!(layer, __riode_group_layer_prop);
