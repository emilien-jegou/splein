// Responsibility: Runs a layer's composite chain: its fusion groups, across the passes it needs.

use super::super::chain_pass::{start_pass, ChainPass, PassTarget};
use super::*;
use riode_primitives::GroupPhase;

/// Everything a popped layer's composite chain draws with.
pub(super) struct CompositeChain<'a> {
    pub region: &'a ResolvedRect,
    pub paint: &'a LayerPaint,
    /// The layer's own content: what the first group starts from.
    pub src_view: &'a wgpu::TextureView,
    /// The parent capture this layer owns, and its rect.
    pub capture_view: &'a wgpu::TextureView,
    pub capture_origin: Point,
    pub capture_extent: (u32, u32),
    pub start: u32,
    pub count: u32,
    pub child: LayerTarget,
    pub parent: LayerTarget,
    pub parent_ortho: u32,
}

/// Draws a composite chain, and returns the pass left open on the parent.
///
/// One group draws into the pass the caller opened. From two on, each group is its own pass:
/// intermediate groups render into the layer-sized scratch pair, so the parent's pixels are
/// untouched until the chain lands, and the last group composites onto the parent with the
/// chain's landing blend.
///
/// A free function rather than a method: the views it draws from live in the layer pool and the
/// pipeline cache it draws with is a field of the executor, so borrowing the executor whole
/// would make the two alias.
#[allow(clippy::too_many_arguments)]
pub(super) fn run<'p>(
    layers: &LayerPool,
    gpu: &WgpuContext,
    buffers: &StagingBuffers,
    materials: &mut MaterialPipelineCache,
    enc_ptr: *mut wgpu::CommandEncoder,
    runner: &MaterialRunner<'_>,
    kept: &mut Vec<wgpu::BindGroup>,
    first: wgpu::RenderPass<'p>,
    draw: CompositeChain<'_>,
) -> Option<(wgpu::RenderPass<'p>, u32)> {
    let groups = riode_primitives::group_count(draw.paint, GroupPhase::Composite);
    let depth = layers.stack.len();
    let mut slot: Option<wgpu::RenderPass<'p>> = Some(first);
    let mut ortho = draw.parent_ortho;
    for group in 0..groups {
        let last = group + 1 == groups;
        if groups > 1 {
            // Each group gets its own target: group 0 leaves the caller's pass for the pair,
            // and the last one lands on the parent.
            // SAFETY: the group's pass is finished with before the next one begins.
            drop(slot.take().map(|pass| unsafe { erase_pass(pass) }));
            let (which, target, load) = if last {
                (PassTarget::Real, draw.parent, wgpu::LoadOp::Load)
            } else {
                (
                    PassTarget::Scratch {
                        depth,
                        parity: group % 2,
                    },
                    draw.child,
                    wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                )
            };
            let (pass, next_ortho) = start_pass(
                layers,
                gpu,
                buffers,
                ChainPass {
                    enc: enc_ptr,
                    which,
                    target,
                    load,
                },
            )?;
            ortho = next_ortho;
            slot = Some(pass);
        }
        // The group before this one wrote the other half of the pair.
        let accumulated = (group > 0)
            .then(|| layers.scratch_slot(depth, (group - 1) % 2))
            .flatten()
            .map(|scratch| &scratch.view);
        runner
            .draw_effect()
            .materials(&mut *materials)
            .pass(slot.as_mut()?)
            .kept(kept)
            .region(draw.region)
            .src_view(draw.src_view)
            .dst_view(draw.capture_view)
            .paint(draw.paint)
            .start(draw.start)
            .count(draw.count)
            .src_origin(draw.child.origin)
            .capture_origin(draw.capture_origin)
            .capture_extent(draw.capture_extent)
            .parent_ortho(ortho)
            .group(group)
            .maybe_accumulated(accumulated)
            .last(last)
            .call();
    }
    Some((slot?, ortho))
}
