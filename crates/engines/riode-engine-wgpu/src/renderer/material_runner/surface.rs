// Responsibility: One composed material or overlay group: the draw that runs it.

use super::imports::*;
use super::{Capture, MaterialRunner, SurfaceDraw};

/// One group's staged draw: the pipeline entry, the ring slots it was staged into, and the
/// textures that are bound per draw rather than cached.
struct GroupBinding<'a> {
    entry: &'a crate::material_pipeline::MaterialPipelineEntry,
    geo: u32,
    uniforms: Option<u32>,
    capture: Option<Capture<'a>>,
    accumulated: Option<&'a wgpu::TextureView>,
}

impl<'a> MaterialRunner<'a> {
    pub(crate) fn draw_surface(
        &self,
        materials: &mut MaterialPipelineCache,
        pass: &mut wgpu::RenderPass<'_>,
        draw: SurfaceDraw<'_>,
    ) {
        let SurfaceDraw {
            paint,
            capture,
            phase,
            group,
            accumulated,
            replace,
            ..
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

        let (signature, composed) = materials.compose(paint, phase, group);
        let entry = materials.get_or_create(MaterialPipelineSpec {
            device: &self.gpu.device,
            material_geo_buf: &self.buffers.material_geo_buf,
            material_uniform_buf: &self.buffers.material_uniform_buf,
            signature,
            wgsl: &composed.wgsl,
            uniform_size: composed.total_uniform_size,
            target_format: crate::formats::INTERMEDIATE,
            needs_capture: composed.needs_capture,
            needs_accumulated: composed.input == riode_primitives::GroupInput::Accumulated,
            replace,
        });
        let Some(geo) = self.stage_geo(&draw) else {
            return;
        };
        let uniforms = self.stage_uniforms(&draw, &composed, &entry);
        self.bind_and_draw(
            materials,
            pass,
            GroupBinding {
                entry: &entry,
                geo,
                uniforms,
                capture,
                accumulated,
            },
            &composed,
        );
    }

    /// Stages one group's `ElementGeo`: the coverage quad, the box its geometry resolves
    /// against, and the capture's device rect.
    fn stage_geo(&self, draw: &SurfaceDraw<'_>) -> Option<u32> {
        let SurfaceDraw {
            region,
            content_region,
            capture,
            ..
        } = *draw;
        let geo_offset = self.buffers.alloc_geo_offset()?;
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
        Some(geo_offset)
    }

    /// Streams one group's uniform bytes, and returns the ring slot they went to.
    fn stage_uniforms(
        &self,
        draw: &SurfaceDraw<'_>,
        composed: &riode_primitives::ComposedGroup,
        entry: &crate::material_pipeline::MaterialPipelineEntry,
    ) -> Option<u32> {
        entry.uniform_bind_group.as_ref()?;
        let size = composed.total_uniform_size.max(16);
        let offset = self.buffers.alloc_uniform_offset(size)?;
        let mut bytes = vec![0u8; size];
        // Geometry comes from the content box, never the coverage quad: the quad is grown by
        // the paint outsets, and resolving a shape against it would inflate every silhouette
        // by that band.
        let geo = draw.stage_geo.unwrap_or_else(|| {
            let dpr = self.scale.max(f32::EPSILON);
            let content = draw.content_region.copied().unwrap_or(*draw.region);
            riode::foundation::Geo::new(content.width / dpr, content.height / dpr, [0.0; 4], 0.0)
        });
        riode_primitives::write_group_uniforms(draw.paint, draw.phase, draw.group, &geo, &mut bytes);
        self.buffers.stage_uniform(offset, &bytes);
        Some(offset)
    }

    /// Binds one group's pipeline, geo, uniforms and per-draw textures, and draws its quad.
    fn bind_and_draw(
        &self,
        materials: &MaterialPipelineCache,
        pass: &mut wgpu::RenderPass<'_>,
        binding: GroupBinding<'_>,
        composed: &riode_primitives::ComposedGroup,
    ) {
        let GroupBinding {
            entry,
            geo,
            uniforms,
            capture,
            accumulated,
        } = binding;
        // SAFETY: lifetimes are erased so cached pipeline/bind-group handles can be rebound;
        // every referent outlives this pass.
        #[allow(clippy::multiple_unsafe_ops_per_block)]
        unsafe {
            let pass_dyn: &mut wgpu::RenderPass<'_> = std::mem::transmute(&mut *pass);
            let pipe_dyn: &wgpu::RenderPipeline = std::mem::transmute(&entry.pipeline);
            let geo_bg: &wgpu::BindGroup = std::mem::transmute(&entry.geo_bind_group);

            pass_dyn.set_pipeline(pipe_dyn);
            pass_dyn.set_bind_group(0, geo_bg, &[geo]);

            if let Some(u_offset) = uniforms {
                if let Some(ref u_bg) = entry.uniform_bind_group {
                    let u_dyn: &wgpu::BindGroup = std::mem::transmute(u_bg);
                    pass_dyn.set_bind_group(1, u_dyn, &[u_offset]);
                }
            }
        }

        // The capture is per layer, and the cache keys on the view it names, so a group built
        // for one layer's snapshot is never handed to another layer's draw.
        if let Some(layout) = entry.capture_layout.as_ref() {
            let view = capture.map_or(&self.gpu.capture_dummy, |c| c.view);
            let group = riode_primitives::capture_group(composed.total_uniform_size);
            materials.with_capture_bind_group(
                &self.gpu.device,
                self.effect_sampler,
                CaptureGroupSpec { layout, view },
                |bg| {
                    // SAFETY: as above: the pass outlives this draw, and the cache holds the
                    // group for as long as the view it names lives.
                    #[allow(clippy::multiple_unsafe_ops_per_block)]
                    unsafe {
                        let pass_dyn: &mut wgpu::RenderPass<'_> = std::mem::transmute(&mut *pass);
                        let bg_dyn: &wgpu::BindGroup = std::mem::transmute(bg);
                        pass_dyn.set_bind_group(group, bg_dyn, &[]);
                    }
                },
            );
        }

        // And the group whose output this one continues, when it has an input group.
        if let Some((layout, view)) = entry.accumulated_layout.as_ref().zip(accumulated) {
            let group = riode_primitives::accumulated_group(
                composed.total_uniform_size,
                composed.needs_capture,
            );
            materials.with_capture_bind_group(
                &self.gpu.device,
                self.effect_sampler,
                CaptureGroupSpec { layout, view },
                |bg| {
                    // SAFETY: as above.
                    #[allow(clippy::multiple_unsafe_ops_per_block)]
                    unsafe {
                        let pass_dyn: &mut wgpu::RenderPass<'_> = std::mem::transmute(&mut *pass);
                        let bg_dyn: &wgpu::BindGroup = std::mem::transmute(bg);
                        pass_dyn.set_bind_group(group, bg_dyn, &[]);
                    }
                },
            );
        }

        // SAFETY: as above.
        unsafe {
            let pass_dyn: &mut wgpu::RenderPass<'_> = std::mem::transmute(&mut *pass);
            encode_census::draw();
            pass_dyn.draw(0..6, 0..1);
        }
    }
}
