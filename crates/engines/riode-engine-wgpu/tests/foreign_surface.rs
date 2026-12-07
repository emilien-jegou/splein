// Responsibility: Pins the seam a platform backend hands a host-owned surface through.
//
// A crate that embeds this engine presents into a surface it owns — a layer-shell overlay owns a
// `wl_surface` and the `wl_display` it was created on, and owns nothing that winit would recognise.
// It must be able to say so without naming the rasterizer: `wgpu` — and worse, a pinned *version* of
// it — in a platform crate's manifest is how one audience's surface story leaks into every other
// audience's (`roadmap/audit.md` H10, `roadmap/status.md`).
//
// So the door takes `raw-window-handle` producers, and this test plays a foreign platform: a newtype
// over the two raw pointers, exactly the shape a Wayland, Win32 or Metal backend writes, converted
// into the target the engine builds its surface from. Nothing here starts a GPU — the claim being
// pinned is the shape of the seam, and it is checked by the compiler or not at all.

use std::ptr::NonNull;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle, WindowHandle,
};
use riode_engine_wgpu::SurfaceHandles;

/// Stands in for a platform backend's own handle newtype: two raw pointers, nothing else.
struct ForeignSurface {
    display: RawDisplayHandle,
    window: RawWindowHandle,
}

// Both traits are safe in raw-window-handle 0.6 — the unsafety moved to the constructors below,
// which is where a live-object contract belongs.
impl HasDisplayHandle for ForeignSurface {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        // SAFETY: this type's contract, as a platform's would be: `display` names a live display.
        Ok(unsafe { DisplayHandle::borrow_raw(self.display) })
    }
}

impl HasWindowHandle for ForeignSurface {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: as above, for the surface.
        Ok(unsafe { WindowHandle::borrow_raw(self.window) })
    }
}

// SAFETY: wgpu boxes the producer as a `Send + Sync` trait object. What makes that sound is the
// borrow, not the thread: the target never outlives the objects the pointers name, and creating the
// surface is the only thing ever done with them.
unsafe impl Send for ForeignSurface {}
// SAFETY: as above; `Sync` only permits sharing the box, and nothing is written through it.
unsafe impl Sync for ForeignSurface {}

/// A pair of pointers no platform would ever hand over, and nothing here dereferences. Minting one
/// is safe in `raw-window-handle` 0.6; the unsafety sits at `DisplayHandle::borrow_raw`, which is
/// where the "this is live" claim is made.
fn a_foreign_surface() -> ForeignSurface {
    let pointer = NonNull::<std::ffi::c_void>::dangling();
    ForeignSurface {
        display: RawDisplayHandle::Wayland(WaylandDisplayHandle::new(pointer)),
        window: RawWindowHandle::Wayland(WaylandWindowHandle::new(pointer)),
    }
}

#[test]
fn a_platform_backend_can_describe_its_surface_without_naming_the_rasterizer() {
    fn the_door<T: SurfaceHandles>() {}
    the_door::<ForeignSurface>();

    // The same claim in the engine's own vocabulary: a bare handle producer *is* a surface target,
    // which is what lets `WgpuContext::init_target` take one. Spelling the target here is the one
    // place a wgpu name is allowed — this is the wgpu crate's own test.
    let target: wgpu::SurfaceTarget<'static> = a_foreign_surface().into();
    drop(target);
}
