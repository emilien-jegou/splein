// Responsibility: Turns a caller-owned wayland surface into the `wgpu::SurfaceTarget` the engine takes.
//
// This is the whole of the platform-specific surface story, and it is deliberately pointer-level: a
// `wl_surface` and the `wl_display` it belongs to go in, a `SurfaceTarget` comes out, and nothing
// above this line names the protocol. Any other platform writes the same function for its own
// handle pair (`HWND`/`HDC`, `CAMetalLayer`, `ANativeWindow`) and the rest of the port is unchanged.
//
// Two facts it is built on, both read from the crates rather than assumed:
//
// - wgpu 30 builds a target from `SurfaceTarget::DisplayAndWindow(Box<dyn DisplayAndWindowHandle>)`,
//   with the blanket `impl<T: HasWindowHandle + HasDisplayHandle> DisplayAndWindowHandle for T`.
// - `raw-window-handle` 0.6 implements the two traits for *borrowed* handles, not for the raw enums,
//   so this needs a newtype over the pair rather than a cast.

use std::ptr::NonNull;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle, WindowHandle,
};

/// The raw pair, told to wgpu as the handles it needs.
struct WaylandHandles {
    display: RawDisplayHandle,
    window: RawWindowHandle,
}

// Both traits are *safe* in raw-window-handle 0.6: the unsafety moved to the constructors, which is
// where it belongs. The contract is `wayland_surface_target`'s, below.
impl HasDisplayHandle for WaylandHandles {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        // SAFETY: `self.display` holds a live display, by this type's contract.
        Ok(unsafe { DisplayHandle::borrow_raw(self.display) })
    }
}

impl HasWindowHandle for WaylandHandles {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: `self.window` holds a live surface, by this type's contract.
        Ok(unsafe { WindowHandle::borrow_raw(self.window) })
    }
}

// SAFETY: wgpu boxes its handle as `dyn DisplayAndWindowHandle + Send + Sync`, and a raw pointer is
// neither on its own. What makes this sound is the borrow, not the thread: the target never outlives
// the `wl_surface`/`wl_display` it was built from, and creating the surface is the only thing done
// with them.
unsafe impl Send for WaylandHandles {}
// SAFETY: as above; `Sync` only says the box may be shared, and nothing is written through it.
unsafe impl Sync for WaylandHandles {}

/// A `wgpu::SurfaceTarget` for a wayland surface the caller owns.
///
/// # Safety
///
/// `surface` must be a live `wl_surface` and `display` the `wl_display` it was created on, and both
/// must stay alive for as long as the surface this target creates. They are handed to the graphics
/// backend as-is, so a destroyed proxy is a use-after-free the compiler cannot see.
#[must_use]
pub unsafe fn wayland_surface_target(
    surface: NonNull<std::ffi::c_void>,
    display: NonNull<std::ffi::c_void>,
) -> wgpu::SurfaceTarget<'static> {
    wgpu::SurfaceTarget::DisplayAndWindow(Box::new(WaylandHandles {
        display: RawDisplayHandle::Wayland(WaylandDisplayHandle::new(display)),
        window: RawWindowHandle::Wayland(WaylandWindowHandle::new(surface)),
    }))
}
