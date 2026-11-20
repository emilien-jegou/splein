// Responsibility: Implements Backend trait, presentation timing, damage aggregation, and hardware scroll blits.

use riode::app::runner::backend::{Backend, BackendStartupInfo, Present, PresentReport};
use riode::render::BackendError;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::instrument;

use crate::context::WgpuContext;
use crate::renderer::WgpuRenderer;

pub struct WgpuBackend {
    window: Arc<winit::window::Window>,
    renderer: WgpuRenderer,
    needs_present: bool,
    startup_info: BackendStartupInfo,
}

impl WgpuBackend {
    pub fn new(
        window: Arc<winit::window::Window>,
        width: u32,
        height: u32,
    ) -> Result<Self, BackendError> {
        let gpu = pollster::block_on(WgpuContext::init(Arc::clone(&window), width, height))
            .map_err(BackendError::init)?;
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
            surface: Some(format!(
                "{:?} / {:?}",
                gpu.adapter_info.backend, gpu.config.present_mode
            )),
            software_rendering: gpu.adapter_info.device_type == wgpu::DeviceType::Cpu,
        };
        let mut renderer = WgpuRenderer::new(gpu);
        renderer.set_scale(window.scale_factor() as f32);
        Ok(Self {
            window,
            renderer,
            needs_present: true,
            startup_info,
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

    #[instrument(skip_all, fields(needs_present = %self.needs_present))]
    fn present(&mut self, frame: Present<'_>) -> Result<PresentReport, BackendError> {
        let _frame_trace = riode::runtime::frame_trace::enter(frame.frame_index);
        if frame.damage.is_empty() && frame.extra_damage.is_empty() && !self.needs_present {
            riode::runtime::frame_trace::event("present.skip", format_args!("no damage"));
            return Ok(PresentReport {
                raster: Duration::ZERO,
                present: Duration::ZERO,
            });
        }
        let t = Instant::now();
        self.renderer.set_scale(self.window.scale_factor() as f32);
        riode::runtime::frame_trace::event(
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

        self.renderer
            .apply_scroll_shifts(frame.damage.scroll_shifts());

        let mut cull = riode::foundation::DamageRegion::new();
        for r in frame.damage.rects().iter().chain(frame.extra_damage.iter()) {
            cull.push(*r);
        }

        self.renderer
            .render_frame(frame.scene, frame.surface.background, &cull)?;
        riode::runtime::frame_trace::event(
            "present.end",
            format_args!("elapsed_ms={:.2}", t.elapsed().as_secs_f64() * 1000.0),
        );
        self.needs_present = false;
        Ok(PresentReport {
            raster: t.elapsed(),
            present: Duration::ZERO,
        })
    }
}
