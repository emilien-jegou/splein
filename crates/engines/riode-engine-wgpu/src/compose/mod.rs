// Responsibility: The paint contract a rasterizer compiles — pass groups, their WGSL, the capture chain.

//! What a backend needs and a stage library does not own.
//!
//! A paint is a chain of passes; a rasterizer turns that chain into modules, uniform blocks,
//! bind-group layouts, draw counts and a capture pyramid to sample. All of that is decided by the
//! *shape* of the chain — which pass needs a texture, where a group closes, what a group's landing
//! blend is — and by nothing about which paints exist. The stages themselves (fill, gradient,
//! glass, shadow, blur…) live in `riode-primitives`; each of them carries its own body
//! ([`riode_core::foundation::Pass::body`]), so this module never names one.
//!
//! This was `riode-render-contract`, a crate of its own, and the reason it is not one any more says
//! what it is: the composition it performs emits **WGSL**. No CL backend, no CPU rasterizer and no
//! second engine can consume its output, so the "swap the backend" seam it stood for is the
//! `SceneSink` + command stream that `riode-core` already owns. What was left was the wgpu-flavoured
//! half of this crate (`roadmap/crate-migration.md`, C7).

pub mod blend;
pub mod composition;
pub mod downsample;

pub use composition::*;
pub use downsample::downsample_source;
