use bon::bon;

use super::imports::*;
use super::MaterialRunner;

#[bon]
impl<'a> MaterialRunner<'a> {
    #[builder]
    pub(crate) fn draw_effect(
        &self,
        materials: &mut MaterialPipelineCache,
        pass: &mut wgpu::RenderPass<'_>,
        kept: &mut Vec<wgpu::BindGroup>,
        region: &ResolvedRect,
        src_view: &wgpu::TextureView,
        dst_view: &wgpu::TextureView,
        paint: &LayerPaint,
        start: u32,
        count: u32,
        /// Device-space origin of the source layer target.
        src_origin: Point,
        /// Device-space rect of the capture `dst_view` addresses. A capture is a region, so
        /// its origin is what turns an absolute position into a texel of it.
        capture_origin: Point,
        capture_extent: (u32, u32),
        /// Dynamic ortho slot for the parent target.
        parent_ortho: u32,
        /// Which fusion group of the chain this is, and where the one before it landed.
        group: usize,
        accumulated: Option<&wgpu::TextureView>,
        /// Whether this is the chain's last group: only that one lands on the target.
        last: bool,
    ) {
        let started = encode_census::timer();
        encode_census::material();
        let (signature, composed) = materials.compose(paint, GroupPhase::Composite, group);
        let entry = materials.get_or_create_effect(EffectPipelineSpec {
            device: &self.gpu.device,
            ortho_buf: &self.buffers.ortho_buf,
            material_geo_buf: &self.buffers.material_geo_buf,
            signature,
            wgsl: &composed.wgsl,
            uniform_size: composed.total_uniform_size,
            target_format: crate::formats::INTERMEDIATE,
            needs_accumulated: composed.input == riode_primitives::GroupInput::Accumulated,
            replace: !last,
        });

        let Some((geo_offset, u_offset)) =
            self.upload_effect_data(
                region,
                paint,
                &composed,
                (start, count),
                src_origin,
                (capture_origin, capture_extent),
                group,
            )
        else {
            return;
        };
        let g1_bg = self.effect_bind_group(entry, src_view, dst_view, composed.total_uniform_size);
        // A group past the first reads the one before it, in the group after the effect's own.
        let accumulated_bg_ = accumulated.and_then(|view| {
            entry
                .accumulated_layout
                .as_ref()
                .map(|layout| self.capture_bind_group(layout, view))
        });

        let accumulated_bg = accumulated_bg_;
        // SAFETY: render-pass and resource lifetimes are erased so the cached
        // pipeline can be rebound; all referents outlive this pass.
        #[allow(clippy::multiple_unsafe_ops_per_block)]
        unsafe {
            let pass_dyn: &mut wgpu::RenderPass<'_> = std::mem::transmute(pass);
            let pipe_dyn: &wgpu::RenderPipeline = std::mem::transmute(&entry.pipeline);
            let g0_dyn: &wgpu::BindGroup = std::mem::transmute(&entry.geo_bind_group);
            let g1_dyn: &wgpu::BindGroup = std::mem::transmute(&g1_bg);

            pass_dyn.set_pipeline(pipe_dyn);
            pass_dyn.set_vertex_buffer(0, self.buffers.vert_buf.slice(..));
            pass_dyn.set_bind_group(0, g0_dyn, &[parent_ortho, geo_offset]);
            if composed.total_uniform_size > 0 {
                pass_dyn.set_bind_group(1, g1_dyn, &[u_offset]);
            } else {
                pass_dyn.set_bind_group(1, g1_dyn, &[]);
            }
            if let Some(ref bg) = accumulated_bg {
                let bg_dyn: &wgpu::BindGroup = std::mem::transmute(bg);
                pass_dyn.set_bind_group(2, bg_dyn, &[]);
            }

            pass_dyn.draw(start..start + count, 0..1);
        }

        // Keep the bind groups alive until the end of the frame!
        kept.push(g1_bg);
        if let Some(bg) = accumulated_bg {
            kept.push(bg);
        }
        encode_census::record(started, encode_census::material_sink);
    }
    #[allow(clippy::too_many_arguments)]
    fn upload_effect_data(
        &self,
        region: &ResolvedRect,
        paint: &LayerPaint,
        composed: &riode_primitives::ComposedGroup,
        quads: (u32, u32),
        src_origin: Point,
        capture: (Point, (u32, u32)),
        group: usize,
    ) -> Option<(u32, u32)> {
        let (start, count) = quads;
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
            0.0,
            0.0,
            region.width,
            region.height,
            src_origin.x,
            src_origin.y,
            capture.0.x,
            capture.0.y,
            capture.1 .0 as f32,
            capture.1 .1 as f32,
        ];
        self.buffers
            .stage_geo(geo_offset, bytemuck::cast_slice(&geo_data));
        let u_size = composed.total_uniform_size.max(16);
        let u_offset = self.buffers.alloc_uniform_offset(u_size)?;
        let mut uniform_bytes = vec![0u8; u_size];
        let dpr = self.scale.max(f32::EPSILON);
        let geo =
            riode::foundation::Geo::new(region.width / dpr, region.height / dpr, [0.0; 4], 0.0);
        if riode::runtime::frame_trace::enabled() {
            riode::runtime::frame_trace::event(
                "raster.effect-geometry",
                format_args!(
                    "region_device={region:?} element_geo_device=({}, {}, {}, {}) viewport_device=({}, {}) dpr={} element_geo_logical=({}, {}) quad_vertices=({start}, {count})",
                    geo_data[0], geo_data[1], geo_data[2], geo_data[3], geo_data[4], geo_data[5],
                    geo_data[6], geo.width(), geo.height(),
                ),
            );
        }
        riode_primitives::write_group_uniforms(
            paint,
            GroupPhase::Composite,
            group,
            &paint.resolve_shape_geo(geo),
            &mut uniform_bytes,
        );
        self.buffers.stage_uniform(u_offset, &uniform_bytes);
        Some((geo_offset, u_offset))
    }

    fn effect_bind_group(
        &self,
        entry: &EffectPipelineEntry,
        src_view: &wgpu::TextureView,
        dst_view: &wgpu::TextureView,
        uniform_size: usize,
    ) -> wgpu::BindGroup {
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(src_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(dst_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(self.effect_sampler),
            },
        ];
        if uniform_size > 0 {
            entries.push(wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &self.buffers.material_uniform_buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(uniform_size.max(16).next_multiple_of(16) as u64),
                }),
            });
        }
        let started = encode_census::timer();
        encode_census::bind_group();
        let group = self.gpu
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("riode-effect-g1-bg"),
                layout: &entry.tex_bind_layout,
                entries: &entries,
            });
        encode_census::record(started, encode_census::bind_group_sink);
        group
    }
}
