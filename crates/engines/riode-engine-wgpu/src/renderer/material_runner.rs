// Responsibility: Dispatches material, overlay, and post-effect passes using pre-cached persistent bind groups.

mod imports {
    pub(super) use crate::context::WgpuContext;
    pub(super) use crate::material_pipeline::MaterialPipelineCache;
    pub(super) use crate::renderer::buffers::StagingBuffers;
    pub(super) use riode::foundation::{LayerPaint, ResolvedRect};
}

use self::imports::*;

#[path = "material_runner/effect.rs"]
mod effect;

pub(crate) struct MaterialRunner<'a> {
    pub gpu: &'a WgpuContext,
    pub buffers: &'a StagingBuffers,
    pub effect_sampler: &'a wgpu::Sampler,
    pub scale: f32,
    pub sw: u32,
    pub sh: u32,
}

impl<'a> MaterialRunner<'a> {
    /// Draws the underlay phase before a node's own surface.
    pub(crate) fn draw_underlay(
        &self,
        materials: &mut MaterialPipelineCache,
        pass: &mut wgpu::RenderPass<'_>,
        draw_region: &ResolvedRect,
        content_region: &ResolvedRect,
        paint: &LayerPaint,
    ) {
        let Some(underlay) = paint.underlay.as_ref() else {
            return;
        };
        let underlay_paint = LayerPaint {
            shape: paint.shape.clone(),
            surface: Some(underlay.clone()),
            ..LayerPaint::default()
        };
        let dpr = self.scale.max(f32::EPSILON);
        let stage_geo = paint.resolve_shape_geo(riode::foundation::Geo::new(
            content_region.width / dpr,
            content_region.height / dpr,
            [0.0; 4],
            0.0,
        ));
        self.draw_surface_with_geo(
            materials,
            pass,
            draw_region,
            &underlay_paint,
            Some(stage_geo),
            Some(content_region),
        );
    }

    pub(crate) fn draw_surface(
        &self,
        materials: &mut MaterialPipelineCache,
        pass: &mut wgpu::RenderPass<'_>,
        region: &ResolvedRect,
        paint: &LayerPaint,
    ) {
        self.draw_surface_with_geo(materials, pass, region, paint, None, None);
    }

    #[allow(clippy::multiple_unsafe_ops_per_block)]
    fn draw_surface_with_geo(
        &self,
        materials: &mut MaterialPipelineCache,
        pass: &mut wgpu::RenderPass<'_>,
        region: &ResolvedRect,
        paint: &LayerPaint,
        stage_geo: Option<riode::foundation::Geo>,
        content_region: Option<&ResolvedRect>,
    ) {
        let has_shape = paint.shape.as_ref().is_some_and(|s| !s.is_empty());
        let has_material = paint.surface.as_ref().is_some_and(|m| !m.is_empty());
        if !has_shape && !has_material {
            return;
        }

        let composed = materials.compose_material(paint);
        let entry = materials.get_or_create(
            &self.gpu.device,
            &self.buffers.material_geo_buf,
            &self.buffers.material_uniform_buf,
            &composed.wgsl,
            composed.total_uniform_size,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        );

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
            content_region.map_or(0.0, |r| r.x - region.x),
            content_region.map_or(0.0, |r| r.y - region.y),
            content_region.map_or(region.width, |r| r.width),
            content_region.map_or(region.height, |r| r.height),
        ];
        self.gpu.queue.write_buffer(
            &self.buffers.material_geo_buf,
            geo_offset as u64,
            bytemuck::cast_slice(&geo_data),
        );

        let u_offset = if entry.uniform_bind_group.is_some() {
            let u_size = composed.total_uniform_size.max(16);
            let Some(u_offset) = self.buffers.alloc_uniform_offset(u_size) else {
                return;
            };
            let mut uniform_bytes = vec![0u8; u_size];

            let geo = stage_geo.unwrap_or_else(|| {
                let dpr = self.scale.max(f32::EPSILON);
                riode::foundation::Geo::new(region.width / dpr, region.height / dpr, [0.0; 4], 0.0)
            });
            riode_primitives::write_material_uniforms(paint, &geo, &mut uniform_bytes);

            self.gpu.queue.write_buffer(
                &self.buffers.material_uniform_buf,
                u_offset as u64,
                &uniform_bytes,
            );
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
        let composed = materials.compose_after_children(paint);
        let entry = materials.get_or_create(
            &self.gpu.device,
            &self.buffers.material_geo_buf,
            &self.buffers.material_uniform_buf,
            &composed.wgsl,
            composed.total_uniform_size,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        );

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
        ];
        self.gpu.queue.write_buffer(
            &self.buffers.material_geo_buf,
            geo_offset as u64,
            bytemuck::cast_slice(&geo_data),
        );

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

            self.gpu.queue.write_buffer(
                &self.buffers.material_uniform_buf,
                u_offset as u64,
                &uniform_bytes,
            );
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
