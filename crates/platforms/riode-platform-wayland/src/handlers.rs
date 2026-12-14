// Responsibility: The wayland protocol handlers for [`OverlayHost`] — dispatch, pacing, pointer.
//
// Split from `host.rs` because this is table-stakes protocol surface, not host policy: every
// interface the overlay touches gets its dispatch here, and the two managers need manual impls
// (`delegate_noop!` traps any received event with `unreachable!()`, and both of them send events).
//
// Every one of these events names a *surface*, so every one of them routes through
// [`OverlayHost::session_mut`] and does nothing when the surface is no longer open. That single
// lookup is what makes N monitors the same code as one: the protocol already told us which screen it
// meant.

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

use riode_shared::foundation::Point;
use riode_shared::input::PointerPhase;

use crate::host::OverlayHost;
use crate::item_hints::{RiodeItemManagerV1, RiodeItemV1};
use crate::px::scalar;

// Empty bodies: these interfaces genuinely have no events.
delegate_noop!(OverlayHost: wl_region::WlRegion);
delegate_noop!(OverlayHost: ExtBackgroundEffectSurfaceV1);
delegate_noop!(OverlayHost: RiodeItemV1);

// NOT delegate_noop: both managers send events (`finished`, `capabilities`) and noop traps any
// received event with `unreachable!()`. Ignored — the globals simply go away with the plugin.
impl Dispatch<RiodeItemManagerV1, ()> for OverlayHost {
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

impl Dispatch<ExtBackgroundEffectManagerV1, ()> for OverlayHost {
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

delegate_compositor!(OverlayHost);
delegate_data_device!(OverlayHost);
delegate_layer!(OverlayHost);
delegate_output!(OverlayHost);
delegate_seat!(OverlayHost);
delegate_pointer!(OverlayHost);
delegate_registry!(OverlayHost);

impl ProvidesRegistryState for OverlayHost {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

impl CompositorHandler for OverlayHost {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        new_scale: i32,
    ) {
        let Some(session) = self.session_mut(surface) else {
            return;
        };
        if session.adopt_scale(new_scale) {
            // The swapchain is device px: a scale change is a resize even at the same logical size.
            session.present(qh);
        }
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }

    /// The pacing clock: `present` requests one callback, and this is what makes the next present
    /// legitimate. One outstanding callback per surface, so a burst of input collapses into one
    /// repaint per refresh instead of a runaway chain.
    fn frame(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        _: u32,
    ) {
        let Some(session) = self.session_mut(surface) else {
            return;
        };
        session.waiting_for_frame = false;
        session.advance();
        session.present(qh);
    }
}

impl OutputHandler for OverlayHost {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    /// A monitor appeared. The surface itself is opened from the loop, not from here: it builds a
    /// device, and a dispatch callback that blocks is a callback holding the queue.
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.announce_output(output);
    }

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.drop_output(&output);
    }
}

impl LayerShellHandler for OverlayHost {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        self.close(layer.wl_surface().id());
    }

    fn configure(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        layer: &LayerSurface,
        conf: LayerSurfaceConfigure,
        _: u32,
    ) {
        let Some(session) = self.surfaces.get_mut(&layer.wl_surface().id()) else {
            return;
        };
        session.configure(conf.new_size);
        session.sync_input_region(&self.compositor_state, qh, self.cfg.input_region());
        session.upload_hints(&self.compositor_state, qh, self.cfg.backdrop.as_ref());
        session.advance();
        session.present(qh);
    }
}

/// The drag half: this app is the *source*, so the compositor queries it and it answers.
///
/// Every method here is one moment of a gesture the app does not control — the pointer has already
/// left the surface, and what happens next is the receiver's decision. `send_request` is the only one
/// that does work: the rest only keep the source alive or end it.
impl DataSourceHandler for OverlayHost {
    /// A receiver picked a type it can take. Nothing to do — the answer is built when it asks.
    fn accept_mime(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataSource,
        _: Option<String>,
    ) {
    }

    /// A receiver wants the data. The payload is on the host, so the answer is written here.
    fn send_request(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataSource,
        mime: String,
        fd: WritePipe,
    ) {
        match self.drag() {
            Some(drag) => drag.serve(&mime, fd),
            None => tracing::warn!("wayland: a drag was asked for data after it ended"),
        }
    }

    /// The drag was abandoned — the receiver refused, or the gesture was cancelled.
    fn cancelled(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {
        self.end_drag();
    }

    /// A receiver accepted the drop. The transfer happens after `send_request`, so the source stays.
    fn dnd_dropped(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}

    /// The gesture is over and the compositor is done with this source: it may be destroyed.
    fn dnd_finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {
        self.end_drag();
    }

    /// The action the receiver settled on (copy or move). Logged, not remembered: the app's own
    /// bookkeeping is a *result* signal, which is not wired yet (`roadmap/drag-out.md`).
    fn action(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataSource,
        action: DndAction,
    ) {
        tracing::debug!("wayland: drag action {action:?}");
    }
}

/// The drop half: a drag *into* this surface. Not wired — the overlay has no drop zones yet — so
/// every event is ignored rather than answered with a plausible no.
impl DataDeviceHandler for OverlayHost {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_data_device::WlDataDevice) {}

    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_data_device::WlDataDevice) {}

    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_data_device::WlDataDevice) {}

    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_data_device::WlDataDevice) {
    }

    fn drop_performed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_data_device::WlDataDevice,
    ) {
    }
}

/// An incoming offer's action negotiation. The drop half is not wired, so neither is this.
impl DataOfferHandler for OverlayHost {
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

impl SeatHandler for OverlayHost {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    /// The seat is remembered: a drag begins at a pointer event and the data device belongs to the
    /// seat, so the pointer handler needs it and no event carries it.
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: wl_seat::WlSeat) {
        self.seat = Some(seat);
    }

    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        cap: Capability,
    ) {
        if cap == Capability::Pointer {
            self.seat = Some(seat.clone());
            // A pointer this seat offered and the seat state already tracks: the handle is
            // the seat's, not ours, so there is nothing to keep.
            _ = self.seat_state.get_pointer(qh, &seat);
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

impl PointerHandler for OverlayHost {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        evs: &[SctkPointerEvent],
    ) {
        if !self.cfg.interactive {
            return;
        }
        let Some(seat) = self.seat.clone() else {
            return;
        };
        for ev in evs {
            deliver_pointer(self, ev, qh);
            // A press or a release carries the serial a drag begins at, and it is the *only* place
            // that serial exists. So a payload a handler queued during the dispatch above is started
            // here — in the same event, before the queue can be read by an unrelated one.
            let serial = match ev.kind {
                PointerEventKind::Press { serial, .. } | PointerEventKind::Release { serial, .. } => {
                    Some(serial)
                }
                _ => None,
            };
            if let Some(serial) = serial {
                if !self.dragging() {
                    self.start_drag_out(qh, &ev.surface, &seat, serial);
                }
            }
        }
    }
}

/// Delivers one pointer event to the session whose surface it names.
///
/// Split out so the caller can run the drag check between the dispatch and the next event: a handler
/// that asked for a drag has to be acted on while its serial is still the current one.
fn deliver_pointer(host: &mut OverlayHost, ev: &SctkPointerEvent, qh: &QueueHandle<OverlayHost>) {
    // `position` is local to the surface the event names, which is exactly the coordinate space a
    // session's engine lays out in — no per-monitor arithmetic.
    let at = Point::new(scalar(ev.position.0), scalar(ev.position.1));
    let Some(session) = host.surfaces.get_mut(&ev.surface.id()) else {
        return;
    };
    match ev.kind {
        PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
            let phase = if session.pointer_down {
                PointerPhase::Drag
            } else {
                PointerPhase::Move
            };
            session.pointer(at, phase, qh);
        }
        PointerEventKind::Leave { .. } => {
            // Off-surface: park the pointer outside content so hover states release.
            session.pointer(Point::new(-100.0, -100.0), PointerPhase::Move, qh);
        }
        PointerEventKind::Press { button: 0x110, .. } => {
            session.pointer_down = true;
            session.pointer(at, PointerPhase::Down, qh);
        }
        PointerEventKind::Release { button: 0x110, .. } => {
            session.pointer_down = false;
            session.pointer(at, PointerPhase::Up, qh);
        }
        _ => {}
    }
}
