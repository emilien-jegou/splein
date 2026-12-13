// Responsibility: The `winit` window as a [`Surface`] — the one implementation that has one.

use std::sync::Arc;

use super::imports::*;

/// A `winit` window, plus the id the loop routes by.
///
/// The wrapper exists for the id: `winit::WindowId` is opaque and has no twin on a compositor, so the
/// surface allocates its own. Everything else delegates — this type knows nothing the window does not.
pub(crate) struct WinitSurface {
    window: Arc<Window>,
    id: SurfaceId,
}

impl WinitSurface {
    /// Wraps a window, allocating its route id.
    pub(crate) fn new(window: Arc<Window>) -> Self {
        Self {
            window,
            id: SurfaceId::next(),
        }
    }

    /// The platform's own handle, for the loop's event routing.
    ///
    /// The one place a `winit::WindowId` is still a fact about a surface: the loop receives events
    /// with it, and only this type can say which surface that is.
    pub(crate) fn platform(&self) -> winit::window::WindowId {
        self.window.id()
    }
}

impl HasWindowHandle for WinitSurface {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.window.window_handle()
    }
}

impl HasDisplayHandle for WinitSurface {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.window.display_handle()
    }
}

impl Surface for WinitSurface {
    fn id(&self) -> SurfaceId {
        self.id
    }

    fn scale_factor(&self) -> f64 {
        self.window.scale_factor()
    }

    fn size(&self) -> (u32, u32) {
        let size = self.window.inner_size();
        (size.width, size.height)
    }

    fn refresh_rate_millihertz(&self) -> Option<u32> {
        self.window
            .current_monitor()
            .and_then(|monitor| monitor.refresh_rate_millihertz())
    }

    fn request_redraw(&self) {
        self.window.request_redraw();
    }

    fn set_visible(&self, visible: bool) {
        self.window.set_visible(visible);
    }

    fn is_visible(&self) -> Option<bool> {
        self.window.is_visible()
    }

    fn set_cursor(&self, cursor: CursorIcon) {
        self.window.set_cursor_icon(super::cursor::platform_cursor(cursor));
    }

    fn set_title(&self, title: &str) {
        self.window.set_title(title);
    }

    fn request_size(&self, width: u32, height: u32) {
        // A request, not an assignment: the compositor may refuse, and `winit` says so.
        _ = self
            .window
            .request_inner_size(winit::dpi::LogicalSize::new(width, height));
    }

    fn set_ime_allowed(&self, allowed: bool) {
        self.window.set_ime_allowed(allowed);
    }

    fn set_ime_area(&self, area: [f32; 4]) {
        // Logical coordinates: the engine's rects already are, and winit scales them for the surface.
        self.window.set_ime_cursor_area(
            winit::dpi::LogicalPosition::new(f64::from(area[0]), f64::from(area[1])),
            winit::dpi::LogicalSize::new(f64::from(area[2]), f64::from(area[3])),
        );
    }
}
