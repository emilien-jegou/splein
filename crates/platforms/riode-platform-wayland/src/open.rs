// Responsibility: Opens one monitor's surface — its layer, swapchain, engine and glass objects.
//
// This is the only place a surface comes into being, and it is deliberately not a protocol handler:
// opening builds a device, and a dispatch callback that blocks for a device is a callback that holds
// the queue while a compositor waits. The host queues an output and calls here from its own loop.
//
// Three facts are decided here and nowhere else — which layer shape the config asked for, which
// scale the surface declares, and which swapchain extent the first frame paints at. Everything that
// belongs to *all* surfaces (the connection, the protocol states, the hot-reload supervisor) is the
// host's, which is why this takes them by reference and gives back something that owns only its own.

use smithay_client_toolkit::compositor::CompositorState;
use smithay_client_toolkit::shell::wlr_layer::LayerShell;
use smithay_client_toolkit::shell::WaylandSurface;
use wayland_client::protocol::wl_output;
use wayland_client::{Connection, QueueHandle};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1;

use riode_shared::backend::{Extent, Presenting, WgpuContext, WgpuRenderer};
use riode_shared::runtime::Engine;

use crate::host::{HostConfig, OverlayHost};
use crate::item_hints::{item_for_surface, RiodeItemManagerV1};
use crate::runner::SurfacePolicy;
use crate::session::SurfaceSession;
use crate::surface::{create_bottom_surface, create_overlay_surface, BottomSpec};
use crate::{effect_for_surface, ForeignSurface, WaylandBackend};

/// Everything one new surface needs from the host that owns it.
pub(crate) struct SurfaceBoot<'a> {
    pub(crate) conn: &'a Connection,
    pub(crate) qh: &'a QueueHandle<OverlayHost>,
    pub(crate) compositor: &'a CompositorState,
    pub(crate) layer_shell: &'a LayerShell,
    /// `None` when the compositor plugin is absent — the overlay then renders without glass.
    pub(crate) effect_manager: Option<&'a ExtBackgroundEffectManagerV1>,
    pub(crate) item_manager: Option<&'a RiodeItemManagerV1>,
    pub(crate) cfg: &'a HostConfig,
    pub(crate) output: Option<wl_output::WlOutput>,
    /// Device px per logical px, from the output this surface is bound to.
    pub(crate) scale: i32,
    /// The engine already built for this surface. Its size is the boot size; the first configure
    /// corrects it.
    pub(crate) engine: Engine,
}

/// Creates the layer surface, the swapchain and the session that owns both.
pub(crate) fn open(boot: SurfaceBoot<'_>) -> Result<SurfaceSession, String> {
    let SurfaceBoot {
        conn,
        qh,
        compositor,
        layer_shell,
        effect_manager,
        item_manager,
        cfg,
        output,
        scale,
        engine,
    } = boot;
    let layer = match cfg.surface {
        SurfacePolicy::Fullscreen => create_overlay_surface(
            compositor,
            layer_shell,
            output.as_ref(),
            qh,
            &cfg.namespace,
        ),
        SurfacePolicy::BottomFixed { reserve } => create_bottom_surface(
            compositor,
            layer_shell,
            output.as_ref(),
            qh,
            BottomSpec {
                namespace: &cfg.namespace,
                size: cfg.boot_size,
                reserve,
            },
        ),
    };
    let scale = scale.max(1);
    // The buffer is `scale`× its logical size, and the surface has to say so: `wgpu` never sends
    // this request, so a 2× output would otherwise paint the top-left quarter of the frame at double
    // size. Set before the first commit, so the very first frame is already right.
    layer.wl_surface().set_buffer_scale(scale);

    let effect = effect_manager.map(|manager| effect_for_surface(manager, qh, layer.wl_surface()));
    let item = item_manager.map(|manager| item_for_surface(manager, qh, layer.wl_surface()));

    let (width, height) = cfg.boot_size;
    // A layer surface has no window to ask, and the output's scale is the compositor's `i32`: a
    // surface that reported zero or a negative would be nonsense, so it reads as `1`.
    let factor = u32::try_from(scale).unwrap_or(1).max(1);
    let extent = Extent::new(width.saturating_mul(factor), height.saturating_mul(factor));
    let gpu = pollster::block_on(WgpuContext::init_target(
        ForeignSurface::new(layer.wl_surface(), &conn.display()),
        extent,
        cfg.options.clone(),
    ))
    .map_err(|error| format!("gpu init failed: {error}"))?;
    let presenting = Presenting::new(WgpuRenderer::new(gpu)).map_err(|error| format!("presenting: {error}"))?;

    Ok(SurfaceSession {
        layer,
        output,
        width,
        height,
        scale,
        configured: false,
        waiting_for_frame: false,
        pending_resize: None,
        last_frame: None,
        pointer_down: false,
        engine,
        backend: WaylandBackend::new(presenting, scale as f32),
        effect,
        item,
        root_installed: false,
    })
}
