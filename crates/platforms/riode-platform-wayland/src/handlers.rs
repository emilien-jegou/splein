// Responsibility: The wayland protocol handlers for [`OverlayHost`] — dispatch, pacing, pointer.
//
// Split from `host.rs` because this is table-stakes protocol surface, not host policy: every
// interface the overlay touches gets its dispatch here, and the two managers need manual impls
// (`delegate_noop!` traps any received event with `unreachable!()`, and both of them send events).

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
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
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
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        new_scale: i32,
    ) {
        if new_scale > 0 && new_scale != self.scale {
            self.scale = new_scale;
            // The swapchain is device px: a scale change is a resize even at the same logical size.
            self.pending_resize = Some((
                self.surface.width * new_scale as u32,
                self.surface.height * new_scale as u32,
            ));
            self.present();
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
    /// legitimate. One outstanding callback at a time, so a burst of input collapses into one
    /// repaint per refresh instead of a runaway chain.
    fn frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: u32,
    ) {
        self.surface.waiting_for_frame = false;
        self.advance();
        self.present();
    }
}

impl OutputHandler for OverlayHost {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for OverlayHost {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {}

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        conf: LayerSurfaceConfigure,
        _: u32,
    ) {
        if layer.wl_surface() != self.surface.layer.wl_surface() {
            return;
        }
        let (mut w, mut h) = conf.new_size;
        // A bottom-anchored layer keeps its boot size when the compositor sends zero.
        if w == 0 {
            w = self.surface.width;
        }
        if h == 0 {
            h = self.surface.height;
        }
        self.surface.width = w.max(1);
        self.surface.height = h.max(1);
        self.surface.configured = true;
        self.pending_resize = Some((
            self.surface.width * self.scale.max(1) as u32,
            self.surface.height * self.scale.max(1) as u32,
        ));
        self.sync_input_region();
        self.upload_surface_hints();
        self.advance();
        self.present();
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
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        evs: &[SctkPointerEvent],
    ) {
        for ev in evs {
            let at = Point::new(ev.position.0 as f32, ev.position.1 as f32);
            match ev.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    let phase = if self.pointer_down {
                        PointerPhase::Drag
                    } else {
                        PointerPhase::Move
                    };
                    self.pointer_event(at, phase);
                }
                PointerEventKind::Leave { .. } => {
                    // Off-surface: park the pointer outside content so hover states release.
                    self.pointer_event(Point::new(-100.0, -100.0), PointerPhase::Move);
                }
                PointerEventKind::Press { button: 0x110, .. } => {
                    self.pointer_down = true;
                    self.pointer_event(at, PointerPhase::Down);
                }
                PointerEventKind::Release { button: 0x110, .. } => {
                    self.pointer_down = false;
                    self.pointer_event(at, PointerPhase::Up);
                }
                _ => {}
            }
        }
    }
}
