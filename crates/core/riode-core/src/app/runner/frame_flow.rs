// Single responsibility: Per-frame engine tick, overlay injection, and backend presentation sequencing.

use smallvec::SmallVec;
use std::time::{Duration, Instant};

use super::imports::{narrow, Rounding};

use crate::app::extension::{AppExtension, OverlayCaps};
use crate::app::painter::OverlayPainter;
use crate::app::runner::backend::{
    Backend, Present, PresentOutcome, PresentReport, SurfaceRequest,
};
#[cfg(feature = "desktop")]
use crate::app::surface::Surface;
use crate::foundation::ResolvedRect;
use crate::render::BackendError;
use crate::runtime::{Engine, FrameDiagnostics};

/// Ticks the engine, injects extension overlays, and presents exactly one frame.
///
/// `resize_to` overrides the viewport when the window geometry changed. Returns the
/// wall-clock duration of the frame so the caller can keep pacing its frame budget.
///
/// Public because a host that owns its own event loop — a layer-shell overlay, a headless
/// driver — needs this exact sequence and must not re-derive it: one frame step, one present,
/// one record. The winit loop calls it too, so there is one frame path, not a copy per platform.
#[bon::builder]
pub fn present_one(
    engine: &mut Engine,
    backend: &mut dyn Backend,
    extensions: &mut [Box<dyn AppExtension>],
    resize_to: Option<(u32, u32)>,
    scale_factor: f64,
) -> Duration {
    let t_start = Instant::now();
    let _profile_frame = crate::runtime::frame_profile::enter(engine.next_frame_index());
    let _frame_span = tracing::info_span!("frame", bench_label = "frame").entered();

    sync_viewport(engine, backend, resize_to, scale_factor);
    let mut diag = run_engine_frame(engine);
    let caps = overlay_caps(engine, backend);
    let t_overlay = Instant::now();
    inject_overlays(engine, extensions, &caps, &diag);
    diag.timings.overlay = t_overlay.elapsed();

    // A pass panic leaves a suspect (possibly half-rebuilt) tree; presenting
    // this frame would show it for one frame. The engine already scheduled a
    // full repaint for the next clean frame.
    // The present is the one frame stage outside `Engine::frame`, so it needs its
    // own boundary: a panic inside the GPU path (validation, device loss, a bad
    // encode) skips this present and leaves the loop alive for the next frame.
    if engine.last_frame_error().is_none() {
        match crate::runtime::panic::boundary("present", || {
            present_frame(engine, backend, extensions, diag.frame_index)
        }) {
            Ok(Ok(PresentOutcome::Presented(report))) => {
                record_present(backend, &mut diag, report);
            }
            // The backend kept the frame it painted before, because something it needs was still
            // being prepared off this frame. Nothing was submitted, so the whole frame is owed
            // again — and as a whole viewport, not as its own damage: a backend that gave up
            // mid-frame may already have painted part of its canvas.
            Ok(Ok(PresentOutcome::Deferred)) => engine.defer_present(),
            Ok(Err(error)) => {
                // A backend error is not a panic, but it belongs in the same
                // place: one registry, one overlay row, one list to check.
                crate::runtime::incident::note(
                    crate::runtime::incident::IncidentKind::Gpu,
                    "present",
                    error.to_string(),
                );
                tracing::error!(%error, "frame presentation failed");
            }
            // The boundary printed the incident; skipping this present is the whole aftermath.
            Err(_incident) => {}
        }
    }

    let total = t_start.elapsed();
    diag.timings.total = total;
    diag.timings.unattributed = unattributed(&diag.timings);
    drop(_frame_span);
    drop(_profile_frame);
    for ext in extensions.iter_mut() {
        ext.on_frame(&diag);
    }
    total
}

/// What the frame spent outside every stage it names.
///
/// The subtraction is the instrument: a frame whose stages add up is a frame whose boundary is
/// drawn where the numbers are, and the residual is the honest size of everything nobody has
/// measured yet — the diagnostics payload itself, the backend's preparation, the event-loop
/// bookkeeping. Reporting it as a stage would be a lie; reporting it as `total` alone, which is
/// what the suite did, hides that 134 ms of a 191 ms frame belonged to nothing.
fn unattributed(timings: &crate::runtime::FrameTimings) -> Duration {
    let named = timings.reactivity
        + timings.motion
        + timings.drain
        + timings.layout
        + timings.post_layout
        + timings.spatial
        + timings.compile
        + timings.raster
        + timings.present
        + timings.input
        + timings.overlay;
    timings.total.saturating_sub(named)
}

/// Applies physical resizes in both coordinate spaces and records the DPR.
fn sync_viewport(
    engine: &mut Engine,
    backend: &mut dyn Backend,
    resize_to: Option<(u32, u32)>,
    scale_factor: f64,
) {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    engine.set_scale_factor(narrow::factor(scale));
    let Some((pw, ph)) = resize_to else {
        return;
    };
    // Winit reports the surface in physical pixels; layout and input live in
    // logical pixels. The backend keeps the physical size.
    let logical =
        |value: u32| narrow::counted(f64::from(value) / scale, u32::MAX, Rounding::Nearest).max(1);
    backend.resize(pw.max(1), ph.max(1));
    engine.resize(logical(pw), logical(ph));
}

/// Runs the engine's frame passes and returns their diagnostics.
fn run_engine_frame(engine: &mut Engine) -> FrameDiagnostics {
    // Zone mirror of the engine's own phase timings: plots tell *how long*,
    // this tells *where* when a spike is clicked in Tracy. The tracing span of
    // the same name carries the timing trail; this one carries the timeline.
    // Compiles out without the `tracy` feature.
    #[cfg(feature = "tracy")]
    let _engine_span = tracy_client::span!("riode::engine");
    engine.frame().diagnostics
}

fn overlay_caps(engine: &Engine, backend: &dyn Backend) -> OverlayCaps {
    let (lw, lh) = engine.logical_size();
    OverlayCaps {
        backend: backend.tag(),
        viewport: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(lw as f32)
            .height(lh as f32)
            .build(),
        background: engine.background(),
    }
}

/// Drops last frame's injected overlays, then records this frame's. Idle frames
/// reuse the compiled scene, so appending without the drop accumulates
/// duplicate overlay chunks.
///
/// Each extension gets a stable producer id — its position in the list — so its chunks are
/// recognised as its own and a frame that stops drawing drops exactly those.
fn inject_overlays(
    engine: &mut Engine,
    extensions: &mut [Box<dyn AppExtension>],
    caps: &OverlayCaps,
    diag: &FrameDiagnostics,
) {
    engine.begin_overlay();
    for (producer, ext) in extensions.iter_mut().enumerate() {
        let producer = u32::try_from(producer).unwrap_or(u32::MAX);
        ext.render_overlay(
            &mut OverlayPainter::new(engine.scene_mut(), producer),
            caps,
            diag,
        );
    }
    engine.end_overlay();
}

fn collect_extra_damage(extensions: &[Box<dyn AppExtension>]) -> SmallVec<[ResolvedRect; 4]> {
    extensions
        .iter()
        .filter_map(|ext| ext.overlay_damage())
        .collect()
}

fn present_frame(
    engine: &mut Engine,
    backend: &mut dyn Backend,
    extensions: &mut [Box<dyn AppExtension>],
    frame_index: u64,
) -> Result<PresentOutcome, BackendError> {
    // Zone mirror of the present phase (see the engine span above).
    #[cfg(feature = "tracy")]
    let _present_span = tracy_client::span!("riode::present");

    // What the backend paints beyond the compiled scene: the extensions' own declarations, plus
    // every region this frame's overlays touched (a tagged overlay chunk is not in the tree's
    // damage, so it says so itself).
    let mut extra_damage = collect_extra_damage(extensions);
    extra_damage.extend_from_slice(engine.scene().overlay_damage());
    let damage = engine.current_damage().clone();
    let (lw, lh) = engine.logical_size();
    let frame = Present {
        frame_index,
        scene: engine.scene(),
        damage: &damage,
        extra_damage: &extra_damage,
        surface: SurfaceRequest {
            background: engine.background(),
            width: lw,
            height: lh,
        },
    };
    backend.present(frame)
}

fn record_present(backend: &dyn Backend, diag: &mut FrameDiagnostics, report: PresentReport) {
    diag.presented = true;
    diag.timings.raster = report.raster;
    diag.timings.present = report.present;
    diag.timings.present_interval = backend.present_interval();
    diag.renderer = backend.renderer_counters();
}

/// What one presented frame reports back to the loop.
#[cfg(feature = "desktop")]
pub struct FrameOutcome {
    /// How long the frame took, for the pacing average.
    pub compute: Duration,
    /// Whether an extension asked for another frame.
    pub wants_redraw: bool,
}

/// Runs one frame: extension updates, presentation, and the timing the loop averages.
///
/// Split out of the event arm because "drive a frame" and "decide what a window event means" are two
/// jobs, and the arm was already the largest thing in this file.
#[cfg(feature = "desktop")]
#[bon::builder]
pub fn drive_frame(
    surface: &dyn Surface,
    engine: &mut Engine,
    backend: &mut dyn Backend,
    extensions: &mut [Box<dyn AppExtension>],
    pending_resize: Option<(u32, u32)>,
) -> FrameOutcome {
    let mut wants_redraw = false;
    for ext in extensions.iter_mut() {
        wants_redraw |= ext.on_update(engine);
    }
    for ext in extensions.iter_mut() {
        ext.on_window(surface, engine);
    }
    let compute = present_one()
        .engine(engine)
        .backend(backend)
        .extensions(extensions)
        .maybe_resize_to(pending_resize)
        .scale_factor(surface.scale_factor())
        .call();
    FrameOutcome {
        compute,
        // A deferred present is a request for the next frame: the pixels this one owed are
        // still owed, and the loop has nothing else scheduled to draw them.
        wants_redraw: wants_redraw || engine.present_deferred(),
    }
}
