// Responsibility: Runs a layer's composite chain: its fusion groups, across the passes it needs.

use super::super::super::super::compose::GroupPhase;
use super::super::chain_pass::{start_pass, ChainPass, PassTarget};
use super::super::pass_state::apply_scissor;
use super::*;

/// Everything a popped layer's composite chain draws with.
pub(super) struct CompositeChain<'a> {
    /// The layer's region: its box grown by the paint's outward reach, and the rect its content
    /// target was materialised at. The composite quad covers it, and its content texture *is* it.
    pub region: &'a ResolvedRect,
    /// The node's own box. The shape resolves against this one: the region is that box plus the
    /// band the paint reaches into, and a silhouette resolved against it is inflated by the band.
    pub node: &'a ResolvedRect,
    /// The ancestor clip this layer was emitted under. It belongs to where the chain *lands*: an
    /// intermediate group fills a target of its own and a later group may read across the clip's
    /// edge, so only the group that writes the parent is scissored to it.
    pub scissor: &'a Option<ResolvedRect>,
    pub paint: &'a LayerPaint,
    /// The layer's own content: what the first group starts from.
    pub src_view: &'a wgpu::TextureView,
    /// The parent capture this layer owns: the view the group binds, and the rect and grid the
    /// uniform states for it.
    pub capture_view: &'a wgpu::TextureView,
    pub capture: CaptureRect,
    pub start: u32,
    pub count: u32,
    pub child: LayerTarget,
    pub parent: LayerTarget,
    pub parent_ortho: UniformSlot,
    /// Where the layer's mask cuts. This *is* the composite's job when it is `Content`: the mask has
    /// to reach the children the layer holds, and no surface stage can.
    pub mask_cut: riode_core::scene::command::MaskCut,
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
    first: wgpu::RenderPass<'p>,
    draw: CompositeChain<'_>,
) -> Option<(wgpu::RenderPass<'p>, UniformSlot)> {
    let groups = super::super::super::super::compose::group_count(
        draw.paint,
        GroupPhase::Composite,
        runner.fusion,
    );
    let depth = layers.stack.len();
    let mut slot: Option<wgpu::RenderPass<'p>> = Some(first);
    let mut ortho = draw.parent_ortho;
    for group in 0..groups {
        let last = group + 1 == groups;
        if groups > 1 {
            // Each group gets its own target: group 0 leaves the caller's pass for the pair,
            // and the last one lands on the parent.
            drop(slot.take().map(erase_pass));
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
            if last {
                // The caller's pass carried this clip; the one that replaces it has to be told
                // again, or a split chain paints outside the box its layer was emitted under.
                let open = slot.as_mut().is_some_and(|pass| {
                    apply_scissor(
                        pass,
                        draw.scissor,
                        layers.stack.last().map(|layer| layer.slot),
                        draw.parent,
                    )
                });
                if !open {
                    return Some((slot?, ortho));
                }
            }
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
            .region(draw.region)
            .node(draw.node)
            .target(draw.child)
            .src_view(draw.src_view)
            .dst_view(draw.capture_view)
            .paint(draw.paint)
            .start(draw.start)
            .count(draw.count)
            .src_origin(draw.child.origin)
            .capture(draw.capture)
            .parent_ortho(ortho)
            .group(group)
            .maybe_accumulated(accumulated)
            .last(last)
            .mask_cut(draw.mask_cut)
            .call();
    }
    Some((slot?, ortho))
}
