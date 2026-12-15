// Responsibility: Bounded backdrop snapshots for isolated layers.

use super::super::encode_census;
use super::super::imports::*;
use super::super::layer_trace::{BackdropCopyTrace, TargetTrace};
use super::super::{CaptureJoin, ScenePassExecutor};

#[path = "backdrop/window.rs"]
mod window;
pub(super) use window::capture_window;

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
    /// The capture's allocation: the snapshot rect rounded outward to a pooled class, on the
    /// parent's texel grid. What the copy fills, and what the plan books.
    pub(crate) allocation: LayerTarget,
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
    pub(super) fn open_capture(&mut self, open: CaptureOpen<'_>) -> Option<ResourceId> {
        let CaptureOpen {
            enc_ptr,
            slot,
            region,
            content,
            paint,
            mips,
            allocation,
            capture: proposal,
        } = open;
        let snapshot = Self::backdrop_rect(paint, region, content, self.scale);
        // Before the layer's own target is declared: a capture is the parent's pixels. The
        // identity goes back to the caller, which repeats it when it records the layer that
        // samples it -- so the plan knows which chain belongs to which depth.
        let capture = self.record.then(|| {
            self.plan.record_capture(
                ResourceSpec {
                    role: Role::Capture,
                    width: allocation.width,
                    height: allocation.height,
                    format: Format::Rgba16Float,
                    mips,
                },
                u16::try_from(mips).unwrap_or(u16::MAX),
                snapshot,
            )
        });
        let depth = self.layers.stack.len();
        if self.capture.holds(depth, slot, &snapshot, mips) {
            // A join is a copy the frame did not pay for. Counted rather than assumed: reuse is
            // only worth having if it happens, and II.2.3's ledger says whether it did.
            encode_census::capture_join();
            // The tripwire still runs: it is about the kernel, not about who copied it.
            self.prepare_backdrop(enc_ptr, slot, 0);
            return capture;
        }
        let rect = proposal.map_or(snapshot, |join| join.rect);
        // How far the snapshot reaches past the layer's own box, per side: the trace's own number.
        let margin = (rect.width - content.width).max(0.0) * 0.5;
        self.copy_backdrop(enc_ptr, slot, allocation, margin);
        // The copy leaves the snapshot sharp and single-level; the levels this layer's own
        // composite asks for are built here, while the layer is still the innermost. This slot
        // was allocated for exactly that depth, and the ledger only ever joins a layer whose own
        // slot it already wrote, so the group's proposal cannot ask for more than fits.
        self.prepare_backdrop(enc_ptr, slot, mips);
        self.capture.captured(depth, slot, rect, mips);
        capture
    }

    /// The target the layer being opened captures: the innermost open layer's content, or the
    /// surface at the root.
    ///
    /// A capture is not its own thing — it *is* this target, copied. It therefore takes the
    /// parent's texel count, its origin and its resolution, and a parent that declared one hands
    /// that ratio to everything the child samples.
    pub(super) fn capture_parent(&self) -> LayerTarget {
        self.layers.stack.last().map_or_else(
            || LayerTarget::surface(self.sw, self.sh),
            |layer| layer.target,
        )
    }

    /// Copies the parent into a capture, over the capture's whole allocation.
    ///
    /// The whole allocation, not the rect that asked for it: the class rounding leaves a band of
    /// texels outside the layer's own rect, and those texels are *inside* the texture a pass can
    /// sample. Leaving them stale is how a lens reading two texels past its declared reach picks
    /// up a previous card's pixels, so the band is filled with the parent's current pixels too —
    /// it costs nothing, and it narrows the boundary policy to the class edge.
    pub(super) fn copy_backdrop(
        &self,
        enc_ptr: *mut wgpu::CommandEncoder,
        backdrop_slot: usize,
        allocation: LayerTarget,
        margin: f32,
    ) {
        // The parent's *content*, which is a pooled slot or a retained texture: reading
        // `pool[layer.slot]` would copy whichever target happens to share the depth.
        let parent_tex = match self.layers.stack.last() {
            Some(layer) => self
                .layers
                .content_slot(layer)
                .map_or(&self.gpu.persistent, |slot| &slot.texture),
            None => &self.gpu.persistent,
        };
        let parent = self.capture_parent();
        let rect = ResolvedRect::builder()
            .x(allocation.origin.x)
            .y(allocation.origin.y)
            .width(allocation.device_width)
            .height(allocation.device_height)
            .build();
        let Some(window) = capture_window(&rect, parent, allocation) else {
            return;
        };
        let (width, height) = window.extent;
        let (dx, dy) = window.destination;
        if riode_core::runtime::frame_trace::enabled() {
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
        // What is not written is the part of the allocation clipped away by the parent: a card at
        // the surface's edge cannot copy texels the parent does not have, so reads there meet the
        // boundary policy. Everything inside the parent is current, which is what
        // `backdrop_snapshot_isolation` checks by rendering a card after an opposite-coloured page
        // and failing if any of that history reaches a pixel.
        let started = encode_census::timer();
        encode_census::copy();
        // SAFETY: `enc_ptr` is borrowed mutably for this call only; no other
        // encoder reference is live at this point.
        unsafe {
            (&mut *enc_ptr).copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: parent_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: window.source.0,
                        y: window.source.1,
                        z: 0,
                    },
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
