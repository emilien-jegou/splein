// Responsibility: Build-time asset pre-computation and host-side rasterization entry points.

pub(crate) mod diagnostic;
pub(crate) mod image;
pub(crate) mod svg;
pub(crate) mod track;
pub(crate) mod util;

#[allow(unused_imports)]
pub(crate) use image::{bake_image, include_image_impl};
#[allow(unused_imports)]
pub(crate) use svg::{bake_src_impl, include_svg_impl, inline_markup, svg_markup};
