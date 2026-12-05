// Responsibility: Exposes element-owned APIs and shared syntax helpers.

pub use riode_elements_macros::view;

#[doc(hidden)]
pub mod __private {
    pub use crate::__riode_define_blend_prop as define_blend_prop;
    pub use crate::__riode_define_color_prop as define_color_prop;
    pub use riode_elements_macros::parse_prop;
}

pub mod config;
pub mod drag_spec;
pub mod drag_value;
pub mod gesture;
// Before `group`: the shared prop macros (`enum_prop!`) that group's syntax
// files spell through must be defined first — macro_rules resolve in
// declaration order.
#[doc(hidden)]
pub mod property_syntax;
pub mod group;
pub mod image;
pub mod scroll;
pub mod svg;
pub mod vector;
#[path = "vector_anim.rs"]
pub mod vector_anim;
#[cfg(test)]
#[path = "vector_anim_tests.rs"]
mod vector_anim_tests;
pub mod text;

pub use drag_spec::DragSpec;
pub use drag_value::{DragAxis, DragValue};
pub use gesture::{use_gesture, Drag};
pub use group as g;
pub use __riode_g_props as g_props;
pub use group::{col, group, row, GroupElement};
pub use image as img;
pub use vector as vec;
pub use text::text;
