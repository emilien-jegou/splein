// Single responsibility: Per-frame engine tick, overlay injection, and backend presentation sequencing.

use smallvec::SmallVec;
use std::time::{Duration, Instant};

use crate::app::extension::{AppExtension, OverlayCaps};
use crate::app::painter::OverlayPainter;
use crate::app::runner::adapters::{EngineDamage, ExtensionScanline};
use crate::app::runner::backend::{Backend, FramePostProcess, Present, SurfaceRequest};
use crate::foundation::ResolvedRect;
use crate::runtime::Engine;

/// Ticks the engine, injects extension overlays, and presents exactly one frame.
///
/// `resize_to` overrides the viewport when the window geometry changed. Returns the
/// wall-clock duration of the frame so the caller can keep pacing its frame budget.
pub fn present_one(
    engine: &mut Engine,
    backend: &mut dyn Backend,
    extensions: &mut [Box<dyn AppExtension>],
    resize_to: Option<(u32, u32)>,
) -> Duration {
    let t_start = Instant::now();
    let _profile_frame = crate::runtime::frame_profile::enter(engine.next_frame_index());
    let _frame_span = tracing::info_span!("frame", bench_label = "frame").entered();
    let (w, h) = resize_to.unwrap_or_else(|| engine.logical_size());
    if (w, h) != engine.logical_size() {
        backend.resize(w, h);
        engine.resize(w, h);
    }

    let mut diag = {
        // Zone mirror of the engine's own phase timings: plots tell *how
        // long*, this tells *where* when a spike is clicked in Tracy. The
        // tracing span of the same name carries the timing trail; this one
        // carries the timeline. Compiles out without the `tracy` feature.
        #[cfg(feature = "tracy")]
        let _engine_span = tracy_client::span!("riode::engine");
        engine.frame().diagnostics
    };
    let (lw, lh) = engine.logical_size();
    let caps = OverlayCaps {
        backend: backend.tag(),
        scanline_overlays: backend.supports_scanline(),
        viewport: ResolvedRect::new(0.0, 0.0, lw as f32, lh as f32),
        background: engine.background(),
    };

    for ext in extensions.iter_mut() {
        ext.render_overlay(&mut OverlayPainter::new(engine.scene_mut()), &caps, &diag);
    }

    let extra_damage: SmallVec<[ResolvedRect; 4]> = extensions
        .iter()
        .filter_map(|ext| ext.overlay_damage())
        .collect();
    let damage = engine.current_damage().clone();
    let report = {
        // Zone mirror of the present phase (see the engine span above).
        #[cfg(feature = "tracy")]
        let _present_span = tracy_client::span!("riode::present");
        let mut resolver = EngineDamage::new(engine);
        let mut scanline = caps
            .scanline_overlays
            .then(|| ExtensionScanline::new(extensions));
        let frame = Present {
            frame_index: diag.frame_index,
            scene: engine.scene(),
            damage: &damage,
            extra_damage: &extra_damage,
            surface: SurfaceRequest {
                background: engine.background(),
                width: w,
                height: h,
            },
            damage_resolver: &mut resolver,
            post_process: scanline
                .as_mut()
                .map(|pass| pass as &mut dyn FramePostProcess),
        };
        backend.present(frame)
    };
    match report {
        Ok(report) => {
            diag.presented = true;
            diag.timings.raster = report.raster;
            diag.timings.present = report.present;
            diag.timings.present_interval = backend.present_interval();
            diag.renderer = backend.renderer_counters();
        }
        Err(error) => tracing::error!(%error, "frame presentation failed"),
    }
    let compute_dur = t_start.elapsed();
    diag.timings.total = compute_dur;
    drop(_frame_span);
    drop(_profile_frame);
    for ext in extensions.iter_mut() {
        ext.on_frame(&diag);
    }
    compute_dur
}
