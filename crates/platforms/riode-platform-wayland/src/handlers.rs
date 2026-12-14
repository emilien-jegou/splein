// Responsibility: The protocol dispatch a layer-shell host owes — every interface it touches, routed to the surface it names.

//! Table stakes, not host policy.
//!
//! Every event here names a *surface*, so every one routes by `wl_surface.id()` and does nothing when
//! that surface is no longer open. One lookup is what makes N screens the same code as one: the
//! protocol already said which screen it meant.
//!
//! Nothing in this file calls the loop. A callback runs inside `dispatch_pending`, and delivering the
//! loop's sink from there would re-enter the queue it is being dispatched from — so an event is pushed
//! onto the outbox in [`Client`] and the loop empties it, in the order the compositor spoke in.

use smithay_client_toolkit::compositor::CompositorHandler;
use smithay_client_toolkit::data_device_manager::data_device::DataDeviceHandler;
use smithay_client_toolkit::data_device_manager::data_offer::{DataOfferHandler, DragOffer};
use smithay_client_toolkit::data_device_manager::data_source::DataSourceHandler;
use smithay_client_toolkit::data_device_manager::WritePipe;
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::pointer::{PointerEvent as SctkPointerEvent, PointerEventKind, PointerHandler};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::wlr_layer::{LayerShellHandler, LayerSurface, LayerSurfaceConfigure};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::{
    delegate_compositor, delegate_data_device, delegate_layer, delegate_output, delegate_pointer,
    delegate_registry, delegate_seat, registry_handlers,
};
use wayland_client::protocol::{
    wl_data_device, wl_data_device_manager::DndAction, wl_data_source::WlDataSource, wl_output,
    wl_pointer, wl_region, wl_seat, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1;
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1;

use riode_core::app::host::HostEvent;
use riode_core::app::surface::Surface;
use riode_core::app::input::InputEvent;


use super::client::Client;
use super::input;
use super::item_hints::{RiodeItemManagerV1, RiodeItemV1};
use super::px::{scalar, whole, Edge};

// Empty bodies: these interfaces genuinely have no events.
delegate_noop!(Client: wl_region::WlRegion);
delegate_noop!(Client: ExtBackgroundEffectSurfaceV1);
delegate_noop!(Client: RiodeItemV1);

// NOT delegate_noop: both managers send events (`finished`, `capabilities`) and noop traps any
// received event with `unreachable!()`. Ignored — the globals simply go away with the plugin.
impl Dispatch<RiodeItemManagerV1, ()> for Client {
    fn event(
        _: &mut Self,
        _: &RiodeItemManagerV1,
        _: <RiodeItemManagerV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtBackgroundEffectManagerV1, ()> for Client {
    fn event(
        _: &mut Self,
        _: &ExtBackgroundEffectManagerV1,
        _: <ExtBackgroundEffectManagerV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_compositor!(Client);
delegate_data_device!(Client);
delegate_layer!(Client);
delegate_output!(Client);
delegate_seat!(Client);
delegate_pointer!(Client);
delegate_registry!(Client);

impl ProvidesRegistryState for Client {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

impl CompositorHandler for Client {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        new_scale: i32,
    ) {
        let Some(presented) = self.presented(surface) else {
            return;
        };
        presented.handle.state().rescaled(new_scale);
        let id = presented.handle.state().id();
        // The physical size moved even though the logical one may not have: the loop recomputes its
        // viewport, and a frame is owed for it.
        self.outbox.push(HostEvent::Input {
            surface: id,
            event: InputEvent::Rescale,
        });
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }

    /// A frame callback this host never asks for.
    ///
    /// Under the seam the *rasterizer* owns the swapchain, so a frame is paced by the engine's present
    /// rather than by asking the compositor for a callback and drawing in its answer. The event is
    /// still routed here because a compositor may send one for a surface whose pacing it changed.
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
}

impl OutputHandler for Client {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output
    }

    /// A monitor appeared. Surfaces are opened from the loop, never from here: opening builds a
    /// device, and a dispatch callback that blocks is a callback holding the queue.
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        if !self.pending.contains(&output) {
            self.pending.push(output);
        }
    }

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.drop_output(&output);
    }
}

impl LayerShellHandler for Client {
    /// The compositor withdrew a surface — a monitor went away, or the layer was removed.
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        let key = layer.wl_surface().id();
        let Some(presented) = self.surfaces.get(&key) else {
            return;
        };
        let id = presented.handle.state().id();
        self.close(&key);
        self.outbox.push(HostEvent::Gone { surface: id });
    }

    /// The surface has a size. It is the first moment anything may be drawn into it, and the moment
    /// every geometry hint has to be re-sent.
    fn configure(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        let key = layer.wl_surface().id();
        let Some(presented) = self.surfaces.get_mut(&key) else {
            return;
        };
        let logical = configure.new_size;
        let scale = presented.handle.state().scale_factor();
        presented.handle.state().configured(logical, scale_for(scale));
        presented.logical = logical;
        presented
            .hints
            .upload(&self.compositor, qh, logical, scale_for(scale));
        let id = presented.handle.state().id();
        let (width, height) = device(logical, scale);
        self.outbox.push(HostEvent::Input {
            surface: id,
            event: InputEvent::Resized { width, height },
        });
    }
}

impl SeatHandler for Client {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat
    }

    /// The seat is remembered: a drag begins at a pointer event, the data device belongs to the seat,
    /// and no pointer event names it.
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: wl_seat::WlSeat) {
        self.seat_proxy = Some(seat);
    }

    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        cap: Capability,
    ) {
        if cap == Capability::Pointer {
            self.seat_proxy = Some(seat.clone());
            // The seat state already tracks the pointer; the handle is the seat's, not ours.
            _ = self.seat.get_pointer(qh, &seat);
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        _: Capability,
    ) {
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl PointerHandler for Client {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _qh: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[SctkPointerEvent],
    ) {
        if !self.config.interactive {
            return;
        }
        for event in events {
            let Some(presented) = self.surfaces.get(&event.surface.id()) else {
                continue;
            };
            let id = presented.handle.state().id();
            let scale = presented.handle.state().scale_factor();
            for event in input::translate(&event.kind, event.position, scale) {
                self.outbox.push(HostEvent::Input {
                    surface: id,
                    event,
                });
            }
            // A press carries the serial a drag begins at, and it is the only place that serial
            // exists — so a payload a handler queued during the frame above is started here, while
            // its serial is still the current one.
            if let PointerEventKind::Press { serial, .. } = event.kind {
                self.last_press = Some((id, serial));
            }
        }
    }
}

/// The drag half: this app is the *source*, so the compositor queries it and it answers.
///
/// Every method here is one moment of a gesture the app does not control — the pointer has already
/// left the surface, and what happens next is the receiver's decision. `send_request` is the only one
/// that does work: the rest keep the source alive or end it.
impl DataSourceHandler for Client {
    fn accept_mime(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: Option<String>) {}

    /// A receiver wants the data. The payload is on the host, so the answer is written here.
    fn send_request(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataSource,
        mime: String,
        fd: WritePipe,
    ) {
        match self.drag.as_ref() {
            Some(drag) => drag.serve(&mime, fd),
            None => tracing::warn!("wayland: a drag was asked for data after it ended"),
        }
    }

    fn cancelled(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {
        self.drag = None;
    }

    fn dnd_dropped(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}

    fn dnd_finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {
        self.drag = None;
    }

    /// The action the receiver settled on (copy or move). Logged, not remembered: the app's own
    /// bookkeeping is a result signal, which is not wired yet (`roadmap/drag-out.md`).
    fn action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, action: DndAction) {
        tracing::debug!("wayland: drag action {action:?}");
    }
}

/// The drop half: a drag *into* this surface. Not wired — the overlay has no drop zones — so every
/// event is ignored rather than answered with a plausible no.
impl DataDeviceHandler for Client {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_data_device::WlDataDevice) {}
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_data_device::WlDataDevice) {}
    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_data_device::WlDataDevice) {}
    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_data_device::WlDataDevice) {}
    fn drop_performed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_data_device::WlDataDevice) {}
}

/// An incoming offer's action negotiation. The drop half is not wired, so neither is this.
impl DataOfferHandler for Client {
    fn source_actions(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &mut DragOffer,
        _: DndAction,
    ) {
    }

    fn selected_action(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &mut DragOffer,
        _: DndAction,
    ) {
    }
}

/// A configure's logical size as the device px the loop states.
fn device(logical: (u32, u32), scale: f64) -> (u32, u32) {
    let factor = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let side = |points: u32| {
        let device = whole(scalar(f64::from(points) * factor), Edge::Near);
        u32::try_from(device.max(1)).unwrap_or(1)
    };
    (side(logical.0), side(logical.1))
}

/// A scale factor as the small integer the protocol states.
fn scale_for(scale: f64) -> i32 {
    whole(scalar(scale), Edge::Near).max(1)
}
