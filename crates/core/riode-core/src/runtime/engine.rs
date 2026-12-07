// Single responsibility: Encapsulated UI engine orchestrating layout, scene compilation, and invalidations.

use std::cell::RefCell;
use std::rc::Rc;
#[cfg(feature = "hot-reload")]
use std::time::Duration;

use crate::dsl::element::Element;
use crate::dsl::reconciler::reconcile;
use crate::dsl::reconciler::{replace_child, ChildSlot};
use crate::dsl::IntoElement;
use crate::foundation::{Color, DamageRegion, Key, Point, ResolvedRect, Transform};
#[cfg(feature = "hot-reload")]
use crate::hot_reload::{HotReload, HotReloadStats, ReloadReport, SharedFactory};
use crate::input::selection::ContentSpan;
use crate::input::{
    Composition, CursorIcon, KeyEvent, PointerEvent, PointerOutcome, WheelInfo,
};
use crate::reactive::{Cx, ReactiveRuntime, Signal};
use crate::runtime::diagnostics::EngineDiagnostics;
use crate::runtime::frame::{run_frame_passes, FramePass};
use crate::runtime::node_query::NodeQuery;
use crate::runtime::pointer_input::PointerInput;
use crate::runtime::scheduler::{FrameScheduler, FrameStats};
use crate::runtime::{FrameDiagnostics, FrameReport};
use crate::scene::Scene;
use crate::tree::TreeArena;
use crate::tree::{DirtyFlags, NodeId, SubscriberRouter};

/// Single-point facade managing the UI tree, reactive runtime, and scene compilation.
pub struct Engine {
    scheduler: FrameScheduler,
    scene: Scene,
    logical_size: (u32, u32),
    background: Color,
    damage: DamageRegion,
    pending_damage: DamageRegion,
    frame_counter: u64,
    /// This engine's identity in the incident registry. Every boundary this engine
    /// runs tags its incident with it, so [`Self::incidents`] answers about *this*
    /// engine instead of the process.
    run: u64,
    /// Device pixel ratio of the presentation window. Layout runs in logical
    /// pixels; backends scale by this. Damage decisions that must match a
    /// device-space blit (scroll shifts) need it too.
    scale_factor: f32,
    /// Scene chunk count at the end of the last compiled frame. Extension
    /// overlay chunks are appended after that; truncating to this mark keeps
    /// idle frames from accumulating stale overlay copies.
    overlay_base: usize,
    pending_preserved_canvas_rect: Option<ResolvedRect>,
    /// Pointer routing: hit resolution, press capture, gesture recognition, and the queue
    /// of events waiting for the next frame.
    pointer: PointerInput,
    /// Key presses waiting for the next frame, drained after pointer events so a
    /// press that moves focus lands before the key that uses it.
    queued_keys: Vec<KeyEvent>,
    queued_compositions: Vec<Composition>,
    queued_pastes: Vec<Option<String>>,
    /// Wheel scrolls waiting for the next frame, drained with the keys.
    queued_wheels: Vec<WheelInfo>,
    /// Panic message from the last frame that unwound, if any. Set when the
    /// frame boundary catches a panic (binding eval, ticker, paint); cleared
    /// on the next clean frame. Surfaces in the HUD and survives for
    /// hot-reload loops to display. Surviving a frame is the point: a bad
    /// literal or a buggy handler drops one frame, never the app.
    last_frame_error: Option<String>,
    /// Hot-reload orchestrator: queued rebuilds, component registry, file watcher.
    ///
    /// Dormant until used — with no factory and nothing queued, the per-frame drain is a
    /// flag check. See [`crate::hot_reload`]. Absent without the `hot-reload` feature: a
    /// shipped app has nothing to swap in, so it carries no watcher and no factory slot.
    #[cfg(feature = "hot-reload")]
    hot_reload: HotReload,
    /// Hot-reload failure staged for the end of the frame.
    ///
    /// A failed rebuild must stay visible in [`Self::last_frame_error`] for a full frame:
    /// recording it in the drain and letting the pass below clear it would hide it inside
    /// the same `frame()` call. Applied after the pass outcome so it wins over the clean
    /// slate, then clears on the next clean frame like any other frame error.
    #[cfg(feature = "hot-reload")]
    staged_reload_error: Option<String>,
}

/// Inputs captured at frame start that the pass and finish sections need.
struct FrameContext {
    w: u32,
    h: u32,
    #[cfg(feature = "hot-reload")]
    pending_report: Option<ReloadReport>,
}

/// The engine's own teardown, behind a boundary.
///
/// Destroying the tree runs code the framework does not own: handler drops,
/// per-node cleanups, cancel-token hooks, and the hot-reload watcher thread. A
/// panic there would abort the process on the way out — after a whole session of
/// surviving panics — so the destruction happens inside a boundary, which files
/// the incident and lets the rest of the drop finish.
///
/// Limit worth knowing: if a *second* cleanup panics while the first is
/// unwinding, Rust aborts by definition. One bad cleanup survives; two at once
/// cannot.
impl Drop for Engine {
    fn drop(&mut self) {
        let arena = std::mem::take(&mut self.scheduler.arena);
        let router = std::mem::take(&mut self.scheduler.router);
        #[cfg(feature = "hot-reload")]
        let reload = std::mem::take(&mut self.hot_reload);
        drop(super::panic::boundary("teardown", move || {
            drop((arena, router));
            // The watcher's thread and the factory's closures are what make teardown
            // worth a boundary at all; a shipped build has neither.
            #[cfg(feature = "hot-reload")]
            drop(reload);
        }));
    }
}

impl Engine {
    /// Creates an engine instance configured with an existing reactive runtime.
    pub fn with_runtime(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        root: Element,
        width: u32,
        height: u32,
    ) -> Self {
        // The initial reconcile runs builders, which may read captured signals.
        let _ambient = crate::reactive::ambient_guard(&runtime);
        let (mut arena, mut router) = (TreeArena::new(), SubscriberRouter::new());
        let root_key = root.key();
        // Join-only when the caller opened a build window (AppConfig::run spans the
        // factory and this reconcile under one generation); otherwise open and commit
        // our own, so the initial tree's registrations are sweepable by later reloads.
        // Standalone use with no window behaves exactly as before (untracked).
        let joined = runtime.borrow().build_window_open();
        if !joined {
            runtime.borrow_mut().begin_build_window();
        }
        let root_id = {
            let mut ctx = crate::dsl::ReconcileCtx::new(&runtime, &mut arena, &mut router);
            reconcile(&mut ctx, None, root)
        };
        if !joined {
            runtime.borrow_mut().end_build_window(true);
        }
        // The root's key has to be registered here as well as on re-mount, or a keyed root
        // would be unreachable from every key-based lookup while its own subtree worked.
        arena.bind_key(root_key, root_id);
        let engine = Self {
            scheduler: FrameScheduler::new(arena, router, runtime, root_id),
            scene: Scene::new(),
            logical_size: (width.max(1), height.max(1)),
            background: Color::WHITE,
            damage: DamageRegion::new(),
            pending_damage: DamageRegion::new(),
            frame_counter: 0,
            run: {
                static NEXT_RUN: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(1);
                NEXT_RUN.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            },
            scale_factor: 1.0,
            overlay_base: 0,
            pending_preserved_canvas_rect: None,
            pointer: PointerInput::new(),
            queued_keys: Vec::new(),
            queued_compositions: Vec::new(),
            queued_pastes: Vec::new(),
            queued_wheels: Vec::new(),
            last_frame_error: None,
            #[cfg(feature = "hot-reload")]
            hot_reload: HotReload::new(),
            #[cfg(feature = "hot-reload")]
            staged_reload_error: None,
        };
        // The window exists before the first frame, so a view's first build already reads it.
        engine.publish_viewport();
        // Every boundary from here on can attribute what it catches: the hook
        // supplies the panic's own location and stack, once per distinct failure.
        super::panic::install();
        engine
    }

    /// Constructs an engine instance with a fresh reactive runtime.
    pub fn new(root_element: Element, width: u32, height: u32) -> Self {
        Self::with_runtime(
            Rc::new(RefCell::new(ReactiveRuntime::new())),
            root_element,
            width,
            height,
        )
    }

    pub fn headless(width: u32, height: u32) -> Self {
        Self::new(Element::empty(), width, height)
    }

    /// Mounts a declarative element as the root of the UI tree.
    pub fn mount(&mut self, element: impl IntoElement) {
        self.set_root(element.into_element());
    }

    /// Allocates a reactive signal bound to this engine instance.
    pub fn signal<T: Clone + 'static>(&self, initial: T) -> Signal<T> {
        Signal::new(self.runtime(), initial)
    }

    /// Current logical resolution dimensions in pixels.
    #[inline(always)]
    pub fn logical_size(&self) -> (u32, u32) {
        self.logical_size
    }

    /// Hands a queued `clip.write(…)` to the router, which is what syncs it to the OS.
    ///
    /// Before the frame's own input, so a copy the view asked for last frame is already in the
    /// clipboard when this frame's paste handler runs.
    fn drain_clipboard_queue(&mut self) {
        let queued = { self.scheduler.runtime.borrow_mut().take_clipboard() };
        if let Some(text) = queued {
            self.pointer.router_mut().set_clipboard(text);
        }
    }

    /// Tells the runtime what window it is laying out in, so `use_window_size()` answers.
    ///
    /// The write happens after the borrow: a `Signal::write` re-enters the runtime, so setting the
    /// value inside `note_viewport`'s borrow would panic on the first resize.
    fn publish_viewport(&self) {
        let (w, h) = self.logical_size;
        let viewport = crate::foundation::Viewport::new(w as f32, h as f32, self.scale_factor);
        let signal = { self.scheduler.runtime.borrow_mut().note_viewport(viewport) };
        if let Some(signal) = signal {
            signal.set(viewport);
        }
    }

    /// Frame ID that the next call to [`Engine::frame`] will produce.
    #[doc(hidden)]
    pub fn next_frame_index(&self) -> u64 {
        self.frame_counter.wrapping_add(1)
    }

    /// Configures the base background clear color.
    pub fn set_background(&mut self, color: Color) {
        if self.background != color {
            self.background = color;
            // The persistent canvas keeps undamaged pixels; a new background
            // must repaint every pixel or the change only shows where content
            // happens to change later.
            let (w, h) = self.logical_size;
            self.pending_damage
                .push(ResolvedRect::new(0.0, 0.0, w as f32, h as f32));
        }
    }

    /// Sets the window device pixel ratio used by the active backend.
    ///
    /// The engine itself lays out in logical pixels; this is only consumed by
    /// damage decisions that have to agree with device-space backend work.
    pub fn set_scale_factor(&mut self, scale_factor: f32) {
        let next = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };
        if (next - self.scale_factor).abs() > f32::EPSILON {
            self.scale_factor = next;
            // Publish it: element builders size intrinsic assets from it, and they run
            // with no engine handle in scope.
            crate::foundation::set_scale_factor(next);
            self.publish_viewport();
            // Cached device-space geometry and the retained canvas are stale
            // at the new ratio.
            let (w, h) = self.logical_size;
            self.pending_damage
                .push(ResolvedRect::new(0.0, 0.0, w as f32, h as f32));
        }
    }

    /// The window device pixel ratio last reported by the platform.
    #[inline(always)]
    pub fn scale_factor(&self) -> f32 {
        self.scale_factor
    }

    /// Drops overlay chunks injected by extensions in the previous frame.
    ///
    /// Idle frames reuse the compiled scene instead of recompiling it, so
    /// without this an overlay appended every present would accumulate
    /// duplicate (and possibly stale) copies.
    pub fn begin_overlay(&mut self) {
        let base = self.overlay_base.min(self.scene.chunks.len());
        self.scene.chunks.truncate(base);
    }

    /// Current background clear color.
    #[inline(always)]
    pub fn background(&self) -> Color {
        self.background
    }

    /// Accesses the compiled display list scene from the most recent frame.
    #[inline(always)]
    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// Mutably accesses the scene so extensions can inject overlay chunks.
    #[inline(always)]
    pub fn scene_mut(&mut self) -> &mut Scene {
        &mut self.scene
    }

    /// Resizes engine viewport dimensions and records perimeter damage.
    ///
    /// A resize pushes the FULL new viewport as damage, not just the exposed
    /// strips. Resizing reallocates the backend surface, so no previously
    /// presented pixel can be trusted — a fresh buffer's validity is governed
    /// solely by the swapchain age, and a stale nonzero age would leave the
    /// "preserved" region unpainted (tear). One full repaint per resize event
    /// is the only safe assumption. This mirrors the backends' own convention
    /// (`WaylandBackend::needs_full`, vello's present-unconditionally-after-
    /// reconfigure) at the engine level so every present path agrees.
    /// `pending_preserved_canvas_rect` still reports the reusable overlap for
    /// diagnostics and for the renderer's canvas-pixel preservation, which is
    /// a separate concern from surface-buffer validity.
    pub fn resize(&mut self, width: u32, height: u32) {
        let (nw, nh) = (width.max(1), height.max(1));
        if self.logical_size == (nw, nh) {
            return;
        }
        let (ow, oh) = self.logical_size;
        self.logical_size = (nw, nh);
        self.publish_viewport();
        // A size change starts the resize window: content measures against
        // nearby widths for the next few frames, during which nearby-bucket
        // reuse replaces cold reshapes.
        self.scheduler.arena.note_viewport_resize();
        self.pending_preserved_canvas_rect = Some(ResolvedRect::new(
            0.0,
            0.0,
            ow.min(nw) as f32,
            oh.min(nh) as f32,
        ));
        self.pending_damage
            .push(ResolvedRect::new(0.0, 0.0, nw as f32, nh as f32));
    }

    /// Marks the full viewport damaged on the next frame without resizing.
    ///
    /// For presentation backends with retained canvases (a fresh backend
    /// after an engine/backend swap, a reconfigured surface): their pixels
    /// are undefined, so the next frame must repaint everything rather than
    /// only the incremental damage ring. Idempotent and cheap (one frame).
    pub fn request_full_repaint(&mut self) {
        let (w, h) = self.logical_size;
        self.pending_damage
            .push(ResolvedRect::new(0.0, 0.0, w as f32, h as f32));
    }

    /// Replaces the declarative root node and marks layout dirty.
    ///
    /// A panicking rebuild does not propagate either: the old root is kept,
    /// the error is logged (and visible via [`Engine::last_frame_error`]),
    /// and a full repaint is scheduled. This is the remount half of the
    /// hot-reload story — `frame()` is the per-frame half.
    pub fn set_root(&mut self, element: Element) {
        let _ambient = crate::reactive::ambient_guard(&self.runtime());
        let key = element.key();
        // Join-only when a window is already open (reload drain, demo switch); otherwise
        // open and commit our own so remount registrations are sweepable by later reloads.
        // A panicking reconcile closes without committing (drops its partials).
        let joined = self.scheduler.runtime.borrow().build_window_open();
        crate::runtime::frame_trace::event(
            "reload.set_root",
            format_args!("stage=begin joined={joined} key={key:?}"),
        );
        if !joined {
            self.scheduler.runtime.borrow_mut().begin_build_window();
        }
        let outcome = super::panic::boundary("set_root", || {
            crate::runtime::frame_trace::event(
                "reload.reconcile",
                format_args!("stage=begin key={key:?}"),
            );
            let mut ctx = crate::dsl::ReconcileCtx::new(
                &self.scheduler.runtime,
                &mut self.scheduler.arena,
                &mut self.scheduler.router,
            );
            reconcile(&mut ctx, Some(self.scheduler.root), element)
        });
        crate::runtime::frame_trace::event(
            "reload.reconcile",
            format_args!("stage=end ok={}", outcome.is_ok()),
        );
        match outcome {
            Ok(root) => {
                if !joined {
                    self.scheduler.runtime.borrow_mut().end_build_window(true);
                }
                self.scheduler.arena.bind_key(key, root);
                self.scheduler.root = root;
                self.scheduler.arena.mark_dirty(root, DirtyFlags::LAYOUT);
                self.scheduler.dirty_nodes_this_frame.push(root);
            }
            Err(incident) => {
                if !joined {
                    self.scheduler.runtime.borrow_mut().end_build_window(false);
                }
                let msg = incident.message;
                tracing::error!("riode: set_root panicked ({msg}); keeping previous root");
                self.last_frame_error = Some(msg);
                let (w, h) = self.logical_size;
                self.pending_damage
                    .push(ResolvedRect::new(0.0, 0.0, w as f32, h as f32));
            }
        }
    }

    /// Replaces the whole UI tree for demo/route switching.
    ///
    /// Hot-reload remounts (`set_root`) preserve hook state and tickers on
    /// purpose; a demo switch must not: the old tree's clocks, timers and
    /// memoized signals belong to a UI that no longer exists.
    ///
    /// Two-phase by necessity: component bodies run (and register tickers)
    /// while the replacement tree is *built*, so the epoch bump and hook
    /// clear happen in [`Self::prepare_switch`] *before* building, and this
    /// commits the built tree after. Bumping after the build would retire
    /// the new tree's own just-registered tickers (frozen animation).
    /// Demo-owned `AppExtension`s still need explicit swapping by the caller.
    pub fn switch_root(&mut self, element: Element) {
        // Closes the window `prepare_switch` opened: the incoming tree's registrations tag
        // with its generation, so this commit drops the dead tree's tagged registrations
        // alongside the epoch retire. Called without `prepare_switch`, this is a harmless
        // no-op close and the reconcile stays untracked, as before.
        self.scheduler.runtime.borrow_mut().end_build_window(true);
        self.set_root(element);
        self.request_full_repaint();
    }

    /// Begins a demo switch: retires older-epoch tickers and clears
    /// per-component hook state so the incoming tree mounts genuinely fresh
    /// (no recalled signals, no memoized clocks from a dead tree).
    ///
    /// Call before building the replacement tree, then commit with
    /// [`Self::switch_root`].
    pub fn prepare_switch(&mut self) {
        self.scheduler.runtime.borrow_mut().advance_ticker_epoch();
        self.scheduler.runtime.borrow_mut().clear_hook_state();
        // Opens the build window the boot builds under; `switch_root` closes it. The boot
        // runs component bodies (registering tickers) between the two calls, so the window
        // must span all three — opening here and closing there is the pairing. A stray open
        // window (a previous boot that never committed) is committed first so depth cannot
        // wedge: commit keeps its generation, never drops live registrations.
        if self.scheduler.runtime.borrow().build_window_open() {
            self.scheduler.runtime.borrow_mut().end_build_window(true);
        }
        self.scheduler.runtime.borrow_mut().begin_build_window();
    }

    #[cfg(feature = "hot-reload")]
    /// Installs (or swaps) the root factory re-run on every hot-reload.
    ///
    /// `AppConfig::run` installs the app's root builder; a dylib host swaps in a fresh
    /// factory after its reloader reports a new library. See [`crate::hot_reload`].
    pub fn set_root_factory(&mut self, factory: SharedFactory) {
        self.hot_reload.set_root_factory(factory);
    }

    #[cfg(feature = "hot-reload")]
    /// Queues a state-preserving full rebuild for the start of the next frame.
    ///
    /// The root factory re-runs under the same stable `"root"` hook scope, so every
    /// `use_signal`, `Transition::bind`, and ticker survives. The reconciler then patches
    /// only what changed. No-op without a factory (recorded in stats as a failure).
    pub fn queue_full_reload(&mut self) {
        self.hot_reload.queue_full_reload();
    }

    #[cfg(feature = "hot-reload")]
    /// Queues a reload scoped to one stable component identity.
    ///
    /// Resolves to a root rebuild reported under that identity — the reconciler still
    /// patches only what changed, so scoping is about reporting, not cost.
    pub fn queue_component_reload(&mut self, instance: impl AsRef<str>) {
        self.hot_reload.queue_component_reload(instance);
    }

    #[cfg(feature = "hot-reload")]
    /// Cumulative hot-reload telemetry.
    pub fn hot_reload_stats(&self) -> HotReloadStats {
        self.hot_reload.stats().clone()
    }

    #[cfg(feature = "hot-reload")]
    /// Direct access to the hot-reload orchestrator (watcher registration, factory swap).
    pub fn hot_reload_mut(&mut self) -> &mut HotReload {
        &mut self.hot_reload
    }

    #[cfg(feature = "hot-reload")]
    /// Direct read access to the hot-reload orchestrator.
    pub fn hot_reload(&self) -> &HotReload {
        &self.hot_reload
    }

    /// Replaces a single child slot of `parent` with a freshly built element.
    ///
    /// The surgical primitive behind component-scoped reloads: only the named slot is
    /// re-reconciled, so siblings keep their `NodeId`s, layout caches, and state. Panic-safe
    /// like [`Self::set_root`] — a panicking build keeps the previous subtree and records
    /// the error.
    pub fn set_root_at(&mut self, parent: NodeId, slot: usize, element: Element) {
        let _ambient = crate::reactive::ambient_guard(&self.runtime());
        // Join-or-open like `set_root`: remount registrations stay sweepable.
        let joined = self.scheduler.runtime.borrow().build_window_open();
        if !joined {
            self.scheduler.runtime.borrow_mut().begin_build_window();
        }
        let outcome = super::panic::boundary("set_root_at", || {
            let mut ctx = crate::dsl::ReconcileCtx::new(
                &self.scheduler.runtime,
                &mut self.scheduler.arena,
                &mut self.scheduler.router,
            );
            replace_child(&mut ctx, ChildSlot { parent, slot }, element)
        });
        match outcome {
            Ok(_) => {
                if !joined {
                    self.scheduler.runtime.borrow_mut().end_build_window(true);
                }
                self.scheduler.dirty_nodes_this_frame.push(parent);
            }
            Err(incident) => {
                if !joined {
                    self.scheduler.runtime.borrow_mut().end_build_window(false);
                }
                let msg = incident.message;
                tracing::error!("riode: set_root_at panicked ({msg}); keeping previous subtree");
                self.last_frame_error = Some(msg);
                let (w, h) = self.logical_size;
                self.pending_damage
                    .push(ResolvedRect::new(0.0, 0.0, w as f32, h as f32));
            }
        }
    }

    /// Drains hot-reload work at the start of a frame: build notes, watcher events, queued
    /// rebuilds. Runs before input dispatch so a reloaded tree sees this frame's passes.
    ///
    /// Returns the executed rebuild's report when one ran, with impact fields still zero:
    /// `frame()` fills them from the pass stats and records the report, so impact
    /// describes what the reload frame actually did.
    #[cfg(feature = "hot-reload")]
    fn drain_hot_reload(&mut self) -> Option<ReloadReport> {
        self.hot_reload.drain_build_notes();
        let watched_changed = self.hot_reload.drain_watcher();
        if !watched_changed.is_empty() {
            // The paths are the only explanation of *why* this frame rebuilds.
            tracing::debug!("riode: hot reload queued by {watched_changed:?}");
        }
        let targets = self.hot_reload.take_collapsed_pending()?;
        let t0 = std::time::Instant::now();
        let mut report = ReloadReport {
            reloaded: targets,
            duration: Duration::ZERO,
            error: None,
            laid_out: false,
            nodes_dirtied: 0,
            damage_rects: 0,
        };
        let Some(factory) = self.hot_reload.root_factory() else {
            report.error =
                Some("no root factory installed; call Engine::set_root_factory".to_string());
            report.duration = t0.elapsed();
            tracing::warn!(
                "riode: hot-reload requested ({})",
                report.error.as_deref().unwrap_or("")
            );
            self.hot_reload.record_report(&report);
            return None;
        };
        let _ambient = crate::reactive::ambient_guard(&self.runtime());
        // Generation-scoped build window: everything the factory registers tags with this
        // generation. Commit keeps it and drops superseded twins; abort drops exactly the
        // failed build's registrations and keeps the live tree's.
        let build_gen = self.scheduler.runtime.borrow_mut().begin_build_window();
        crate::runtime::frame_trace::event(
            "reload.build",
            format_args!("stage=begin generation={build_gen}"),
        );
        let outcome = super::panic::boundary("hot_reload", || {
            let cx = Cx::new(self.scheduler.runtime.clone());
            crate::runtime::frame_trace::event(
                "reload.factory",
                format_args!("stage=begin generation={build_gen}"),
            );
            let element = cx.enter_keyed("root", || factory());
            crate::runtime::frame_trace::event(
                "reload.factory",
                format_args!("stage=end generation={build_gen}"),
            );
            element
        });
        match outcome {
            Ok(element) => {
                // Before/after IR for human diffing: the previous reload's tree
                // against this one's. DEBUG-gated (a tree walk per reload frame);
                // the per-node reconcile lines say what differed against retained
                // state, these two say what the factory produced.
                if tracing::enabled!(tracing::Level::DEBUG) {
                    tracing::debug!(
                        "riode: hot-reload tree before:\n{}",
                        self.hot_reload
                            .last_tree_summary()
                            .unwrap_or("<first build>")
                    );
                    let after = element.summarize();
                    tracing::debug!("riode: hot-reload tree after:\n{after}");
                    self.hot_reload.set_last_tree_summary(after);
                }
                self.set_root(element);
                crate::runtime::frame_trace::event(
                    "reload.build",
                    format_args!("stage=commit_begin generation={build_gen}"),
                );
                self.scheduler.runtime.borrow_mut().end_build_window(true);
                crate::runtime::frame_trace::event(
                    "reload.build",
                    format_args!("stage=commit_end generation={build_gen}"),
                );
                report.duration = t0.elapsed();
                tracing::info!(
                    "riode: hot-reload rebuilt [{}] in {:.1}ms",
                    report.reloaded.join(", "),
                    report.duration.as_secs_f64() * 1000.0
                );
                Some(report)
            }
            Err(incident) => {
                self.scheduler.runtime.borrow_mut().end_build_window(false);
                let msg = incident.message;
                tracing::error!(
                    "riode: hot-reload rebuild panicked ({msg}); keeping previous tree"
                );
                self.staged_reload_error = Some(msg.clone());
                report.error = Some(msg);
                report.duration = t0.elapsed();
                self.hot_reload.record_report(&report);
                let (w, h) = self.logical_size;
                self.pending_damage
                    .push(ResolvedRect::new(0.0, 0.0, w as f32, h as f32));
                None
            }
        }
    }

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
    #[tracing::instrument(skip_all, fields(w = self.logical_size.0, h = self.logical_size.1))]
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
        let _ambient = crate::reactive::ambient_guard(&self.runtime());
        let _run = super::incident::RunScope::new(self.run);
        self.frame_counter = self.frame_counter.wrapping_add(1);
        let _frame_trace = crate::runtime::frame_trace::enter(self.frame_counter);
        let _frame_profile = crate::runtime::frame_profile::enter(self.frame_counter);

        self.drain_clipboard_queue();
        let context = self.begin_frame();
        // The hook narrates the panic and files the incident; this arm only
        // decides what the frame does next.
        if let Err(incident) = super::panic::boundary("input", || {
            self.pump_input_and_damage();
        }) {
            let msg = incident.message;
            tracing::error!(
                "riode: frame {} input panicked ({msg})",
                self.frame_counter
            );
            self.last_frame_error = Some(msg);
            self.pending_damage.push(ResolvedRect::new(
                0.0,
                0.0,
                context.w as f32,
                context.h as f32,
            ));
            return self.finish_frame(context, Default::default(), Default::default());
        }
        let (stats, diagnostics) = self.run_passes(&context);
        self.finish_frame(context, stats, diagnostics)
    }

    /// Frame inputs that outlive the pass section.
    fn begin_frame(&mut self) -> FrameContext {
        let (w, h) = self.logical_size;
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
        self.damage.clear();
        for rect in self.pending_damage.rects() {
            self.damage.push(*rect);
        }
        self.pending_damage.clear();
    }

    fn run_passes(&mut self, context: &FrameContext) -> (FrameStats, FrameDiagnostics) {
        let root = self.scheduler.root;
        let resize_window = self.scheduler.arena.resize_window_active();
        let outcome = super::panic::boundary("frame", || {
            run_frame_passes(FramePass {
                scheduler: &mut self.scheduler,
                root,
                scene: &mut self.scene,
                width: context.w,
                height: context.h,
                frame_counter: self.frame_counter,
                frame_damage: &mut self.damage,
                preserved: self.pending_preserved_canvas_rect.take(),
                resize_window,
                scale_factor: self.scale_factor,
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
                tracing::error!(
                    "riode: frame {} panicked ({msg}); keeping last good scene",
                    self.frame_counter
                );
                self.last_frame_error = Some(msg);
                // The tree may hold partial pass state; repaint everything
                // next frame so recovery starts from a consistent tree.
                self.pending_damage.push(ResolvedRect::new(
                    0.0,
                    0.0,
                    context.w as f32,
                    context.h as f32,
                ));
                Default::default()
            }
        }
    }

    fn finish_frame(
        &mut self,
        context: FrameContext,
        stats: FrameStats,
        diagnostics: FrameDiagnostics,
    ) -> FrameReport {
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
        // Everything present now is compiled content; extension overlays are
        // appended after this call and dropped by `begin_overlay` next frame.
        self.overlay_base = self.scene.chunks.len();

        FrameReport { stats, diagnostics }
    }

    /// Panic message from the last frame that unwound, if any.
    ///
    /// `Some` means the most recent `frame()` call caught a panic and kept the
    /// previous scene: skip presenting and show this instead (the HUD reads
    /// it). Cleared by the next clean frame.
    pub fn last_frame_error(&self) -> Option<&str> {
        self.last_frame_error.as_deref()
    }

    /// Every failure the engine swallowed this run, oldest first.
    ///
    /// One entry per distinct failure, with the component or boundary that
    /// caught it, the panic's own location, a stack for the first occurrence,
    /// and a repeat count. A dev overlay renders this; nothing else needs to.
    pub fn incidents(&self) -> Vec<super::incident::Incident> {
        let run = self.run;
        super::incident::incidents()
            .into_iter()
            .filter(|incident| incident.run == run)
            .collect()
    }

    /// This engine's incident run id: what [`Self::incidents`] filters on, and what a
    /// host driving the engine off-thread passes to
    /// [`crate::runtime::incident::with_run`] so its work stays attributed here.
    pub fn run_id(&self) -> u64 {
        self.run
    }

    /// Queues a key press for dispatch at the start of the next frame.
    pub fn queue_key_event(&mut self, event: KeyEvent) {
        self.queued_keys.push(event);
    }

    /// Queues one platform text-input step for the focused editable leaf.
    ///
    /// Queued rather than dispatched inline for the same reason a key is: the step mutates a leaf's
    /// content and therefore the tree, which must happen inside the frame boundary, not inside the
    /// platform callback.
    pub fn queue_composition(&mut self, composition: Composition) {
        self.queued_compositions.push(composition);
    }

    /// Queues a paste into the focused editable run.
    ///
    /// `None` means "paste this app's own clipboard", i.e. what `Ctrl+C` last copied. That is the
    /// headless path and the fallback: a real window prefers the OS clipboard, because the user's
    /// last copy may well have been in another program.
    pub fn queue_paste(&mut self, text: Option<String>) {
        self.queued_pastes.push(text);
    }

    /// Copies the live selection into the internal clipboard, the way `Ctrl+C` does.
    ///
    /// Exposed because cut is copy-then-delete, and because an app with its own Edit menu needs the
    /// copy half without synthesising a key.
    pub fn copy_selection(&mut self) -> bool {
        let Some(copied) = self
            .pointer
            .router()
            .clipboard_content_for(&self.scheduler.arena)
        else {
            return false;
        };
        if copied.is_empty() {
            return false;
        }
        self.pointer.router_mut().set_clipboard(copied);
        true
    }

    /// Whether the focused node accepts typed text, and so whether the platform should open an
    /// input method on this window.
    ///
    /// Read once per frame by the runner: focus moves without a window event, so a value pushed
    /// only on key or pointer events would leave an IME open over a readonly view.
    pub fn wants_text_input(&self) -> bool {
        self.pointer
            .router()
            .edits_focused_content(&self.scheduler.arena)
    }

    /// Queues a wheel scroll for dispatch at the start of the next frame.
    pub fn queue_wheel_event(&mut self, event: WheelInfo) {
        self.queued_wheels.push(event);
    }

    /// Cursor shape for the platform: I-beam while hovering selectable content.
    pub fn cursor_icon(&self) -> CursorIcon {
        self.pointer.router().cursor_icon(&self.scheduler.arena)
    }

    /// Current selection span on a keyed content node, if it holds one.
    pub fn selected_range(&self, key: impl Into<Key>) -> Option<ContentSpan> {
        self.with_arena(|arena, _| {
            let id = arena.node_for_key(&key.into())?;
            let node = arena.get(id);
            let primitive = node.kind.primitive()?;
            primitive.selected_span(&node.state)
        })
    }

    /// Selected substring on a keyed content node, empty when collapsed or absent.
    pub fn selected_content(&self, key: impl Into<Key>) -> Option<String> {
        self.with_arena(|arena, _| {
            let id = arena.node_for_key(&key.into())?;
            let node = arena.get(id);
            let primitive = node.kind.primitive()?;
            let span = primitive.selected_span(&node.state)?;
            let (s, e) = span.normalized();
            primitive.content_in_range(&node.state, s, e)
        })
    }

    /// Selected substrings across all painted runs, in document order.
    ///
    /// Single-run selections yield one entry; cross-run drags yield one entry
    /// per covered run (edge runs clipped to their sub-range, interior runs
    /// whole). Empty when nothing is highlighted.
    pub fn combined_selected_content(&self) -> Vec<String> {
        self.with_arena(|arena, root| {
            let mut out = Vec::new();
            let mut stack = vec![root];
            // Preorder DFS with reversed pushes keeps document order. The
            // per-node child collect below is the one owned copy the reverse
            // walk needs (CSR links are forward-only).
            while let Some(id) = stack.pop() {
                if !arena.is_valid(id) {
                    continue;
                }
                {
                    let node = arena.get(id);
                    if let Some(primitive) = node.kind.primitive() {
                        if primitive.selectable() {
                            if let Some(span) = primitive.selected_span(&node.state) {
                                let (s, e) = span.normalized();
                                if let Some(part) = primitive.content_in_range(&node.state, s, e) {
                                    if !part.is_empty() {
                                        out.push(part);
                                    }
                                }
                            }
                        }
                    }
                }
                let children = arena.children(id);
                for &child in children.iter().rev() {
                    stack.push(child);
                }
            }
            out
        })
    }

    /// Programmatically sets (or clears) a keyed content node's selection.
    ///
    /// Offsets snap to content boundaries; the node repaints but never
    /// re-lays out. Returns false when the key resolves to no selectable node.
    pub fn set_selected_range(
        &mut self,
        key: impl Into<Key>,
        selection: Option<ContentSpan>,
    ) -> bool {
        let id = self.with_arena(|arena, _| arena.node_for_key(&key.into()));
        let Some(id) = id else { return false };
        let selectable = self
            .scheduler
            .arena
            .get(id)
            .kind
            .primitive()
            .is_some_and(|p| p.selectable());
        if !selectable {
            return false;
        }
        let primitive = self.scheduler.arena.get(id).kind.primitive_rc();
        if let Some(p) = primitive {
            p.set_selected_span(&mut self.scheduler.arena.get_mut(id).state, selection);
        }
        self.scheduler.arena.mark_dirty(id, DirtyFlags::PAINT);
        true
    }

    /// Selects every selectable leaf in the document — what Ctrl+A means.
    ///
    /// The chord is routed by the key chain (which returns `true` when it acts), so a client binding
    /// that wants to own the shortcut can claim it first; this is the programmatic half.
    pub fn select_all(&mut self) -> bool {
        // The router learns the root from the first event it dispatches, which makes this
        // programmatic half a silent no-op until something has been clicked or typed. An Edit menu
        // has no such event, so the root is primed here from the arena the engine already owns.
        let root = self.with_arena(|_, root| root);
        self.pointer.router_mut().set_root(root);
        self.pointer.router_mut().select_all(&mut self.scheduler.arena)
    }

    /// Undoes the focused editable run's last edit.
    ///
    /// The keyboard path (`Ctrl+Z`) is the same code; this is for an Edit menu that has no key to
    /// synthesise. `false` means nothing undid — no leaf, no history, or nothing left to undo.
    pub fn undo(&mut self) -> bool {
        self.pointer
            .router_mut()
            .undo_focused(&mut self.scheduler.arena)
    }

    /// Re-applies the focused editable run's last undone edit.
    pub fn redo(&mut self) -> bool {
        self.pointer
            .router_mut()
            .redo_focused(&mut self.scheduler.arena)
    }

    /// Where the live selection's caret is, in window coordinates.
    ///
    /// The seam a client-side autoscroller needs (E4): the drag state and the wrapped caret geometry
    /// both live here, and the scrollers that would have to move live in the client, so this is the
    /// only value that lets the two meet. `None` when nothing is selected, the leaf has no caret
    /// geometry yet, or the node is gone.
    pub fn selection_caret_rect(&self) -> Option<ResolvedRect> {
        self.with_arena(|arena, _| {
            let (node, offset) = match self.pointer.router().selection_focus() {
                Some(focus) => focus,
                None => {
                    let node = self.pointer.router().focused()?;
                    if !arena.is_valid(node) {
                        return None;
                    }
                    let span = arena.get(node).kind.primitive()?.selected_span(&arena.get(node).state)?;
                    (node, span.focus)
                }
            };
            if !arena.is_valid(node) {
                return None;
            }
            let layout_node = arena.get(node);
            let local = layout_node.kind.primitive()?.caret_geometry(&layout_node.state, offset)?;
            let origin = arena
                .node_absolute_transform(node)
                .transform_point(Point::new(local.x, local.y));
            Some(ResolvedRect::new(
                origin.x,
                origin.y,
                local.width.max(1.0),
                local.height.max(1.0),
            ))
        })
    }

    /// Key of the content node owning keyboard focus, if any.
    pub fn focused_content(&self) -> Option<Key> {
        self.with_arena(|arena, _| {
            let id = self.pointer.router().focused()?;
            if !arena.is_valid(id) {
                return None;
            }
            arena.get(id).key.clone()
        })
    }

    /// Last content copied with Ctrl+C, if any (internal clipboard).
    pub fn clipboard_content(&self) -> Option<String> {
        self.pointer.router().clipboard().map(str::to_string)
    }

    /// Queues a pointer event for dispatch at the start of the next frame.
    pub fn queue_pointer_event(&mut self, event: PointerEvent) {
        self.pointer.queue(event);
    }

    /// Convenience for a press at a point.
    pub fn queue_pointer_down(&mut self, x: f32, y: f32) {
        self.pointer.queue_down(x, y);
    }

    /// Convenience for a release at a point.
    pub fn queue_pointer_up(&mut self, x: f32, y: f32) {
        self.pointer.queue_up(x, y);
    }

    /// Convenience for a pointer move to a point, classified as drag or hover by the router.
    pub fn queue_pointer_move(&mut self, x: f32, y: f32) {
        self.pointer.queue_move(x, y);
    }

    /// Pointer position the engine last saw, absent while the pointer is outside the window.
    pub fn pointer_position(&self) -> Option<Point> {
        self.pointer.position()
    }

    /// Whether the pointer has travelled far enough past a press to count as a drag.
    ///
    /// Diagnostics, and how a test can tell a recognised gesture from an armed one: a press
    /// alone is not a drag, and treating it as one is how "the card is stuck to the cursor"
    /// bugs get introduced.
    pub fn pointer_is_dragging(&self) -> bool {
        self.pointer.is_dragging()
    }

    /// Releases any gesture the engine is holding, for instance when the window loses focus
    /// or the pointer leaves the surface.
    ///
    /// This gives up the capture as well as the hover. A drag that is only half-released keeps
    /// sending moves to the view it was pressed on, so the view follows a pointer that no
    /// longer exists.
    pub fn cancel_pointer_gesture(&mut self) {
        self.pointer.cancel_gesture(&mut self.scheduler);
    }

    /// Drains queued pointer events, returning the state left behind by the last one.
    fn dispatch_queued_events(&mut self) -> Option<PointerOutcome> {
        let _probe = (self.pointer.has_queued()
            || !self.queued_keys.is_empty()
            || !self.queued_compositions.is_empty()
            || !self.queued_pastes.is_empty()
            || !self.queued_wheels.is_empty())
        .then(|| crate::runtime::semantic_probe(crate::runtime::Marker::EventDispatch));
        let last_delta = self.scheduler.clock.last_delta();
        let wall_delta = self.scheduler.clock.wall_delta();
        let outcome = self
            .pointer
            .dispatch(&mut self.scheduler, last_delta, wall_delta);
        // Keys run after the pointer queue so a press that moves focus lands
        // before the key that uses it. Wheels run with them: position-routed,
        // needing no focus, but sharing the frame boundary for signal writes.
        for key in std::mem::take(&mut self.queued_keys) {
            self.pointer.router_mut().dispatch_key(
                &mut self.scheduler.arena,
                self.scheduler.root,
                &key,
            );
        }
        // Compositions run after keys and before wheels: an input method's step belongs with the
        // typing it continues, and must see focus as the last key left it.
        for composition in std::mem::take(&mut self.queued_compositions) {
            self.pointer.router_mut().dispatch_composition(
                &mut self.scheduler.arena,
                &composition,
            );
        }
        for paste in std::mem::take(&mut self.queued_pastes) {
            let text = paste.or_else(|| self.pointer.router().clipboard().map(str::to_string));
            if let Some(text) = text {
                self.pointer
                    .router_mut()
                    .dispatch_paste(&mut self.scheduler.arena, &text);
            }
        }
        for wheel in std::mem::take(&mut self.queued_wheels) {
            let observed = crate::input::event::ObsEvent::Wheel(wheel);
            let actions = self.scheduler.runtime.borrow().observer_actions(&observed);
            for action in actions {
                action(&observed);
            }
            self.pointer.router_mut().dispatch_wheel(
                &mut self.scheduler.arena,
                self.scheduler.root,
                &wheel,
            );
        }
        outcome
    }

    /// Key-based reads of node geometry, in explicit coordinate spaces.
    pub fn nodes(&self) -> NodeQuery<'_> {
        NodeQuery::new(&self.scheduler)
    }

    /// Reads the render box of a keyed view: where it is actually drawn right now.
    ///
    /// Differs from [`Self::rect`] while layout motion is animating, which is exactly
    /// when a caller wants to inspect the moving box rather than the settled one.
    pub fn render_rect(&self, key: impl Into<Key>) -> Option<ResolvedRect> {
        self.nodes().render_rect(key)
    }

    /// Reads the laid-out rect of a keyed view in its parent's coordinate space.
    pub fn rect(&self, key: impl Into<Key>) -> Option<ResolvedRect> {
        self.nodes().flow_rect(key)
    }

    /// Reads the transform a keyed view is currently painted with.
    ///
    /// This is the composed result of declared style, the reactive pose components, and any
    /// compositor override, so it is what a caller should compare against when a view is
    /// driven by an animated transform rather than by layout.
    pub fn transform(&self, key: impl Into<Key>) -> Option<Transform> {
        self.nodes().transform(key)
    }

    /// Reads a keyed view's box in absolute window coordinates.
    ///
    /// [`Self::rect`] is parent-local, which is what layout wants but not what a pointer
    /// wants: anything positioning a cursor, a hit test, or an overlay needs the position
    /// the view is actually drawn at.
    pub fn absolute_rect(&self, key: impl Into<Key>) -> Option<ResolvedRect> {
        self.nodes().absolute_rect(key)
    }

    /// Sets the rate time runs at: `0.0` freezes the engine, `0.1` is slow motion.
    ///
    /// Applies to every time-driven system at once — compositor motion, reactive tickers,
    /// render-box springs — which is what makes it usable for inspecting a transition
    /// mid-flight rather than only for slowing the whole app down.
    pub fn set_time_scale(&mut self, scale: f32) {
        self.scheduler.clock.set_time_scale(scale);
    }

    /// Scaled delta the last frame produced, for diagnostics.
    pub fn clock_debug_last_delta(&self) -> f32 {
        self.diagnostics().last_delta
    }

    /// Asks for exactly one animation quantum to run on the next frame, whatever the time scale.
    ///
    /// This is what makes a frozen engine inspectable one frame at a time. Freezing alone shows
    /// one frame forever, and forcing a delta cannot help because a forced delta is scaled like
    /// any other.
    pub fn step_animation(&mut self) {
        self.scheduler.clock.request_step();
    }

    /// Whether a requested step is still waiting to run, for diagnostics.
    pub fn animation_step_pending(&self) -> bool {
        self.diagnostics().animation_step_pending
    }

    /// Total animation time simulated so far, in seconds.
    ///
    /// Frame-rate independent by construction, so it is the only way to compare two runs that
    /// used different frame rates.
    pub fn clock_debug_simulated(&self) -> f32 {
        self.diagnostics().simulated
    }

    /// Time banked toward the next animation quantum, for diagnostics.
    pub fn clock_debug_accumulated(&self) -> f32 {
        self.diagnostics().accumulated
    }

    /// The current time scale.
    pub fn time_scale(&self) -> f32 {
        self.diagnostics().time_scale
    }

    /// Runs a read-only closure over the retained tree.
    ///
    /// Diagnostics need to walk nodes the public key API cannot reach — every sibling, every
    /// unclipped overflow, every ancestor chain. This hands out an immutable view rather than
    /// the arena itself, so a diagnostic cannot mutate the tree behind the engine's back.
    pub fn with_arena<R>(&self, visit: impl FnOnce(&TreeArena, NodeId) -> R) -> R {
        self.nodes().with_arena(visit)
    }

    /// Forces the next frame delta so headless tests can step time deterministically.
    pub fn advance(&mut self, dt: f32) {
        self.scheduler.clock.force(dt);
    }

    /// Whether any animation still wants frames.
    pub fn has_active_motion(&self) -> bool {
        self.scheduler.runtime.borrow().has_active_tickers()
            || self.scheduler.arena.is_settling_presence()
            || !self.scheduler.arena.layout_movers.is_empty()
    }

    /// A consistent snapshot of every internal counter, for tests and debug tooling.
    ///
    /// The individual accessors above all read through this, so there is one derivation point
    /// rather than a dozen that can disagree.
    pub fn diagnostics(&self) -> EngineDiagnostics {
        EngineDiagnostics {
            last_delta: self.scheduler.clock.last_delta(),
            simulated: self.scheduler.clock.simulated(),
            accumulated: self.scheduler.clock.accumulated(),
            time_scale: self.scheduler.clock.time_scale(),
            animation_step_pending: self.scheduler.clock.step_pending(),
        }
    }

    /// Resolves a window point to the topmost keyed view under it.
    ///
    /// Deliberately the same code path the router uses for real pointer events. This used to be a
    /// second implementation that ignored ancestor clips and used document order, so it disagreed
    /// with the router on clipped and `z_index`-stacked views -- and this is the entry point tests
    /// aim with, so the disagreement sent them at the wrong view.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<Key> {
        self.nodes().hit_test(x, y)
    }

    /// Accesses the active damaged boundary regions for the current frame.
    #[inline(always)]
    pub fn current_damage(&self) -> &DamageRegion {
        &self.damage
    }

    /// The reactive runtime this engine drives.
    ///
    /// Typically for a value that has to outlive a driven region: a toolkit head building its
    /// signals in a hook, a probe reading a signal outside a frame. Signals made from it carry an
    /// epoch, so using one under another engine panics by name rather than reading the wrong cell.
    pub fn runtime(&self) -> Rc<RefCell<ReactiveRuntime>> {
        Rc::clone(&self.scheduler.runtime)
    }

    /// Runs `f` with this engine's runtime ambient.
    ///
    /// Needed for signal access outside driven regions (frames, dispatch, mounts):
    /// test assertions, setup writes, event-loop callbacks. Inside driven regions
    /// the engine pushes its own guard, so this is only for external code — and
    /// only when another engine was active more recently on this thread.
    pub fn guard<R>(&self, f: impl FnOnce() -> R) -> R {
        let _guard = crate::reactive::ambient_guard(&self.runtime());
        f()
    }

    /// Builds a component context bound to this engine's runtime.
    pub fn cx(&self) -> Cx {
        Cx::new(self.runtime())
    }
}
