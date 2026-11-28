// Single responsibility: Flat registry and re-exports of visual primitives.

pub mod blend;
pub mod downsample;
pub mod blur;
mod mask;
pub mod effects;
pub mod fill;
pub mod glass;
pub mod shadow;
pub mod shapes;
pub mod stroke;

pub use blend::*;
pub use downsample::*;
pub use blur::*;
pub use mask::*;
pub use effects::*;
pub use fill::*;
pub use glass::*;
pub use shadow::*;
pub use shapes::*;
pub use stroke::*;

#[cfg(test)]
#[path = "invalidation_tests.rs"]
mod invalidation_tests;
