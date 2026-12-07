// Responsibility: Names the interop contract a host-owned surface arrives through.

use wgpu::rwh::{HasDisplayHandle, HasWindowHandle};

/// What a host hands this crate to present into a surface it owns: the surface's handles.
///
/// A layer-shell overlay has no window. It owns a `wl_surface` and the `wl_display` it was created
/// on, and it wants a swapchain on those rather than a `winit` event loop driving one — so the
/// platform backend that speaks the protocol is the thing that must describe the surface, and this
/// crate is the only thing that should know a rasterizer is behind it.
///
/// `raw-window-handle` is that seam, because it is the one vocabulary both sides already speak: a
/// windowing client produces the two handles, a graphics API consumes them, and neither has to
/// agree on anything else. Spelling the door this way is what keeps `wgpu` — and worse, *which
/// version of `wgpu`* — out of every platform crate that will ever embed this engine
/// (`roadmap/audit.md` H10). A platform crate writes one newtype over its two raw pointers, calls
/// `WgpuContext::init_target` with it, and its own manifest never names the backend.
///
/// The traits are safe in `raw-window-handle` 0.6: the unsafety moved to the constructors that mint
/// a handle from a pointer, which is where the borrow contract belongs — in the crate that owns the
/// protocol objects.
pub trait SurfaceHandles: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static {}

impl<T: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static> SurfaceHandles for T {}
