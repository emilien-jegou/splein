// Responsibility: Bounded backdrop snapshots for isolated layers.

use super::super::encode_census;
use super::super::imports::*;
use super::super::layer_trace::{BackdropCopyTrace, TargetTrace};
use super::super::{CaptureJoin, ScenePassExecutor};

/// What opening a layer's capture needs.
pub(crate) struct CaptureOpen<'a> {
    pub(crate) enc_ptr: *mut wgpu::CommandEncoder,
    /// The snapshot slot this layer's capture lives in.
    pub(crate) slot: usize,
    pub(crate) region: &'a ResolvedRect,
    pub(crate) content: &'a ResolvedRect,
    pub(crate) paint: &'a LayerPaint,
    /// Levels this layer's own chain asks for.
    pub(crate) mips: u32,
    /// The sharing proposal for this op, when the frame's plan found one.
    pub(crate) capture: Option<CaptureJoin>,
}

impl<'a> ScenePassExecutor<'a> {
    /// Copies and chains the capture a layer samples — unless it is already in the snapshot.
    ///
    /// The snapshot is surface-sized and holds what the frame target held when it was copied, so a
    /// card whose pixels are already there, because nothing painted over them since, has nothing to
    /// copy and no chain to build. That is the difference between a screen full of cards paying per
    /// card for one backdrop and paying for it once: the first member of a group copies the *union*
    /// of what the group samples.
    ///
    /// The plan is a prediction about the op stream, not a promise; the ledger decides here, and a
    /// frame that did something the plan did not model falls back to a private copy.
    pub(super) fn open_capture(&mut self, open: CaptureOpen<'_>) {
        let CaptureOpen {
            enc_ptr,
            slot,
            region,
            content,
            paint,
            mips,
            capture,
        } = open;
        let snapshot = Self::backdrop_rect(paint, region, content, self.scale);
        if self.record {
            // Before the layer's own target is declared: a capture is the parent's pixels.
            self.plan.record_capture(
                ResourceSpec {
                    role: Role::Capture,
                    width: self.sw,
                    height: self.sh,
                    format: Format::Rgba16Float,
                    mips,
                },
                u16::try_from(mips).unwrap_or(u16::MAX),
                snapshot,
            );
        }
        let depth = self.layers.stack.len();
        if self.capture.holds(depth, slot, &snapshot, mips) {
            // The tripwire still runs: it is about the kernel, not about who copied it.
            self.prepare_backdrop(enc_ptr, slot, 0);
            return;
        }
        let rect = capture.map_or(snapshot, |join| join.rect);
        let margin = (rect.width - content.width).max(0.0) * 0.5;
        self.copy_backdrop(enc_ptr, slot, &rect, margin);
        // The copy leaves the snapshot sharp and single-level; the levels this layer's own
        // composite asks for are built here, while the layer is still the innermost. This slot
        // was allocated for exactly that depth, and the ledger only ever joins a layer whose own
        // slot it already wrote, so the group's proposal cannot ask for more than fits.
        self.prepare_backdrop(enc_ptr, slot, mips);
        self.capture.captured(depth, slot, rect, mips);
    }

    pub(super) fn copy_backdrop(
        &self,
        enc_ptr: *mut wgpu::CommandEncoder,
        backdrop_slot: usize,
        region: &ResolvedRect,
        margin: f32,
    ) {
        // The parent's *content*, which is a pooled slot or a retained texture: reading
        // `pool[layer.slot]` would copy whichever target happens to share the depth.
        let parent_tex = match self.layers.stack.last() {
            Some(layer) => self.layers.content_slot(layer).map_or(&self.gpu.persistent, |slot| {
                &slot.texture
            }),
            None => &self.gpu.persistent,
        };
        let parent = self.layers.stack.last().map_or_else(
            || LayerTarget::surface(self.sw, self.sh),
            |layer| layer.target,
        );
        let backdrop = &self.layers.backdrops[backdrop_slot];
        let sx = (region.x - parent.origin.x)
            .max(0.0)
            .min(parent.width as f32) as u32;
        let sy = (region.y - parent.origin.y)
            .max(0.0)
            .min(parent.height as f32) as u32;
        let dx = (region.x - backdrop.origin.x)
            .max(0.0)
            .min(backdrop.width as f32) as u32;
        let dy = (region.y - backdrop.origin.y)
            .max(0.0)
            .min(backdrop.height as f32) as u32;
        let width = (region.width.max(0.0) as u32)
            .min(parent.width.saturating_sub(sx))
            .min(backdrop.width.saturating_sub(dx));
        let height = (region.height.max(0.0) as u32)
            .min(parent.height.saturating_sub(sy))
            .min(backdrop.height.saturating_sub(dy));
        if width == 0 || height == 0 {
            return;
        }
        if riode::runtime::frame_trace::enabled() {
            TargetTrace {
                layers: self.layers,
                persistent: &self.gpu.persistent,
                sw: self.sw,
                sh: self.sh,
            }
            .backdrop_copy(BackdropCopyTrace {
                slot: backdrop_slot,
                origin: (dx, dy),
                extent: (width, height),
                margin,
            });
        }
        // Only the region is written; the rest of the surface-sized snapshot keeps whatever
        // this recycled slot held. That is safe *because* the region is the layer's rect grown
        // by the reach its passes declare, and the chain's own kernel footprint is smaller:
        // `backdrop_snapshot_isolation` renders a card after an opposite-coloured page and
        // fails if any of that history reaches a pixel.
        let started = encode_census::timer();
        encode_census::copy();
        // SAFETY: `enc_ptr` is borrowed mutably for this call only; no other
        // encoder reference is live at this point.
        unsafe {
            (&mut *enc_ptr).copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: parent_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: sx, y: sy, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyTextureInfo {
                    texture: &self.layers.backdrops[backdrop_slot].texture,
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
        encode_census::record(started, encode_census::copy_sink);
    }
}
