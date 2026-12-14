// Responsibility: The protocol state a layer-shell app holds, the surfaces it opened, and what it tells the loop.

//! Everything shared, and nothing per frame.
//!
//! This is the state a `Dispatch` implementation needs: the connection, the five protocol states, the
//! two managers the riode plugin adds, the seat, and the surfaces those are all about. It is separate
//! from the loop ([`super::host`]) for one structural reason — a `Dispatch` callback is handed
//! `&mut State` while an event queue is dispatching, so the state cannot be the queue's owner.
//!
//! Events are *collected*, never delivered: a protocol callback that called the loop's sink would
//! re-enter the queue it is being dispatched from. So a callback pushes a [`HostEvent`] onto an
//! outbox and the loop empties it, which also keeps the order the compositor spoke in.

use std::collections::HashMap;
use std::sync::Arc;

use smithay_client_toolkit::compositor::CompositorState;
use smithay_client_toolkit::data_device_manager::data_device::DataDevice;
use smithay_client_toolkit::data_device_manager::DataDeviceManagerState;
use smithay_client_toolkit::output::OutputState;
use smithay_client_toolkit::registry::RegistryState;
use smithay_client_toolkit::seat::SeatState;
use smithay_client_toolkit::shell::wlr_layer::{LayerShell, LayerSurface};
use smithay_client_toolkit::shell::WaylandSurface;
use wayland_client::backend::ObjectId;
use wayland_client::protocol::{
    wl_display::WlDisplay, wl_output, wl_seat, wl_surface::WlSurface,
};
use wayland_client::{Proxy, QueueHandle};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1;

use riode_core::app::host::HostEvent;
use riode_core::app::surface::{Surface, SurfaceId};
use riode_core::app::window::WindowId;

use super::config::{LayerShell as Config, OutputPolicy};
use super::drag_out::DragInFlight;
use super::hints::Hints;
use super::item_hints::RiodeItemManagerV1;
use super::redraw::Redraw;
use super::surface::SurfaceHandle;

/// One surface the app is drawing into: the protocol object, the seam handle, and what belongs to it.
pub(crate) struct Presented {
    /// The layer-shell surface; its `wl_surface` id is the key it routes by.
    pub(crate) layer: LayerSurface,
    /// The same surface as the loop sees it.
    pub(crate) handle: SurfaceHandle,
    /// The declaration it was opened for, which is how a popup finds its parent.
    pub(crate) window: WindowId,
    /// The output it covers, when it is bound to one.
    pub(crate) output: Option<wl_output::WlOutput>,
    /// The blur region and stage stack it carries.
    pub(crate) hints: Hints,
    /// The surface this popup hangs off, or `None` for a declared window.
    pub(crate) parent: Option<SurfaceId>,
    /// The logical size from the last configure.
    pub(crate) logical: (u32, u32),
}

impl Presented {
    /// Whether this surface is a popup: no declaration of its own, and gone with its parent.
    pub(crate) fn is_popup(&self) -> bool {
        self.parent.is_some()
    }
}

/// Everything the protocol needs to exist, gathered so construction is one argument.
pub(crate) struct ClientBoot {
    pub(crate) display: WlDisplay,
    pub(crate) qh: QueueHandle<Client>,
    pub(crate) registry: RegistryState,
    pub(crate) compositor: CompositorState,
    pub(crate) layer_shell: LayerShell,
    pub(crate) seat: SeatState,
    pub(crate) output: OutputState,
    pub(crate) data_device_manager: Option<DataDeviceManagerState>,
    pub(crate) effect_manager: Option<ExtBackgroundEffectManagerV1>,
    pub(crate) item_manager: Option<RiodeItemManagerV1>,
    pub(crate) config: Config,
    pub(crate) redraw: Arc<Redraw>,
}

/// The protocol state, the surfaces, and what the loop is owed.
pub(crate) struct Client {
    pub(crate) display: WlDisplay,
    pub(crate) qh: QueueHandle<Self>,
    pub(crate) registry: RegistryState,
    pub(crate) compositor: CompositorState,
    pub(crate) layer_shell: LayerShell,
    pub(crate) seat: SeatState,
    pub(crate) output: OutputState,
    pub(crate) data_device_manager: Option<DataDeviceManagerState>,
    pub(crate) effect_manager: Option<ExtBackgroundEffectManagerV1>,
    pub(crate) item_manager: Option<RiodeItemManagerV1>,
    pub(crate) config: Config,
    pub(crate) redraw: Arc<Redraw>,
    /// One entry per surface on screen, keyed by the `wl_surface` id every event routes by.
    pub(crate) surfaces: HashMap<ObjectId, Presented>,
    /// Outputs announced and not yet covered by a surface, oldest first.
    pub(crate) pending: Vec<wl_output::WlOutput>,
    /// The seat, remembered because a drag begins at a pointer event and no event names the seat.
    pub(crate) seat_proxy: Option<wl_seat::WlSeat>,
    /// The seat's data device, made on the first drag.
    pub(crate) data_device: Option<DataDevice>,
    /// The drag in flight, and the protocol object that must outlive it.
    pub(crate) drag: Option<DragInFlight>,
    /// What the loop is owed, in the order the compositor said it.
    pub(crate) outbox: Vec<HostEvent>,
    /// The surface of the last press and its serial, which is where a drag may begin: the serial
    /// exists only in the press, and `start_drag` refuses anything else.
    pub(crate) last_press: Option<(SurfaceId, u32)>,
}

impl Client {
    pub(crate) fn new(boot: ClientBoot) -> Self {
        let pending: Vec<wl_output::WlOutput> = boot.output.outputs().collect();
        Self {
            display: boot.display,
            qh: boot.qh,
            registry: boot.registry,
            compositor: boot.compositor,
            layer_shell: boot.layer_shell,
            seat: boot.seat,
            output: boot.output,
            data_device_manager: boot.data_device_manager,
            effect_manager: boot.effect_manager,
            item_manager: boot.item_manager,
            config: boot.config,
            redraw: boot.redraw,
            surfaces: HashMap::new(),
            pending,
            seat_proxy: None,
            data_device: None,
            drag: None,
            outbox: Vec::new(),
            last_press: None,
        }
    }

    /// How many surfaces one declaration becomes here.
    ///
    /// A layer shell covers screens: the answer is the number the compositor has announced, so a bar
    /// is one declaration and every monitor shows it. [`OutputPolicy::FirstOutput`] is the app saying
    /// "one, wherever it lands".
    pub(crate) fn surface_count(&self) -> u32 {
        match self.config.outputs {
            OutputPolicy::FirstOutput => 1,
            OutputPolicy::EveryOutput => {
                let known = self.output.outputs().count();
                u32::try_from(known).unwrap_or(1).max(1)
            }
        }
    }

    /// The surface an event naming `surface` is about.
    pub(crate) fn presented(&mut self, surface: &WlSurface) -> Option<&mut Presented> {
        self.surfaces.get_mut(&surface.id())
    }

    /// Registers a freshly created surface and hands the loop its handle.
    pub(crate) fn install(
        &mut self,
        layer: SurfaceHandle,
        window: WindowId,
        output: Option<wl_output::WlOutput>,
        parent: Option<SurfaceId>,
    ) -> Arc<dyn Surface> {
        let state = layer.state();
        let wl_surface = state.wl_surface();
        let blur = self
            .effect_manager
            .as_ref()
            .map(|manager| super::background_effect::effect_for_surface(manager, &self.qh, &wl_surface));
        let item = self
            .item_manager
            .as_ref()
            .map(|manager| super::item_hints::item_for_surface(manager, &self.qh, &wl_surface));
        let hints = Hints::new(blur, item, self.config.backdrop.clone());
        self.surfaces.insert(
            wl_surface.id(),
            Presented {
                layer: state.layer_surface(),
                handle: layer.clone(),
                window,
                output,
                hints,
                parent,
                logical: (1, 1),
            },
        );
        Arc::clone(state) as Arc<dyn Surface>
    }

    /// The next screen a surface belongs on, taken from the pending queue.
    pub(crate) fn next_output(&mut self) -> Option<wl_output::WlOutput> {
        if matches!(self.config.outputs, OutputPolicy::FirstOutput)
            && self.surfaces.values().any(|presented| !presented.is_popup())
        {
            return None;
        }
        let covered: Vec<ObjectId> = self
            .surfaces
            .values()
            .filter_map(|presented| presented.output.as_ref().map(Proxy::id))
            .collect();
        let index = self
            .pending
            .iter()
            .position(|output| !covered.contains(&output.id()))?;
        Some(self.pending.remove(index))
    }

    /// Drops a surface: its entry first, then the protocol object they painted into.
    ///
    /// The order matters. `wgpu`'s surface holds the `wl_surface` alive and may still send requests
    /// when it is dropped, so the protocol object goes last.
    pub(crate) fn close(&mut self, key: &ObjectId) {
        let Some(presented) = self.surfaces.remove(key) else {
            return;
        };
        let surface = presented.layer.wl_surface().clone();
        drop(presented);
        surface.destroy();
    }

    /// Drops every surface bound to an output that went away, and says so.
    pub(crate) fn drop_output(&mut self, output: &wl_output::WlOutput) {
        let doomed: Vec<ObjectId> = self
            .surfaces
            .iter()
            .filter(|(_, presented)| presented.output.as_ref() == Some(output))
            .map(|(key, _)| key.clone())
            .collect();
        self.pending.retain(|pending| pending != output);
        for key in doomed {
            if let Some(presented) = self.surfaces.get(&key) {
                self.outbox.push(HostEvent::Gone {
                    surface: presented.handle.state().id(),
                });
            }
            self.close(&key);
        }
    }
}
