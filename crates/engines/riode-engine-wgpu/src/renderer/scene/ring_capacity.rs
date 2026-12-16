// Responsibility: Sizes the material uniform rings for one frame's draws, before encoding.

use super::super::WgpuRenderer;

impl WgpuRenderer {
    /// Sizes the material uniform rings for this frame's draws, before anything is encoded.
    ///
    /// The rings hold one 256-byte `ElementGeo` slot per material draw and one aligned slot
    /// per fusion group's uniforms. They used to be a fixed 64 KiB with no growth path:
    /// `alloc_*_offset` answered `None` past 256 slots and the draw paths read that as "skip
    /// this draw", so any frame with more than 256 material draws silently lost the rest --
    /// a 640-quad page dropped its frosted panel entirely, with one `warn!` nobody sees and
    /// no error. The rings can only be replaced between the plan and the encode, because
    /// every cached material/effect bind group pins the buffer objects; replacing them
    /// therefore drops those cache entries, which is what `ensure_material_cap` reports.
    ///
    /// Every op that allocates counts, and the count is derived from the same op it budgets
    /// for: a reserve that misses an op is worse than no reserve, because it makes the ring
    /// look sized while the frame silently drops the draws the reservation forgot. The layer
    /// pair is the one that was forgotten: a `BeginLayer` draws its underlay and surface
    /// phases into the new target, and its `EndLayer` draws the whole composite chain, and
    /// none of that is a `SurfaceDirect` or a `Chain`. A page of glass cards therefore ran
    /// its material rings at their initial capacity whatever the reservation said.
    pub(super) fn reserve_material_rings(&mut self) {
        let mut slots = 0u64;
        let mut bytes = 0u64;
        let fusion = self.fusion();
        // One element's cost, multiplied by how many the op stamps.
        //
        // Per element, not per op: `compose` is asked what a group's payload block is worth, and
        // that is a property of the paint, not of where any element sits. Asking it once for a
        // two-thousand-element batch and scaling the answer is the same arithmetic — the plan has
        // already proved every member draws the same program — while asking it per element hashed
        // every pass body (a stage's WGSL is a few hundred bytes) two thousand times to reserve a
        // ring. Measured on `material_density` at 2 048 boxes, this loop was the largest remaining
        // per-element CPU term in `frame.raster_ns`, larger than staging the uniforms themselves.
        let mut budget = |paint: &riode_core::foundation::LayerPaint,
                          phase,
                          elements: u64,
                          slots: &mut u64,
                          bytes: &mut u64| {
            *slots += elements;
            let mut element = 0u64;
            for group in 0..crate::compose::group_count(paint, phase, fusion) {
                let (_, composed) =
                    self.materials
                        .compose(
                            paint,
                            phase,
                            group,
                            fusion,
                            crate::compose::Lane::One,
                            riode_core::scene::command::MaskCut::Surface,
                        );
                element += (composed.total_uniform_size.max(16) as u64).div_ceil(256) * 256;
            }
            *bytes += element * elements;
        };
        for op in &self.batch.ops {
            match op {
                crate::command::Op::SurfaceDirect {
                    region,
                    content,
                    instances,
                    paint,
                    ..
                } => {
                    // Every box a stamp draws stages its own geo and uniform slots: a planned
                    // batch is one op and N draws' worth of ring, not one.
                    let elements =
                        crate::command::Op::placements(region, content, instances.as_deref()).count();
                    budget(
                        paint,
                        crate::compose::GroupPhase::Surface,
                        elements as u64,
                        &mut slots,
                        &mut bytes,
                    );
                }
                crate::command::Op::Chain { paint, .. } => {
                    budget(
                        paint,
                        crate::compose::GroupPhase::Overlay,
                        1,
                        &mut slots,
                        &mut bytes,
                    );
                }
                // A layer's own bundle: the underlay phase as a surface pass over the
                // underlay's own paint, then the surface phase over the node's.
                crate::command::Op::BeginLayer { paint, .. } => {
                    if let Some(underlay) = paint.underlay.as_ref() {
                        let underlay_paint = riode_core::foundation::LayerPaint {
                            shape: paint.shape.clone(),
                            surface: Some(underlay.clone()),
                            ..Default::default()
                        };
                        budget(
                            &underlay_paint,
                            crate::compose::GroupPhase::Surface,
                            1,
                            &mut slots,
                            &mut bytes,
                        );
                    }
                    budget(
                        paint,
                        crate::compose::GroupPhase::Surface,
                        1,
                        &mut slots,
                        &mut bytes,
                    );
                }
                // The composite chain, drawn onto the parent when the layer closes.
                crate::command::Op::EndLayer { paint, .. } => {
                    budget(
                        paint,
                        crate::compose::GroupPhase::Composite,
                        1,
                        &mut slots,
                        &mut bytes,
                    );
                }
                _ => {}
            }
        }
        if self
            .buffers
            .ensure_material_cap(&self.gpu.device, slots, bytes)
        {
            self.materials.forget_dynamic_bind_groups();
        }
    }
}
