// Responsibility: One composed material or overlay group: the draw that runs it.

use super::imports::*;
use super::{MaterialRunner, SurfaceDraw};

impl<'a> MaterialRunner<'a> {
    /// The capture's bind group: the layer's pyramid, or the 1x1 dummy that stands in for it.
    fn capture_bind_group(
        &self,
        layout: &wgpu::BindGroupLayout,
        view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        self.gpu
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("riode-material-capture-bg"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(self.effect_sampler),
                    },
                ],
            })
    }

    #[allow(clippy::multiple_unsafe_ops_per_block)]
    pub(crate) fn draw_surface(
        &self,
        materials: &mut MaterialPipelineCache,
        pass: &mut wgpu::RenderPass<'_>,
        draw: SurfaceDraw<'_>,
    ) {
        let SurfaceDraw {
            region,
            paint,
            stage_geo,
            content_region,
            capture,
            phase,
        } = draw;
        let has_shape = paint.shape.as_ref().is_some_and(|s| !s.is_empty());
        let chain = match phase {
            GroupPhase::Overlay => paint.after_children.as_ref(),
            GroupPhase::Surface => paint.surface.as_ref(),
            GroupPhase::Composite => None,
        };
        let has_material = chain.is_some_and(|m| !m.is_empty());
        if !has_shape && !has_material {
            return;
        }

        let (signature, composed) = materials.compose(paint, phase);
        let entry = materials.get_or_create(MaterialPipelineSpec {
            device: &self.gpu.device,
            material_geo_buf: &self.buffers.material_geo_buf,
            material_uniform_buf: &self.buffers.material_uniform_buf,
            signature,
            wgsl: &composed.wgsl,
            uniform_size: composed.total_uniform_size,
            target_format: wgpu::TextureFormat::Rgba8UnormSrgb,
            needs_capture: composed.needs_capture,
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
            0.0,
            content_region.map_or(0.0, |r| r.x - region.x),
            content_region.map_or(0.0, |r| r.y - region.y),
            content_region.map_or(region.width, |r| r.width),
            content_region.map_or(region.height, |r| r.height),
            self.origin.x,
            self.origin.y,
            // The capture as a region: origin and extent, or a 1x1 dummy when this group
            // samples nothing.
            capture.map_or(0.0, |c| c.origin.x),
            capture.map_or(0.0, |c| c.origin.y),
            capture.map_or(1.0, |c| c.extent.0 as f32),
            capture.map_or(1.0, |c| c.extent.1 as f32),
        ];
        self.buffers
            .stage_geo(geo_offset, bytemuck::cast_slice(&geo_data));

        let u_offset = if entry.uniform_bind_group.is_some() {
            let u_size = composed.total_uniform_size.max(16);
            let Some(u_offset) = self.buffers.alloc_uniform_offset(u_size) else {
                return;
            };
            let mut uniform_bytes = vec![0u8; u_size];

            // Geometry comes from the content box, never the coverage quad:
            // the quad is grown by the paint outsets, and resolving a shape
            // against it would inflate every silhouette by that band.
            let geo = stage_geo.unwrap_or_else(|| {
                let dpr = self.scale.max(f32::EPSILON);
                let content = content_region.copied().unwrap_or(*region);
                riode::foundation::Geo::new(content.width / dpr, content.height / dpr, [0.0; 4], 0.0)
            });
            riode_primitives::write_group_uniforms(paint, phase, &geo, &mut uniform_bytes);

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

            // The capture is per layer, so its bind group is per draw: a cached one would
            // pin one layer's snapshot onto every other layer's group of the same shape.
            let capture_bg = entry.capture_layout.as_ref().map(|layout| {
                self.capture_bind_group(
                    layout,
                    capture.map_or(&self.gpu.capture_dummy, |c| c.view),
                )
            });
            if let Some(bg) = capture_bg.as_ref() {
                let group = riode_primitives::capture_group(composed.total_uniform_size);
                let bg_dyn: &wgpu::BindGroup = std::mem::transmute(bg);
                pass_dyn.set_bind_group(group, bg_dyn, &[]);
            }

            pass_dyn.draw(0..6, 0..1);
        }
    }
}
