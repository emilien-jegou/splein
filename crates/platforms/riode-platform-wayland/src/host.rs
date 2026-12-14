// Responsibility: Owns the overlay's wayland state — the protocol objects, one session per output, hot reload.
//
// The host is the app, not the screen. What it holds is what every surface shares: the connection,
// the four protocol states, the two optional managers, the config, the hot-reload supervisor and the
// map of sessions. What it does not hold is anything a monitor owns — see [`SurfaceSession`].
//
// A session per output is the whole point: events arrive naming a surface, so the map is keyed by
// `wl_surface.id()`, a proxy id that is hashable, unique, and never reused while the object lives.
// The alternative — one host comparing against one field — is a shell that exists on whichever
// monitor the compositor happened to list first.
//
// Nor does the host present one surface on behalf of all of them: each session has its own engine,
// its own reactive runtime and its own frame clock, because a surface is laid out for its own
// viewport and two monitors with two sizes cannot share one layout.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use smithay_client_toolkit::compositor::CompositorState;
use smithay_client_toolkit::data_device_manager::data_device::DataDevice;
use smithay_client_toolkit::data_device_manager::DataDeviceManagerState;
use smithay_client_toolkit::output::OutputState;
use smithay_client_toolkit::registry::RegistryState;
use smithay_client_toolkit::seat::SeatState;
use smithay_client_toolkit::shell::wlr_layer::LayerShell;
use smithay_client_toolkit::shell::WaylandSurface;
use wayland_client::backend::ObjectId;
use wayland_client::protocol::wl_data_device_manager::DndAction;
use wayland_client::protocol::{wl_output, wl_surface::WlSurface};
use wayland_client::{Connection, Proxy, QueueHandle};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1;

use riode_shared::backend::RenderOptions;
use riode_shared::foundation::LayerPaint;
use riode_shared::hot_reload::contract::LoadedUiContract;
use riode_shared::hot_reload::events::SupervisorEvent;
use riode_shared::hot_reload::DevSupervisor;
use riode_shared::runtime::Engine;

use crate::drag_out::DragInFlight;
use crate::item_hints::RiodeItemManagerV1;
use crate::open::{open, SurfaceBoot};
use crate::reload::{self, RootCell};
use crate::runner::{OutputPolicy, SurfacePolicy};
use crate::session::{InputRegion, SurfaceSession};

/// Makes an engine for a surface of the given logical size.
///
/// One per surface, and a factory rather than an engine: a monitor that appears after boot needs the
/// same build, and each surface needs its own reactive runtime — one runtime driving N engines would
/// make one screen's state a function of when the other drew.
pub(crate) type EngineFactory = Rc<dyn Fn(u32, u32) -> Engine>;

/// Runner-owned copy of the app-facing config, plus what the runner already resolved.
pub(crate) struct HostConfig {
    pub(crate) namespace: String,
    pub(crate) interactive: bool,
    /// The backdrop paint to compose and send, or `None` for the compositor's own fallback.
    pub(crate) backdrop: Option<LayerPaint>,
    /// The layer shape every surface takes.
    pub(crate) surface: SurfacePolicy,
    /// Which outputs get a surface.
    pub(crate) outputs: OutputPolicy,
    /// Logical size to open a surface at, before its first configure.
    pub(crate) boot_size: (u32, u32),
    /// The render dials, read once from the environment at boot: a frame's picture must not depend
    /// on when a variable was consulted, and every surface this app opens shares the one answer.
    pub(crate) options: RenderOptions,
}

impl HostConfig {
    /// The pointer region every surface declares: an interactive overlay takes the whole surface, a
    /// click-through one takes nothing and lets the desktop below keep its clicks.
    pub(crate) fn input_region(&self) -> InputRegion {
        if self.interactive {
            InputRegion::Full
        } else {
            InputRegion::Empty
        }
    }
}

/// Everything the host needs to exist, gathered so the constructor is one argument.
pub(crate) struct HostBoot {
    pub(crate) conn: Connection,
    pub(crate) qh: QueueHandle<OverlayHost>,
    pub(crate) registry_state: RegistryState,
    pub(crate) seat_state: SeatState,
    pub(crate) output_state: OutputState,
    /// The drag source's interface, when the compositor has one.
    pub(crate) data_device_manager: Option<DataDeviceManagerState>,
    pub(crate) compositor_state: CompositorState,
    pub(crate) layer_shell: LayerShell,
    pub(crate) effect_manager: Option<ExtBackgroundEffectManagerV1>,
    pub(crate) item_manager: Option<RiodeItemManagerV1>,
    pub(crate) cfg: HostConfig,
    pub(crate) build_engine: EngineFactory,
    pub(crate) dev: DevSupervisor,
}

/// The event-loop state: protocol objects, one session per surface, hot reload.
pub(crate) struct OverlayHost {
    conn: Connection,
    pub(crate) qh: QueueHandle<Self>,
    pub(crate) registry_state: RegistryState,
    pub(crate) seat_state: SeatState,
    pub(crate) output_state: OutputState,
    /// The drag source's interface, when the compositor has one.
    data_device_manager: Option<DataDeviceManagerState>,
    pub(crate) compositor_state: CompositorState,
    layer_shell: LayerShell,
    effect_manager: Option<ExtBackgroundEffectManagerV1>,
    item_manager: Option<RiodeItemManagerV1>,
    /// The seat, remembered because a drag begins at a pointer event and the data device belongs to
    /// the seat — and no pointer event names it.
    pub(crate) seat: Option<wayland_client::protocol::wl_seat::WlSeat>,
    /// The seat's data device, made when the seat first offers a pointer.
    data_device: Option<DataDevice>,
    /// The drag in flight: what it carries, and the protocol object that must outlive it.
    drag: Option<DragInFlight>,
    /// One session per presented surface, keyed by the `wl_surface` id every event routes by.
    pub(crate) surfaces: HashMap<ObjectId, SurfaceSession>,
    /// Outputs known but not yet opened. Opening builds a device, so it happens in the host's loop
    /// rather than inside a protocol dispatch.
    pending: Vec<wl_output::WlOutput>,
    pub(crate) cfg: HostConfig,
    build_engine: EngineFactory,
    pub(crate) dev: DevSupervisor,
    shared_root: RootCell,
}

impl OverlayHost {
    /// Builds the host around the protocol objects and queues the outputs it can already see.
    pub(crate) fn new(boot: HostBoot) -> Self {
        let pending: Vec<wl_output::WlOutput> = boot.output_state.outputs().collect();
        Self {
            conn: boot.conn,
            qh: boot.qh,
            registry_state: boot.registry_state,
            seat_state: boot.seat_state,
            output_state: boot.output_state,
            data_device_manager: boot.data_device_manager,
            compositor_state: boot.compositor_state,
            layer_shell: boot.layer_shell,
            effect_manager: boot.effect_manager,
            item_manager: boot.item_manager,
            seat: None,
            data_device: None,
            drag: None,
            surfaces: HashMap::new(),
            pending,
            cfg: boot.cfg,
            build_engine: boot.build_engine,
            dev: boot.dev,
            shared_root: Rc::new(Cell::new(None)),
        }
    }

    /// Whether a drag is being carried right now.
    pub(crate) fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Starts the drag a view queued, at the serial of the pointer event that asked for it.
    ///
    /// Answers whether a drag began. A view may queue a payload from any handler, so this is called
    /// on every pointer event that carries a serial and does nothing when the queue is empty — which
    /// is also what keeps a queued payload from being consumed by an unrelated motion later.
    pub(crate) fn start_drag_out(
        &mut self,
        qh: &QueueHandle<Self>,
        surface: &WlSurface,
        seat: &wayland_client::protocol::wl_seat::WlSeat,
        serial: u32,
    ) -> bool {
        let Some(payload) = self
            .session_mut(surface)
            .and_then(|session| session.engine.runtime().borrow_mut().take_drag_out())
        else {
            return false;
        };
        if self.data_device_manager.is_none() {
            tracing::warn!(
                "{}: a drag was asked for, but the compositor has no wl_data_device_manager",
                self.cfg.namespace
            );
            return false;
        }
        if self.dragging() {
            tracing::warn!(
                "{}: a drag is already in flight; the new payload is dropped",
                self.cfg.namespace
            );
            return false;
        }
        // The device is per seat and created once, on the first drag: a compositor may announce the
        // seat after the first surface exists.
        if self.data_device.is_none() {
            self.data_device = self
                .data_device_manager
                .as_ref()
                .map(|manager| manager.get_data_device(qh, seat));
        }
        let source = {
            let Some(manager) = self.data_device_manager.as_ref() else {
                return false;
            };
            manager.create_drag_and_drop_source(
                qh,
                payload.mime_types(),
                DndAction::Copy | DndAction::Move,
            )
        };
        let Some(device) = self.data_device.as_ref() else {
            return false;
        };
        let started = DragInFlight { payload, source }.start(device, surface, serial);
        self.drag = Some(started);
        tracing::debug!("{}: drag started from {:?}", self.cfg.namespace, surface.id());
        true
    }

    /// The drag in flight, for the source's event handlers.
    pub(crate) fn drag(&self) -> Option<&DragInFlight> {
        self.drag.as_ref()
    }

    /// Ends the drag in flight: the compositor is done with the source, so it may be destroyed.
    pub(crate) fn end_drag(&mut self) {
        if self.drag.take().is_some() {
            tracing::debug!("{}: drag finished", self.cfg.namespace);
        }
    }

    /// The session an event naming `surface` belongs to, if that surface is still open.
    pub(crate) fn session_mut(&mut self, surface: &WlSurface) -> Option<&mut SurfaceSession> {
        self.surfaces.get_mut(&surface.id())
    }

    /// Queues an output for a surface. Called for every output the compositor announces.
    pub(crate) fn announce_output(&mut self, output: wl_output::WlOutput) {
        if self.pending.contains(&output) {
            return;
        }
        self.pending.push(output);
    }

    /// Whether the output policy still wants another surface.
    fn wants_surface(&self) -> bool {
        match self.cfg.outputs {
            OutputPolicy::EveryOutput => true,
            OutputPolicy::FirstOutput => self.surfaces.is_empty(),
        }
    }

    /// Opens a session for every queued output the policy wants, and logs one line per surface.
    pub(crate) fn open_pending(&mut self) {
        let queued = std::mem::take(&mut self.pending);
        for output in queued {
            if !self.wants_surface() {
                break;
            }
            if self
                .surfaces
                .values()
                .any(|session| session.output.as_ref() == Some(&output))
            {
                continue;
            }
            let scale = self
                .output_state
                .info(&output)
                .map_or(1, |info| info.scale_factor);
            let engine = (self.build_engine)(self.cfg.boot_size.0, self.cfg.boot_size.1);
            let boot = SurfaceBoot {
                conn: &self.conn,
                qh: &self.qh,
                compositor: &self.compositor_state,
                layer_shell: &self.layer_shell,
                effect_manager: self.effect_manager.as_ref(),
                item_manager: self.item_manager.as_ref(),
                cfg: &self.cfg,
                output: Some(output.clone()),
                scale,
                engine,
            };
            match open(boot) {
                Ok(mut session) => {
                    reload::install(&mut session, &self.shared_root);
                    tracing::info!(
                        "{}: surface opened (output {} at {scale}x, booted at {} logical px)",
                        self.cfg.namespace,
                        self.output_name(&output),
                        self.cfg.boot_size.0,
                    );
                    self.surfaces.insert(session.key(), session);
                }
                Err(error) => {
                    tracing::error!(
                        "{}: no surface for output {} ({error})",
                        self.cfg.namespace,
                        self.output_name(&output)
                    );
                }
            }
        }
    }

    /// The connector name of an output, for a log line a person can match to a screen.
    fn output_name(&self, output: &wl_output::WlOutput) -> String {
        self.output_state
            .info(output)
            .and_then(|info| info.name)
            .unwrap_or_else(|| format!("{:?}", output.id()))
    }

    /// Drops every session bound to an output that went away.
    pub(crate) fn drop_output(&mut self, output: &wl_output::WlOutput) {
        let doomed: Vec<ObjectId> = self
            .surfaces
            .iter()
            .filter(|(_, session)| session.output.as_ref() == Some(output))
            .map(|(key, _)| key.clone())
            .collect();
        for key in doomed {
            self.close(key);
        }
    }

    /// Drops one surface: its engine and swapchain first, then the layer surface they painted into.
    ///
    /// The order matters. `wgpu`'s surface holds the `wl_surface` alive and may still send requests
    /// when it is dropped, so the protocol object goes last.
    pub(crate) fn close(&mut self, key: ObjectId) {
        let Some(session) = self.surfaces.remove(&key) else {
            return;
        };
        let surface = session.layer.wl_surface().clone();
        drop(session);
        surface.destroy();
        tracing::info!(
            "{}: surface closed, {} left",
            self.cfg.namespace,
            self.surfaces.len()
        );
    }

    /// Pumps hot reload. Returns true when the engines have a new tree to present.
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

    /// Resolves the freshly loaded image and points every surface's engine at it.
    fn adopt_ui(&mut self) -> bool {
        let contract = match LoadedUiContract::resolve(self.dev.loader()) {
            Ok(contract) => contract,
            Err(err) => {
                tracing::warn!("{}: hot image rejected ({err})", self.cfg.namespace);
                return false;
            }
        };
        self.shared_root.set(Some(contract.root));
        for session in self.surfaces.values_mut() {
            reload::install(session, &self.shared_root);
            session.engine.queue_full_reload();
        }
        tracing::info!(
            "{}: hot image adopted on {} surface(s)",
            self.cfg.namespace,
            self.surfaces.len()
        );
        !self.surfaces.is_empty()
    }

    /// Presents one frame on every surface, so a reload that has not been configured yet is not lost.
    pub(crate) fn boot_present(&mut self) {
        let qh = self.qh.clone();
        for session in self.surfaces.values_mut() {
            session.advance();
            session.present(&qh);
        }
    }
}
