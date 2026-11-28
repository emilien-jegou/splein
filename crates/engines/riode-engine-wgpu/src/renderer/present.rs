use tracing::instrument;

use super::imports::*;
use super::WgpuRenderer;

impl WgpuRenderer {
    /// Renders one frame into the surface this renderer was built over, and presents it.
    ///
    /// The surface is whatever `WgpuContext` was initialised with — a `winit` window or a
    /// `wl_surface` a host owns — so this is the whole present path a platform backend needs, and
    /// the reason a second platform is a surface target plus a [`Backend`](riode::app::runner::backend::Backend)
    /// impl rather than a second renderer. `damage` is a culling hint only: a swapchain presents the
    /// whole surface.
    #[instrument(skip_all)]
    pub fn render_frame(
        &mut self,
        scene: &Scene,
        base_color: Color,
        damage: &DamageRegion,
    ) -> Result<riode::runtime::RendererCounters, BackendError> {
        let surface = self
            .gpu
            .surface
            .as_ref()
            .expect("render_frame requires a presentation surface");
        // wgpu 30 returns the outcome as one enum instead of a `Result`, so the recovery arm is
        // a match on the variants that mean "try again" rather than on an error type.
        let frame = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated
            | wgpu::CurrentSurfaceTexture::Lost
            | wgpu::CurrentSurfaceTexture::Timeout => {
                // Reconfigure and retry once. Timeout is often transient, but
                // retrying is safe; doing so before touching the persistent
                // target keeps scroll blits from being applied to a frame
                // that never presents.
                surface.configure(&self.gpu.device, &self.gpu.config);
                match surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(t)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
                    other => {
                        return Err(BackendError::surface(format!(
                            "recovery failed: {other:?}"
                        )))
                    }
                }
            }
            other => {
                return Err(BackendError::surface(format!("acquire failed: {other:?}")));
            }
        };

        // Retained-pixel scroll moves belong to this acquired frame: if the
        // acquire above failed, nothing was moved.
        self.apply_scroll_shifts(damage.scroll_shifts());

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let renderer = self.render_scene_offscreen_inner(scene, base_color, damage, Some(&view))?;
        self.gpu.queue.present(frame);
        Ok(renderer)
    }
}
