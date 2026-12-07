// Responsibility: Turns a caller-owned wayland surface into the handle pair the engine takes.
//
// This is the whole of the platform-specific surface story, and it is deliberately pointer-level: a
// `wl_surface` and the `wl_display` it belongs to go in, a [`ForeignSurface`] comes out, and nothing
// above this line names the protocol or the rasterizer. Any other platform writes the same newtype
// for its own handle pair (`HWND`/`HDC`, `CAMetalLayer`, `ANativeWindow`) and the rest of the port
// is unchanged.
//
// The interchange is `raw-window-handle`, not `wgpu`: the engine's surface door is open to any
// producer of those two handles, so this crate does not depend on the rasterizer behind the
// swapchain — which also means it does not pin a rasterizer version the engine has to agree with
// (`roadmap/audit.md` H10).
//
// Two facts it is built on, both read from the crates rather than assumed:
//
// - `raw-window-handle` 0.6 implements its two traits for *borrowed* handles, so this is a newtype
//   over the pair rather than a cast, and minting one from a pointer is safe — the unsafe step is
//   `DisplayHandle::borrow_raw`, called when the surface is created.
// - wgpu boxes a `SurfaceTarget` producer as `Send + Sync`, which a pair of raw pointers is not on
//   its own; the two impls at the bottom are what close that gap.

use std::ptr::NonNull;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle, WindowHandle,
};

/// A surface this crate's embedder owns, told to the engine as the handles it needs.
pub struct ForeignSurface {
    display: RawDisplayHandle,
    window: RawWindowHandle,
}

// Both traits are safe in raw-window-handle 0.6: the unsafety moved to the borrow, inside each
// accessor. The contract is `foreign_surface`'s, below.
impl HasDisplayHandle for ForeignSurface {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        // SAFETY: `self.display` holds a live display, by this type's contract.
        Ok(unsafe { DisplayHandle::borrow_raw(self.display) })
    }
}

impl HasWindowHandle for ForeignSurface {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: `self.window` holds a live surface, by this type's contract.
        Ok(unsafe { WindowHandle::borrow_raw(self.window) })
    }
}

// SAFETY: the engine boxes this as a `Send + Sync` trait object, and a raw pointer is neither on
// its own. What makes this sound is the borrow, not the thread: the value never outlives the
// `wl_surface`/`wl_display` it was built from, and creating the surface is the only thing done with
// them.
unsafe impl Send for ForeignSurface {}
// SAFETY: as above; `Sync` only says the box may be shared, and nothing is written through it.
unsafe impl Sync for ForeignSurface {}

/// The handle pair for a wayland surface the embedder owns.
///
/// # Safety
///
/// `surface` must be a live `wl_surface` and `display` the `wl_display` it was created on, and both
/// must stay alive for as long as the surface the engine creates from this. They are handed to the
/// graphics backend as-is, so a destroyed proxy is a use-after-free the compiler cannot see.
#[must_use]
pub unsafe fn foreign_surface(
    surface: NonNull<std::ffi::c_void>,
    display: NonNull<std::ffi::c_void>,
) -> ForeignSurface {
    ForeignSurface {
        display: RawDisplayHandle::Wayland(WaylandDisplayHandle::new(display)),
        window: RawWindowHandle::Wayland(WaylandWindowHandle::new(surface)),
    }
}
