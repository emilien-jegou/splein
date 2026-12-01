// Responsibility: Exposes element-owned APIs and shared syntax helpers.

pub use riode_elements_macros::view;

#[doc(hidden)]
pub mod __private {
    pub use crate::__riode_define_blend_prop as define_blend_prop;
    pub use crate::__riode_define_color_prop as define_color_prop;
    pub use riode_elements_macros::parse_prop;
}

pub mod config;
pub mod gesture;
pub mod grid;
pub mod group;
pub mod image;
#[doc(hidden)]
pub mod property_syntax;
pub mod scroll;
pub mod svg;
pub mod text;

pub use gesture::{use_gesture, Drag};
pub use grid::AutoGrid;
pub use group as g;
pub use __riode_g_props as g_props;
pub use group::{group, GroupElement};
pub use image as img;
pub use text::text;
