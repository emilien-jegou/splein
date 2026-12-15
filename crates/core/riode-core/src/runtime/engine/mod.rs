// Single responsibility: Encapsulated UI engine orchestrating layout, scene compilation, and invalidations.

use std::cell::RefCell;
use std::rc::Rc;

/// Outside dependencies, gathered for the parts beside this one — the module-boundary rule: a part
/// reaches its crate-level imports through here, never through `crate::` from inside the folder.
mod imports {
    pub(super) use crate::dsl::element::Element;
    pub(super) use crate::dsl::reconciler::{reconcile, replace_child, ChildSlot};
    pub(super) use crate::dsl::IntoElement;
    pub(super) use crate::foundation::{Color, Key, Point, ResolvedRect, Transform};
    #[cfg(feature = "hot-reload")]
    pub(super) use crate::hot_reload::{HotReload, HotReloadStats, ReloadReport, SharedFactory};
    #[cfg(feature = "devtools")]
    pub(super) use crate::input::router::{write_axis_bit, AxisTarget};
    pub(super) use crate::input::selection::ContentSpan;
    pub(super) use crate::input::{
        ClipboardPayload, Composition, CursorIcon, KeyEvent, PointerEvent, PointerOutcome,
        WheelInfo,
    };
    pub(super) use crate::reactive::{Cx, ReactiveRuntime, Signal};
    pub(super) use crate::render::DamageRegion;
    pub(super) use crate::runtime::diagnostics::EngineDiagnostics;
    pub(super) use crate::runtime::frame::{run_frame_passes, FramePass};
    pub(super) use crate::runtime::node_query::NodeQuery;
    pub(super) use crate::runtime::pointer_input::PointerInput;
    pub(super) use crate::runtime::scheduler::{FrameScheduler, FrameStats};
    pub(super) use crate::runtime::{FrameDiagnostics, FrameReport, InputEventCounts};
    pub(super) use crate::scene::Scene;
    pub(super) use crate::tree::{DirtyFlags, NodeId, SubscriberRouter, TreeArena};
}

use self::imports::*;

#[cfg(feature = "devtools")]
mod devtools;
#[cfg(feature = "devtools")]
pub use devtools::DevAxis;
#[cfg(test)]
#[path = "file_drop_tests.rs"]
mod file_drop_tests;
mod frame;
mod input;
mod presentation;
#[cfg(test)]
#[path = "presentation_tests.rs"]
mod presentation_tests;
mod probe;
#[cfg(feature = "hot-reload")]
mod reload;
mod roots;
mod selection;

use input::InputQueue;
use presentation::Presentation;

/// Single-point facade managing the UI tree, reactive runtime, and scene compilation.
pub struct Engine {
    /// The session: the tree, the reactive runtime, the clock, and what is dirty.
    scheduler: FrameScheduler,
    /// Everything a backend reads: the compiled scene, the window size, the clear colour, the
    /// device ratio, and the damage ring.
    presentation: Presentation,
    frame_counter: u64,
    /// This engine's identity in the incident registry. Every boundary this engine
    /// runs tags its incident with it, so [`Self::incidents`] answers about *this*
    /// engine instead of the process.
    run: u64,
    /// What the platform has handed the engine and it has not dispatched yet.
    input: InputQueue,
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
    /// Whether this engine answers for the ambient a window publishes.
    ///
    /// `true` for a window: the viewport every view in its runtime reads is its own. `false` for a
    /// *satellite* — a popup or an overlay sharing another engine's runtime — because the window's
    /// rectangle is the window's, and a menu that published its own would answer `use_window_size()`
    /// with a popup's box for as long as the popup was open, then leave it there.
    publishes_ambient: bool,
    /// Hot-reload failure staged for the end of the frame.
    ///
    /// A failed rebuild must stay visible in [`Self::last_frame_error`] for a full frame:
    /// recording it in the drain and letting the pass below clear it would hide it inside
    /// the same `frame()` call. Applied after the pass outcome so it wins over the clean
    /// slate, then clears on the next clean frame like any other frame error.
    #[cfg(feature = "hot-reload")]
    staged_reload_error: Option<String>,
}

/// cannot.
impl Drop for Engine {
    fn drop(&mut self) {
        let arena = std::mem::take(&mut self.scheduler.arena);
        let router = std::mem::take(&mut self.scheduler.router);
        // The session's registrations, taken out before the runtime reference goes: a FLIP cell
        // owns a post-layout callback and a ticker, the callback owns the cell, and the cell owns an
        // element handle that owns the runtime. That cycle is why dropping the last outside handle
        // used to reclaim nothing at all — the runtime's own destructor could never run.
        let runtime = Rc::clone(&self.scheduler.runtime);
        #[cfg(feature = "hot-reload")]
        let reload = std::mem::take(&mut self.hot_reload);
        drop(crate::runtime::panic::boundary("teardown", move || {
            drop((arena, router));
            let leftovers = std::mem::take(&mut *runtime.borrow_mut()).tear_down();
            // Outside the borrow: a dropped effect cell disposes itself through this runtime.
            drop(leftovers);
            // The watcher's thread and the factory's closures are what make teardown
            // worth a boundary at all; a shipped build has neither.
            #[cfg(feature = "hot-reload")]
            drop(reload);
        }));
    }
}

#[bon::bon]
impl Engine {
    /// Creates an engine instance configured with an existing reactive runtime.
    #[builder]
    pub fn with_runtime(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        root: Element,
        width: u32,
        height: u32,
    ) -> Self {
        Self::seat(runtime, root, width, height, true)
    }

    /// Creates an engine that shares a window's runtime without speaking for it.
    ///
    /// This is what a popup is: its own tree, its own arena and its own surface, laid out against the
    /// signals of the window it hangs off — which is the only way a menu item can act on the page it
    /// was opened from. What it does not do is answer the questions only a window can answer. It
    /// publishes no viewport, so `use_window_size()` keeps meaning the window's rectangle rather than
    /// the popup's for as long as the popup lives.
    #[builder]
    pub fn satellite_with_runtime(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        root: Element,
        width: u32,
        height: u32,
    ) -> Self {
        Self::seat(runtime, root, width, height, false)
    }

    /// The one constructor both doors above open onto.
    fn seat(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        root: Element,
        width: u32,
        height: u32,
        publishes_ambient: bool,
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
            scheduler: FrameScheduler::builder()
                .arena(arena)
                .router(router)
                .runtime(runtime)
                .root(root_id)
                .build(),
            presentation: Presentation::new(width, height),
            frame_counter: 0,
            run: {
                static NEXT_RUN: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(1);
                NEXT_RUN.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            },
            input: InputQueue::new(),
            last_frame_error: None,
            publishes_ambient,
            #[cfg(feature = "hot-reload")]
            hot_reload: HotReload::new(),
            #[cfg(feature = "hot-reload")]
            staged_reload_error: None,
        };
        // The window exists before the first frame, so a view's first build already reads it.
        if publishes_ambient {
            engine.publish_viewport();
        }
        // Every boundary from here on can attribute what it catches: the hook
        // supplies the panic's own location and stack, once per distinct failure.
        crate::runtime::panic::install();
        engine
    }

    /// Constructs an engine instance with a fresh reactive runtime.
    pub fn new(root_element: Element, width: u32, height: u32) -> Self {
        Self::with_runtime()
            .runtime(Rc::new(RefCell::new(ReactiveRuntime::new())))
            .root(root_element)
            .width(width)
            .height(height)
            .call()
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
        if (next - self.presentation.scale_factor).abs() > f32::EPSILON {
            self.presentation.scale_factor = next;
            // Publish it: element builders size intrinsic assets from it, and they run
            // with no engine handle in scope.
            crate::foundation::set_scale_factor(next);
            self.publish_viewport();
            // Cached device-space geometry and the retained canvas are stale at the new ratio.
            self.presentation.mark_full_damage();
        }
    }

    /// Whether `node` is still in this engine's tree.
    ///
    /// The question a *marker* asks: a `<popup>` asks the loop for a surface at the node it reserved,
    /// and the loop answers "does that node still exist?" before drawing a surface nobody wants. A
    /// removed node's id is invalid forever after — the arena is generational — so a rebuilt branch
    /// that reclaims the index is a different marker, which is the behaviour that makes unmounting
    /// close the popup and remounting open a new one.
    #[must_use]
    pub fn holds_node(&self, node: NodeId) -> bool {
        self.scheduler.arena.is_valid(node)
    }

    /// The window device pixel ratio last reported by the platform.
    #[inline(always)]
    pub fn scale_factor(&self) -> f32 {
        self.presentation.scale_factor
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
        if self.presentation.logical_size == (nw, nh) {
            return;
        }
        let (ow, oh) = self.presentation.logical_size;
        self.presentation.logical_size = (nw, nh);
        self.publish_viewport();
        // A size change starts the resize window: content measures against
        // nearby widths for the next few frames, during which nearby-bucket
        // reuse replaces cold reshapes.
        self.scheduler.arena.note_viewport_resize();
        self.presentation.pending_preserved_canvas_rect = Some(
            ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(ow.min(nw) as f32)
                .height(oh.min(nh) as f32)
                .build(),
        );
        self.presentation.mark_full_damage();
    }

    /// Panic message from the last frame that unwound, if any.
    ///
    /// `Some` means the most recent `frame()` call caught a panic and kept the
    /// previous scene: skip presenting and show this instead (the HUD reads
    /// it). Cleared by the next clean frame.
    pub fn last_frame_error(&self) -> Option<&str> {
        self.last_frame_error.as_deref()
    }

    /// Runs a read-only closure over the retained tree.
    ///
    /// Diagnostics need to walk nodes the public key API cannot reach — every sibling, every
    /// unclipped overflow, every ancestor chain. This hands out an immutable view rather than
    /// the arena itself, so a diagnostic cannot mutate the tree behind the engine's back.
    pub fn with_arena<R>(&self, visit: impl FnOnce(&TreeArena, NodeId) -> R) -> R {
        self.nodes().with_arena(visit)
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
}
