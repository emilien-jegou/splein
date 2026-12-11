// Responsibility: The falloff, light, type and uniform tables the stages share.

pub mod falloff;
pub mod light;
pub mod types;
pub mod uniform;

pub use falloff::*;
pub use light::*;
pub use types::*;
pub use uniform::*;
