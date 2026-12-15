// Responsibility: The window half of a renderer — the swapchain it presents into, and the frames it acquires.

use tracing::instrument;

use super::imports::*;
use super::WgpuRenderer;

/// A renderer over a window's swapchain: the only type that presents.
///
/// The surface lives here, not in [`WgpuContext`], because "presenting needs a surface" is a fact
/// about which half of the engine you are holding. A [`WgpuRenderer`] draws into the persistent
/// target and reads it back; only a `Presenting` has a swapchain to acquire a frame from, and
/// [`Presenting::new`] is the one place that decides whether a context has one at all. The version
/// this replaces kept the surface as an `Option` inside the context and asserted it with
/// `expect("render_frame requires a presentation surface")` on a public entry point — a panic where
/// the caller had no way to ask the question first.
pub struct Presenting {
    renderer: WgpuRenderer,
    /// The swapchain, taken out of the context at construction.
    ///
    /// Taking it is what makes the two halves mutually exclusive: after `Presenting::new`, the
    /// context has no surface, so nothing else in the process can present into the same window.
    surface: wgpu::Surface<'static>,
}

impl Presenting {
    /// Wraps a renderer in the swapchain its context negotiated.
    ///
    /// `Err` when the context was built headless: that renderer shades into its persistent target
    /// and [`WgpuRenderer::read_back`](WgpuRenderer) takes the pixels, but there is nothing to
    /// present into.
    pub fn new(renderer: WgpuRenderer) -> Result<Self, BackendError> {
        let mut renderer = renderer;
        let Some(surface) = renderer.gpu.surface.take() else {
            return Err(BackendError::surface(
                "this context was built without a presentation surface",
            ));
        };
        Ok(Self { renderer, surface })
    }

    /// The drawing half.
    #[must_use]
    pub fn renderer(&self) -> &WgpuRenderer {
        &self.renderer
    }

    /// The drawing half, to mutate.
    pub fn renderer_mut(&mut self) -> &mut WgpuRenderer {
        &mut self.renderer
    }

    /// Gives the renderer back, dropping the swapchain.
    pub fn into_renderer(self) -> WgpuRenderer {
        self.renderer
    }

    /// Makes sure the swapchain is configured, and rebuilds the blit pipeline when a deferred
    /// surface configuration chose a different format than the fallback used at construction.
    ///
    /// Returns false while the window still exposes no surface formats — it is not mapped yet, and
    /// the next frame asks again.
    pub fn ensure_swapchain(&mut self) -> bool {
        if !self.renderer.gpu.configure_surface(&self.surface) {
            return false;
        }
        let format = self.renderer.gpu.config.format;
        self.renderer.rebuild_blit_for(format);
        true
    }

    /// Sizes the target and reconfigures the swapchain for it.
    pub fn resize(&mut self, width: u32, height: u32) {
        self.renderer.resize(width, height);
        if !self.ensure_swapchain() {
            return;
        }
        let gpu = &self.renderer.gpu;
        self.surface.configure(&gpu.device, &gpu.config);
    }

    /// Renders one frame into the surface this renderer was built over, and presents it.
    ///
    /// `damage` is a culling hint only: a swapchain presents the whole surface. The swaps of
    /// retained pixels scroll belongs to this acquired frame, so a failed acquire moves nothing.
    ///
    /// `None` means the frame was not painted: a pipeline it draws is still compiling, so the
    /// acquired image is dropped rather than presented and the previous frame stays on screen.
    #[instrument(skip_all)]
    pub fn render_frame(
        &mut self,
        scene: &Scene,
        base_color: Color,
        damage: &DamageRegion,
    ) -> Result<Option<riode_core::runtime::RendererCounters>, BackendError> {
        // Measured unconditionally: two `Instant::now` calls a frame, against the one place a
        // frame's cost can be the driver's rather than ours.
        let acquire_started = std::time::Instant::now();
        let frame = self.acquire()?;
        self.renderer.acquire_cpu_ns = Some(crate::counts::nanos(
            acquire_started.elapsed().as_nanos(),
        ));
        self.renderer.apply_scroll_shifts(damage.scroll_shifts());
        let view_started = std::time::Instant::now();
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.renderer.view_cpu_ns = Some(crate::counts::nanos(
            view_started.elapsed().as_nanos(),
        ));
        // SAFETY of the split borrow: `frame` is owned, so the surface borrow ended at the acquire,
        // and the renderer is the only thing mutated below.
        let renderer =
            self.renderer
                .render_scene_offscreen_inner(scene, base_color, damage, Some(&view))?;
        let Some(renderer) = renderer else {
            // Nothing was submitted, so nothing is presented: the frame the display shows is the
            // frame it already showed, and the caller repaints on the next one.
            return Ok(None);
        };
        let present_started = std::time::Instant::now();
        self.renderer.gpu.queue.present(frame);
        self.renderer.present_call_cpu_ns = Some(crate::counts::nanos(
            present_started.elapsed().as_nanos(),
        ));
        Ok(Some(renderer))
    }

    /// Acquires the next frame from the swapchain, reconfiguring once on a stale one.
    ///
    /// wgpu 30 returns the outcome as one enum instead of a `Result`, so the recovery arm matches
    /// the variants that mean "try again" rather than an error type. Timeout is often transient,
    /// but retrying before touching the persistent target is what keeps scroll blits from being
    /// applied to a frame that never presents.
    fn acquire(&mut self) -> Result<wgpu::SurfaceTexture, BackendError> {
        let surface = &self.surface;
        let frame = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated
            | wgpu::CurrentSurfaceTexture::Lost
            | wgpu::CurrentSurfaceTexture::Timeout => {
                surface.configure(&self.renderer.gpu.device, &self.renderer.gpu.config);
                match surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(texture)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
                    other => {
                        return Err(BackendError::surface(format!(
                            "recovery failed: {other:?}"
                        )))
                    }
                }
            }
            other => return Err(BackendError::surface(format!("acquire failed: {other:?}"))),
        };
        Ok(frame)
    }
}
