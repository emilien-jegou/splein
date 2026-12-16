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

/// Where one group's geometry and payload landed, and how many elements they hold.
struct Staged {
    /// The first geo slot's offset: an instanced draw's array base.
    geo: u32,
    /// The first payload slot's offset, when the group has a payload at all.
    uniforms: Option<u32>,
    /// Elements the draw stamps: 1 for the ordinary path, the batch's length otherwise.
    count: u32,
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
        // The lane is the draw's own: a box on its own stamps one element, a planned batch stamps
        // all of them, and the module it compiles is the one that addresses whichever it is.
        let count = u32::try_from(draw.rest.len() + 1).unwrap_or(u32::MAX);
        let lane = if count > 1 {
            Lane::Instances
        } else {
            Lane::One
        };

        let (signature, composed) =
            materials.compose(paint, phase, group, self.fusion, lane, draw.mask_cut);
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
            needs_accumulated: composed.input == crate::compose::GroupInput::Accumulated,
            replace,
            lane,
        }) else {
            return;
        };
        let Some(staged) = self.stage(&draw, &composed, &entry, count) else {
            return;
        };
        self.bind_and_draw(
            materials,
            pass,
            GroupBinding {
                entry: &entry,
                geo: staged.geo,
                uniforms: staged.uniforms,
                capture,
                accumulated,
            },
            &composed,
            &staged,
        );
    }

    /// Stages one group's elements: a geo slot and a payload slot each, the slots consecutive.
    ///
    /// Consecutive is the whole trick. The geometry ring hands out 256-byte slots and the payload
    /// ring the shader's own padding, so a batch is one reservation per ring and one write per
    /// element into it — and the shader's array elements are then exactly its slots.
    ///
    /// A batch reserves **one slot more than it has elements**: the first is a header naming the
    /// slot the elements start at. That is not decoration. A storage binding that covers the ring
    /// (which an unbounded array must) cannot also take a dynamic offset — wgpu checks
    /// `offset + dynamic + size <= buffer size`, and there is no headroom — so the array's base has
    /// to arrive as a value, and binding 0 already names the header.
    fn stage(
        &self,
        draw: &SurfaceDraw<'_>,
        composed: &crate::compose::ComposedGroup,
        entry: &crate::material_pipeline::MaterialPipelineEntry,
        count: u32,
    ) -> Option<Staged> {
        let instanced = count > 1;
        let geo = if instanced {
            self.buffers.alloc_geo_slots(count.checked_add(1)?)?
        } else {
            self.buffers.alloc_geo_offset()?
        };
        let stride = crate::compose::param_slot_bytes(composed.total_uniform_size);
        let uniforms = match entry.uniform_bind_group {
            None => None,
            Some(_) if instanced => Some(
                self.buffers
                    .alloc_uniform_slots(composed.total_uniform_size, count)?,
            ),
            Some(_) => Some(
                self.buffers
                    .alloc_uniform_offset(composed.total_uniform_size.max(16))?,
            ),
        };
        // One slot's width, as the ring counts it: the same number the shader's `GeoSlot` pads to.
        let slot = u32::try_from(GEO_SLOT_BYTES).ok()?;
        // The header, as slot indices because that is what the shader indexes the arrays with: the
        // geometry's first element, and the payload's first slot. Both rings' offsets are multiples
        // of their stride, so the division is exact.
        let elements = if instanced {
            let stride = u32::try_from(stride).ok()?.max(1);
            let geo_base = geo / slot + 1;
            let params_base = uniforms.unwrap_or(0) / stride;
            self.buffers.stage_geo(
                geo,
                bytemuck::cast_slice(&[geo_base, params_base, 0, 0]),
            );
            geo + slot
        } else {
            geo
        };
        let content = draw.content_region.unwrap_or(draw.region);
        for (index, placement) in Op::placements(draw.region, content, Some(draw.rest)).enumerate()
        {
            let index = u32::try_from(index).ok()?;
            let geo_data = self.geo_frame(draw, &placement);
            self.buffers
                .stage_geo(elements + index * slot, bytemuck::cast_slice(&geo_data));
            if let Some(base) = uniforms {
                let lanes = self.payload(draw, &placement, composed, instanced);
                self.buffers.stage_uniform(
                    base + index * u32::try_from(stride).ok()?,
                    bytemuck::cast_slice(&lanes),
                );
            }
        }
        Some(Staged {
            geo,
            uniforms,
            count,
        })
    }

    /// One element's `ElementGeo`: the box its geometry resolves against, the quad the draw
    /// covers, and the capture's device rect.
    fn geo_frame(
        &self,
        draw: &SurfaceDraw<'_>,
        placement: &Placement,
    ) -> [f32; crate::compose::ELEMENT_GEO_LANES] {
        let capture = draw.capture;
        crate::compose::ElementGeoFrame::for_paint()
            .quad(placement.region)
            .node(placement.content)
            .surface([self.sw as f32, self.sh as f32])
            .scale(self.scale)
            .origin([self.origin.x, self.origin.y])
            .capture(
                capture.map_or(crate::compose::ElementGeoFrame::NO_CAPTURE, |c| {
                    [
                        c.rect.origin.x,
                        c.rect.origin.y,
                        c.rect.extent.0 as f32,
                        c.rect.extent.1 as f32,
                    ]
                }),
            )
            // One texel per device pixel when nothing is bound: a capture that does not exist
            // cannot shift any level.
            .capture_ratio(capture.map_or(1.0, |c| c.rect.ratio))
            // What a read outside the capture means (II.10.1). The paint declares it; every
            // capture read in a composed module goes through it.
            .boundary(draw.paint.boundary.id())
            .call()
            .lanes()
    }

    /// One element's payload lanes.
    ///
    /// Geometry comes from the content box, never the coverage quad: the quad is grown by the paint
    /// outsets, and resolving a shape against it would inflate every silhouette by that band. A
    /// batched element resolves its own box — a geometry shared across a batch would do exactly
    /// that inflation to every element but the first, which is why the lane's predicate refuses an
    /// underlay (the only phase that stages one).
    fn payload(
        &self,
        draw: &SurfaceDraw<'_>,
        placement: &Placement,
        composed: &crate::compose::ComposedGroup,
        instanced: bool,
    ) -> Vec<f32> {
        let size = composed.total_uniform_size.max(16);
        let mut lanes = vec![0.0f32; size / 4];
        // Resolved, not bare. A pass reads its params off this `Geo`, and the four corner radii are
        // part of them: handing over a bare one gave every corner-reading pass authored in `surface`
        // or `after_children` radius 0 and exponent 0, so a rim vanished in the corner arcs it exists
        // for — the `baseline` backend clamps `radius * dpr` to 0 and the `verbatim` one folds the
        // corners to 0 outright. The composite phase always resolved (`effect.rs`), which is why only
        // a pass in these two phases ever saw it.
        let geo = draw.stage_geo.filter(|_| !instanced).unwrap_or_else(|| {
            let dpr = self.scale.max(f32::EPSILON);
            draw.paint
                .resolve_shape_geo(riode_core::foundation::Geo::new(
                    [
                        placement.content.width / dpr,
                        placement.content.height / dpr,
                    ],
                    [0.0; 4],
                    0.0,
                ))
        });
        crate::compose::write_group_uniforms()
            .paint(draw.paint)
            .phase(draw.phase)
            .group(draw.group)
            // The surface's factor travels with the geometry: a pass that holds a device unit
            // resolves it here, and nothing earlier could have.
            .geo(&geo.with_density(self.density))
            .lanes(&mut lanes)
            .fusion(self.fusion)
            .mask_cut(draw.mask_cut)
            .call();
        lanes
    }

    /// Binds one group's pipeline, geo, uniforms and per-draw textures, and draws its quad.
    #[allow(clippy::too_many_arguments)] // the cache, the pass, what to bind, and what it stamps
    fn bind_and_draw(
        &self,
        materials: &MaterialPipelineCache,
        pass: &mut wgpu::RenderPass<'_>,
        binding: GroupBinding<'_>,
        composed: &crate::compose::ComposedGroup,
        staged: &Staged,
    ) {
        let GroupBinding {
            entry,
            geo,
            uniforms,
            capture,
            accumulated,
        } = binding;
        pass.set_pipeline(&entry.pipeline);
        // One dynamic offset, both lanes: for a single element it is the box, and for a batch it is
        // the header whose `base` names the elements — the slot array itself is bound whole and
        // carries no offset (`stage` says why).
        pass.set_bind_group(0, &entry.geo_bind_group, &[geo]);

        // The payload: one dynamic offset for a single element's block, none for a batch — its
        // first slot is in the header, for the same reason the geometry's is.
        if let Some(u_offset) = uniforms {
            if let Some(ref u_bg) = entry.uniform_bind_group {
                match entry.lane {
                    Lane::One => pass.set_bind_group(1, u_bg, &[u_offset]),
                    Lane::Instances => pass.set_bind_group(1, u_bg, &[]),
                }
            }
        }

        // The capture is per layer, and the cache keys on the view it names, so a group built
        // for one layer's snapshot is never handed to another layer's draw.
        if let Some(layout) = entry.capture_layout.as_ref() {
            let view = capture.map_or(&self.gpu.capture_dummy, |c| c.view);
            let group = crate::compose::capture_group(composed.total_uniform_size);
            materials.with_capture_bind_group(
                &self.gpu.device,
                self.effect_sampler,
                CaptureGroupSpec { layout, view },
                |bg| pass.set_bind_group(group, bg, &[]),
            );
        }

        // And the group whose output this one continues, when it has an input group.
        if let Some((layout, view)) = entry.accumulated_layout.as_ref().zip(accumulated) {
            let group = crate::compose::accumulated_group(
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

        encode_census::drawn(SURFACE_VERTICES, staged.count);
        // The quad's vertex count, not a literal: the vertex shader indexes a corner array of the
        // same length, and an out-of-bounds `vertex_index` is garbage rather than an error. One
        // draw per element stamped: a batch is N instances of the same quad.
        pass.draw(0..SURFACE_VERTICES, 0..staged.count);
    }
}
