// Single responsibility: Crate root declaring the public domain module boundaries.

pub mod commands;
pub mod inspector;
pub mod model;
pub mod report;
mod scalar;
pub mod toggle;

#[cfg(test)]
mod tests;

pub use inspector::Inspector;
pub use model::{pick_at, sample_boxes, InspectedBox};
pub use report::status;
pub use toggle::inspector_toggle;
