// Single responsibility: Backend presentation contract and shared per-frame parameters.

use std::sync::Arc;
use std::time::Duration;

use crate::foundation::{Color, ResolvedRect};
use crate::render::DamageRegion;
use crate::render::BackendError;
use crate::scene::Scene;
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
}

/// Records what a backend did while presenting one frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct PresentReport {
    /// Time spent rasterizing the scene.
    pub raster: Duration,
    /// Time spent converting pixels and flipping the OS surface.
    pub present: Duration,
}

/// What one [`Backend::present`] call did with the frame it was handed.
///
/// The distinction exists because painting nothing is sometimes the *right* thing to do: a backend
/// that would have to stall the present waiting for something (a material pipeline compiling off
/// the frame, a device waiting on a fence) can keep the frame it already painted on screen and hand
/// the new one back. That is a deferral, not a failure — the frame is owed again, as a full repaint,
/// and the engine re-owes it (`Engine::defer_present`).
///
/// It is deliberately not a [`BackendError`]: errors are filed as incidents and shown in the
/// console, and a warm-up frame that kept the previous pixels is the system working.
pub enum PresentOutcome {
    /// The frame reached the surface.
    Presented(PresentReport),
    /// Nothing was painted; the surface still shows the frame it showed before.
    Deferred,
}

impl PresentOutcome {
    /// The report of a presented frame; `None` when the frame was deferred.
    pub fn reported(self) -> Option<PresentReport> {
        match self {
            Self::Presented(report) => Some(report),
            Self::Deferred => None,
        }
    }
}

impl From<PresentReport> for PresentOutcome {
    fn from(report: PresentReport) -> Self {
        Self::Presented(report)
    }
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

    /// Generic renderer counters from the most recently presented frame.
    fn renderer_counters(&self) -> crate::runtime::RendererCounters {
        crate::runtime::RendererCounters::default()
    }

    /// Interval between successful backend present calls for the latest frame,
    /// if measured. This is not a display-refresh or scanout timestamp.
    fn present_interval(&self) -> Option<Duration> {
        None
    }

    /// Rasterizes and presents exactly one frame, or keeps the last one it presented.
    fn present(&mut self, frame: Present<'_>) -> Result<PresentOutcome, BackendError>;
}

/// Constructs a presentation backend for a surface, implemented by backend crates.
///
/// `riode` owns this contract but never implements it: `riode-engine-wgpu`
/// provides `create_backend`. The factory is handed to
/// [`AppConfig::backend_factory`](crate::app::AppConfig::backend_factory) so the
/// engine crate never names a concrete rasterizer.
///
/// The surface arrives as a trait object, not as a window: a layer surface, an Android
/// `ANativeWindow` and a `winit` window are one thing to everything above this line, and the two
/// handles a rasterizer needs ride on [`Surface`](crate::app::surface::Surface)'s supertraits.
///
/// Desktop-only: headless embedders implement [`Backend`] directly without surfaces.
#[cfg(feature = "desktop")]
pub type BackendFactory =
    fn(Arc<dyn crate::app::surface::Surface>, u32, u32) -> Result<Box<dyn Backend>, BackendError>;
