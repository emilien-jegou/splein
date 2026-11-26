use riode::foundation::{Color, DamageRegion};
use riode::render::BackendError;
use riode::scene::scene::Scene;
use tracing::instrument;

use super::WgpuRenderer;

impl WgpuRenderer {
    #[instrument(skip_all)]
    pub(crate) fn render_frame(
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
        let frame = match surface.get_current_texture() {
            Ok(t) => t,
            Err(wgpu::SurfaceError::Outdated | wgpu::SurfaceError::Lost | wgpu::SurfaceError::Timeout) => {
                // Reconfigure and retry once. Timeout is often transient, but
                // retrying is safe; doing so before touching the persistent
                // target keeps scroll blits from being applied to a frame
                // that never presents.
                surface.configure(&self.gpu.device, &self.gpu.config);
                surface
                    .get_current_texture()
                    .map_err(|e| BackendError::surface(format!("recovery failed: {e:?}")))?
            }
            Err(e) => return Err(BackendError::surface(format!("acquire failed: {e:?}"))),
        };

        // Retained-pixel scroll moves belong to this acquired frame: if the
        // acquire above failed, nothing was moved.
        self.apply_scroll_shifts(damage.scroll_shifts());

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let renderer = self.render_scene_offscreen_inner(scene, base_color, damage, Some(&view))?;
        frame.present();
        Ok(renderer)
    }
}
