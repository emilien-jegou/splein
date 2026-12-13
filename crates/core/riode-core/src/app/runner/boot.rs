// Responsibility: Turning a declared window into a live surface — window, runtime, engine, backend — at boot and lazily.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::event_loop::{EventLoopProxy, EventLoopWindowTarget};
use winit::window::WindowBuilder;

use super::backend::BackendFactory;
use super::imports::*;
use super::winit_surface::WinitSurface;
use super::slot::OpenedWindow;
use crate::app::window::{Windows, WindowId};
use crate::foundation::narrow::{self, Rounding};
use crate::foundation::Color;
use crate::reactive::{Cx, ReactiveRuntime};
use crate::runtime::Engine;

/// How long each part of opening a window took, for the startup banner.
///
/// Reported only for the main window: a window opened by a click has no banner to print into, and
/// timing it would be a number nobody reads.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct BootTiming {
    /// Creating the native surface.
    pub(crate) window: Duration,
    /// Building the root element.
    pub(crate) ui: Duration,
    /// Initialising the rasterizer.
    pub(crate) backend: Duration,
}

/// Everything opening a window needs, owned once per app.
///
/// It exists because a window can be opened twice in an app's life — once at boot for the main one,
/// and once per `use_window().show(…)` after that — and both must take the same path, or the second
/// window is a copy of the boot code that drifts from it.
pub(crate) struct WindowBoot {
    /// The app's declarations, and the set of windows currently open.
    pub(crate) windows: Rc<Windows>,
    /// Builds the rasterizer for a surface.
    backend_factory: BackendFactory,
    /// The clear colour every window paints its first pixel with.
    background: Color,
    /// A runtime the app supplied for the main window; taken once, never by a second window.
    runtime: RefCell<Option<Rc<RefCell<ReactiveRuntime>>>>,
}

impl WindowBoot {
    /// Binds the boot to the app's declarations and its configured backend.
    pub(crate) fn new(
        windows: Rc<Windows>,
        backend_factory: BackendFactory,
        background: Color,
        runtime: Option<Rc<RefCell<ReactiveRuntime>>>,
    ) -> Self {
        Self {
            windows,
            backend_factory,
            background,
            runtime: RefCell::new(runtime),
        }
    }

    /// Opens a declared window and attaches its runtime, engine and backend.
    ///
    /// Answers `None` when the platform refuses a surface, or when the id names no declaration — a
    /// request for a window the app never declared cannot get here (the hook resolves the key first),
    /// so a `None` here is the platform's answer and the caller reports it.
    pub(crate) fn open(
        &self,
        target: &EventLoopWindowTarget<()>,
        proxy: &EventLoopProxy<()>,
        id: WindowId,
    ) -> Option<(OpenedWindow, BootTiming)> {
        let decl = self.windows.decl(id)?;
        let options = &decl.options;

        let phase = Instant::now();
        let window = Arc::new(
            WindowBuilder::new()
                .with_title(&options.title)
                .with_inner_size(winit::dpi::LogicalSize::new(options.width, options.height))
                .with_fullscreen(
                    options
                        .fullscreen
                        .then(|| winit::window::Fullscreen::Borderless(None)),
                )
                .with_resizable(options.resizable)
                .with_visible(options.visible)
                .build(target)
                .map_err(|error| {
                    tracing::error!(
                        "riode: window {:?} could not be created: {error}",
                        decl.key
                    );
                    error
                })
                .ok()?,
        );
        let timing = BootTiming {
            window: phase.elapsed(),
            ..BootTiming::default()
        };

        let native = Arc::new(WinitSurface::new(window));
        // The platform's own handle, read before the surface is erased to the trait: routing an event
        // is the one thing the loop does with it.
        let platform = native.platform();
        let surface: Arc<dyn Surface> = native;
        let ((pw, ph), (lw, lh), scale) = logical_size(surface.as_ref());
        let phase = Instant::now();
        let engine = self.engine(id, (lw, lh), scale, proxy);
        let timing = BootTiming {
            ui: phase.elapsed(),
            ..timing
        };

        let phase = Instant::now();
        let backend = (self.backend_factory)(Arc::clone(&surface), pw, ph).unwrap_or_else(|error| {
            panic!("riode: backend init failed for window {:?}: {error:?}", decl.key)
        });
        let timing = BootTiming {
            backend: phase.elapsed(),
            ..timing
        };

        // Recorded here rather than by the caller: a window that exists is open, and every door that
        // builds one comes through this function.
        self.windows.note_open(id, true);

        Some((
            OpenedWindow {
                id,
                surface,
                platform,
                engine,
                backend,
                hidden: !options.visible,
            },
            timing,
        ))
    }

    /// Builds a window's engine: a fresh runtime of its own, the declared root, and the app's chrome.
    ///
    /// The runtime is *not* shared (see `windows.md`): every hook-visible ambient — the viewport, the
    /// focus tree, the clipboard mirror — is per window, so two windows on one runtime would answer
    /// `use_window_size()` with whichever window resized last.
    fn engine(
        &self,
        id: WindowId,
        logical: (u32, u32),
        scale: f64,
        proxy: &EventLoopProxy<()>,
    ) -> Engine {
        let root_factory = self.windows.decl(id).map(|decl| Rc::clone(&decl.root));
        let runtime = self
            .runtime
            .borrow_mut()
            .take()
            .unwrap_or_else(|| Rc::new(RefCell::new(ReactiveRuntime::new())));
        runtime.borrow_mut().set_windows(Rc::clone(&self.windows));
        let cx = Cx::new(Rc::clone(&runtime));
        runtime.borrow_mut().begin_build_window();
        let root = cx.enter_keyed("root", || match &root_factory {
            Some(factory) => factory(),
            // A declaration is always built from a factory; reaching here means the id named a
            // window that was not declared, which `open` already answered `None` for.
            None => crate::dsl::Element::empty(),
        });
        let (lw, lh) = logical;
        let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, lw, lh);
        engine.set_scale_factor(narrow::factor(scale));
        engine.set_background(self.background);
        #[cfg(feature = "hot-reload")]
        if let Some(factory) = root_factory {
            engine.set_root_factory(factory);
        }
        runtime.borrow_mut().end_build_window(true);

        // A write from a view or a worker wakes this window only: the machinery is the same, the
        // proxy is what the event loop turns into a frame for the surface it belongs to.
        let dirty = proxy.clone();
        engine.runtime().borrow_mut().set_on_dirty(move || {
            _ = dirty.send_event(());
        });
        // A finished task has queued a result but written no signal, so `on_dirty` cannot fire for
        // it: applying it needs a frame the completion has to ask for from the worker thread.
        let wake = parking_lot::Mutex::new(proxy.clone());
        engine.runtime().borrow_mut().set_wake_handle(move || {
            _ = wake.lock().send_event(());
        });
        engine
    }
}

/// The physical size, the logical size and the device-pixel ratio of a surface.
fn logical_size(surface: &dyn Surface) -> ((u32, u32), (u32, u32), f64) {
    let (width, height) = surface.size();
    let (pw, ph) = (width.max(1), height.max(1));
    let scale = surface.scale_factor();
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    // A logical size is a physical one divided by the scale: `narrow` rounds it and clamps it into a
    // `u32`, and the floor of one logical pixel keeps a window from reporting a zero-sized surface.
    let (lw, lh) = (
        narrow::counted(pw as f64 / scale, u32::MAX, Rounding::Nearest).max(1),
        narrow::counted(ph as f64 / scale, u32::MAX, Rounding::Nearest).max(1),
    );
    ((pw, ph), (lw, lh), scale)
}