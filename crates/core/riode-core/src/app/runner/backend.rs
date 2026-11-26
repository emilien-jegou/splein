// Single responsibility: Backend presentation contract and shared per-frame parameters.

#[cfg(feature = "desktop")]
use std::sync::Arc;
use std::time::Duration;
#[cfg(feature = "desktop")]
use winit::window::Window;

use crate::foundation::{Color, DamageRegion, ResolvedRect};
use crate::render::BackendError;
use crate::scene::Scene;
#[cfg(feature = "desktop")]
/// Resolves the accumulated damage a swapchain buffer age requires.
pub trait DamageResolver {
    /// Returns every rectangle that must be repainted for the given buffer age.
    fn for_age(&mut self, age: u8) -> DamageRegion;
}

/// Scanline pass applied to a CPU framebuffer between rasterization and flip.
pub trait FramePostProcess {
    /// Post-processes the presentation buffer for the damaged rows in place.
    fn apply(&mut self, buffer: &mut [u32], damage: &DamageRegion, stride: usize, height: usize);
}

/// Target surface geometry and clear color for one presented frame.
pub struct SurfaceRequest {
    /// Base clear color painted behind the scene.
    pub background: Color,
    /// Presentation width in physical pixels.
    pub width: u32,
    /// Presentation height in physical pixels.
    pub height: u32,
}

/// Per-frame inputs shared by every presentation backend.
pub struct Present<'a> {
    /// Engine frame sequence, shared with frame-level trace events.
    pub frame_index: u64,
    /// Compiled display list for the frame, including extension overlays.
    pub scene: &'a Scene,
    /// Region changed since the previous frame; a raster culling hint.
    pub damage: &'a DamageRegion,
    /// Extra bounds extensions asked to have repainted this frame.
    pub extra_damage: &'a [ResolvedRect],
    /// Surface geometry and clear color to present into.
    pub surface: SurfaceRequest,
    /// Engine-owned accumulated damage lookup by swapchain buffer age.
    pub damage_resolver: &'a mut dyn DamageResolver,
    /// Scanline pass, only supplied to backends that advertise `supports_scanline`.
    pub post_process: Option<&'a mut dyn FramePostProcess>,
}

/// Records what a backend did while presenting one frame.
pub struct PresentReport {
    /// Time spent rasterizing the scene.
    pub raster: Duration,
    /// Time spent converting pixels and flipping the OS surface.
    pub present: Duration,
}

/// Per-engine stats inside a combine backend (one entry per quadrant).
#[derive(Clone, Debug)]
pub struct QuadEngineStat {
    /// Engine display name, e.g. `"tiny-skia"`.
    pub name: &'static str,
    /// Average FPS over the trailing 5s window.
    pub fps_avg5: f32,
    /// Last frame's raster time in milliseconds.
    pub raster_ms: f32,
}

/// Backend facts available after renderer and device initialization.
#[derive(Clone, Debug, Default)]
pub struct BackendStartupInfo {
    pub renderer: String,
    pub device: Option<String>,
    pub device_driver: Option<String>,
    pub surface: Option<String>,
    pub surface_width_px: Option<u32>,
    pub surface_height_px: Option<u32>,
    pub scale_factor: Option<f64>,
    pub software_rendering: bool,
}

/// Fine-grained backend initialization interval.
#[derive(Clone, Copy, Debug)]
pub struct BackendStartupPhaseTiming {
    pub phase: BackendStartupPhase,
    pub elapsed: Duration,
    /// Bytes the phase left allocated, when the backend can account for them.
    /// Startup-phase *memory* attribution: a phase can be fast and expensive, and
    /// only the pair tells you whether moving work into a shared runtime pays.
    pub allocated_bytes: Option<u64>,
}

impl BackendStartupPhaseTiming {
    /// Timing with no memory attribution (phases whose cost is not allocator-driven).
    #[must_use]
    pub fn timed(phase: BackendStartupPhase, elapsed: Duration) -> Self {
        Self {
            phase,
            elapsed,
            allocated_bytes: None,
        }
    }

    /// Timing with the GPU bytes the phase left allocated.
    #[must_use]
    pub fn with_allocated_bytes(self, allocated_bytes: u64) -> Self {
        Self {
            allocated_bytes: Some(allocated_bytes),
            ..self
        }
    }
}

/// Stable phase labels for backend startup attribution.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BackendStartupPhase {
    WgpuInstanceSurface,
    AdapterSelection,
    DeviceRequest,
    SurfaceSetup,
    RendererPipelines,
    RendererResources,
}

/// Presents compiled frames to an OS window surface.
pub trait Backend {
    /// Resizes the surface and any retained rasterizer buffers.
    fn resize(&mut self, width: u32, height: u32);

    /// Human-readable backend tag, e.g. `"CPU"` or `"GPU"`.
    fn tag(&self) -> &'static str;

    /// Startup details for the development console. Backends without extra
    /// details inherit their renderer tag.
    fn startup_info(&self) -> BackendStartupInfo {
        BackendStartupInfo {
            renderer: self.tag().to_owned(),
            ..BackendStartupInfo::default()
        }
    }

    /// Fine-grained synchronous initialization intervals, when available.
    fn startup_phases(&self) -> Vec<BackendStartupPhaseTiming> {
        Vec::new()
    }

    /// Whether this backend can expose its framebuffer to a scanline post-process pass.
    fn supports_scanline(&self) -> bool {
        false
    }

    /// Per-engine stats for combine backends (one entry per engine).
    ///
    /// `None` for single-engine backends. The multi-backend runner logs the
    /// entries 1x/s in combine mode for side-by-side perf comparison.
    fn quad_stats(&self) -> Option<Vec<QuadEngineStat>> {
        None
    }

    /// Generic renderer counters from the most recently presented frame.
    fn renderer_counters(&self) -> crate::runtime::RendererCounters {
        crate::runtime::RendererCounters::default()
    }

    /// Interval between successful backend present calls for the latest frame,
    /// if measured. This is not a display-refresh or scanout timestamp.
    fn present_interval(&self) -> Option<Duration> {
        None
    }

    /// Rasterizes and presents exactly one frame.
    fn present(&mut self, frame: Present<'_>) -> Result<PresentReport, BackendError>;
}

/// Constructs a presentation backend for a window, implemented by backend crates.
///
/// `riode` owns this contract but never implements it: `riode-engine-wgpu`
/// provides `create_backend`. The factory is handed to
/// [`AppConfig::backend_factory`](crate::app::AppConfig::backend_factory) so the
/// engine crate never names a concrete rasterizer.
///
/// Desktop-only: headless embedders implement [`Backend`] directly without windows.
#[cfg(feature = "desktop")]
pub type BackendFactory = fn(Arc<Window>, u32, u32) -> Result<Box<dyn Backend>, BackendError>;
