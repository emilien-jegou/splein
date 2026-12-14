// Responsibility: A layer surface as the `Surface` core drives — its creation, and the nine questions the loop asks it.

//! What a host owns, and what it hands over.
//!
//! The loop asks a surface for its id, its size, its scale, a frame and a cursor, and it presents into
//! it through the two handles a rasterizer needs. Everything here is that answer for a layer surface:
//! the state a compositor callback writes and the loop reads, in atomics because both sides of it are
//! `&self`.
//!
//! Three facts are decided at creation and nowhere else — which layer shape the config asked for, the
//! buffer scale the output asked for, and whether the surface takes the pointer. The protocol objects
//! stay with the host: a `Surface` is the *seam*, and the loop has no business naming
//! `zwlr_layer_surface_v1`.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use smithay_client_toolkit::shell::wlr_layer::LayerSurface;
use smithay_client_toolkit::shell::WaylandSurface;
use wayland_client::protocol::wl_surface::WlSurface;

use riode_core::app::surface::{Surface, SurfaceId};
use riode_core::input::CursorIcon;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

use super::foreign_surface::ForeignSurface;
use super::redraw::Redraw;

/// What a compositor callback writes and the loop reads.
///
/// Atomics rather than a `Cell` because a [`Surface`] is shared: the loop reads it from its own thread
/// through an `Arc<dyn Surface>`, and a callback writes it from the protocol dispatch on that same
/// thread — but through a borrow the two never hold at once, which is exactly what these are for.
pub(crate) struct LayerState {
    /// The id events route by.
    id: SurfaceId,
    /// The layer surface, kept so a size request can reach the protocol.
    layer: LayerSurface,
    /// The handle pair the rasterizer takes. Its lifetime is this state's, which is the surface's.
    handles: ForeignSurface,
    /// The surface's size in **device** px: the last configure, multiplied by the scale.
    size: (AtomicU32, AtomicU32),
    /// Device px per logical px, in thousandths, as the output reports it.
    scale_milli: AtomicU32,
    /// The rate the output refreshes at, in millihertz; zero when the compositor did not say.
    refresh: u32,
    /// Whether the surface has been configured: before that, nothing may be drawn into it.
    configured: AtomicBool,
    /// Whether the app considers it visible. A layer surface has no hide, so this is a fact the loop
    /// reads back rather than an instruction the compositor obeys — see [`Surface::set_visible`].
    visible: AtomicBool,
    /// Where a redraw request goes.
    redraw: Arc<Redraw>,
}

/// One layer surface, as the loop sees it.
///
/// A cheap handle over shared state: the host keeps the protocol object, this keeps the answers.
#[derive(Clone)]
pub(crate) struct SurfaceHandle {
    state: Arc<LayerState>,
}

impl SurfaceHandle {
    /// The state a compositor callback updates.
    pub(crate) fn state(&self) -> &Arc<LayerState> {
        &self.state
    }
}

/// The state behind a freshly created surface, before its first configure.
///
/// The size starts at one device pixel and the surface reads as unconfigured, which is the truth:
/// nothing may be drawn into a layer surface until the compositor has said how big it is.
pub(crate) fn attach(
    layer: LayerSurface,
    handles: ForeignSurface,
    scale: i32,
    refresh: Option<u32>,
    redraw: Arc<Redraw>,
) -> SurfaceHandle {
    SurfaceHandle {
        state: Arc::new(LayerState {
            id: SurfaceId::next(),
            layer,
            handles,
            size: (AtomicU32::new(1), AtomicU32::new(1)),
            scale_milli: AtomicU32::new(milli(scale)),
            refresh: refresh.unwrap_or(0),
            configured: AtomicBool::new(false),
            visible: AtomicBool::new(false),
            redraw,
        }),
    }
}

impl LayerState {
    /// Records a configure: the surface's new logical size and the scale it is drawn at.
    ///
    /// Answers whether the device size changed, which is what decides whether the backend must resize.
    pub(crate) fn configured(&self, logical: (u32, u32), scale: i32) -> bool {
        let scale = scale.max(1);
        let factor = u32::try_from(scale).unwrap_or(1).max(1);
        let device = (
            logical.0.saturating_mul(factor).max(1),
            logical.1.saturating_mul(factor).max(1),
        );
        self.scale_milli.store(milli(scale), Ordering::Relaxed);
        let previous = (self.size.0.load(Ordering::Relaxed), self.size.1.load(Ordering::Relaxed));
        self.size.0.store(device.0, Ordering::Relaxed);
        self.size.1.store(device.1, Ordering::Relaxed);
        self.configured.store(true, Ordering::Relaxed);
        self.visible.store(true, Ordering::Relaxed);
        previous != device
    }

    /// Records a scale the compositor announced for this surface.
    pub(crate) fn rescaled(&self, scale: i32) {
        self.scale_milli.store(milli(scale), Ordering::Relaxed);
    }

    /// The layer surface itself, for the host that owns the protocol object.
    pub(crate) fn layer_surface(&self) -> LayerSurface {
        self.layer.clone()
    }

    /// The wl surface, for the protocol objects that hang off it.
    pub(crate) fn wl_surface(&self) -> WlSurface {
        self.layer.wl_surface().clone()
    }
}

impl HasWindowHandle for LayerState {
    fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        self.handles.window_handle()
    }
}

impl HasDisplayHandle for LayerState {
    fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        self.handles.display_handle()
    }
}

impl Surface for LayerState {
    fn id(&self) -> SurfaceId {
        self.id
    }

    fn scale_factor(&self) -> f64 {
        f64::from(self.scale_milli.load(Ordering::Relaxed).max(1000)) / 1000.0
    }

    fn size(&self) -> (u32, u32) {
        (
            self.size.0.load(Ordering::Relaxed),
            self.size.1.load(Ordering::Relaxed),
        )
    }

    fn refresh_rate_millihertz(&self) -> Option<u32> {
        (self.refresh > 0).then_some(self.refresh)
    }

    fn request_redraw(&self) {
        // Queued rather than remembered: a request that arrives while the loop is presenting must
        // survive it, and the queue is what wakes the loop either way.
        self.redraw.request(self.id);
    }

    fn set_visible(&self, visible: bool) {
        // A layer surface has no "hidden": it is mapped when it is configured and unmapped when the
        // compositor takes it away. So this records the fact the loop asked about rather than
        // pretending to act on it, and `is_visible` answers the same fact.
        self.visible.store(visible, Ordering::Relaxed);
    }

    fn is_visible(&self) -> Option<bool> {
        Some(self.configured.load(Ordering::Relaxed) && self.visible.load(Ordering::Relaxed))
    }

    fn set_cursor(&self, _cursor: CursorIcon) {
        // A layer surface sets a cursor through the seat's pointer and a serial from the last enter,
        // and neither is this surface's to hold. The pointer's own handler is where a cursor will be
        // set, when the seat offers a cursor theme (`roadmap/platforms.md`).
    }

    fn request_size(&self, width: u32, height: u32) {
        // A request, not an assignment: the compositor answers with a configure that may disagree,
        // which is why the size is read from `configured` and never from this call.
        self.layer.set_size(width.max(1), height.max(1));
        self.layer.commit();
    }

    fn set_ime_allowed(&self, _allowed: bool) {
        // Text input is `text-input-v3`, which this host does not bind yet: a layer shell's search
        // field is the case that will need it (`roadmap/platforms.md`), and until then an input
        // method cannot attach and nothing here should pretend one did.
    }

    fn set_ime_area(&self, _area: [f32; 4]) {
        // The caret's area is only meaningful to an input method that is attached — see
        // `set_ime_allowed`.
    }
}

/// A scale factor as thousandths, which is how it is stored: an output's scale is a small integer,
/// and a `u32` in milli is exact where an `f32` would be a rounding question.
pub(crate) fn milli(scale: i32) -> u32 {
    u32::try_from(scale.max(1)).unwrap_or(1).saturating_mul(1000)
}
