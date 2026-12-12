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
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::pointer::{PointerEvent as SctkPointerEvent, PointerEventKind, PointerHandler};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::wlr_layer::{LayerShellHandler, LayerSurface, LayerSurfaceConfigure};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::{
    delegate_compositor, delegate_layer, delegate_output, delegate_pointer, delegate_registry,
    delegate_seat, registry_handlers,
};
use wayland_client::protocol::{wl_output, wl_pointer, wl_region, wl_seat, wl_surface};
use wayland_client::{delegate_noop, Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1;
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1;

use riode_shared::foundation::Point;
use riode_shared::input::PointerPhase;

use crate::host::OverlayHost;
use crate::item_hints::{RiodeItemManagerV1, RiodeItemV1};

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
        _: <RiodeItemManagerV1 as wayland_client::Proxy>::Event,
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
        _: <ExtBackgroundEffectManagerV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_compositor!(OverlayHost);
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
        _: wayland_client::protocol::wl_output::Transform,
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

impl SeatHandler for OverlayHost {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}

    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        cap: Capability,
    ) {
        if cap == Capability::Pointer {
            let _ = self.seat_state.get_pointer(qh, &seat);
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
        for ev in evs {
            // `position` is local to the surface the event names, which is exactly the coordinate
            // space a session's engine lays out in — no per-monitor arithmetic.
            let at = Point::new(ev.position.0 as f32, ev.position.1 as f32);
            let Some(session) = self.surfaces.get_mut(&ev.surface.id()) else {
                continue;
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
    }
}
