// Responsibility: The chain runner: one phase's fusion groups, carried across the passes they need.

use super::chain_pass::{ChainPass, PassTarget};
use super::imports::*;
use super::pass_state::{apply_scissor_cached, ScissorState};
use super::{capture_of, DrawState, ScenePassExecutor};

/// One fusion group's place in its chain.
pub(super) struct GroupDraw {
    pub group: usize,
    /// The scratch half the previous group wrote, as `(depth, parity)`.
    pub accumulated: Option<(usize, usize)>,
    /// Whether this group replaces the target rather than blending with it.
    pub replace: bool,
}

/// One phase's draw, before it is split into fusion groups.
///
/// A phase is a chain of passes, and a chain is not a draw count: the runner asks the
/// scheduler how many groups the chain fuses into, and draws that many.
pub(super) struct PhaseDraw<'a> {
    pub region: &'a ResolvedRect,
    /// The node's own box, when it differs from the coverage quad.
    pub content: Option<&'a ResolvedRect>,
    pub paint: &'a LayerPaint,
    pub phase: crate::compose::GroupPhase,
    pub scissor: Option<ResolvedRect>,
    /// The geometry the group resolves its uniforms against, when it is not the content box.
    pub stage_geo: Option<Geo>,
    /// The other boxes one draw stamps, when the planner grouped them. A group stages them all
    /// and issues one draw over them; the runner is what decides that, so the loop it replaces
    /// does not sit here.
    pub rest: &'a [Placement],
    /// Where this node's mask is cut, decided by the tree.
    pub mask_cut: riode_core::scene::command::MaskCut,
}

impl<'a> ScenePassExecutor<'a> {
    /// Draws a node's paint: its underlay phase, then its surface phase.
    ///
    /// They are two chains, not one: the underlay is painted into the layer's accumulation
    /// before the node's own surface, and each is split into its own fusion groups.
    pub(super) fn draw_bundle(
        &mut self,
        state: &mut DrawState<'a>,
        enc_ptr: *mut wgpu::CommandEncoder,
        runner: &MaterialRunner<'_>,
        draw: BundleDraw<'_>,
    ) {
        let BundleDraw {
            region,
            content,
            paint,
            scissor,
            rest,
            mask_cut,
        } = draw;
        // The underlay's paint is the node's shape over the underlay chain, once for the whole
        // bundle: every box of a planned batch stamps the same programme, so it is one value.
        let underlay_paint = paint.underlay.as_ref().map(|underlay| LayerPaint {
            shape: paint.shape.clone(),
            surface: Some(underlay.clone()),
            ..LayerPaint::default()
        });
        let dpr = self.scale.max(f32::EPSILON);
        let stage_geo = paint.resolve_shape_geo(Geo::new(
            [content.width / dpr, content.height / dpr],
            [0.0; 4],
            0.0,
        ));
        if let Some(underlay_paint) = underlay_paint.as_ref() {
            self.draw_phase(
                state,
                enc_ptr,
                runner,
                PhaseDraw {
                    region,
                    content: Some(content),
                    paint: underlay_paint,
                    phase: crate::compose::GroupPhase::Surface,
                    scissor,
                    stage_geo: Some(stage_geo),
                    rest,
                    mask_cut,
                },
            );
        }
        self.draw_phase(
            state,
            enc_ptr,
            runner,
            PhaseDraw {
                region,
                content: Some(content),
                paint,
                phase: crate::compose::GroupPhase::Surface,
                scissor,
                stage_geo: None,
                rest,
                mask_cut,
            },
        );
    }
}

/// A node's paint, ready to be drawn as its underlay and surface phases.
///
/// The boxes are the op's own; `rest` is what the planner folded into it, drawn one after the
/// other today. [`Op::placements`] is the only reader that has to know there are two cases.
pub(super) struct BundleDraw<'a> {
    pub region: &'a ResolvedRect,
    pub content: &'a ResolvedRect,
    pub paint: &'a LayerPaint,
    pub scissor: Option<ResolvedRect>,
    pub rest: &'a [Placement],
    /// Where this bundle's mask is cut: `Content` for a layer's own paint.
    pub mask_cut: riode_core::scene::command::MaskCut,
}

impl<'a> ScenePassExecutor<'a> {
    /// Runs a phase's chain: one draw when it fuses into one group, one pass per group when not.
    ///
    /// A single group draws into the pass that is already open, so nothing that fused before
    /// this existed pays anything for it. From two groups on, each group is its own pass:
    /// group `k` reads the half of the pair that group `k-1` wrote while writing the other,
    /// and the last group lands on the phase's real target with the chain's landing blend.
    pub(super) fn draw_phase(
        &mut self,
        state: &mut DrawState<'a>,
        enc_ptr: *mut wgpu::CommandEncoder,
        runner: &MaterialRunner<'_>,
        draw: PhaseDraw<'_>,
    ) {
        // The plan decides the schedule: how many groups this phase's pass list splits into, which
        // target each writes, and what they read of the capture. The executor draws what it says.
        let content = draw.content.unwrap_or(draw.region);
        let backdrop = self.phase_backdrop(draw.paint, draw.phase, content);
        let chain = self
            .plan
            .plan_chain(draw.phase, draw.paint, *draw.region, backdrop);
        if chain.groups() <= 1 {
            self.draw_group(
                state,
                runner,
                &draw,
                GroupDraw {
                    group: 0,
                    accumulated: None,
                    replace: false,
                },
            );
            return;
        }
        let target = self.current_target();
        // A chain of its own, at this depth: the scratch pair is sized to the phase target.
        let depth = self.layers.stack.len();
        self.ensure_scratch(depth, target);
        for (group, which) in chain.targets() {
            let last = which == Target::Surface;
            let which = match which {
                Target::Surface => PassTarget::Real,
                Target::Scratch { parity } => PassTarget::Scratch {
                    depth,
                    parity: usize::from(parity),
                },
            };
            let load = if last {
                wgpu::LoadOp::Load
            } else {
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
            };
            self.begin_chain_pass(
                state,
                ChainPass {
                    enc: enc_ptr,
                    which,
                    target,
                    load,
                },
            );
            // The group before this one wrote the other half of the pair.
            self.draw_group(
                state,
                runner,
                &draw,
                GroupDraw {
                    group: usize::from(group),
                    // `then_some` would evaluate `group - 1` for the first group too, where it
                    // underflows: the closure is what keeps the subtraction behind the test.
                    accumulated: (group > 0).then(|| (depth, usize::from((group - 1) % 2))),
                    replace: !last,
                },
            );
        }
        // Leave the phase's own pass open for whatever the op stream draws next.
        self.begin_chain_pass(
            state,
            ChainPass {
                enc: enc_ptr,
                which: PassTarget::Real,
                target,
                load: wgpu::LoadOp::Load,
            },
        );
    }

    /// Draws one fusion group into the pass that is open.
    fn draw_group(
        &mut self,
        state: &mut DrawState<'a>,
        runner: &MaterialRunner<'_>,
        draw: &PhaseDraw<'_>,
        part: GroupDraw,
    ) {
        let GroupDraw {
            group,
            accumulated,
            replace,
        } = part;
        let target = self.current_target();
        let Some(pass) = state.pass.as_mut() else {
            return;
        };
        let scissor = apply_scissor_cached(
            pass,
            &draw.scissor,
            ScissorState {
                target,
                slot: self.layers.stack.last().map(|layer| layer.slot),
                previous: &mut state.scissor,
            },
        );
        if !scissor {
            return;
        }
        let accumulated = accumulated
            .and_then(|(depth, parity)| self.layers.scratch_slot(depth, parity))
            .map(|slot| &slot.view);
        runner.for_target(target).draw_surface(
            self.materials,
            pass,
            SurfaceDraw {
                region: draw.region,
                paint: draw.paint,
                stage_geo: draw.stage_geo,
                content_region: draw.content,
                capture: capture_of(self.layers),
                phase: draw.phase,
                rest: draw.rest,
                group,
                accumulated,
                replace,
                // A phase's own draw carries the bundle's cut: `Content` only for a layer's own
                // paint, where the mask has to reach the children the layer holds.
                mask_cut: draw.mask_cut,
            },
        );
        state.reset_caches();
    }
}
