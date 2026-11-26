// Single responsibility: Orchestrates the per-frame pass sequence: layout, damage, compile, and bounds commit.

use crate::foundation::{Constraints, DamageRegion, ResolvedRect};
use crate::layout::LayoutResult;
use crate::pipeline::{commit_painted_bounds, CompileResult, DamageOptions, DamagePlan};
use crate::runtime::scheduler::FrameScheduler;
use crate::runtime::{
    CompileDiagnostics, FrameDiagnostics, FrameTimings, InvalidationDiagnostics, LayoutDiagnostics,
    SpatialDiagnostics,
};
use crate::scene::Scene;
use crate::tree::NodeId;

/// Runs the frame passes over arena state, emitting the compiled scene and telemetry.
#[tracing::instrument(name = "Engine::frame", skip_all)]
#[allow(clippy::too_many_arguments)]
pub fn run_frame_passes(
    scheduler: &mut FrameScheduler,
    root: NodeId,
    scene: &mut Scene,
    w: u32,
    h: u32,
    frame_counter: u64,
    frame_damage: &mut DamageRegion,
    preserved: Option<ResolvedRect>,
    resize_window: bool,
    scale_factor: f32,
) -> (crate::runtime::FrameStats, FrameDiagnostics) {
    crate::runtime::component_metrics::begin_frame();
    let t_start = std::time::Instant::now();

    // The clock already ticked in `Engine::frame`, before input dispatch, so
    // queued gestures measure against this frame's own delta. Ticking again
    // here would consume a second delta per frame and starve forced test
    // deltas one frame early.
    //
    // One clock feeds everything time-driven this frame: the reactive tickers that drive
    // userland animation.
    let t_react0 = std::time::Instant::now();
    // Idle wake bursts: banked time from a gap with no live animation is
    // owed to nobody — spending it would fast-forward the next retarget
    // (up to 12 steps into a fresh segment). Live animation keeps its
    // catch-up (slow frames still converge). Fresh retargets report settled
    // until their first advance, so a toggle out of idle correctly discards.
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
    // Total time the tickers were given this frame. The post-layout phase instead gets the
    // frame's own scaled delta, so work that lives there (FLIP spring integration, scroll
    // resolution) advances on every present rather than only on whole-quantum frames. Tickers
    // stay quantized for determinism; a zero-step frame would otherwise publish a duplicate
    // scene, which reads as a freeze whenever nothing event-driven (e.g. pointer motion) is
    // masking it.
    //
    // Exception: a frame whose own delta is exactly zero (frozen clock) still honors the
    // tickers' quantum — that is the F8-freeze/`.`-step workflow advancing one quantum
    // while stopped. Without this, post-layout work would ignore single-steps while
    // ticker work obeys them, and a frozen FLIP would never move under inspection.
    let render_dt = scheduler.clock.last_delta();
    let ticked = step * steps as f32;
    let post_dt = if render_dt > 0.0 { render_dt } else { ticked };
    if steps == 0 {
        // Poll the tickers with no time passing. Adopting a new target is not a function of
        // elapsed time, so a frame too short to advance the clock still has to let a ticker
        // notice that its target moved. Without this, an animation triggered while time is
        // slowed or frozen is never observed as started, the engine reports itself idle, and
        // the animation simply never begins.
        let _probe = crate::runtime::semantic_probe(crate::runtime::Marker::TickerAdvance);
        crate::reactive::tick(&scheduler.runtime, 0.0);
    }

    let t0 = std::time::Instant::now();
    let mut layout_res = LayoutResult::default();

    // Forget last frame's geometry *before* layout writes this frame's, so a handle read after
    // publication can tell "this frame put it here" from "nothing has measured it yet". Doing it
    // in the other order would leave a stale entry readable for the whole layout pass.
    scheduler.runtime.borrow_mut().begin_geometry_frame();

    let stats = {
        let _span = tracing::info_span!("Pass::Layout").entered();
        scheduler.commit_frame(Constraints::tight(w as f32, h as f32), &mut layout_res)
    };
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

    // Publish watched geometry after layout and before anything reads it. This is a table rather
    // than signals, so there is no invalidation to reason about: a handle that reads it is asking
    // a question, and the answer cannot dirty anything.
    if scheduler.runtime.borrow().geometry_watched() {
        let watched = scheduler.runtime.borrow().watched_geometry();
        let snapshot = scheduler.runtime.borrow().snapshot().clone();
        // The runtime hands back opaque packed identities; unpacking restores the
        // generational ids so publication still skips stale (purged/reused) nodes.
        let watched: Vec<NodeId> = watched.iter().map(|&p| NodeId::unpack(p)).collect();
        scheduler
            .arena
            .publish_watched(&watched, |index, rect| snapshot.put(index, rect));
    }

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
    let t_react = t_react0.elapsed();

    // Whatever those callbacks wrote into a bound signal is applied here, in the same frame.
    // Without this the value would be picked up next frame, and a FLIP would show the row at its
    // destination for one frame before jumping back to animate.
    let (paint_flags, paint_passes) = scheduler.drain_paint_after_layout();
    crate::runtime::frame_trace::event("post_layout", format_args!("paint_passes={paint_passes}"));
    let _ = paint_flags;
    // Marks recorded while the commit ran (drain, reconcile, layout, and the
    // paint drain above) are already represented through explicit pushes; only
    // between-frame writes may accumulate from here on. See
    // `FrameScheduler::discard_commit_marks`.
    scheduler.discard_commit_marks();

    let t1 = std::time::Instant::now();
    let removed = scheduler.arena.drain_removed_damage();
    // Epoch bump before damage: layout placements and post-layout paint
    // drains may have moved geometry without invalidating per-node, so every
    // absolute-transform query from here on re-walks once and memoizes for
    // the rest of the frame (damage → compile → spatial queries). O(1).
    scheduler.arena.bump_tx_frame();
    let _plan = {
        let _span = tracing::info_span!("Pass::Damage").entered();
        let plan = DamagePlan::compute(
            &mut scheduler.arena,
            root,
            removed.clone(),
            &scheduler.dirty_nodes_this_frame,
            DamageOptions {
                laid_out: stats.laid_out,
                scale_factor,
            },
        );
        for rect in plan.region.rects() {
            frame_damage.push(*rect);
        }
        // Scroll shifts travel with the damage they were computed with: the
        // raster blit reads them from this same region. Rect unions
        // downstream (swapchain age) move rects only, so a shift never leaks
        // into another frame.
        for shift in plan.region.scroll_shifts() {
            frame_damage.push_scroll_shift(shift.clip, shift.delta);
        }
        // NOTE: no preserved-rect carve-out here, deliberately. A previous
        // revision subtracted the preserved overlap ("copied verbatim by the
        // present path"), which is true of the *renderer's* persistent canvas
        // (renderer.resize copies old pixels) but NOT of the *surface* buffer:
        // resize reallocates it, so its validity is governed solely by the
        // swapchain age, and a stale nonzero age leaves the "preserved"
        // region unpainted (tear). Engine::resize already pushes the full new
        // viewport; subtracting the overlap back out re-opens the hole.
        // `preserved` survives below for diagnostics only.
        plan
    };
    crate::runtime::frame_trace::event(
        "damage",
        format_args!(
            "rects={:?} shifts={:?}",
            frame_damage.rects(),
            frame_damage.scroll_shifts(),
        ),
    );
    let t_spatial = t1.elapsed();

    let viewport = ResolvedRect::new(0.0, 0.0, w as f32, h as f32);
    let t2 = std::time::Instant::now();
    // [STAGE0 #19] Idle skip: no layout, no damage, past first frame → reuse scene.
    // Content settle backstop: runs mid-glide cannot advance while compilation
    // pauses, so an otherwise-idle frame with unsettled content repaints their
    // bounds instead of freezing them mid-nudge. Bounded: the glide
    // converges in a frame or two, then idle stays idle.
    let mut idle = frame_counter > 0 && !stats.laid_out && frame_damage.is_empty();
    if idle {
        let mut settling = false;
        for rect in scheduler.arena.unsettled_content_bounds() {
            frame_damage.push(rect);
            settling = true;
        }
        idle = !settling;
    }
    let comp = if idle {
        CompileResult {
            new_commands_emitted: 0,
            cached_chunks_reused: scene.chunks.len(),
            stacking_contexts_count: 0,
            context_bounds: Vec::new(),
            layers_opened: 0,
            surface_draws: 0,
        }
    } else {
        let _span = tracing::info_span!("Pass::Compile").entered();
        CompileResult::compile(
            &mut scheduler.arena,
            root,
            scene,
            frame_damage,
            crate::pipeline::compile::CompileView {
                viewport,
                resize_window,
            },
        )
    };
    crate::runtime::frame_trace::event(
        "compile",
        format_args!(
            "idle={idle} chunks={} fresh={} cached={} commands={} layers={} materials={}",
            scene.chunks.len(),
            scene.chunks.iter().filter(|c| c.fresh).count(),
            comp.cached_chunks_reused,
            comp.new_commands_emitted,
            comp.layers_opened,
            comp.surface_draws,
        ),
    );
    let t_compile = t2.elapsed();

    if stats.laid_out || !frame_damage.is_empty() {
        commit_painted_bounds(&mut scheduler.arena, root);
    }
    crate::runtime::frame_trace::event("bounds", format_args!("committed"));

    let diag = FrameDiagnostics {
        frame_index: frame_counter,
        presented: false,
        timings: FrameTimings {
            total: t_start.elapsed(),
            reactivity: t_react,
            layout: t_layout,
            spatial: t_spatial,
            compile: t_compile,
            raster: std::time::Duration::ZERO,
            present: std::time::Duration::ZERO,
            present_interval: None,
        },
        invalidation: InvalidationDiagnostics {
            flags: stats.flags,
            nodes_dirtied: stats.nodes_dirtied,
            drain_passes: stats.drain_passes,
            paint_passes,
        },
        layout: LayoutDiagnostics {
            recomputed_nodes: layout_res.recomputed_nodes,
            cached_nodes: layout_res.cached_nodes,
            boundary_nodes: layout_res.boundary_nodes,
            total_nodes: layout_res.total_nodes,
            laid_out: stats.laid_out,
        },
        spatial: SpatialDiagnostics {
            damaged_rects: frame_damage.rects().iter().copied().collect(),
            removed_rects: removed,
            preserved_canvas_rect: preserved,
        },
        compile: CompileDiagnostics {
            chunks_emitted: scene.chunks.len(),
            cached_chunks: comp.cached_chunks_reused,
            stacking_contexts: comp.stacking_contexts_count,
            commands_emitted: comp.new_commands_emitted,
            context_bounds: comp.context_bounds,
            layers_opened: comp.layers_opened,
            surface_draws: comp.surface_draws,
        },
        renderer: Default::default(),
        sink: crate::scene::sink_ignored_counts(),
        component_builds: crate::runtime::component_metrics::finish_frame(),
    };

    (stats, diag)
}
