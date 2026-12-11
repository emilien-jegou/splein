// Responsibility: Retained composite pixels for effect layers — root and nested — and the write
// test that decides when they may be shown again.

use super::copies::{copy_back, copy_extent, copy_region, required_extent};
use super::host::host_of;
use super::*;
use riode_core::foundation::{Invalidation, LayerPaint};

/// Cap on retained composites, in entries.
///
/// A count is not what the ceiling is about — see [`MAX_RETAINED_BYTES`] — but it is a hard stop
/// that survives a page of tiny layers, where sixteen bytes-budgeted entries would be free and the
/// map's own bookkeeping would not be.
const MAX_RETAINED_COMPOSITES: usize = 16;

/// Cap on retained composites, in bytes — the number the count above has always been documented as.
///
/// Derived, not chosen: sixteen composites of a card-sized layer's region at density 1, which is
/// where the entry count stops and this starts. The same sixteen at density 2 are four times the
/// bytes and at density 3 nine times, so past 1x this ceiling is the one that binds — and a page
/// that retains half a gigabyte of glass is a dropped layer or a lost device rather than a slow
/// frame. Measured with `retained_bytes`, the same function the memory report prints, because a
/// budget counted one way and reported another is two budgets.
const MAX_RETAINED_BYTES: u64 = 64 * 1024 * 1024;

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
    /// How much of `region` the store actually moved, in texels.
    ///
    /// Not redundant with `region`: a composite half off the window stores only the visible band,
    /// and a frame that later wants more of the region must not read the band it never wrote. An
    /// entry claims exactly the pixels it holds, which is what makes the hit test's proof of a
    /// landing a proof rather than a hope.
    stored: (u32, u32),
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
        gpu: &WgpuContext,
        writes: &[ResolvedRect],
        rebuilt: &[ResolvedRect],
        reference: bool,
    ) -> bool {
        if reference {
            return false;
        }
        let host = host_of(&self.pool, &self.cached, &self.stack, gpu);
        let frame = self.frame;
        let Some(entry) = self.retained.get_mut(&key.key) else {
            return false;
        };
        // Two sets, because the frame touches pixels in two ways the damage cannot express: it
        // predicts what it will repaint, and then it re-composites layers that a prediction made
        // before the first op could not know about. A reader over either is stale.
        let touched = |rect: &ResolvedRect| {
            intersects_any(writes, rect) || intersects_any(rebuilt, rect)
        };
        let samples_capture = key.invalidation.contains(Invalidation::CAPTURE);
        let unchanged = entry.revision == key.revision
            && entry.invalidation == key.invalidation
            && entry.paint.ptr_eq(&key.paint)
            && entry.scale_q16 == key.scale_q16
            && (entry.slot.width, entry.slot.height) == key.extent
            && entry.region == key.region
            && if samples_capture {
                entry.capture == key.capture && !touched(&key.capture)
            } else {
                !touched(&key.region)
            };
        // The copy has to *land*, not merely exist: an entry whose slot is smaller than the region
        // the frame needs would restore a band of it and leave the rest as it was, then report
        // success. Asked of the same planner the restore calls, so admission and execution cannot
        // answer differently — and compared against what the store actually moved, because a
        // composite half off the window holds less than its rect.
        let lands = required_extent(key.region, &host).is_some_and(|needed| {
            entry.stored == needed && copy_extent(key.region, &host, &entry.slot) == Some(needed)
        });
        let hit = unchanged && lands;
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
        let host = host_of(&self.pool, &self.cached, &self.stack, gpu);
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
                    // The grid this slot is copied on is the region's (`copies::plan`), so the
                    // origin recorded here is the *snapped* region origin: the same rounding the
                    // copy takes, because a texture's device position and the texels a copy moves
                    // out of it are one fact and must not be rounded two ways. Nothing in the
                    // retained path reads this field back; it is what a dump or a trace reports.
                    origin: {
                        let snapped = key.region.snapped_to_texels();
                        Point::new(snapped.x, snapped.y)
                    },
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
                    stored: (0, 0),
                    last_frame: frame,
                },
            );
            while !self.inside_budget() {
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
        // What the store reached, not what it wanted to reach: the entry holds the visible band of
        // a composite half off the window, and nothing more.
        let stored = copy_region(encoder, &host, &entry.slot, key.region);
        entry.stored = stored.unwrap_or((0, 0));
    }

    /// Copies a retained composite back over its host: a replace, not a blend.
    ///
    /// The slot holds the host's pixels *with* the effect composited into them, so putting them
    /// back is a copy. Blending them would composite the effect a second time over a backdrop it
    /// already contains.
    ///
    /// `None` means there is no entry to show — the layer was opened as a restore and its pixels
    /// are gone. `Some(false)` means the entry exists and the copy moved nothing: the frame wants
    /// a region this slot cannot hold, which the hit test is supposed to have refused. Both are
    /// defects rather than cache decisions, so neither is reported as a landing.
    pub(crate) fn restore_composite(
        &self,
        key: LayerKey,
        gpu: &WgpuContext,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Option<bool> {
        let entry = self.retained.get(&key)?;
        let host = host_of(&self.pool, &self.cached, &self.stack, gpu);
        let landed = copy_back(encoder, &entry.slot, &host, entry.region);
        if landed.is_none() {
            // Admission proved this copy reaches the region, so one that moved nothing is the two
            // of them disagreeing — a hole, named rather than reported as a landing.
            riode_core::runtime::frame_trace::event("raster.retained_miss", format_args!("no extent"));
        }
        Some(landed.is_some())
    }

    /// Forgets retained composites of layers that have not been seen for a while.
    pub(crate) fn release_stale_retained(&mut self) {
        let frame = self.frame;
        self.retained
            .retain(|_, entry| frame.saturating_sub(entry.last_frame) <= 8);
    }

    /// Whether the retained composites fit both ceilings: a count, and the bytes they hold.
    ///
    /// The count is a hard stop; the bytes are the budget. Least-recently-used goes first, which is
    /// the frame an entry was last *shown* — a composite that keeps being restored is the one worth
    /// its bytes.
    fn inside_budget(&self) -> bool {
        let (entries, bytes) = self.retained_bytes();
        entries <= MAX_RETAINED_COMPOSITES && bytes <= MAX_RETAINED_BYTES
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

