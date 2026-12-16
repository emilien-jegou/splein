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
    /// `damage` is a culling hint only: a swapchain presents the whole surface.
    ///
    /// `None` means the frame was not painted: a pipeline it draws is still compiling, so nothing is
    /// submitted, no swapchain image is taken, and the previous frame stays on screen.
    #[instrument(skip_all)]
    pub fn render_frame(
        &mut self,
        scene: &Scene,
        base_color: Color,
        damage: &DamageRegion,
    ) -> Result<Option<riode_core::runtime::RendererCounters>, BackendError> {
        // The two halves of `Self`, borrowed apart so the renderer can take an image out of the
        // swapchain at the one moment it knows it needs one.
        let Self { renderer, surface } = self;
        let Some(painted) =
            renderer.render_scene_offscreen_inner(scene, base_color, damage, Some(surface))?
        else {
            // Nothing was submitted, so nothing is presented: the frame the display shows is the
            // frame it already showed, and the caller repaints on the next one.
            //
            // The surface went in and came back without an image, which is the whole point of the
            // order: a taken image that is never presented is never returned to the presentation
            // engine, and a run of deferred frames that each took one starves the swapchain until
            // an acquire blocks for wgpu's full one-second timeout.
            riode_core::runtime::frame_trace::event("present.dropped", format_args!("reason=deferred"));
            return Ok(None);
        };
        let Some(frame) = painted.target else {
            // Only a frame handed a surface has an image to present, and this one was.
            return Err(BackendError::surface(
                "a submitted frame was asked to present without a swapchain image",
            ));
        };
        let present_started = std::time::Instant::now();
        renderer.gpu.queue.present(frame);
        renderer.present_call_cpu_ns = Some(crate::counts::nanos(
            present_started.elapsed().as_nanos(),
        ));
        Ok(Some(painted.counters))
    }
}

/// The next swapchain image, reconfiguring once on a stale one.
///
/// A free function rather than a method, because the one caller that needs it is the frame encoder:
/// the acquire belongs where the decision to present is made, and that decision is inside the
/// encoder. wgpu 30 returns the outcome as one enum instead of a `Result`, so the recovery arm
/// matches the variants that mean "try again" rather than an error type.
pub(super) fn acquire_image(
    surface: &wgpu::Surface<'static>,
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
) -> Result<wgpu::SurfaceTexture, BackendError> {
    let started = std::time::Instant::now();
    let frame = match surface.get_current_texture() {
        wgpu::CurrentSurfaceTexture::Success(texture)
        | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
        other @ (wgpu::CurrentSurfaceTexture::Outdated
        | wgpu::CurrentSurfaceTexture::Lost
        | wgpu::CurrentSurfaceTexture::Timeout) => {
            // Which of the three it was, and what it cost: a `Timeout` here is wgpu's own
            // one-second wait for an image nobody returned, and a reconfigure that hides it makes
            // a starved swapchain look like a slow frame.
            riode_core::runtime::frame_trace::event(
                "present.acquire",
                format_args!(
                    "recovering waited_ns={} reason={other:?}",
                    started.elapsed().as_nanos()
                ),
            );
            surface.configure(device, config);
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