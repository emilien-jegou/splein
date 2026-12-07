// Responsibility: Turns a caller-owned wayland surface into the handle pair the engine takes.
//
// This is the whole of the platform-specific surface story, and it owns the objects it names: a
// `WlSurface` and the `WlDisplay` it belongs to go in, a [`ForeignSurface`] comes out holding a
// clone of each, and nothing above this line names the protocol or the rasterizer. Any other
// platform writes the same newtype over its own handle pair (`HWND`/`HDC`, `CAMetalLayer`,
// `ANativeWindow`) and the rest of the port is unchanged.
//
// Ownership is the point, not tidiness. The engine's door takes handles a graphics API reads as
// raw pointers, and it stores them as `'static` — so a guard that only *borrowed* them would have
// its lifetime erased at that boundary and the obligation would be prose in a comment. A wayland
// proxy is reference-counted client-side, so holding one keeps the `wl_proxy` its pointer names
// alive for exactly as long as this value lives, which is as long as the engine keeps the surface
// target it boxes. There is no `unsafe` constructor left to call: the unsafe step is the `borrow_raw`
// inside each accessor, and its justification is the field that keeps the address valid.
//
// The interchange is `raw-window-handle`, not `wgpu`: the engine's surface door is open to any
// producer of those two handles, so this crate does not depend on the rasterizer behind the
// swapchain — which also means it does not pin a rasterizer version the engine has to agree with
// (`roadmap/audit.md` H10).

use std::ptr::NonNull;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle, WindowHandle,
};
use wayland_client::protocol::{wl_display::WlDisplay, wl_surface::WlSurface};
use wayland_client::Proxy;

/// A surface this crate's embedder owns, told to the engine as the handles it needs.
///
/// The two proxies are clones, and they are fields rather than arguments for a reason: each one
/// keeps the address its accessor hands out valid until this value is dropped, so the engine's
/// `'static` erasure cannot dangle.
pub struct ForeignSurface {
    surface: WlSurface,
    display: WlDisplay,
}

impl ForeignSurface {
    /// The handle pair for a wayland surface this crate already has proxies for.
    ///
    /// No `unsafe`: the guard takes ownership of what it names, so there is no obligation left for
    /// the caller to discharge. The proxies are dropped with it, which is after the engine's
    /// surface target — the only thing that reads them — has been released.
    #[must_use]
    pub fn new(surface: &WlSurface, display: &WlDisplay) -> Self {
        Self {
            surface: surface.clone(),
            display: display.clone(),
        }
    }
}

// Both traits are safe in raw-window-handle 0.6: the unsafety is the borrow inside each accessor.
impl HasDisplayHandle for ForeignSurface {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        let display = NonNull::new(self.display.id().as_ptr().cast())
            .ok_or(HandleError::Unavailable)?;
        // SAFETY: `self.display` is a live clone of the proxy whose pointer this is, so the object
        // cannot be freed while this value lives.
        Ok(unsafe {
            DisplayHandle::borrow_raw(RawDisplayHandle::Wayland(WaylandDisplayHandle::new(display)))
        })
    }
}

impl HasWindowHandle for ForeignSurface {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let surface =
            NonNull::new(self.surface.id().as_ptr().cast()).ok_or(HandleError::Unavailable)?;
        // SAFETY: as above, for the surface proxy.
        Ok(unsafe {
            WindowHandle::borrow_raw(RawWindowHandle::Wayland(WaylandWindowHandle::new(surface)))
        })
    }
}

// SAFETY: the engine boxes this as a `Send + Sync` trait object and a raw-pointer pair is neither
// on its own, so the impls stay. What makes them sound is that nothing is written through these
// values: the accessors mint a borrowed handle and hand it to the backend, which is the only reader.
unsafe impl Send for ForeignSurface {}
// SAFETY: as above; `Sync` only says the box may be shared, and it is read-only.
unsafe impl Sync for ForeignSurface {}
