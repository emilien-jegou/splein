// Responsibility: Beginning a chain pass: which target, at what size, and into which pass.

use super::imports::*;
use super::pass_state::erase_pass;
use super::{DrawState, ScenePassExecutor};

/// A chain pass to begin, and everything beginning one needs.
pub(super) struct ChainPass {
    pub enc: *mut wgpu::CommandEncoder,
    pub which: PassTarget,
    pub target: LayerTarget,
    pub load: wgpu::LoadOp<wgpu::Color>,
}

/// Which target a chain pass renders into.
#[derive(Clone, Copy)]
pub(super) enum PassTarget {
    /// The phase's own target: the layer's content, or the surface's persistent target.
    Real,
    /// One half of the ping-pong pair at a nesting depth.
    Scratch { depth: usize, parity: usize },
}

/// The one place a chain pass is begun: a scratch half, or the phase's own target.
pub(super) fn start_pass<'p>(
    layers: &LayerPool,
    gpu: &WgpuContext,
    buffers: &StagingBuffers,
    pass: ChainPass,
) -> Option<(wgpu::RenderPass<'p>, UniformSlot)> {
    let ChainPass {
        enc,
        which,
        target,
        load,
    } = pass;
    let started = encode_census::timer();
    encode_census::pass();
    let view = match which {
        PassTarget::Real => layers
            .stack
            .last()
            .and_then(|layer| layers.layer_view(layer))
            .unwrap_or(&gpu.persistent_view),
        PassTarget::Scratch { depth, parity } => layers
            .scratch_slot(depth, parity)
            .map_or(&gpu.persistent_view, |slot| &slot.render_view),
    };
    let ortho = match buffers.alloc_ortho(target.device_width, target.device_height, target.origin)
    {
        Ok(ortho) => ortho,
        Err(crate::renderer::buffers::RingFull { .. }) => {
            encode_census::record(started, encode_census::start_pass_sink);
            return None;
        }
    };
    // SAFETY: `enc` is exclusively borrowed for this call; the returned pass is closed
    // before the encoder is touched again, and every referent outlives it.
    let pass = unsafe {
        (&mut *enc).begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("riode-wgpu-chain"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                depth_slice: None,
                view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: gpu.timing.marks(GpuPhase::Chain),
            multiview_mask: None,
        })
    };
    encode_census::record(started, encode_census::start_pass_sink);
    Some((erase_pass(pass), ortho))
}

impl<'a> ScenePassExecutor<'a> {
    /// Starts a pass on one target of a chain, and returns it with its ortho slot.
    fn chain_pass<'p>(&self, pass: ChainPass) -> Option<(wgpu::RenderPass<'p>, UniformSlot)> {
        start_pass(self.layers, self.gpu, self.buffers, pass)
    }

    /// Ends the open pass and starts one on another target of the chain.
    pub(super) fn begin_chain_pass(&self, state: &mut DrawState<'a>, next: ChainPass) {
        state.close();
        if let Some((pass, ortho)) = self.chain_pass(next) {
            state.ortho_offset = ortho;
            state.pass = Some(pass);
            state.closing = Some(encode_census::chain_pass_sink);
        }
        state.reset_caches();
    }

    /// Ensures the ping-pong pair a splitting phase renders through, sized to `target`.
    pub(super) fn ensure_scratch(&mut self, depth: usize, target: LayerTarget) {
        self.layers.ensure_scratch(FilterSlotSpec {
            device: &self.gpu.device,
            filter_layout: &self.pipes.filter_layout,
            slot: depth,
            sw: target.width,
            sh: target.height,
            origin: target.origin,
            device_extent: (target.device_width, target.device_height),
            src_origin_buf: &self.buffers.src_origin_buf,
            mips: 0,
            mip: None,
        });
    }
}
