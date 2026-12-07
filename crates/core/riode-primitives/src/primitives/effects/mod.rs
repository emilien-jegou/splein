// Responsibility: Registers subtree post-processing effect stages.

mod imports {
    pub(super) use crate::foundation::uniform::{write_lane, write_lanes};
}

pub mod color_matrix;
pub mod opacity;

pub use color_matrix::{ColorMatrix, COLOR_MATRIX_WGSL};
pub use opacity::{Opacity, OPACITY_WGSL};
