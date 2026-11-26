// Responsibility: Stamps the after-children overlay phase into the current pass.

use super::imports::*;
use super::MaterialRunner;

impl<'a> MaterialRunner<'a> {
    #[allow(clippy::multiple_unsafe_ops_per_block)]
    pub(crate) fn draw_after_children(
        &self,
        materials: &mut MaterialPipelineCache,
        pass: &mut wgpu::RenderPass<'_>,
        region: &ResolvedRect,
        paint: &LayerPaint,
    ) {
        let Some(after_children) = paint.after_children.as_ref() else {
            return;
        };
        if after_children.is_empty() {
            return;
        }
        let (signature, composed) = materials.compose_after_children(paint);
        let entry = materials.get_or_create(MaterialPipelineSpec {
            device: &self.gpu.device,
            material_geo_buf: &self.buffers.material_geo_buf,
            material_uniform_buf: &self.buffers.material_uniform_buf,
            signature,
            wgsl: &composed.wgsl,
            uniform_size: composed.total_uniform_size,
            target_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        });

        let Some(geo_offset) = self.buffers.alloc_geo_offset() else {
            return;
        };
        let geo_data = [
            region.x,
            region.y,
            region.width,
            region.height,
            self.sw as f32,
            self.sh as f32,
            self.scale,
            0.0f32,
            0.0f32,
            region.width,
            region.height,
            self.origin.x,
            self.origin.y,
        ];
        self.buffers
            .stage_geo(geo_offset, bytemuck::cast_slice(&geo_data));

        let u_offset = if entry.uniform_bind_group.is_some() {
            let u_size = composed.total_uniform_size.max(16);
            let Some(u_offset) = self.buffers.alloc_uniform_offset(u_size) else {
                return;
            };
            let mut uniform_bytes = vec![0u8; u_size];

            let dpr = self.scale.max(f32::EPSILON);
            let geo =
                riode::foundation::Geo::new(region.width / dpr, region.height / dpr, [0.0; 4], 0.0);
            riode_primitives::write_after_children_uniforms(paint, &geo, &mut uniform_bytes);

            self.buffers.stage_uniform(u_offset, &uniform_bytes);
            Some(u_offset)
        } else {
            None
        };

        // SAFETY: lifetimes are erased so cached pipeline/bind-group handles can
        // be rebound; every referent outlives this pass.
        unsafe {
            let pass_dyn: &mut wgpu::RenderPass<'_> = std::mem::transmute(pass);
            let pipe_dyn: &wgpu::RenderPipeline = std::mem::transmute(&entry.pipeline);
            let geo_dyn: &wgpu::BindGroup = std::mem::transmute(&entry.geo_bind_group);

            pass_dyn.set_pipeline(pipe_dyn);
            pass_dyn.set_bind_group(0, geo_dyn, &[geo_offset]);

            if let Some(u_offset) = u_offset {
                if let Some(ref u_bg) = entry.uniform_bind_group {
                    let u_dyn: &wgpu::BindGroup = std::mem::transmute(u_bg);
                    pass_dyn.set_bind_group(1, u_dyn, &[u_offset]);
                }
            }

            pass_dyn.draw(0..6, 0..1);
        }
    }
}
