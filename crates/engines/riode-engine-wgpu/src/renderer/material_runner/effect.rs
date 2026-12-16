use bon::bon;

use super::imports::*;

#[bon]
impl<'a> MaterialRunner<'a> {
    #[builder]
    pub(crate) fn draw_effect(
        &self,
        materials: &mut MaterialPipelineCache,
        pass: &mut wgpu::RenderPass<'_>,
        /// The layer's region: its box grown by the paint's outward reach, and the rect its
        /// content target was materialised at.
        region: &ResolvedRect,
        /// The node's own box: what a module resolves its silhouette against.
        node: &ResolvedRect,
        /// The target this chain's intermediate groups write. The accumulated texture a group
        /// past the first reads is that target, so its device extent — not the frame's — is what
        /// turns a device position into a uv of it.
        target: LayerTarget,
        src_view: &wgpu::TextureView,
        dst_view: &wgpu::TextureView,
        paint: &LayerPaint,
        start: u32,
        count: u32,
        /// Device-space origin of the source layer target.
        src_origin: Point,
        /// The capture `dst_view` addresses, and the grid it was materialised on: its rect turns
        /// an absolute position into a texel of it, its ratio into a level of its chain.
        capture: CaptureRect,
        /// Dynamic ortho slot for the parent target.
        parent_ortho: UniformSlot,
        /// Which fusion group of the chain this is, and where the one before it landed.
        group: usize,
        accumulated: Option<&wgpu::TextureView>,
        /// Whether this is the chain's last group: only that one lands on the target.
        last: bool,
        /// Where the layer's mask is cut, which is what its composite is for.
        mask_cut: riode_core::scene::command::MaskCut,
    ) {
        let started = encode_census::timer();
        encode_census::material();
        let (signature, composed) =
            materials.compose(
                paint,
                GroupPhase::Composite,
                group,
                self.fusion,
                Lane::One,
                mask_cut,
            );
        // Still compiling on the thread: draw nothing for this group; the frame is not presented.
        let Some(entry) = materials.get_or_create_effect(EffectPipelineSpec {
            device: &self.gpu.device,
            ortho_buf: &self.buffers.ortho_buf,
            material_geo_buf: &self.buffers.material_geo_buf,
            signature,
            wgsl: &composed.wgsl,
            uniform_size: composed.total_uniform_size,
            target_format: crate::formats::INTERMEDIATE,
            needs_accumulated: composed.input == crate::compose::GroupInput::Accumulated,
            replace: !last,
        }) else {
            encode_census::record(started, encode_census::material_sink);
            return;
        };
        encode_census::record(started, encode_census::effect_setup_sink);
        let prepared = encode_census::timer();
        let Some((geo_offset, u_offset)) = self.upload_effect_data(
            region,
            node,
            target,
            paint,
            &composed,
            (start, count),
            src_origin,
            capture,
            group,
            mask_cut,
        ) else {
            encode_census::record(prepared, encode_census::effect_upload_sink);
            encode_census::record(started, encode_census::material_sink);
            return;
        };
        encode_census::record(prepared, encode_census::effect_upload_sink);
        let issued = encode_census::timer();
        pass.set_pipeline(&entry.pipeline);
        pass.set_vertex_buffer(0, self.buffers.vert_buf.slice(..));
        pass.set_bind_group(
            0,
            &entry.geo_bind_group,
            &[parent_ortho.offset(), geo_offset],
        );

        let bind_started = encode_census::timer();
        let built = materials.with_effect_bind_group(
            &self.gpu.device,
            self.effect_sampler,
            EffectGroupSpec {
                layout: &entry.tex_bind_layout,
                src: src_view,
                dst: dst_view,
                uniform_buf: &self.buffers.material_uniform_buf,
                uniform_size: composed.total_uniform_size,
            },
            |g1_bg| {
                if composed.total_uniform_size > 0 {
                    pass.set_bind_group(1, g1_bg, &[u_offset]);
                } else {
                    pass.set_bind_group(1, g1_bg, &[]);
                }
            },
        );
        // A group past the first reads the one before it, in the group after the effect's own.
        let accumulated_built = match (entry.accumulated_layout.as_ref(), accumulated) {
            (Some(layout), Some(view)) => materials.with_capture_bind_group(
                &self.gpu.device,
                self.effect_sampler,
                CaptureGroupSpec { layout, view },
                |bg| pass.set_bind_group(2, bg, &[]),
            ),
            _ => false,
        };
        encode_census::record(bind_started, encode_census::bind_group_sink);
        encode_census::bind_group_obtained(built);
        encode_census::bind_group_obtained(accumulated_built);

        encode_census::drawn(count, 1);
        pass.draw(start..start + count, 0..1);
        // Issuing contains the bind acquisition, so the three sub-spans sum to the total above
        // rather than overlapping it.
        encode_census::record(issued, encode_census::effect_issue_sink);
        encode_census::record(started, encode_census::material_sink);
    }
    #[allow(clippy::too_many_arguments)]
    fn upload_effect_data(
        &self,
        region: &ResolvedRect,
        node: &ResolvedRect,
        target: LayerTarget,
        paint: &LayerPaint,
        composed: &crate::compose::ComposedGroup,
        quads: (u32, u32),
        src_origin: Point,
        capture: CaptureRect,
        group: usize,
        mask_cut: riode_core::scene::command::MaskCut,
    ) -> Option<(u32, u32)> {
        let (start, count) = quads;
        let geo_offset = self.buffers.alloc_geo_offset()?;
        let geo_data = crate::compose::ElementGeoFrame::for_paint()
            .quad(*region)
            .node(*node)
            // The chain's own target, never the frame: a group past the first samples the one
            // before it as a texture of this extent, and the frame's extent is a different rect
            // whenever the layer is smaller than the surface — which is every material.
            .surface([target.device_width, target.device_height])
            .scale(self.scale)
            .origin([src_origin.x, src_origin.y])
            .capture([
                capture.origin.x,
                capture.origin.y,
                capture.extent.0 as f32,
                capture.extent.1 as f32,
            ])
            .capture_ratio(capture.ratio)
            // What a read outside the capture means (II.10.1). A composite pass reads the capture
            // like any other, so the paint's declaration governs here too: the phase is a different
            // executor, not a different policy.
            .boundary(paint.boundary.id())
            .call()
            .lanes();
        self.buffers
            .stage_geo(geo_offset, bytemuck::cast_slice(&geo_data));
        let u_size = composed.total_uniform_size.max(16);
        let u_offset = self.buffers.alloc_uniform_offset(u_size)?;
        let mut uniform_lanes = vec![0.0f32; u_size / 4];
        let dpr = self.scale.max(f32::EPSILON);
        // The box, never the region: resolving a shape against the quad the paint covers would
        // inflate it by exactly the band its own outward reach declares.
        let geo =
            riode_core::foundation::Geo::new([node.width / dpr, node.height / dpr], [0.0; 4], 0.0);
        if riode_core::runtime::frame_trace::enabled() {
            riode_core::runtime::frame_trace::event(
                "raster.effect-geometry",
                format_args!(
                    "region_device={region:?} element_geo_device=({}, {}, {}, {}) viewport_device=({}, {}) dpr={} element_geo_logical=({}, {}) quad_vertices=({start}, {count})",
                    geo_data[0], geo_data[1], geo_data[2], geo_data[3], geo_data[4], geo_data[5],
                    geo_data[6], geo.width(), geo.height(),
                ),
            );
        }
        crate::compose::write_group_uniforms()
            .paint(paint)
            .phase(GroupPhase::Composite)
            .group(group)
            .geo(&paint.resolve_shape_geo(geo.with_density(self.density)))
            .lanes(&mut uniform_lanes)
            .fusion(self.fusion)
            .mask_cut(mask_cut)
            .call();
        self.buffers
            .stage_uniform(u_offset, bytemuck::cast_slice(&uniform_lanes));
        Some((geo_offset, u_offset))
    }
}
