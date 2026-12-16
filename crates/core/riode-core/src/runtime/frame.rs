// Single responsibility: Orchestrates the per-frame pass sequence: layout, damage, compile, and bounds commit.

use crate::foundation::{Constraints, ResolvedRect};
use crate::layout::LayoutResult;
use crate::pipeline::{CompileResult, DamageOptions, DamagePlan};
use crate::render::DamageRegion;
use crate::runtime::scheduler::FrameScheduler;
use crate::runtime::{
    CompileDiagnostics, FrameDiagnostics, FrameTimings, InvalidationDiagnostics, LayoutDiagnostics,
    SpatialDiagnostics, SubtreeTiming,
};
use crate::scene::Scene;
use crate::tree::NodeId;

/// Advances the animation clock and runs one reactive tick per elapsed step.
fn advance_clock(scheduler: &mut FrameScheduler) -> f32 {
    if !scheduler.runtime.borrow().has_active_tickers() {
        scheduler.clock.discard_banked();
    }
    let (steps, step) = scheduler.clock.animation_steps();
    {
        let _probe = crate::runtime::semantic_probe(crate::runtime::Marker::TickerAdvance);
        let _span = tracing::info_span!("Pass::React", steps).entered();
        for _ in 0..steps {
            crate::reactive::tick(&scheduler.runtime, step);
        }
    }
    crate::runtime::frame_trace::event(
        "react",
        format_args!("tick_steps={steps} tick_step={step:.5}"),
    );
    let render_dt = scheduler.clock.last_delta();
    let ticked = step * steps as f32;
    let post_dt = if render_dt > 0.0 { render_dt } else { ticked };
    if steps == 0 {
        let _probe = crate::runtime::semantic_probe(crate::runtime::Marker::TickerAdvance);
        crate::reactive::tick(&scheduler.runtime, 0.0);
    }
    post_dt
}

/// The span an input stage took, threaded from the caller that ran it.
#[derive(Copy, Clone, Default)]
struct StageSpans {
    /// Queued input delivery before the passes, measured by the engine's frame.
    input: std::time::Duration,
}

struct DiagnosticsInput<'a> {
    frame_counter: u64,
    spans: StageSpans,
    timings: (
        std::time::Instant,
        std::time::Duration,
        std::time::Duration,
        std::time::Duration,
        std::time::Duration,
        std::time::Duration,
        std::time::Duration,
    ),
    stats: crate::runtime::FrameStats,
    paint_passes: usize,
    layout: &'a LayoutResult,
    frame_damage: &'a DamageRegion,
    preserved: Option<ResolvedRect>,
    removed: Vec<ResolvedRect>,
    comp: &'a CompileResult,
    scene: &'a Scene,
}

fn build_diagnostics(input: DiagnosticsInput<'_>) -> FrameDiagnostics {
    let DiagnosticsInput {
        frame_counter,
        spans,
        timings: (
            t_start,
            t_clock,
            t_motion,
            t_layout,
            t_post_layout,
            t_spatial,
            t_compile,
        ),
        stats,
        paint_passes,
        layout,
        frame_damage,
        preserved,
        removed,
        comp,
        scene,
    } = input;
    FrameDiagnostics {
        frame_index: frame_counter,
        presented: false,
        timings: FrameTimings {
            total: t_start.elapsed(),
            reactivity: t_clock,
            motion: t_motion,
            drain: stats.drain,
            // The commit's own span minus the drain it begins with: the two add up to the commit,
            // and every stage then adds up to the frame.
            layout: t_layout.saturating_sub(stats.drain),
            post_layout: t_post_layout,
            spatial: t_spatial,
            compile: t_compile,
            raster: std::time::Duration::ZERO,
            present: std::time::Duration::ZERO,
            input: spans.input,
            // The runner owns the overlay and total spans: it is the only place both ends of the
            // frame are visible.
            overlay: std::time::Duration::ZERO,
            unattributed: std::time::Duration::ZERO,
            present_interval: None,
        },
        invalidation: InvalidationDiagnostics {
            flags: stats.flags,
            nodes_dirtied: stats.nodes_dirtied,
            drain_passes: stats.drain_passes,
            paint_passes,
            reactive_bindings: stats.reactive_bindings,
            paint_bindings: stats.paint_bindings,
            damage_nodes: stats.damage_nodes,
            // Layout already knows how many nodes it evaluated; the sum of its three
            // dispositions is the count the audit asks for.
            layout_visits: layout.recomputed_nodes.len()
                + layout.cached_nodes.len()
                + layout.boundary_nodes.len(),
            // The reconciler's own gauge and the input queues' counts are filled by the engine's
            // frame end: both are read once, after everything that writes them has run, and a
            // reconcile the hot-reload rebuild performed before these passes is still this frame's.
            reconcile_depth: 0,
        },
        // Filled by the engine's frame end, for the same reason: the queues drain in the input
        // section, outside every pass this payload describes.
        input_events: crate::runtime::InputEventCounts::default(),
        input_wait: None,
        layout: LayoutDiagnostics {
            recomputed_nodes: layout.recomputed_nodes.clone(),
            cached_nodes: layout.cached_nodes.clone(),
            boundary_nodes: layout.boundary_nodes.clone(),
            total_nodes: layout.total_nodes,
            subtrees: layout
                .subtrees
                .iter()
                .map(|subtree| SubtreeTiming {
                    rect: subtree.rect,
                    elapsed: subtree.elapsed,
                })
                .collect(),
            laid_out: stats.laid_out,
        },
        spatial: SpatialDiagnostics {
            damaged_rects: frame_damage.rects().iter().copied().collect(),
            removed_rects: removed,
            preserved_canvas_rect: preserved,
        },
        compile: CompileDiagnostics {
            chunks_emitted: scene.len(),
            cached_chunks: comp.cached_chunks_reused,
            stacking_contexts: comp.stacking_contexts_count,
            commands_emitted: comp.new_commands_emitted,
            context_bounds: comp.context_bounds.clone(),
            layers_opened: comp.layers_opened,
            surface_draws: comp.surface_draws,
        },
        renderer: Default::default(),
        sink: crate::scene::sink_ignored_counts(),
        component_builds: crate::runtime::component_metrics::finish_frame(),
    }
}

struct DamageInput<'a> {
    scheduler: &'a mut FrameScheduler,
    root: NodeId,
    frame_damage: &'a mut DamageRegion,
    laid_out: bool,
    scale_factor: f32,
}

struct DamageOutcome {
    removed: Vec<ResolvedRect>,
    elapsed: std::time::Duration,
    /// Nodes the walk entered: a paint-only frame visits its dirty subtrees, a laid-out one visits
    /// from the root.
    visited: usize,
}

fn damage_pass(input: DamageInput<'_>) -> DamageOutcome {
    let DamageInput {
        scheduler,
        root,
        frame_damage,
        laid_out,
        scale_factor,
    } = input;
    let t1 = std::time::Instant::now();
    let removed = scheduler.arena.drain_removed_damage();
    scheduler.arena.bump_tx_frame();
    let visited = {
        let _span = tracing::info_span!("Pass::Damage").entered();
        let plan = DamagePlan::compute(
            &mut scheduler.arena,
            root,
            removed.clone(),
            &scheduler.dirty_nodes_this_frame,
            DamageOptions {
                laid_out,
                scale_factor,
            },
        );
        for rect in plan.region.rects() {
            frame_damage.push(*rect);
        }
        for shift in plan.region.scroll_shifts() {
            frame_damage.push_scroll_shift(shift.clip, shift.delta);
        }
        plan.visited_nodes
    };
    crate::runtime::frame_trace::event(
        "damage",
        format_args!(
            "rects={:?} shifts={:?}",
            frame_damage.rects(),
            frame_damage.scroll_shifts(),
        ),
    );
    DamageOutcome {
        removed,
        elapsed: t1.elapsed(),
        visited,
    }
}

pub struct FramePass<'a> {
    pub scheduler: &'a mut FrameScheduler,
    pub root: NodeId,
    pub scene: &'a mut Scene,
    pub width: u32,
    pub height: u32,
    pub frame_counter: u64,
    pub frame_damage: &'a mut DamageRegion,
    pub preserved: Option<ResolvedRect>,
    pub resize_window: bool,
    pub scale_factor: f32,
    /// What queued input delivery cost before these passes ran, measured by the caller because it
    /// happens there.
    pub input: std::time::Duration,
    /// When the frame began — before its input delivery, not at the first pass.
    ///
    /// `timings.total` is measured from here, so the payload's stages are a partition of the frame
    /// rather than of the passes: a frame whose input section exceeded its pass section used to
    /// report a total no stage could fit inside.
    pub started: std::time::Instant,
}

fn publish_geometry(scheduler: &mut FrameScheduler) {
    if !scheduler.runtime.borrow().geometry_watched() {
        return;
    }
    let watched = scheduler.runtime.borrow().watched_geometry();
    let snapshot = scheduler.runtime.borrow().snapshot().clone();
    scheduler
        .arena
        .publish_watched(watched.into_iter().map(NodeId::unpack), |node, rect| {
            snapshot.put(node, rect)
        });
}

fn compute_idle(
    scheduler: &mut FrameScheduler,
    frame_damage: &mut DamageRegion,
    frame_counter: u64,
    laid_out: bool,
) -> bool {
    let mut idle = frame_counter > 0 && !laid_out && frame_damage.is_empty();
    if idle {
        let mut settling = false;
        for rect in scheduler.arena.unsettled_content_bounds() {
            frame_damage.push(rect);
            settling = true;
        }
        idle = !settling;
    }
    idle
}

struct CompileInput<'a> {
    scheduler: &'a mut FrameScheduler,
    root: NodeId,
    scene: &'a mut Scene,
    frame_damage: &'a mut DamageRegion,
    viewport: ResolvedRect,
    resize_window: bool,
    /// The surface's device scale factor: what a `px` in a paint property is measured against.
    scale_factor: f32,
    idle: bool,
}

fn compile_pass(input: CompileInput<'_>) -> (bool, CompileResult, std::time::Duration) {
    let CompileInput {
        scheduler,
        root,
        scene,
        frame_damage,
        viewport,
        resize_window,
        scale_factor,
        idle,
    } = input;
    let t2 = std::time::Instant::now();
    let comp = if idle {
        CompileResult {
            new_commands_emitted: 0,
            cached_chunks_reused: scene.len(),
            stacking_contexts_count: 0,
            context_bounds: Vec::new(),
            layers_opened: 0,
            surface_draws: 0,
        }
    } else {
        let _span = tracing::info_span!("Pass::Compile").entered();
        CompileResult::compile(crate::pipeline::compile::CompileRequest {
            arena: &mut scheduler.arena,
            partition: &mut scheduler.partition,
            root,
            scene,
            damage: frame_damage,
            view: crate::pipeline::compile::CompileView {
                viewport,
                resize_window,
                // The surface's own factor, not the supersample dial: `1px` is `1 / dsf` points.
                density: scale_factor,
            },
        })
    };
    crate::runtime::frame_trace::event(
        "compile",
        format_args!(
            "idle={idle} chunks={} fresh={} cached={} commands={} layers={} materials={}",
            scene.len(),
            scene.iter().filter(|c| c.fresh).count(),
            comp.cached_chunks_reused,
            comp.new_commands_emitted,
            comp.layers_opened,
            comp.surface_draws,
        ),
    );
    (idle, comp, t2.elapsed())
}

/// Runs the frame passes over arena state, emitting the compiled scene and telemetry.
#[tracing::instrument(name = "Engine::frame", skip_all)]
pub fn run_frame_passes(pass: FramePass<'_>) -> (crate::runtime::FrameStats, FrameDiagnostics) {
    let FramePass {
        scheduler,
        root,
        scene,
        width: w,
        height: h,
        frame_counter,
        frame_damage,
        preserved,
        resize_window,
        scale_factor,
        input,
        started,
    } = pass;
    crate::runtime::component_metrics::begin_frame();
    let t_start = started;

    // The clock already ticked in `Engine::frame`, before input dispatch, so
    // queued gestures measure against this frame's own delta. Ticking again
    // here would consume a second delta per frame and starve forced test
    // deltas one frame early.
    //
    // One clock feeds everything time-driven this frame: the reactive tickers that drive
    // userland animation.
    let t_clock0 = std::time::Instant::now();
    // Idle wake bursts: banked time from a gap with no live animation is
    // owed to nobody — spending it would fast-forward the next retarget
    // (up to 12 steps into a fresh segment). Live animation keeps its
    // catch-up (slow frames still converge). Fresh retargets report settled
    // until their first advance, so a toggle out of idle correctly discards.
    let post_dt = advance_clock(scheduler);
    let t_clock = t_clock0.elapsed();
    let t_motion0 = std::time::Instant::now();

    // Boxes whose slot moved glide into it instead of jumping: the builtin FLIP.
    //
    // Advanced *before* layout, and that order is the technique. This frame's
    // decay lands on the offset the last frame left behind, and then layout
    // measures the move it is about to make and seeds the inverse on top — so
    // the first frame after a move draws the box exactly where it was (FLIP's
    // "invert" step) rather than a frame of decay into the glide. Running here
    // also puts the dirty mark in before `commit_frame` drains the outbox, so
    // a still-gliding box reaches this frame's damage list; a mark written
    // after the commit would only be seen next frame.
    {
        let _span = tracing::info_span!("Pass::LayoutMotion").entered();
        let in_flight = crate::pipeline::layout_motion::run_layout_motion(
            &mut scheduler.arena,
            post_dt,
            scale_factor,
        );
        crate::runtime::frame_trace::event("layout_motion", format_args!("in_flight={in_flight}"));
    }
    let t_motion = t_motion0.elapsed();

    let t0 = std::time::Instant::now();
    let mut layout_res = LayoutResult::default();

    // Forget last frame's geometry *before* layout writes this frame's, so a handle read after
    // publication can tell "this frame put it here" from "nothing has measured it yet". Doing it
    // in the other order would leave a stale entry readable for the whole layout pass.
    scheduler.runtime.borrow_mut().begin_geometry_frame();

    // A box the app asked to read as new forgets its motion before placement
    // measures a single origin — `layout::forget(&r)`, queued by the call site
    // because a ref is not an arena.
    crate::layout::forget::drain(&mut scheduler.arena);

    // The session decides whether this pass lands or glides; the tree is told once, because the
    // placement code that seeds motion holds the tree and not the session.
    let landing = scheduler.runtime.borrow_mut().take_landing();
    scheduler.arena.set_landing(landing);

    let mut stats = {
        let _span = tracing::info_span!("Pass::Layout").entered();
        scheduler.commit_frame(Constraints::tight(w as f32, h as f32), &mut layout_res)
    };
    // One layout pass consumes one `layout::transaction` window: the frame after
    // it glides again.
    scheduler.arena.set_landing(false);
    crate::runtime::frame_trace::event(
        "layout",
        format_args!(
            "laid_out={} total_nodes={} recomputed={} cached={}",
            stats.laid_out,
            layout_res.total_nodes,
            layout_res.recomputed_nodes.len(),
            layout_res.cached_nodes.len(),
        ),
    );
    let t_layout = t0.elapsed();

    let t_post_layout0 = std::time::Instant::now();

    // Publish watched geometry after layout and before anything reads it. This is a table rather
    // than signals, so there is no invalidation to reason about: a handle that reads it is asking
    // a question, and the answer cannot dirty anything.
    publish_geometry(scheduler);

    // Client work that has to see this frame's geometry and still reach this frame's transform.
    //
    // Placed after publication and before damage, so a callback that measures sees final boxes
    // and a value it writes is picked up by this frame's compile rather than the next one. The
    // only thing downstream is damage, and a callback cannot dirty a node — it writes signals,
    // which the reactive layer resolves below — so the region computed here is the one this
    // frame's compile will actually use.
    {
        let _probe = crate::runtime::semantic_probe(crate::runtime::Marker::PostLayout);
        let _span = tracing::info_span!("Pass::PostLayout").entered();
        crate::reactive::run_post_layout(&scheduler.runtime, post_dt);
    }
    // Whatever those callbacks wrote into a bound signal is applied here, in the same frame.
    // Without this the value would be picked up next frame, and a FLIP would show the row at its
    // destination for one frame before jumping back to animate.
    let (paint_flags, paint_passes, paint_bindings) = scheduler.drain_paint_after_layout();
    crate::runtime::frame_trace::event("post_layout", format_args!("paint_passes={paint_passes}"));
    // Post-layout callbacks (a FLIP handler, a follow-up write) dirtied paint in this
    // frame; reporting it keeps `FrameStats` honest, so a benchmark explaining a
    // repaint sees the cause instead of a frame that claims nothing changed.
    stats.flags |= paint_flags;
    stats.paint_passes = paint_passes;
    stats.paint_bindings = paint_bindings;
    // Marks recorded while the commit ran (drain, reconcile, layout, and the
    // paint drain above) are already represented through explicit pushes; only
    // between-frame writes may accumulate from here on. See
    // `FrameScheduler::discard_commit_marks`.
    scheduler.discard_commit_marks();

    // A box whose motion is driven by its own travel through the viewport seeks its pose from
    // *this* frame's geometry. Placed here on purpose: after layout measured the box, after the
    // paint drain installed the declared paint (so the pose is the last word on the composite),
    // and before damage, so the mark it leaves covers the frame it changed in. Paint only — the
    // slot is untouched, which is what keeps the progress it is measured by independent of the
    // pose it draws.
    {
        let _span = tracing::info_span!("Pass::ScrollTimeline").entered();
        crate::runtime::scroll_timeline_step::run_scroll_timeline_step(scheduler, h as f32);
    }

    let t_post_layout = t_post_layout0.elapsed();

    let damage = damage_pass(DamageInput {
        scheduler,
        root,
        frame_damage,
        laid_out: stats.laid_out,
        scale_factor,
    });
    let t_spatial = damage.elapsed;
    stats.damage_nodes = damage.visited;

    // [STAGE0 #19] Idle skip: no layout, no damage, past first frame → reuse scene. Content settle
    // backstop: a frame mid-glide cannot advance while compilation pauses, so unsettled content
    // repaints its bounds rather than freezing mid-nudge; the glide converges, then idle stays idle.
    let idle = compute_idle(scheduler, frame_damage, frame_counter, stats.laid_out);
    let (_, comp, t_compile) = compile_pass(CompileInput {
        scheduler,
        root,
        scene,
        frame_damage,
        viewport: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(w as f32)
            .height(h as f32)
            .build(),
        resize_window,
        scale_factor,
        idle,
    });

    let diag = build_diagnostics(DiagnosticsInput {
        frame_counter,
        spans: StageSpans { input },
        timings: (
            t_start,
            t_clock,
            t_motion,
            t_layout,
            t_post_layout,
            t_spatial,
            t_compile,
        ),
        stats,
        paint_passes,
        layout: &layout_res,
        frame_damage,
        preserved,
        removed: damage.removed,
        comp: &comp,
        scene,
    });

    (stats, diag)
}
