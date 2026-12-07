// Responsibility: Exposes the single shared runtime image and devkit entry points for hot reloading.

pub use riode::*;
pub use riode_primitives;

/// The rasterizer this image ships, named as a backend.
///
/// A module with an allow-list rather than `pub use riode_engine_wgpu as wgpu`: the alias read like
/// the raw `wgpu` crate at every call site (`riode_shared::wgpu::WgpuContext` is not
/// `wgpu::Device`, and the two sat in the same file in the wayland crate), and a glob re-export
/// forwards whatever the engine adds tomorrow with no gate. An embedder that needs more of the
/// engine depends on `riode-engine-wgpu` and says so.
pub mod backend {
    pub use riode_engine_wgpu::{
        create_backend, create_backend_with, Extent, PipelineCache, Presenting, RenderOptions,
        WgpuBackend, WgpuContext, WgpuRenderer,
    };
}

#[cfg(feature = "hot-reload")]
pub mod host;
#[cfg(feature = "hot-reload")]
pub mod selftest;

#[cfg(feature = "hot-reload")]
pub use host::devkit_run;
#[cfg(feature = "hot-reload")]
pub use selftest::devkit_selftest;
