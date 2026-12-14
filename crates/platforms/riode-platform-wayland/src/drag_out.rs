// Responsibility: Carrying a drag out of a layer surface — the wl_data_source this app serves, and the drag in flight.
//
// A drag is the one gesture the compositor brokers between two clients, so it is also the one that
// cannot be faked: the pointer leaves this surface, and the data is fetched by whatever is under it.
// Three facts shape this file:
//
// - **It begins at a serial.** `wl_data_device.start_drag` takes the serial of the implicit grab the
//   press created, so a drag can only be started from inside the pointer handler that owns it — never
//   from a frame, and never from an effect.
// - **The source must outlive the gesture.** `wl_data_source` is destroyed by the compositor after
//   `dnd_finished`, and dropping the handle early would cut the transfer short, so the handle is kept
//   in [`DragInFlight`] until the drag ends.
// - **The payload is served lazily.** The receiver asks for one MIME type when it wants the data, and
//   this is where the answer comes from — [`riode_core::input::DragPayload`] turns the type into
//   bytes, so the wire format is core's decision and this file only owns the pipe.

use std::io::Write;

use riode_core::app::surface::{Surface, SurfaceId};

use smithay_client_toolkit::data_device_manager::data_device::DataDevice;
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::data_device_manager::data_source::DragSource;
use smithay_client_toolkit::data_device_manager::WritePipe;
use wayland_client::protocol::wl_data_device_manager::DndAction;

use riode_core::input::DragPayload;

/// A drag this app is carrying: what it holds, and the protocol object that must stay alive.
pub(crate) struct DragInFlight {
    /// What the drag hands the receiver when it asks.
    pub(crate) payload: DragPayload,
    /// The source the compositor will query. Destroyed when this struct drops, which is after
    /// `dnd_finished` or `cancelled`.
    pub(crate) source: DragSource,
}

impl DragInFlight {
    /// Starts the drag on `device`, from the surface the gesture began on.
    ///
    /// `Copy | Move` rather than one of them: which happens is the receiver's decision (a file
    /// manager offers it, a drop-zoned app picks), and offering only `Copy` would make a drag into a
    /// file manager silently land as a copy even when the user asked for a move.
    pub(crate) fn start(self, device: &DataDevice, origin: &wayland_client::protocol::wl_surface::WlSurface, serial: u32) -> Self {
        self.source.set_actions(DndAction::Copy | DndAction::Move);
        self.source.start_drag(device, origin, None, serial);
        self
    }

    /// Writes the payload the receiver asked for, then closes the pipe.
    pub(crate) fn serve(&self, mime: &str, fd: WritePipe) {
        serve(&self.payload, mime, fd);
    }
}

impl std::fmt::Debug for DragInFlight {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DragInFlight")
            .field("mime_types", &self.payload.mime_types())
            .finish_non_exhaustive()
    }
}

/// Writes one MIME type of `payload` into the receiver's pipe, then closes it.
///
/// A type this drag did not offer is answered with nothing at all: the protocol has no way to say
/// "no", and inventing a best-effort answer is how a receiver pastes the wrong thing. Closing without
/// writing is the only honest refusal available.
pub(crate) fn serve(payload: &DragPayload, mime: &str, fd: WritePipe) {
    let Some(bytes) = payload.bytes_for(mime) else {
        tracing::warn!("wayland: a drag was asked for {mime:?}, which this payload does not offer");
        return;
    };
    let mut pipe = fd;
    if let Err(error) = pipe.write_all(&bytes) {
        // A receiver that closed its end early is a cancelled drop, not a fault of ours.
        tracing::debug!("wayland: drag pipe closed early ({error})");
    }
    // Dropping the pipe closes it, which is the receiver's end-of-data signal.
}

impl super::client::Client {
    /// Hands a drag this app queued out to the compositor, from the surface it started on.
    ///
    /// Answers whether a drag began. There are four ways to refuse and each one is a different fact,
    /// so each is said rather than folded into one `false`: no current press (a payload queued from a
    /// frame rather than a press has no serial to start at), no `wl_data_device_manager`, a drag
    /// already in flight, or no seat to route it through.
    pub(crate) fn drag_out(&mut self, surface: SurfaceId, payload: DragPayload) -> bool {
        if !self.last_press.as_ref().is_some_and(|(id, _)| *id == surface) {
            tracing::warn!(
                "wayland: a drag was asked for on {:?}, but no press on it is current",
                surface
            );
            return false;
        }
        if self.drag.is_some() {
            tracing::warn!("wayland: a drag is already in flight; the new payload is dropped");
            return false;
        }
        let Some(manager) = self.data_device_manager.as_ref() else {
            tracing::warn!("wayland: a drag was asked for, but the compositor has no wl_data_device_manager");
            return false;
        };
        let Some(seat) = self.seat_proxy.clone() else {
            tracing::warn!("wayland: a drag was asked for, but the seat announced no pointer");
            return false;
        };
        let serial = self.last_press.as_ref().map_or(0, |(_, serial)| *serial);
        // The device is per seat and made once, on the first drag: a compositor may announce the seat
        // after the first surface exists.
        if self.data_device.is_none() {
            self.data_device = Some(manager.get_data_device(&self.qh, &seat));
        }
        let Some(presented) = self
            .surfaces
            .values()
            .find(|presented| presented.handle.state().id() == surface)
        else {
            return false;
        };
        let origin = presented.layer.wl_surface().clone();
        let source = manager.create_drag_and_drop_source(
            &self.qh,
            payload.mime_types(),
            DndAction::Copy | DndAction::Move,
        );
        let Some(device) = self.data_device.as_ref() else {
            return false;
        };
        self.drag = Some(DragInFlight { payload, source }.start(device, &origin, serial));
        true
    }
}

#[cfg(test)]
#[path = "drag_out_tests.rs"]
mod drag_out_tests;
