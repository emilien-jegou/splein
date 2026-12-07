// Responsibility: Presents a riode scene onto a caller-owned wayland surface through the engine.
//
// The crate used to own a retained CPU rasterizer and the SHM pool behind one `wl_surface`, and
// uploaded BGRA tiles by hand. None of that is a platform concern: the engine presents a frame
// into whatever `wgpu` surface it was built on, so what is left here is the *policy* around that
// call — when a frame is worth presenting at all, and what the frame's damage cull is.
//
// The seam is deliberate and is the reason a second platform is cheap: this file never names the
// display protocol. It takes a [`WgpuRenderer`] that already presents into the surface whoever
// owns the `wl_surface` built, so the only platform-specific code is the surface target itself
// (see [`surface_target`](crate::surface_target)) and the protocol objects the embedder holds.

use std::time::{Duration, Instant};

use riode_shared::app::runner::backend::{
    Backend, BackendStartupInfo, Present, PresentOutcome, PresentReport,
};
use riode_shared::render::DamageRegion;
use riode_shared::render::BackendError;
use riode_shared::backend::{Presenting, WgpuRenderer};

/// Presents scenes into a wayland surface the embedder owns.
///
/// The embedder keeps the protocol side — layer-shell configure, frame-callback pacing, input —
/// and calls [`Backend::resize`] on configure and [`Backend::present`] once per frame.
pub struct WaylandBackend {
    renderer: Presenting,
    /// Set on construction and resize: the next present paints regardless of damage, because a
    /// fresh swapchain holds nothing to keep.
    needs_present: bool,
    renderer_counters: riode_shared::runtime::RendererCounters,
}

impl WaylandBackend {
    /// Wraps a renderer that already presents into this surface, at `scale` device px per logical.
    ///
    /// The context is *not* built here. `WgpuContext::init_with_target` is the one entry point a
    /// host needs, it takes any `raw-window-handle` producer, and describing this platform's
    /// surface is this platform's job — so the engine keeps one present path and this crate keeps
    /// one surface story, in either direction.
    pub fn new(renderer: Presenting, scale: f32) -> Self {
        let mut renderer = renderer;
        // A layer surface has no window to ask: the scale comes from the output the embedder
        // bound, or from `RIODE_SCALE` when it is being forced for a probe.
        renderer.renderer_mut().set_scale(scale);
        Self {
            renderer,
            needs_present: true,
            renderer_counters: Default::default(),
        }
    }

    /// The engine renderer, for an embedder that needs it back.
    pub fn into_renderer(self) -> WgpuRenderer {
        self.renderer.into_renderer()
    }
}

impl Backend for WaylandBackend {
    fn resize(&mut self, width: u32, height: u32) {
        self.renderer.resize(width.max(1), height.max(1));
        self.needs_present = true;
    }

    fn tag(&self) -> &'static str {
        "wayland-wgpu"
    }

    fn startup_info(&self) -> BackendStartupInfo {
        BackendStartupInfo {
            renderer: "wgpu (layer-shell)".to_owned(),
            ..BackendStartupInfo::default()
        }
    }

    fn renderer_counters(&self) -> riode_shared::runtime::RendererCounters {
        self.renderer_counters
    }

    fn present(&mut self, frame: Present<'_>) -> Result<PresentOutcome, BackendError> {
        let idle = PresentReport {
            raster: Duration::ZERO,
            present: Duration::ZERO,
        };
        if !self.renderer.ensure_swapchain() {
            // Configured but not mapped: no surface formats yet. Try again next frame.
            self.needs_present = true;
            return Ok(idle.into());
        }
        if frame.damage.is_empty()
            && frame.extra_damage.is_empty()
            && frame.damage.scroll_shifts().is_empty()
            && !self.needs_present
        {
            return Ok(idle.into());
        }

        let started = Instant::now();
        // What the renderer may cull by. It is *not* what the compositor is told: a swapchain
        // presents the whole surface and has no damage region to attach these to, so the
        // compositor-side tiling this crate used to do with `damage_buffer` is gone on purpose
        // (II.5.5). The tiles themselves still live in `riode_core::render::damage`, where a
        // presenter that owns its pixels can use them.
        let mut cull = DamageRegion::new();
        for rect in frame.damage.rects().iter().chain(frame.extra_damage.iter()) {
            cull.push(*rect);
        }
        // Shifts are carried through rather than folded in: the renderer applies them after the
        // surface texture is acquired, so a failed acquire moves nothing.
        for shift in frame.damage.scroll_shifts() {
            cull.push_scroll_shift(shift.clip, shift.delta);
        }

        let rendered = Instant::now();
        let counters = self
            .renderer
            .render_frame(frame.scene, frame.surface.background, &cull)?;
        let Some(counters) = counters else {
            // A pipeline the frame draws is still compiling: nothing was submitted, the surface
            // keeps the frame it shows, and the engine re-owes this one.
            self.needs_present = true;
            return Ok(PresentOutcome::Deferred);
        };
        self.renderer_counters = counters;
        let raster = rendered.saturating_duration_since(started);
        self.needs_present = false;
        Ok(PresentReport {
            raster,
            // The swapchain present is inside `render_frame`, so what is left outside it is
            // nothing: reporting zero says that rather than inventing a split.
            present: Duration::ZERO,
        }
        .into())
    }
}
