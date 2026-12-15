// Responsibility: Turning a declared window into a live surface — window, runtime, engine, backend — at boot and lazily.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::backend::BackendFactory;
use super::imports::*;
use super::slot::{OpenedWindow, SlotOwner};
use crate::app::window::{WindowId, Windows};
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
    /// Answers `None` when the platform refuses a surface or its backend cannot start. A request for
    /// a window the app never declared cannot get here (the hook resolves the key first), so `None`
    /// is an operational failure for the caller to report.
    pub(crate) fn open(
        &self,
        host: &mut dyn Host,
        id: WindowId,
    ) -> Option<(OpenedWindow, BootTiming)> {
        let decl = self.windows.decl(id)?;
        let options = &decl.options;

        let phase = Instant::now();
        let Some(surface) = host.open(id, options) else {
            tracing::error!(
                "riode: window {:?} could not be created; the platform refused a surface",
                decl.key
            );
            return None;
        };
        let timing = BootTiming {
            window: phase.elapsed(),
            ..BootTiming::default()
        };

        let ((pw, ph), (lw, lh), scale) = logical_size(surface.as_ref());
        let phase = Instant::now();
        let engine = self.engine(id, (lw, lh), scale, &host.waker());
        let timing = BootTiming {
            ui: phase.elapsed(),
            ..timing
        };

        let phase = Instant::now();
        let backend = match (self.backend_factory)(Arc::clone(&surface), pw, ph) {
            Ok(backend) => backend,
            Err(error) => {
                tracing::error!(
                    "riode: backend init failed for window {:?}: {error:?}",
                    decl.key
                );
                return None;
            }
        };
        let timing = BootTiming {
            backend: phase.elapsed(),
            ..timing
        };

        // Recorded here rather than by the caller: a window that exists is open, and every door that
        // builds one comes through this function.
        self.windows.note_open(id, true);

        Some((
            OpenedWindow {
                owner: SlotOwner::Window(id),
                surface,
                engine,
                backend,
                hidden: !options.visible,
                dismiss: None,
            },
            timing,
        ))
    }

    /// Opens a declared window as every surface the host gives it.
    ///
    /// One answer for an ordinary window, and one per screen for a host that repeats the declaration
    /// ([`Host::surfaces`]) — a bar on three monitors is three layouts of one root, so each surface
    /// gets its own runtime, engine and backend. The runtimes are *not* shared between them for the
    /// reason two windows' are not: the viewport, the focus tree and the pointer are per surface, and
    /// one runtime driving three engines would answer `use_window_size()` with whichever screen
    /// resized last.
    ///
    /// A surface the platform refuses stops the set: half a bar on a two-screen desktop is a state
    /// nobody asked for, and the caller reports the refusal once.
    pub(crate) fn open_all(
        &self,
        host: &mut dyn Host,
        id: WindowId,
    ) -> Vec<(OpenedWindow, BootTiming)> {
        let surfaces = host.surfaces().max(1);
        let mut opened = Vec::with_capacity(usize::try_from(surfaces).unwrap_or(1));
        for _ in 0..surfaces {
            let Some(one) = self.open(host, id) else {
                break;
            };
            opened.push(one);
        }
        opened
    }

    /// Opens a popup surface and lays its content out in the parent window's runtime.
    ///
    /// The runtime is the point. A menu is not a second app: it reads the page's signals and its items
    /// write them, and the only way a handle in one tree reaches the other is that both resolve the
    /// same ambient runtime. So the popup's engine is a *satellite* — its own arena, its own surface
    /// and its own backend, over the window's runtime.
    ///
    /// Answers `None` when the host has no popups, which a host says by leaving `open_popup` at its
    /// default: the caller above draws the popup as an overlay instead, inside the parent's rect.
    pub(crate) fn open_popup(
        &self,
        host: &mut dyn Host,
        window: &Engine,
        ask: &PopupAsk,
    ) -> Option<OpenedWindow> {
        let request = &ask.request;
        let surface = host.open_popup(request)?;
        let ((pw, ph), (lw, lh), scale) = logical_size(surface.as_ref());

        let runtime = window.runtime();
        let (w, h) = (lw, lh);
        let root = {
            let cx = Cx::new(Rc::clone(&runtime));
            runtime.borrow_mut().begin_build_window();
            // A scope of its own, numbered: two popups over one window must not seat their hooks in
            // the same place, and a popup's root must not seat its hooks where the window's root did.
            static NEXT_POPUP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
            let site = format!(
                "popup:{}",
                NEXT_POPUP.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            );
            let root = cx.enter_keyed(site, || (ask.root)());
            runtime.borrow_mut().end_build_window(true);
            root
        };

        let mut engine = Engine::satellite_with_runtime()
            .runtime(runtime)
            .root(root)
            .width(w)
            .height(h)
            .call();
        engine.set_scale_factor(narrow::factor(scale));
        engine.set_background(self.background);
        // The size the backend presents at is the surface's, not the request's: a host that had to
        // shrink the popup to keep it on screen knows the real number and core does not.
        // A rasterizer that cannot start is not the whole app's failure the way a window's is: the
        // menu simply does not appear, and the page it belongs to keeps running.
        let Ok(backend) = (self.backend_factory)(Arc::clone(&surface), pw, ph) else {
            tracing::error!("riode: a popup's backend failed to start; the popup is dropped");
            return None;
        };
        Some(OpenedWindow {
            owner: SlotOwner::Popup {
                parent: request.parent,
                marker: ask.marker,
            },
            surface,
            engine,
            backend,
            dismiss: ask.dismiss.clone(),
            // Shown by its first frame, like a window declared `visible: false`: a popup drawn from a
            // blank surface is a flash of nothing where a menu should be.
            hidden: true,
        })
    }

    /// Builds a window's engine: a fresh runtime of its own, the declared root, and the app's chrome.
    ///
    /// The runtime is *not* shared (see `windows.md`): every hook-visible ambient — the viewport, the
    /// focus tree, the clipboard mirror — is per window, so two windows on one runtime would answer
    /// `use_window_size()` with whichever window resized last.
    fn engine(&self, id: WindowId, logical: (u32, u32), scale: f64, waker: &Waker) -> Engine {
        let root_factory = self.windows.decl(id).map(|decl| Rc::clone(&decl.root));
        let runtime = self
            .runtime
            .borrow_mut()
            .take()
            .unwrap_or_else(|| Rc::new(RefCell::new(ReactiveRuntime::new())));
        runtime.borrow_mut().set_windows(Rc::clone(&self.windows));
        runtime.borrow_mut().set_window_id(id);
        let cx = Cx::new(Rc::clone(&runtime));
        runtime.borrow_mut().begin_build_window();
        let root = cx.enter_keyed("root", || match &root_factory {
            Some(factory) => factory(),
            // A declaration is always built from a factory; reaching here means the id named a
            // window that was not declared, which `open` already answered `None` for.
            None => crate::dsl::Element::empty(),
        });
        let (lw, lh) = logical;
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(lw)
            .height(lh)
            .call();
        engine.set_scale_factor(narrow::factor(scale));
        engine.set_background(self.background);
        #[cfg(feature = "hot-reload")]
        if let Some(factory) = root_factory {
            engine.set_root_factory(factory);
        }
        runtime.borrow_mut().end_build_window(true);

        // A write from a view or a worker wakes this window only: the machinery is the same, and the
        // waker is what the host turns into a frame for the surface it belongs to.
        let dirty = waker.clone();
        engine.runtime().borrow_mut().set_on_dirty(move || {
            dirty.wake();
        });
        // A finished task has queued a result but written no signal, so `on_dirty` cannot fire for
        // it: applying it needs a frame the completion has to ask for from the worker thread.
        let wake = waker.clone();
        engine.runtime().borrow_mut().set_wake_handle(move || {
            wake.wake();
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
