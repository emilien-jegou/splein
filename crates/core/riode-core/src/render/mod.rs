//! Backend error type and shared raster helpers.
//!
//! Aurora draws through a backend it does not own: `riode-engine-wgpu`
//! implements the rasterizer behind a factory fn handed to
//! [`AppConfig::backend_factory`](crate::app::AppConfig::backend_factory).
//!
//! This module holds what is genuinely engine-side and backend-agnostic —
//! [`BackendError`], and [`damage_tiles`], which is planning rather than pixel
//! maths: which tiles a rect touches is a question about the *frame*, so it
//! outlives any one rasterizer.
//!
//! If you find yourself adding a rasterizer *here*, stop — it belongs in the
//! backend crate. A pixel-format conversion is the clearest case: it is unsafe
//! intrinsics per architecture, it is only ever called while touching a
//! framebuffer, and the engine that needs it is the one that owns a present
//! path. `swizzle_rgba_to_bgra` lived here with runtime-dispatched AVX2, SSSE3
//! and NEON kernels for an engine (`riode-engine-tiny-skia`) that no longer
//! builds; a kernel nobody calls is not a shared kernel, it is `unsafe` in the
//! crate that promises to hold none of it.

pub mod damage;
pub mod error;
pub mod hint;

pub use damage::{damage_tiles, DamageTile};
pub use error::BackendError;
pub use hint::{DamageRegion, ScrollShift};
