// Responsibility: Implements Backend trait, presentation timing, damage aggregation, and hardware scroll blits.

use riode_core::app::runner::backend::{
    Backend, BackendStartupInfo, BackendStartupPhase, BackendStartupPhaseTiming, Present,
    PresentOutcome, PresentReport,
};
use riode_core::render::BackendError;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::instrument;

use riode_core::app::surface::Surface;

use crate::context::WgpuContext;
use crate::options::{Extent, RenderOptions};
use crate::renderer::{Presenting, WgpuRenderer};
use crate::texel;

/// Device pixels per logical pixel this backend renders at.
///
/// Defaults to the window's own factor, and `RIODE_SCALE` overrides it (`RIODE_SCALE=2`
/// renders the whole UI at twice the density). It is not a zoom: layout stays in logical
/// units, so the surface must be big enough to hold them -- on a 1x display that means a
/// window twice the pixels, or a smaller layout.
///
/// It exists because a density decides whether a material's rim is visible at all. A shipped
/// material stage is authored for the 2x-3x of a phone or a Mac: Android's highlight is
/// `0.5.dp` wide, RN's edge line is 1 px, and their coverage AA is one pixel. At a 1x
/// factor those features are sub-pixel, so they alias into dirt instead of drawing a rim.
fn effective_scale(surface: &dyn Surface, options: &RenderOptions) -> f32 {
    options.density(texel::factor(surface.scale_factor()))
}

pub struct WgpuBackend {
    surface: Arc<dyn Surface>,
    renderer: Presenting,
    needs_present: bool,
    startup_info: BackendStartupInfo,
    startup_phases: Vec<BackendStartupPhaseTiming>,
    renderer_counters: riode_core::runtime::RendererCounters,
    last_present_completed: Option<Instant>,
    present_interval: Option<Duration>,
}

impl Drop for WgpuBackend {
    fn drop(&mut self) {
        // The device is still alive here — the backend's own fields have not been dropped yet —
        // which is what makes this the one place a cache can be serialised on the way out. A
        // process that mounted a drawer and closed a hundred milliseconds later compiled six
        // pipelines and, without this, persisted none of them.
        self.renderer.renderer().flush_pipeline_cache_on_exit();
    }
}

impl WgpuBackend {
    /// A backend with the default dials.
    pub fn new(
        surface: Arc<dyn Surface>,
        width: u32,
        height: u32,
    ) -> Result<Self, BackendError> {
        Self::with_options(surface, Extent::new(width, height), RenderOptions::default())
    }

    /// A backend with the dials stated — the shape a host and a probe both use.
    pub fn with_options(
        surface: Arc<dyn Surface>,
        extent: Extent,
        options: RenderOptions,
    ) -> Result<Self, BackendError> {
        let (width, height) = (extent.width, extent.height);
        let scale = options.density(texel::factor(surface.scale_factor()));
        let gpu = pollster::block_on(WgpuContext::init_target(
            Arc::clone(&surface),
            extent,
            options,
        ))
        .map_err(BackendError::init)?;
        let mut startup_phases = gpu.startup_phases.clone();
        let device_kind = match gpu.adapter_info.device_type {
            wgpu::DeviceType::DiscreteGpu => "discrete GPU",
            wgpu::DeviceType::IntegratedGpu => "integrated GPU",
            wgpu::DeviceType::VirtualGpu => "virtual GPU",
            wgpu::DeviceType::Cpu => "CPU",
            wgpu::DeviceType::Other => "other device",
        };
        let startup_info = BackendStartupInfo {
            renderer: "wgpu".to_owned(),
            device: Some(format!("{} ({device_kind})", gpu.adapter_info.name)),
            device_driver: Some(format!(
                "{} {}",
                gpu.adapter_info.driver, gpu.adapter_info.driver_info
            ))
            .filter(|driver| !driver.trim().is_empty()),
            surface: Some(format!(
                "{:?} / {:?}",
                gpu.adapter_info.backend, gpu.config.present_mode
            )),
            surface_width_px: Some(width),
            surface_height_px: Some(height),
            scale_factor: Some(f64::from(effective_scale(surface.as_ref(), gpu.options()))),
            software_rendering: gpu.adapter_info.device_type == wgpu::DeviceType::Cpu,
        };
        let build = WgpuRenderer::new_profiled(gpu);
        startup_phases.push(
            BackendStartupPhaseTiming::timed(
                BackendStartupPhase::RendererPipelines,
                build.pipelines.elapsed,
            )
            .with_allocated_bytes(build.pipelines.allocated_bytes),
        );
        startup_phases.push(
            BackendStartupPhaseTiming::timed(
                BackendStartupPhase::RendererResources,
                build.resources.elapsed,
            )
            .with_allocated_bytes(build.resources.allocated_bytes),
        );
        let mut renderer = build.renderer;
        renderer.set_scale(scale);
        // The surface this backend was handed *is* the presentation target: a context built for a
        // surface that cannot present is a bug in the host, and the constructor says so instead of a
        // frame panicking later.
        let renderer = Presenting::new(renderer)?;
        Ok(Self {
            surface,
            renderer,
            needs_present: true,
            startup_info,
            startup_phases,
            renderer_counters: Default::default(),
            last_present_completed: None,
            present_interval: None,
        })
    }
}

impl Backend for WgpuBackend {
    fn resize(&mut self, width: u32, height: u32) {
        self.renderer.resize(width, height);
        self.needs_present = true;
    }

    fn tag(&self) -> &'static str {
        "wgpu"
    }

    fn startup_info(&self) -> BackendStartupInfo {
        self.startup_info.clone()
    }

    fn startup_phases(&self) -> Vec<BackendStartupPhaseTiming> {
        self.startup_phases.clone()
    }

    #[instrument(skip_all, fields(needs_present = %self.needs_present))]
    fn present(&mut self, frame: Present<'_>) -> Result<PresentOutcome, BackendError> {
        let _frame_trace = riode_core::runtime::frame_trace::enter(frame.frame_index);
        self.present_interval = None;
        // Every frame, including the ones that draw nothing: a pipeline that landed while the page
        // was idle is only persisted if a frame that runs at all asks, and an idle page is exactly
        // the state a burst of first-paint compiles leaves behind. Gated inside on "a compile landed
        // and its burst is over", so a frame that compiled nothing costs two atomic loads.
        self.renderer
            .renderer()
            .flush_pipeline_cache();
        if !self.renderer.ensure_swapchain() {
            // Window not mapped yet: no surface formats. Try again next frame.
            self.needs_present = true;
            return Ok(PresentOutcome::Deferred);
        }
        let scale = effective_scale(self.surface.as_ref(), self.renderer.renderer().options());
        if (scale - self.renderer.renderer().scale).abs() > f32::EPSILON {
            // Same physical size can still mean a new ratio (monitor swap).
            // Device-space caches and the persisted canvas assume the old one.
            self.needs_present = true;
            let inner = self.renderer.renderer_mut();
            inner.clear_next = true;
            inner.chunks.clear();
            inner.layers.clear();
        }
        self.renderer.renderer_mut().set_scale(scale);
        if frame.damage.is_empty()
            && frame.extra_damage.is_empty()
            && frame.damage.scroll_shifts().is_empty()
            && !self.needs_present
        {
            // A skipped frame has no renderer work, but live GPU bytes are a
            // process property, not a per-frame one: keep sampling them.
            self.renderer_counters = riode_core::runtime::RendererCounters {
                gpu_bytes: self.renderer_counters.gpu_bytes,
                ..Default::default()
            };
            riode_core::runtime::frame_trace::event("present.skip", format_args!("no damage"));
            return Ok(PresentReport {
                raster: Duration::ZERO,
                present: Duration::ZERO,
            }
            .into());
        }
        let t = Instant::now();
        riode_core::runtime::frame_trace::event(
            "present.begin",
            format_args!(
                "damage={:?} shifts={:?} extra_damage={:?} size={}x{}",
                frame.damage.rects(),
                frame.damage.scroll_shifts(),
                frame.extra_damage,
                frame.surface.width,
                frame.surface.height,
            ),
        );

        // The frame's rects go no further than this: a swapchain texture has no damage region to
        // attach them to, so what gets presented is the whole surface. Said out loud rather than
        // left to be rediscovered — the SHM backend (`riode-platform-wayland`) is the one that
        // *can* hand rects onward, one `wl_surface::damage_buffer` per tile, and a reader
        // comparing the two needs to know which half of II.5.5 they are looking at.
        riode_core::runtime::frame_trace::event(
            "present.whole",
            format_args!(
                "reason=swapchain-has-no-damage-region tiles=1 culled_by={}",
                frame.damage.rects().len() + frame.extra_damage.len(),
            ),
        );
        let mut cull = riode_core::render::DamageRegion::new();
        for r in frame.damage.rects().iter().chain(frame.extra_damage.iter()) {
            cull.push(*r);
        }
        // Carry the shifts through: `render_frame` applies them after the
        // surface texture is acquired, so a failed acquire moves nothing.
        for shift in frame.damage.scroll_shifts() {
            cull.push_scroll_shift(shift.clip, shift.delta);
        }

        let counters = self
            .renderer
            .render_frame(frame.scene, frame.surface.background, &cull)?;
        let Some(counters) = counters else {
            // A pipeline this frame draws is still compiling on the material thread. Nothing was
            // submitted, so the surface keeps the frame the display already shows, and the engine
            // re-owes this one (`Engine::defer_present`).
            riode_core::runtime::frame_trace::event(
                "present.deferred",
                format_args!("reason=material-compiling"),
            );
            self.needs_present = true;
            return Ok(PresentOutcome::Deferred);
        };
        self.renderer_counters = counters;
        let completed = Instant::now();
        self.present_interval = self
            .last_present_completed
            .map(|previous| completed.duration_since(previous));
        self.last_present_completed = Some(completed);
        // The whole span, then the parts of it that are ours versus the driver's: the same split
        // `examples/common/stats.rs` prints, kept beside the total it belongs to so a frame that
        // was slow in `acquire` cannot be read as a frame that was slow to encode.
        let ms = |nanos: Option<u64>| nanos.map_or(0.0, |nanos| nanos as f64 / 1_000_000.0);
        riode_core::runtime::frame_trace::event(
            "present.end",
            format_args!(
                "elapsed_ms={:.2} pre_encode={:.2} plan={:.2} upload={:.2} encode={:.2} acquire={:.2} view={:.2} submit={:.2} present_call={:.2}",
                t.elapsed().as_secs_f64() * 1000.0,
                ms(counters.pre_encode_cpu_ns),
                ms(counters.plan_cpu_ns),
                ms(counters.upload_cpu_ns),
                ms(counters.encode_submit_cpu_ns),
                ms(counters.acquire_cpu_ns),
                ms(counters.view_cpu_ns),
                ms(counters.submit_cpu_ns),
                ms(counters.present_call_cpu_ns),
            ),
        );
        self.needs_present = false;
        Ok(PresentReport {
            raster: t.elapsed(),
            present: Duration::ZERO,
        }
        .into())
    }

    fn renderer_counters(&self) -> riode_core::runtime::RendererCounters {
        self.renderer_counters
    }

    fn present_interval(&self) -> Option<Duration> {
        self.present_interval
    }
}
