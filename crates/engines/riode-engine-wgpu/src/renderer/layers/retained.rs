// Responsibility: Retained composite pixels for backdrop-reading layers, and the write test that
// keeps them honest.

use super::*;

/// Cap on retained composites. Every one is a layer-sized texture, so the ceiling is about bytes
/// rather than entries; a desktop overlay with a dozen cards is well inside it.
const MAX_RETAINED_COMPOSITES: usize = 16;

/// The pixels a composite wrote over the frame target, kept so a card whose backdrop did not
/// change can be shown again without capturing, blurring or drawing.
///
/// A backdrop-reading layer cannot be retained the way a text layer is: its *content* is not what
/// costs — the capture copy, the level chain and the effect draw are, and they all run at
/// `EndLayer`. So what is kept here is the composite's *output*: the frame target's pixels for the
/// layer's rect, with the effect already composited into them. Reusing it is a texture copy.
///
/// The output is only valid while the target still holds the pixels it was built from, which is why
/// the entry remembers the capture rect it sampled: a frame that writes anywhere in that rect
/// invalidates it. That rect is the layer's box grown by the reach its passes declare — exactly
/// what `backdrop_rect` copies, so one region answers both questions.
///
/// Only root-level layers are retained. A nested layer's parent is a content target whose own
/// lifetime and pooling this cache would have to track as well, and the case that pays — a card
/// laid over the desktop — is a root layer.
pub(crate) struct RetainedComposite {
    slot: LayerSlot,
    revision: u64,
    scale_q16: u16,
    /// Device-space rect the composite *sampled*: the capture, not the layer box.
    capture: ResolvedRect,
    last_frame: u64,
}

/// Everything a layer hands back so its composite can be kept, gathered because the layer stack is
/// already unwound by the time the copy is issued.
pub(crate) struct RetainComposite<'a> {
    pub(crate) gpu: &'a WgpuContext,
    pub(crate) filter_layout: &'a wgpu::BindGroupLayout,
    pub(crate) src_origin_buf: &'a wgpu::Buffer,
    pub(crate) id: riode::scene::command::LayerId,
    pub(crate) revision: u64,
    pub(crate) scale_q16: u16,
    pub(crate) capture: ResolvedRect,
    /// Device rect of the layer's own target: what the composite covered.
    pub(crate) region: ResolvedRect,
    pub(crate) encoder: &'a mut wgpu::CommandEncoder,
}

/// The size a retained composite has to be for a layer region.
pub(crate) fn retained_extent(region: &ResolvedRect) -> (u32, u32) {
    (
        region.width.max(1.0) as u32,
        region.height.max(1.0) as u32,
    )
}

impl LayerPool {
    /// Whether a retained composite can be reused for this frame.
    ///
    /// Four things have to hold, and the last is what makes this a cache rather than a gamble:
    /// the layer's content and scale are unchanged, the slot still describes the same capture at
    /// the same size, and nothing this frame was told to repaint touches the region the composite
    /// sampled.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn retained_composite_hit(
        &mut self,
        id: riode::scene::command::LayerId,
        revision: u64,
        scale_q16: u16,
        extent: (u32, u32),
        capture: ResolvedRect,
        writes: &[ResolvedRect],
    ) -> bool {
        if crate::context::reference_mode() {
            return false;
        }
        let frame = self.frame;
        let Some(entry) = self.retained.get_mut(&id) else {
            return false;
        };
        let hit = entry.revision == revision
            && entry.scale_q16 == scale_q16
            && (entry.slot.width, entry.slot.height) == extent
            && entry.capture == capture
            && !writes.iter().any(|write| write.intersects(&capture));
        if hit {
            entry.last_frame = frame;
        }
        hit
    }

    /// Keeps the frame target's pixels for `region` as this layer's retained composite.
    ///
    /// Called once the composite pass has closed, so the target already holds the effect. From then
    /// on the slot is this layer's own texture: a hit copies it back and no pass runs at all.
    pub(crate) fn retain_composite(&mut self, job: RetainComposite<'_>) {
        let RetainComposite {
            gpu,
            filter_layout,
            src_origin_buf,
            id,
            revision,
            scale_q16,
            capture,
            region,
            encoder,
        } = job;
        let extent = retained_extent(&region);
        let frame = self.frame;
        let resized = self
            .retained
            .get(&id)
            .is_none_or(|entry| (entry.slot.width, entry.slot.height) != extent);
        if resized {
            let slot = make_filter_slot(
                &FilterSlotSpec {
                    device: &gpu.device,
                    filter_layout,
                    slot: 0,
                    sw: extent.0,
                    sh: extent.1,
                    origin: Point::new(region.x, region.y),
                    src_origin_buf,
                    mips: 0,
                    mip: None,
                },
                &format!("riode-wgpu-retained-composite-{}", id.0),
            );
            self.retained.insert(
                id,
                RetainedComposite {
                    slot,
                    revision,
                    scale_q16,
                    capture,
                    last_frame: frame,
                },
            );
            while self.retained.len() > MAX_RETAINED_COMPOSITES {
                let victim = self
                    .retained
                    .iter()
                    .min_by_key(|(_, entry)| entry.last_frame)
                    .map(|(id, _)| *id);
                match victim {
                    Some(victim) => {
                        self.retained.remove(&victim);
                    }
                    None => break,
                }
            }
        }
        let Some(entry) = self.retained.get_mut(&id) else {
            return;
        };
        entry.revision = revision;
        entry.scale_q16 = scale_q16;
        entry.capture = capture;
        entry.last_frame = frame;
        copy_region(
            encoder,
            &gpu.persistent,
            Point::new(0.0, 0.0),
            (gpu.target.0, gpu.target.1),
            &entry.slot,
            region,
        );
    }

    /// Copies a retained composite back over the frame target: a replace, not a blend.
    ///
    /// The slot holds the target's pixels *with* the effect composited into them, so putting them
    /// back is a copy. Blending them would composite the effect a second time over a backdrop it
    /// already contains.
    pub(crate) fn restore_composite(
        &self,
        id: riode::scene::command::LayerId,
        gpu: &WgpuContext,
        encoder: &mut wgpu::CommandEncoder,
        region: ResolvedRect,
    ) -> bool {
        let Some(entry) = self.retained.get(&id) else {
            return false;
        };
        copy_out(
            encoder,
            &entry.slot,
            &gpu.persistent,
            (gpu.target.0, gpu.target.1),
            region,
        );
        true
    }

    /// Forgets retained composites of layers that have not been seen for a while.
    pub(crate) fn release_stale_retained(&mut self) {
        let frame = self.frame;
        self.retained
            .retain(|_, entry| frame.saturating_sub(entry.last_frame) <= 8);
    }

    /// Booked bytes of the retained composites, for the memory report.
    pub(crate) fn retained_bytes(&self) -> (usize, u64) {
        let bytes = self
            .retained
            .values()
            .map(|entry| {
                texture_bytes(
                    entry.slot.width,
                    entry.slot.height,
                    crate::formats::INTERMEDIATE,
                )
            })
            .fold(0u64, u64::saturating_add);
        (self.retained.len(), bytes)
    }
}

/// Copies a slot's pixels for `region` back into the frame target.
fn copy_out(
    encoder: &mut wgpu::CommandEncoder,
    slot: &LayerSlot,
    to: &wgpu::Texture,
    to_extent: (u32, u32),
    region: ResolvedRect,
) {
    let sx = (region.x - slot.origin.x).max(0.0) as u32;
    let sy = (region.y - slot.origin.y).max(0.0) as u32;
    let width = (region.width.max(0.0) as u32)
        .min(slot.width.saturating_sub(sx))
        .min(to_extent.0.saturating_sub(region.x.max(0.0) as u32));
    let height = (region.height.max(0.0) as u32)
        .min(slot.height.saturating_sub(sy))
        .min(to_extent.1.saturating_sub(region.y.max(0.0) as u32));
    if width == 0 || height == 0 {
        return;
    }
    encoder.copy_texture_to_texture(
        wgpu::ImageCopyTexture {
            texture: &slot.texture,
            mip_level: 0,
            origin: wgpu::Origin3d { x: sx, y: sy, z: 0 },
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyTexture {
            texture: to,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: region.x.max(0.0) as u32,
                y: region.y.max(0.0) as u32,
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}

/// Copies `region` (device space) between the frame target and a slot, clamped to both.
///
/// One helper for both directions — the store copies the target into the slot, the restore copies
/// the slot back — because they differ only in argument order. Clamping matters: a layer region can
/// run past a region-sized parent, and asking wgpu for a copy that does not fit is a validation
/// error rather than a clipped copy.
#[allow(clippy::too_many_arguments)]
fn copy_region(
    encoder: &mut wgpu::CommandEncoder,
    from: &wgpu::Texture,
    from_origin: Point,
    from_extent: (u32, u32),
    to: &LayerSlot,
    region: ResolvedRect,
) {
    let sx = (region.x - from_origin.x).max(0.0) as u32;
    let sy = (region.y - from_origin.y).max(0.0) as u32;
    let dx = (region.x - to.origin.x).max(0.0) as u32;
    let dy = (region.y - to.origin.y).max(0.0) as u32;
    let width = (region.width.max(0.0) as u32)
        .min(to.width.saturating_sub(dx))
        .min(from_extent.0.saturating_sub(sx));
    let height = (region.height.max(0.0) as u32)
        .min(to.height.saturating_sub(dy))
        .min(from_extent.1.saturating_sub(sy));
    if width == 0 || height == 0 {
        return;
    }
    encoder.copy_texture_to_texture(
        wgpu::ImageCopyTexture {
            texture: from,
            mip_level: 0,
            origin: wgpu::Origin3d { x: sx, y: sy, z: 0 },
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyTexture {
            texture: &to.texture,
            mip_level: 0,
            origin: wgpu::Origin3d { x: dx, y: dy, z: 0 },
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}
