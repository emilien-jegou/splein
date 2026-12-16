// Responsibility: One frame — the order of its sections (drain, input, passes, report) and the
// boundaries that decide what a panic in one of them does to the next.

use super::imports::*;

use super::Engine;

/// Inputs captured at frame start that the pass and finish sections need.
struct FrameContext {
    w: u32,
    h: u32,
    #[cfg(feature = "hot-reload")]
    pending_report: Option<ReloadReport>,
}

impl Engine {
    /// Runs the frame passes, committing bounds and compiling the display list scene.
    ///
    /// A panicking pass does not propagate: the boundary catches it, keeps the
    /// last good scene (callers present what `scene()` still holds), records
    /// the error for [`Engine::last_frame_error`], and schedules a full
    /// repaint so the next clean frame redraws from a consistent tree. The
    /// scene may be half-rebuilt at the catch point — presenting it would
    /// flash a partial frame, so callers should skip presenting a frame whose
    /// report follows an error. `RefCell`-based runtime state is not poisoned
    /// by unwinds, and no `borrow_mut` is held across the boundary: the
    /// `&mut` scheduler reborrow ends as the stack unwinds.
    #[tracing::instrument(skip_all, fields(w = self.presentation.logical_size.0, h = self.presentation.logical_size.1))]
    pub fn frame(&mut self) -> FrameReport {
        // No mutable borrow may be held across this boundary: a component body that
        // panics while one is held would poison every later frame with
        // `BorrowMutError`. Debug-only tripwire; release pays nothing.
        debug_assert!(
            self.scheduler.runtime.try_borrow_mut().is_ok(),
            "runtime mutably borrowed across frame boundary"
        );
        // Ambient for everything a frame runs: tickers, effects, post-layout
        // callbacks, scheduler rebuilds, and component bodies. Nested guards
        // (dispatch pushes its own below) resolve to the same runtime.
        // The frame starts here: everything below is inside `timings.total`, including the input
        // section that runs before any pass.
        let started = std::time::Instant::now();
        let _ambient = crate::reactive::ambient_guard(&self.runtime());
        let _run = crate::runtime::incident::RunScope::new(self.run);
        self.frame_counter = self.frame_counter.wrapping_add(1);
        let _frame_trace = crate::runtime::frame_trace::enter(self.frame_counter);
        let _frame_profile = crate::runtime::frame_profile::enter(self.frame_counter);

        self.drain_clipboard_queue();
        let context = self.begin_frame();
        // The hook narrates the panic and files the incident; this arm only
        // decides what the frame does next.
        //
        // Timed because it is the one section of the frame that no pass covers: the clock tick,
        // the presence step, the event dispatch and the task pump all happen here, and a handler
        // that costs a tenth of the frame used to be visible only as a total.
        let t_input = started;
        if let Err(incident) = crate::runtime::panic::boundary("input", || {
            self.pump_input_and_damage();
        }) {
            let msg = incident.message;
            self.last_frame_error = Some(msg);
            self.presentation.pending_damage.push(
                ResolvedRect::builder()
                    .x(0.0)
                    .y(0.0)
                    .width(context.w as f32)
                    .height(context.h as f32)
                    .build(),
            );
            return self.finish_frame(context, Default::default(), Default::default());
        }
        let input = t_input.elapsed();
        let (stats, diagnostics) = self.run_passes(&context, input, started);
        self.finish_frame(context, stats, diagnostics)
    }

    /// Frame inputs that outlive the pass section.
    fn begin_frame(&mut self) -> FrameContext {
        let (w, h) = self.presentation.logical_size;
        crate::runtime::frame_trace::event("frame.begin", format_args!("size={}x{}", w, h));
        // Age the resize window once per frame (see resize()).
        self.scheduler.arena.tick_resize_window();
        // Hot-reload rebuilds land before anything else: the new tree is reconciled first,
        // so this frame's tick, input, react, and layout passes all see it at once. A
        // returned report is completed from the pass stats below and recorded there.
        #[cfg(feature = "hot-reload")]
        let pending_report = self.drain_hot_reload();
        FrameContext {
            w,
            h,
            #[cfg(feature = "hot-reload")]
            pending_report,
        }
    }

    /// Advances the clock, dispatches queued input, and seeds frame damage.
    fn pump_input_and_damage(&mut self) {
        // The clock ticks before input dispatch, so queued events advance
        // against this frame's own deltas: pointer velocity measures the
        // frame it arrives in, and the click burst sees an idle stretch in
        // full on the very first frame back rather than one frame late.
        // Presence: leavers advance on the same clock tick the frame consumed,
        // so a removed node's exit lands in this frame's layout and paint.
        let dt = self.scheduler.clock.tick();
        crate::runtime::presence_step::run_presence_step(&mut self.scheduler, dt);
        crate::runtime::frame_trace::event("tick", format_args!("complete"));
        // Pointer handlers run before any pass so a write they make is picked up by this
        // frame's layout and damage, rather than landing one frame late.
        self.dispatch_queued_events();
        // Task results land after input handlers and before layout: a handler
        // that spawned work sees it applied by the next frame, and results that
        // arrived between frames are visible before this frame's tree compiles.
        crate::reactive::pump_tasks(&self.runtime());
        crate::runtime::frame_trace::event("input", format_args!("dispatch complete"));
        self.presentation.begin_frame_damage();
    }

    fn run_passes(
        &mut self,
        context: &FrameContext,
        input: std::time::Duration,
        started: std::time::Instant,
    ) -> (FrameStats, FrameDiagnostics) {
        let root = self.scheduler.root;
        let resize_window = self.scheduler.arena.resize_window_active();
        let outcome = crate::runtime::panic::boundary("frame", || {
            run_frame_passes(FramePass {
                scheduler: &mut self.scheduler,
                root,
                scene: &mut self.presentation.scene,
                width: context.w,
                height: context.h,
                frame_counter: self.frame_counter,
                frame_damage: &mut self.presentation.damage,
                preserved: self.presentation.pending_preserved_canvas_rect.take(),
                resize_window,
                scale_factor: self.presentation.scale_factor,
                input,
                started,
            })
        });
        match outcome {
            Ok(ok) => {
                self.last_frame_error = None;
                ok
            }
            Err(incident) => {
                // Visibility is the hook's job: it narrates the first occurrence of
                // every distinct failure, with its location and stack, and the
                // registry counts the repeats. This arm only decides the aftermath.
                let msg = incident.message;
                self.last_frame_error = Some(msg);
                // The tree may hold partial pass state; repaint everything
                // next frame so recovery starts from a consistent tree.
                self.presentation.pending_damage.push(
                    ResolvedRect::builder()
                        .x(0.0)
                        .y(0.0)
                        .width(context.w as f32)
                        .height(context.h as f32)
                        .build(),
                );
                Default::default()
            }
        }
    }

    fn finish_frame(
        &mut self,
        context: FrameContext,
        stats: FrameStats,
        mut diagnostics: FrameDiagnostics,
    ) -> FrameReport {
        // The two gauges a pass section cannot see, read here because this is where the frame ends:
        // the reconciler's stack (hot-reload rebuilt before any pass, and every drain rebuilds
        // inside one) and the input queues, which drained before the first pass.
        diagnostics.invalidation.reconcile_depth =
            crate::dsl::reconcile_depth::take_peak_depth();
        diagnostics.input_events = self.input.take_dispatched();
        diagnostics.input_wait = self.input.take_waited();
        crate::runtime::frame_trace::event(
            "frame.report",
            format_args!(
                "damage_rects={} scene_chunks={} new_commands={} cached_chunks={} error={}",
                diagnostics.spatial.damaged_rects.len(),
                diagnostics.compile.chunks_emitted,
                diagnostics.compile.commands_emitted,
                diagnostics.compile.cached_chunks,
                self.last_frame_error.is_some(),
            ),
        );
        // A failed hot-reload rebuild stages its error here so it survives the clean pass
        // above and stays visible for exactly one presented frame.
        #[cfg(feature = "hot-reload")]
        if let Some(msg) = self.staged_reload_error.take() {
            self.last_frame_error = Some(msg);
        }
        // A panic inside the passes must not have leaked a borrow: fail fast in debug
        // tests instead of cascading `BorrowMutError` through later frames.
        debug_assert!(
            self.scheduler.runtime.try_borrow_mut().is_ok(),
            "frame passes leaked a runtime borrow across unwind"
        );
        // Without the loop there is no report to complete, so the frame's context is
        // entirely spent by the pass section.
        #[cfg(not(feature = "hot-reload"))]
        let _ = context;
        #[cfg(feature = "hot-reload")]
        if let Some(mut report) = context.pending_report {
            if self.last_frame_error.is_none() {
                report.laid_out = stats.laid_out;
                report.nodes_dirtied = stats.nodes_dirtied;
                report.damage_rects = diagnostics.spatial.damaged_rects.len();
            }
            tracing::info!(
                "riode: hot-reload frame [{}] laid_out={} dirtied={} damage={} \
                 new_cmds={} cached_chunks={} layers={} mat_draws={} in {:.1}ms{}",
                report.reloaded.join(","),
                report.laid_out,
                report.nodes_dirtied,
                report.damage_rects,
                diagnostics.compile.commands_emitted,
                diagnostics.compile.cached_chunks,
                diagnostics.compile.layers_opened,
                diagnostics.compile.surface_draws,
                report.duration.as_secs_f64() * 1000.0,
                report
                    .error
                    .as_deref()
                    .map(|e| format!(" error={e}"))
                    .unwrap_or_default(),
            );
            self.hot_reload.record_report(&report);
        }

        FrameReport { stats, diagnostics }
    }
}
