// Responsibility: Creating a layer surface — the shape a policy asks for, and the placement a popup states.

//! Three shapes, one file, because they are three answers to the same question: what does this surface
//! tell the compositor before it is committed?
//!
//! The protocol side of each answer is `smithay-client-toolkit`'s; what is ours is which of them a
//! [`SurfacePolicy`](super::config::SurfacePolicy) means, and what a popup's margins are. Creation is
//! generic over the dispatch state because the state is the caller's — the host that owns it names
//! itself once, at the bottom of this file.

use std::sync::Arc;

use smithay_client_toolkit::compositor::CompositorState;
use smithay_client_toolkit::reexports::protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::ZwlrLayerSurfaceV1;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerSurface, LayerSurfaceData,
};
use smithay_client_toolkit::shell::WaylandSurface;
use wayland_client::protocol::{
    wl_display::WlDisplay, wl_output, wl_region::WlRegion, wl_surface::WlSurface,
};
use wayland_client::{Dispatch, QueueHandle};

use super::config::ExclusiveZone;
use super::foreign_surface::ForeignSurface;
use super::place::Placement;
use super::redraw::Redraw;
use super::surface::{attach, SurfaceHandle};

/// What one new layer surface needs from the host that owns it.
pub(crate) struct LayerBoot<'a, State> {
    pub(crate) compositor: &'a CompositorState,
    pub(crate) layer_shell: &'a LayerShell,
    pub(crate) qh: &'a QueueHandle<State>,
    /// The connection's display proxy, which the rasterizer's handle pair names.
    pub(crate) display: &'a WlDisplay,
    pub(crate) namespace: &'a str,
    /// `None` is an unbound layer surface, which the compositor places wherever it likes.
    pub(crate) output: Option<&'a wl_output::WlOutput>,
    /// Device px per logical px, from the output this surface is bound to.
    pub(crate) scale: i32,
    /// The output's refresh rate in millihertz, when the compositor said.
    pub(crate) refresh: Option<u32>,
    /// Whether the surface takes the pointer at all.
    pub(crate) interactive: bool,
    /// Where a redraw request goes.
    pub(crate) redraw: Arc<Redraw>,
}

/// The bounds every creation shares.
fn common<State>(
    boot: &LayerBoot<'_, State>,
    layer: LayerSurface,
    input_region: InputRegion,
) -> SurfaceHandle
where
    State: Dispatch<WlSurface, smithay_client_toolkit::compositor::SurfaceData>
        + Dispatch<ZwlrLayerSurfaceV1, LayerSurfaceData>
        + Dispatch<WlRegion, ()>
        + 'static,
{
    let scale = boot.scale.max(1);
    // The buffer is `scale`× its logical size and the surface has to say so: `wgpu` never sends this
    // request, so a 2× output would otherwise paint the top-left quarter of the frame at double size.
    // Set before the first commit, so the very first frame is already right.
    layer.wl_surface().set_buffer_scale(scale);
    match input_region {
        InputRegion::Full => layer.wl_surface().set_input_region(None),
        InputRegion::Empty => {
            let empty = boot.compositor.wl_compositor().create_region(boot.qh, ());
            layer.wl_surface().set_input_region(Some(&empty));
            empty.destroy();
        }
    }
    let handle = attach(
        layer.clone(),
        ForeignSurface::new(layer.wl_surface(), boot.display),
        scale,
        boot.refresh,
        Arc::clone(&boot.redraw),
    );
    layer.commit();
    handle
}

/// What a surface's input region covers.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum InputRegion {
    /// The whole surface takes the pointer.
    Full,
    /// Nothing does: clicks fall through to whatever is under the overlay.
    Empty,
}

/// A fullscreen surface pinned to all four edges, displacing nothing.
pub(crate) fn overlay<State>(boot: &LayerBoot<'_, State>) -> SurfaceHandle
where
    State: Dispatch<WlSurface, smithay_client_toolkit::compositor::SurfaceData>
        + Dispatch<ZwlrLayerSurfaceV1, LayerSurfaceData>
        + Dispatch<WlRegion, ()>
        + 'static,
{
    let layer = layer_surface(boot);
    layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    // A surface pinned to all four edges cannot reserve anything: there is no edge left, which is
    // why a fullscreen policy states no zone.
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    let region = if boot.interactive {
        InputRegion::Full
    } else {
        InputRegion::Empty
    };
    common(boot, layer, region)
}

/// A bottom-anchored surface of a stated size, reserving what the policy says.
pub(crate) fn dock<State>(
    boot: &LayerBoot<'_, State>,
    size: (u32, u32),
    reserve: ExclusiveZone,
) -> SurfaceHandle
where
    State: Dispatch<WlSurface, smithay_client_toolkit::compositor::SurfaceData>
        + Dispatch<ZwlrLayerSurfaceV1, LayerSurfaceData>
        + Dispatch<WlRegion, ()>
        + 'static,
{
    let layer = layer_surface(boot);
    layer.set_anchor(Anchor::BOTTOM);
    layer.set_size(size.0.max(1), size.1.max(1));
    layer.set_exclusive_zone(reserve.value(size.1));
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    let region = if boot.interactive {
        InputRegion::Full
    } else {
        InputRegion::Empty
    };
    common(boot, layer, region)
}

/// A popup: a surface of its own, placed against an anchor in its parent.
///
/// A layer surface is `xdg_popup`'s equal for a shell that lives on the overlay layer: it is a
/// separate surface, so it extends past its parent's edges, and the compositor positions it from
/// anchors and margins rather than from a positioner. What it does not do is constrain itself to the
/// parent — see [`super::place`].
pub(crate) fn popup<State>(boot: &LayerBoot<'_, State>, placement: Placement, grabs: bool) -> SurfaceHandle
where
    State: Dispatch<WlSurface, smithay_client_toolkit::compositor::SurfaceData>
        + Dispatch<ZwlrLayerSurfaceV1, LayerSurfaceData>
        + Dispatch<WlRegion, ()>
        + 'static,
{
    let layer = layer_surface(boot);
    layer.set_anchor(anchor_bits(placement.anchor));
    layer.set_size(placement.size.0.max(1), placement.size.1.max(1));
    let (top, right, bottom, left) = placement.margin;
    layer.set_margin(top, right, bottom, left);
    layer.set_exclusive_zone(-1);
    // A grab is keyboard focus the user asked for: `OnDemand` is how a layer shell says "focus me
    // when I am clicked", which is the closest thing it has to a menu's grab. A tooltip takes none.
    layer.set_keyboard_interactivity(if grabs {
        KeyboardInteractivity::OnDemand
    } else {
        KeyboardInteractivity::None
    });
    common(boot, layer, InputRegion::Full)
}

/// The layer-shell anchor flags for the bits [`super::place`] states.
fn anchor_bits(bits: u32) -> Anchor {
    let mut anchor = Anchor::empty();
    for (bit, edge) in [
        (super::place::edge::TOP, Anchor::TOP),
        (super::place::edge::BOTTOM, Anchor::BOTTOM),
        (super::place::edge::LEFT, Anchor::LEFT),
        (super::place::edge::RIGHT, Anchor::RIGHT),
    ] {
        if bits & bit != 0 {
            anchor.insert(edge);
        }
    }
    anchor
}

/// One `zwlr_layer_surface_v1` over a fresh `wl_surface`, on the overlay layer.
fn layer_surface<State>(boot: &LayerBoot<'_, State>) -> LayerSurface
where
    State: Dispatch<WlSurface, smithay_client_toolkit::compositor::SurfaceData>
        + Dispatch<ZwlrLayerSurfaceV1, LayerSurfaceData>
        + 'static,
{
    let surface = boot.compositor.create_surface(boot.qh);
    boot.layer_shell.create_layer_surface(
        boot.qh,
        surface,
        Layer::Overlay,
        Some(boot.namespace.to_owned()),
        boot.output,
    )
}

