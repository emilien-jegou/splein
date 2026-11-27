// Responsibility: Post-copy preparation of a layer's backdrop snapshot: the Gaussian level chain
// recorded between the snapshot copy and the composite that samples it.

use super::super::pass_state::erase_pass;
use super::super::ScenePassExecutor;

impl<'a> ScenePassExecutor<'a> {
    /// Builds the level chain over a layer's snapshot, before its composite reads it.
    ///
    /// Level 0 stays the *sharp* capture and every level below it adds `CAPTURE_SIGMA` of
    /// Gaussian, so a pass states the blur it wants (`blur_lod(sigma)`) and gets it. The
    /// earlier shape of this — pre-blur level 0 by the widest sigma the chain declared, then
    /// box-downsample — could only ever serve one radius per chain: RN 26's four radii, and
    /// Android's `blurRadiusDp` alongside its own lens, collapsed into the widest one.
    ///
    /// Downsampling belongs to the engine because a composite pass is one fragment
    /// evaluation: it cannot build a chain from inside its own shader, and emulating the
    /// blur with sparse taps and offset reads is what made the first ports disagree with
    /// their source.
    pub(super) fn prepare_backdrop(
        &mut self,
        enc_ptr: *mut wgpu::CommandEncoder,
        slot: usize,
        mips: u32,
    ) {
        if mips > 0 {
            self.downsample_backdrop(enc_ptr, slot);
        }
    }

    /// One Gaussian downsample per level, level 0 to the deepest the chain asked for.
    ///
    /// The source level is chosen by binding that level's view, so a single pipeline serves
    /// the whole chain. `mip_downsample.wgsl` carries the kernel: a 5-tap separable Gaussian
    /// at `sigma = 0.6` source texels, which is what makes a level a blur rather than a
    /// box average.
    fn downsample_backdrop(&self, enc_ptr: *mut wgpu::CommandEncoder, slot: usize) {
        let Some(backdrop) = self.layers.backdrop(slot) else {
            return;
        };
        for level in 0..backdrop.mip_views.len() {
            let Some(bg) = backdrop.mip_bgs.get(level) else {
                continue;
            };
            let attachment = [Some(overwrite_attachment(&backdrop.mip_views[level]))];
            // SAFETY: as above: one pass per level, closed before the encoder is reused.
            let mut pass = unsafe {
                (&mut *enc_ptr).begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("riode-wgpu-backdrop-mip"),
                    color_attachments: &attachment,
                    depth_stencil_attachment: None,
                    occlusion_query_set: None,
                    timestamp_writes: None,
                })
            };
            pass.set_pipeline(&self.pipes.mip_pipeline);
            pass.set_bind_group(0, bg, &[]);
            pass.draw(0..3, 0..1);
            // SAFETY: the pass is finished with before the encoder is reused.
            let _ = unsafe { erase_pass(pass) };
        }
    }
}

/// Attachment for a pass that fully overwrites a single-level target and reads back nothing
/// of it: every one of these passes writes each texel it owns.
fn overwrite_attachment(view: &wgpu::TextureView) -> wgpu::RenderPassColorAttachment<'_> {
    wgpu::RenderPassColorAttachment {
        view,
        resolve_target: None,
        ops: wgpu::Operations {
            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            store: wgpu::StoreOp::Store,
        },
    }
}
