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

        let (signature, composed) = materials.compose(paint, phase, group, self.fusion);
        // Still compiling on the thread: draw nothing for this group. The cache has already marked
        // the frame unpresentable, so these missing pixels are never shown.
        let Some(entry) = materials.get_or_create(MaterialPipelineSpec {
            device: &self.gpu.device,
            material_geo_buf: &self.buffers.material_geo_buf,
            material_uniform_buf: &self.buffers.material_uniform_buf,
            signature,
            wgsl: &composed.wgsl,
            uniform_size: composed.total_uniform_size,
            target_format: crate::formats::INTERMEDIATE,
            needs_capture: composed.needs_capture,
            needs_accumulated: composed.input == riode_render_contract::GroupInput::Accumulated,
            replace,
        }) else {
            return;
        };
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

    /// Stages one group's `ElementGeo`: the box its geometry resolves against, the quad the draw
    /// covers, and the capture's device rect.
    fn stage_geo(&self, draw: &SurfaceDraw<'_>) -> Option<u32> {
        let SurfaceDraw {
            region,
            content_region,
            capture,
            ..
        } = *draw;
        let geo_offset = self.buffers.alloc_geo_offset()?;
        let node = content_region.copied().unwrap_or(*region);
        let geo_data = riode_render_contract::ElementGeoFrame::for_paint(
            *region,
            node,
            [self.sw as f32, self.sh as f32],
            self.scale,
            [self.origin.x, self.origin.y],
            capture.map_or(riode_render_contract::ElementGeoFrame::NO_CAPTURE, |c| {
                [
                    c.rect.origin.x,
                    c.rect.origin.y,
                    c.rect.extent.0 as f32,
                    c.rect.extent.1 as f32,
                ]
            }),
            // One texel per device pixel when nothing is bound: a capture that does not exist
            // cannot shift any level.
            capture.map_or(1.0, |c| c.rect.ratio),
            // What a read outside the capture means (II.10.1). The paint declares it; every
            // capture read in a composed module goes through it.
            draw.paint.boundary.id(),
        )
        .lanes();
        self.buffers
            .stage_geo(geo_offset, bytemuck::cast_slice(&geo_data));
        Some(geo_offset)
    }

    /// Streams one group's uniform bytes, and returns the ring slot they went to.
    fn stage_uniforms(
        &self,
        draw: &SurfaceDraw<'_>,
        composed: &riode_render_contract::ComposedGroup,
        entry: &crate::material_pipeline::MaterialPipelineEntry,
    ) -> Option<u32> {
        entry.uniform_bind_group.as_ref()?;
        let size = composed.total_uniform_size.max(16);
        let offset = self.buffers.alloc_uniform_offset(size)?;
        let mut lanes = vec![0.0f32; size / 4];
        // Geometry comes from the content box, never the coverage quad: the quad is grown by
        // the paint outsets, and resolving a shape against it would inflate every silhouette
        // by that band.
        let geo = draw.stage_geo.unwrap_or_else(|| {
            let dpr = self.scale.max(f32::EPSILON);
            let content = draw.content_region.copied().unwrap_or(*draw.region);
            riode::foundation::Geo::new(content.width / dpr, content.height / dpr, [0.0; 4], 0.0)
        });
        riode_render_contract::write_group_uniforms(
            draw.paint,
            draw.phase,
            draw.group,
            &geo,
            &mut lanes,
            self.fusion,
        );
        self.buffers
            .stage_uniform(offset, bytemuck::cast_slice(&lanes));
        Some(offset)
    }

    /// Binds one group's pipeline, geo, uniforms and per-draw textures, and draws its quad.
    fn bind_and_draw(
        &self,
        materials: &MaterialPipelineCache,
        pass: &mut wgpu::RenderPass<'_>,
        binding: GroupBinding<'_>,
        composed: &riode_render_contract::ComposedGroup,
    ) {
        let GroupBinding {
            entry,
            geo,
            uniforms,
            capture,
            accumulated,
        } = binding;
        pass.set_pipeline(&entry.pipeline);
        pass.set_bind_group(0, &entry.geo_bind_group, &[geo]);

        if let Some(u_offset) = uniforms {
            if let Some(ref u_bg) = entry.uniform_bind_group {
                pass.set_bind_group(1, u_bg, &[u_offset]);
            }
        }

        // The capture is per layer, and the cache keys on the view it names, so a group built
        // for one layer's snapshot is never handed to another layer's draw.
        if let Some(layout) = entry.capture_layout.as_ref() {
            let view = capture.map_or(&self.gpu.capture_dummy, |c| c.view);
            let group = riode_render_contract::capture_group(composed.total_uniform_size);
            materials.with_capture_bind_group(
                &self.gpu.device,
                self.effect_sampler,
                CaptureGroupSpec { layout, view },
                |bg| pass.set_bind_group(group, bg, &[]),
            );
        }

        // And the group whose output this one continues, when it has an input group.
        if let Some((layout, view)) = entry.accumulated_layout.as_ref().zip(accumulated) {
            let group = riode_render_contract::accumulated_group(
                composed.total_uniform_size,
                composed.needs_capture,
            );
            materials.with_capture_bind_group(
                &self.gpu.device,
                self.effect_sampler,
                CaptureGroupSpec { layout, view },
                |bg| pass.set_bind_group(group, bg, &[]),
            );
        }

        encode_census::draw();
        // The quad's vertex count, not a literal: the vertex shader indexes a corner array of the
        // same length, and an out-of-bounds `vertex_index` is garbage rather than an error.
        pass.draw(0..SURFACE_VERTICES, 0..1);
    }
}
