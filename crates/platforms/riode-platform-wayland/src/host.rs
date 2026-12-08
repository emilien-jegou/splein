// Responsibility: Owns the overlay's wayland state and turns its events into presented frames.
//
// One layer surface, one engine, one backend. There is no per-island surface, no SHM buffer and no
// rasterizer here: a frame is `frame_flow::present_one` into [`WaylandBackend`], and the compositor
// gets it through the swapchain. Glass is a *hint* on this surface (`riode-item-v1`,
// `ext-background-effect-v1`), so N glass shapes in the scene are N shapes in the hint — not N
// surfaces to keep in sync.
//
// What this file owns and a second platform would own differently: the protocol types, the
// configure/frame-callback pacing, and the pointer bridge. Everything below the backend call is
// portable.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use smithay_client_toolkit::compositor::CompositorState;
use smithay_client_toolkit::output::OutputState;
use smithay_client_toolkit::registry::RegistryState;
use smithay_client_toolkit::seat::SeatState;
use smithay_client_toolkit::shell::wlr_layer::LayerSurface;
use smithay_client_toolkit::shell::WaylandSurface;
use wayland_client::QueueHandle;
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1;

use riode_shared::app::extension::AppExtension;
use riode_shared::app::runner::frame_flow;
use riode_shared::foundation::{Point, ResolvedRect};
use riode_shared::hot_reload::contract::LoadedUiContract;
use riode_shared::hot_reload::events::SupervisorEvent;
use riode_shared::hot_reload::{ComponentRootFn, DevSupervisor, SharedFactory};
use riode_shared::prelude::*;
use riode_shared::runtime::Engine;

use crate::background_effect::upload_blur_region;
use crate::item_hints::{upload_item_shape, upload_stage, RiodeItemV1, Stage};
use crate::stage::stages_for;
use crate::WaylandBackend;

/// Longest step the engine may take in one tick, so a stalled host does not fast-forward motion.
const MAX_STEP: f32 = 0.1;

/// The one surface this host presents into.
pub(crate) struct HostSurface {
    pub(crate) layer: LayerSurface,
    /// Logical size from the last configure; the backend keeps the physical one.
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) configured: bool,
    /// Set between `frame()` request and its callback: a commit while a buffer is pending would
    /// present twice for one refresh, so paint waits instead.
    pub(crate) waiting_for_frame: bool,
}

/// Runner-owned copy of the app-facing config.
pub(crate) struct HostConfig {
    pub namespace: String,
    pub interactive: bool,
    /// The backdrop paint to compose and send, or `None` for the compositor's own fallback.
    pub backdrop: Option<riode_shared::foundation::LayerPaint>,
}

fn placeholder_root() -> impl IntoElement {
    group()
        .w(400.0)
        .h(100.0)
        .child([text("building hot-ui…").into_element()])
        .into_element()
}

/// The event-loop state: protocol objects, engine, backend, hot reload.
pub struct OverlayHost {
    pub(crate) qh: QueueHandle<Self>,
    pub(crate) registry_state: RegistryState,
    pub(crate) seat_state: SeatState,
    pub(crate) output_state: OutputState,
    pub(crate) compositor_state: CompositorState,
    pub(crate) surface: HostSurface,
    pub(crate) engine: Engine,
    pub(crate) backend: WaylandBackend,
    pub(crate) cfg: HostConfig,
    /// Device px per logical px, from the output the surface landed on.
    pub(crate) scale: i32,
    /// One effect + one item object: the protocols allow at most one per surface.
    pub(crate) effect: Option<ExtBackgroundEffectSurfaceV1>,
    pub(crate) item: Option<RiodeItemV1>,
    /// Physical size waiting for the next present (`None` = unchanged).
    pub(crate) pending_resize: Option<(u32, u32)>,
    pub(crate) last_frame: Option<Instant>,
    pub(crate) pointer_down: bool,
    pub(crate) dev: DevSupervisor,
    pub(crate) shared_root: Rc<Cell<Option<ComponentRootFn>>>,
    pub(crate) factory_installed: bool,
}

impl OverlayHost {
    /// Builds the host around a surface that is already committed and waiting for its configure.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        qh: QueueHandle<Self>,
        registry_state: RegistryState,
        seat_state: SeatState,
        output_state: OutputState,
        compositor_state: CompositorState,
        surface: HostSurface,
        engine: Engine,
        backend: WaylandBackend,
        cfg: HostConfig,
        effect: Option<ExtBackgroundEffectSurfaceV1>,
        item: Option<RiodeItemV1>,
        dev: DevSupervisor,
    ) -> Self {
        Self {
            qh,
            registry_state,
            seat_state,
            output_state,
            compositor_state,
            surface,
            engine,
            backend,
            cfg,
            scale: 1,
            effect,
            item,
            pending_resize: None,
            last_frame: None,
            pointer_down: false,
            dev,
            shared_root: Rc::new(Cell::new(None)),
            factory_installed: false,
        }
    }

    /// Root factory for the first engine build: the placeholder until a dylib is adopted.
    pub(crate) fn boot_factory() -> SharedFactory {
        Rc::new(|| placeholder_root().into_element())
    }

    /// Pumps hot reload. Returns true when the engine has a new tree to present.
    pub(crate) fn hot_poll(&mut self) -> bool {
        match self.dev.poll() {
            SupervisorEvent::LibraryReady => self.adopt_ui(),
            SupervisorEvent::BuildFailed { cause, .. } => {
                tracing::error!("{}: hot build failed ({cause})", self.cfg.namespace);
                false
            }
            _ => false,
        }
    }

    /// Resolves the freshly loaded image and points the engine's root at it.
    fn adopt_ui(&mut self) -> bool {
        let contract = match LoadedUiContract::resolve(self.dev.loader()) {
            Ok(contract) => contract,
            Err(err) => {
                tracing::warn!("{}: hot image rejected ({err})", self.cfg.namespace);
                return false;
            }
        };
        self.shared_root.set(Some(contract.root));
        if !self.factory_installed {
            self.factory_installed = true;
            // Re-runs the *current* image on every rebuild, so hook state survives the swap.
            let shared = Rc::clone(&self.shared_root);
            let factory: SharedFactory = Rc::new(move || match shared.get() {
                Some(root) => root(),
                None => placeholder_root().into_element(),
            });
            self.engine.set_root_factory(factory);
        }
        self.engine.queue_full_reload();
        tracing::info!("{}: hot image adopted", self.cfg.namespace);
        true
    }

    /// Presents one frame and asks the compositor for the callback that will schedule the next.
    ///
    /// One callback at a time: a pointer or configure present while one is outstanding renders
    /// (the scene changed) but does not queue a second, so a burst collapses into one repaint per
    /// refresh instead of a runaway callback chain.
    pub(crate) fn present(&mut self) {
        if !self.surface.configured {
            return;
        }
        if !self.surface.waiting_for_frame {
            let wl_surface = self.surface.layer.wl_surface().clone();
            wl_surface.frame(&self.qh, wl_surface.clone());
            self.surface.waiting_for_frame = true;
        }
        let resize = self.pending_resize.take();
        let mut no_extensions: [Box<dyn AppExtension>; 0] = [];
        frame_flow::present_one(
            &mut self.engine,
            &mut self.backend,
            &mut no_extensions,
            resize,
            self.scale as f64,
        );
    }

    /// Surface-extent hints: the layer *is* the effect area, so the blur region and the input region
    /// are the surface rectangle. Three hints describe one surface, and they are sent together so
    /// they cannot disagree: the blur region, the shape, and — when the app declared a backdrop
    /// paint — the stage stack the plugin draws.
    pub(crate) fn upload_surface_hints(&mut self) {
        let (w, h) = (self.surface.width, self.surface.height);
        if w == 0 || h == 0 {
            return;
        }
        if let Some(effect) = self.effect.as_ref() {
            upload_blur_region(
                &self.qh,
                self.compositor_state.wl_compositor(),
                effect,
                &[ResolvedRect::new(0.0, 0.0, w as f32, h as f32)],
            );
        }
        if let Some(item) = self.item.as_ref() {
            // The shape is the surface, which is what the hint has to agree with after a resize.
            upload_item_shape(item, 0.0, 0.0, w as f64, h as f64, [0.0; 4]);
            // The stack: one stage per fusion group of the app's backdrop paint, composed by the
            // engine's own composer. A configure is the only time this changes, and restating the
            // whole stack is how a shrinking one cannot leak — the plugin latches by index.
            let scale = self.scale.max(1) as f32;
            let device = (w as f32 * scale, h as f32 * scale);
            let stages = self
                .cfg
                .backdrop
                .as_ref()
                .map_or_else(Vec::new, |paint| stages_for(paint, device, scale));
            item.clear_stages();
            for (index, stage) in stages.iter().enumerate() {
                upload_stage(
                    item,
                    &Stage {
                        stack_index: index as i32,
                        wgsl: &stage.wgsl,
                        uniforms: &stage.uniforms,
                        geo: &stage.geo,
                        capture: stage.capture,
                        capture_ratio: stage.capture_ratio,
                        backdrop: stage.backdrop,
                        backdrop_sigma: stage.backdrop_sigma,
                    },
                );
            }
        }
    }

    /// The pointer region: the whole surface when interactive, empty (click-through) otherwise.
    pub(crate) fn sync_input_region(&mut self) {
        let region = self.compositor_state.wl_compositor().create_region(&self.qh, ());
        if self.cfg.interactive {
            region.add(0, 0, self.surface.width as i32, self.surface.height as i32);
        }
        self.surface
            .layer
            .wl_surface()
            .set_input_region(Some(&region));
        region.destroy();
    }

    pub(crate) fn pointer_event(&mut self, position: Point, phase: PointerPhase) {
        if !self.cfg.interactive {
            return;
        }
        self.engine.queue_pointer_event(PointerEvent {
            position,
            button: PointerButton::Primary,
            phase,
            // The overlay is a mouse surface: one contact, and the platform reports no others.
            id: riode_shared::input::PointerId::PRIMARY,
            click_count: 0,
            kind: riode_shared::input::PointerKind::Mouse,
            force: None,
            shift: false,
            alt: false,
            ctrl: false,
            meta: false,
        });
        self.advance();
        self.present();
    }

    /// Ticks the engine by the wall time since the last tick.
    pub(crate) fn advance(&mut self) {
        let now = Instant::now();
        let dt = self
            .last_frame
            .replace(now)
            .map_or(0.0, |prev| now.duration_since(prev).as_secs_f32().min(MAX_STEP));
        self.engine.advance(dt);
    }

    /// Builds the engine and renders the first frame, so the first commit has content.
    pub(crate) fn boot_present(&mut self) {
        self.advance();
        self.present();
    }
}
