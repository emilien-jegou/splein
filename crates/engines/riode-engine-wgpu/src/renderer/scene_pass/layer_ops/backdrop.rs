// Responsibility: Bounded backdrop snapshots for isolated layers.

use super::super::encode_census;
use super::super::imports::*;
use super::super::layer_trace::{BackdropCopyTrace, TargetTrace};
use super::super::ScenePassExecutor;

impl<'a> ScenePassExecutor<'a> {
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
                wgpu::ImageCopyTexture {
                    texture: parent_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: sx, y: sy, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::ImageCopyTexture {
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
