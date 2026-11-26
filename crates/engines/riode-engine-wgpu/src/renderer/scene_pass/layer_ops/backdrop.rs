// Responsibility: Bounded backdrop snapshots for isolated layers.

use super::super::imports::*;
use super::super::layer_trace::{BackdropCopyTrace, TargetTrace};
use super::super::ScenePassExecutor;

impl<'a> ScenePassExecutor<'a> {
    pub(super) fn copy_backdrop(
        &self,
        enc_ptr: *mut wgpu::CommandEncoder,
        backdrop_slot: usize,
        region: &ResolvedRect,
    ) {
        let parent_tex = match self.layers.stack.last() {
            Some(layer) => &self.layers.pool[layer.slot].texture,
            None => &self.gpu.persistent,
        };
        let x = region.x.max(0.0).min(self.sw as f32) as u32;
        let y = region.y.max(0.0).min(self.sh as f32) as u32;
        let width = (region.width.max(0.0) as u32).min(self.sw.saturating_sub(x));
        let height = (region.height.max(0.0) as u32).min(self.sh.saturating_sub(y));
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
                origin: (x, y),
                extent: (width, height),
                margin: 0.0,
            });
        }
        // SAFETY: `enc_ptr` is borrowed mutably for this call only; no other
        // encoder reference is live at this point.
        unsafe {
            (&mut *enc_ptr).copy_texture_to_texture(
                wgpu::ImageCopyTexture {
                    texture: parent_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x, y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::ImageCopyTexture {
                    texture: &self.layers.backdrops[backdrop_slot].texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x, y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
}
