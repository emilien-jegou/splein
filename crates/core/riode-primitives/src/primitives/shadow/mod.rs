// Responsibility: The shadow stage: box/alpha shadows as one layered WGSL pass.

mod parse;
pub mod types;

pub use types::*;
pub(crate) use types::SHADOW_STAGE_WGSL;
