// Responsibility: Retained composite pixels for effect layers — root and nested — and the write
// test that decides when they may be shown again.

use super::copies::{copy_back, copy_region};
use super::*;
use riode::foundation::{Invalidation, LayerPaint};

/// Cap on retained composites. Every one is a layer-sized texture, so the ceiling is about bytes
/// rather than entries; a desktop overlay with a dozen cards is well inside it.
const MAX_RETAINED_COMPOSITES: usize = 16;

/// The frame target, described as a composite host: what a root layer's composite lands on.
#[derive(Clone, Copy)]
pub(crate) struct SurfaceHost<'a> {
    pub(crate) texture: &'a wgpu::Texture,
    pub(crate) extent: (u32, u32),
}

/// Where a composite lands, and therefore where its pixels are both read from and written back.
///
/// A root layer lands on the frame target; a nested one lands on its parent's *content* target,
/// which is a pooled or retained texture at the parent's origin. Both directions of the retained
/// copy go through this, so nesting is a property of the host rather than a second code path.
pub(crate) struct CompositeHost<'a> {
    pub(crate) texture: &'a wgpu::Texture,
    pub(crate) origin: Point,
    pub(crate) extent: (u32, u32),
}

/// The pixels a composite wrote over its host, kept so a layer whose inputs did not change can be
/// shown again without capturing, blurring or drawing.
///
/// A backdrop-reading layer cannot be retained the way a text layer is: its *content* is not what
/// costs — the capture copy, the level chain and the effect draw are, and they all run at
/// `EndLayer`. So what is kept here is the composite's *output*: the host's pixels for the
/// layer's rect, with the effect already composited into them. Reusing it is a texture copy.
///
/// Which inputs have to match is not decided here: [`Invalidation`] is folded out of the paint
/// itself, so a chain that never samples the parent makes the capture rect one comparison this
/// entry does not make.
pub(crate) struct RetainedComposite {
    slot: LayerSlot,
    revision: u64,
    paint: LayerPaint,
    invalidation: Invalidation,
    scale_q16: u16,
    /// Device-space rect the composite *sampled*: the capture, not the layer box.
    capture: ResolvedRect,
    /// The layer's own rect: what a restore overwrites.
    region: ResolvedRect,
    last_frame: u64,
}

/// Everything that decides whether last frame's composite may be shown again.
///
/// One value rather than seven arguments because two unrelated sites build it — the hit test and
/// the store — and a key that can be built two different ways eventually is.
#[derive(Clone)]
pub(crate) struct RetainedKey {
    pub(crate) key: LayerKey,
    /// The layer's content revision, as the content cache sees it.
    pub(crate) revision: u64,
    /// The bundle's own identity: a material whose *parameters* changed is a different paint.
    pub(crate) paint: LayerPaint,
    /// What can invalidate the output, folded out of `paint`.
    pub(crate) invalidation: Invalidation,
    pub(crate) scale_q16: u16,
    /// The size of the layer's own rect, rounded as the retained texture needs it.
    pub(crate) extent: (u32, u32),
    pub(crate) capture: ResolvedRect,
    pub(crate) region: ResolvedRect,
}

/// Everything a layer hands back so its composite can be kept, gathered because the layer stack is
/// already unwound by the time the copy is issued.
pub(crate) struct RetainComposite<'a> {
    pub(crate) gpu: &'a WgpuContext,
    pub(crate) filter_layout: &'a wgpu::BindGroupLayout,
    pub(crate) src_origin_buf: &'a wgpu::Buffer,
    pub(crate) key: RetainedKey,
    pub(crate) encoder: &'a mut wgpu::CommandEncoder,
}

/// The size a retained composite has to be for a layer region.
///
/// The layer's own rounding rule, not a second one: truncating here while the layer target ceils
/// made the retained slot a column short of the target it was copied from, so a fractional card
/// lost its last column and gained it back as its fractional part swept — a one-pixel flicker on
/// a moving panel. See [`ResolvedRect::snapped_to_texels`].
pub(crate) fn retained_extent(region: &ResolvedRect) -> (u32, u32) {
    let snapped = region.snapped_to_texels();
    (
        texel::offset(snapped.width, Rounding::Nearest).max(1),
        texel::offset(snapped.height, Rounding::Nearest).max(1),
    )
}

/// Resolves a composite's host from the layer stack: the parent's content target, or the frame
/// target at the root.
///
/// Field-wise rather than `&LayerPool` because the caller holds the retained map mutably at the
/// same time, and both are fields of the same pool.
pub(crate) fn resolve_host<'a>(
    stack: &LayerStackRefs<'a>,
    surface: SurfaceHost<'a>,
) -> CompositeHost<'a> {
    let slot = stack
        .open
        .last()
        .and_then(|parent| stack.slot_of(parent));
    match slot {
        Some(slot) => CompositeHost {
            texture: &slot.texture,
            origin: slot.origin,
            extent: (slot.width, slot.height),
        },
        None => CompositeHost {
            texture: surface.texture,
            origin: Point::new(0.0, 0.0),
            extent: surface.extent,
        },
    }
}

/// The pool's fields a host lookup needs, borrowed separately from the retained map.
pub(crate) struct LayerStackRefs<'a> {
    pub(crate) pool: &'a [LayerSlot],
    pub(crate) cached: &'a rustc_hash::FxHashMap<LayerKey, CachedLayer>,
    pub(crate) open: &'a [OpenLayer],
}

impl<'a> LayerStackRefs<'a> {
    /// The content slot for an open layer, whether transient or retained — the same rule
    /// `LayerPool::content_slot` applies, restated here because the borrow is split.
    ///
    /// The returned reference borrows the pool, not this view: the view is a temporary at the
    /// call site and the host outlives it.
    fn slot_of(&self, open: &OpenLayer) -> Option<&'a LayerSlot> {
        match open.cached {
            Some(key) => self.cached.get(&key).map(|entry| &entry.slot),
            None => self.pool.get(open.slot),
        }
    }
}

impl LayerPool {
    /// Whether a retained composite can be reused for this frame.
    ///
    /// The comparisons are the classes the paint declared, and nothing else. `content`, `params`
    /// and `scale` are always in a paint's set, so those three are unconditional; the capture is
    /// only in the set for a chain that samples the parent, and only then is the capture rect
    /// compared and the reach margin outside the layer's own box honoured. The layer's rect is
    /// checked either way: the restore overwrites it, so whatever changed there is ours to answer
    /// for even when nothing sampled out there.
    pub(crate) fn retained_composite_hit(
        &mut self,
        key: &RetainedKey,
        writes: &[ResolvedRect],
        reference: bool,
    ) -> bool {
        if reference {
            return false;
        }
        let frame = self.frame;
        let Some(entry) = self.retained.get_mut(&key.key) else {
            return false;
        };
        let samples_capture = key.invalidation.contains(Invalidation::CAPTURE);
        let hit = entry.revision == key.revision
            && entry.invalidation == key.invalidation
            && entry.paint.ptr_eq(&key.paint)
            && entry.scale_q16 == key.scale_q16
            && (entry.slot.width, entry.slot.height) == key.extent
            && entry.region == key.region
            && if samples_capture {
                entry.capture == key.capture && !intersects_any(writes, &key.capture)
            } else {
                !intersects_any(writes, &key.region)
            };
        if hit {
            entry.last_frame = frame;
        }
        hit
    }

    /// Keeps the host's pixels for the layer's rect as this layer's retained composite.
    ///
    /// Called once the composite pass has closed, so the host already holds the effect. From then
    /// on the slot is this layer's own texture: a hit copies it back and no pass runs at all.
    pub(crate) fn retain_composite(&mut self, job: RetainComposite<'_>) {
        let RetainComposite {
            gpu,
            filter_layout,
            src_origin_buf,
            key,
            encoder,
        } = job;
        let host = resolve_host(
            &LayerStackRefs {
                pool: &self.pool,
                cached: &self.cached,
                open: &self.stack,
            },
            SurfaceHost {
                texture: &gpu.persistent,
                extent: (gpu.target.0, gpu.target.1),
            },
        );
        let frame = self.frame;
        let resized = self
            .retained
            .get(&key.key)
            .is_none_or(|entry| (entry.slot.width, entry.slot.height) != key.extent);
        if resized {
            let slot = make_filter_slot(
                &FilterSlotSpec {
                    device: &gpu.device,
                    filter_layout,
                    slot: 0,
                    sw: key.extent.0,
                    sh: key.extent.1,
                    origin: Point::new(key.region.x, key.region.y),
                    // A retained composite keeps the device pixels it was captured at.
                    device_extent: (key.extent.0 as f32, key.extent.1 as f32),
                    src_origin_buf,
                    mips: 0,
                    mip: None,
                },
                &format!("riode-wgpu-retained-composite-{}-{}", key.key.id.0, key.key.ordinal),
            );
            self.retained.insert(
                key.key,
                RetainedComposite {
                    slot,
                    revision: key.revision,
                    paint: key.paint.clone(),
                    invalidation: key.invalidation,
                    scale_q16: key.scale_q16,
                    capture: key.capture,
                    region: key.region,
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
        let Some(entry) = self.retained.get_mut(&key.key) else {
            return;
        };
        entry.revision = key.revision;
        entry.paint = key.paint.clone();
        entry.invalidation = key.invalidation;
        entry.scale_q16 = key.scale_q16;
        entry.capture = key.capture;
        entry.region = key.region;
        entry.last_frame = frame;
        copy_region(encoder, &host, &entry.slot, key.region);
    }

    /// Copies a retained composite back over its host: a replace, not a blend.
    ///
    /// The slot holds the host's pixels *with* the effect composited into them, so putting them
    /// back is a copy. Blending them would composite the effect a second time over a backdrop it
    /// already contains.
    pub(crate) fn restore_composite(
        &self,
        key: LayerKey,
        gpu: &WgpuContext,
        encoder: &mut wgpu::CommandEncoder,
    ) -> bool {
        let Some(entry) = self.retained.get(&key) else {
            return false;
        };
        let host = resolve_host(
            &LayerStackRefs {
                pool: &self.pool,
                cached: &self.cached,
                open: &self.stack,
            },
            SurfaceHost {
                texture: &gpu.persistent,
                extent: (gpu.target.0, gpu.target.1),
            },
        );
        copy_back(encoder, &entry.slot, &host, entry.region);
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

fn intersects_any(writes: &[ResolvedRect], rect: &ResolvedRect) -> bool {
    writes.iter().any(|write| write.intersects(rect))
}

