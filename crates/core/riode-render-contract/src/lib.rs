// Responsibility: The paint contract a rasterizer compiles — pass groups, their WGSL, the capture chain.

//! What a backend needs and a stage library does not own.
//!
//! A paint is a chain of passes; a rasterizer turns that chain into modules, uniform blocks,
//! bind-group layouts, draw counts and a capture pyramid to sample. All of that is decided by the
//! *shape* of the chain — which pass needs a texture, where a group closes, what a group's landing
//! blend is — and by nothing about which paints exist. The stages themselves (fill, gradient,
//! glass, shadow, blur…) live in `riode-primitives`; each of them carries its own body
//! ([`riode_core::foundation::Pass::body`]), so this crate never names one.
//!
//! That is the seam this crate is: an engine depends on the contract, an application depends on
//! the stage library, and swapping the library out is a dependency change rather than a fork.

pub mod blend;
pub mod composition;
pub mod downsample;

pub use composition::*;
pub use downsample::downsample_source;
