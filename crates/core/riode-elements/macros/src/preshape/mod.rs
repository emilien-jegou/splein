// Responsibility: Build-time asset pre-computation and host-side rasterization entry points.

pub mod image;
pub mod svg;
pub mod util;

#[allow(unused_imports)]
pub use image::{bake_image, include_image_impl};
#[allow(unused_imports)]
pub use svg::{bake_src_impl, bake_svg, include_svg_impl};
