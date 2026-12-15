// Responsibility: Second-phase draw planning: reorder disjoint runs and merge compatible draws.

use super::*;
use rustc_hash::{FxHashMap, FxHasher};
use std::hash::{Hash, Hasher};

#[path = "plan/bounds.rs"]
mod bounds;

pub(super) use bounds::{padded, VertexSlices};

#[path = "plan/copy.rs"]
mod copy;
pub(super) use copy::copy_op;
#[path = "plan/key.rs"]
mod key;
#[path = "plan/run.rs"]
mod run;
#[path = "plan/run_index.rs"]
mod run_index;
use bounds::op_bounds;
use key::{instance_lane, op_key, op_key_without_texture};
use run::{flush_run, RunStats};
pub(super) use key::surface_lane_key;
pub(super) use run_index::RunIndex;

/// Result counters for one planning pass.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PlanStats {
    pub draws_before: usize,
    pub draws_after: usize,
    pub merged: usize,
    /// Draws that a bindless lane would have merged and the per-draw texture bind did not: two
    /// glyph runs on different atlas pages, or two images, alike in everything else.
    pub texture_blocked: usize,
    /// Material surfaces the *planner* folded into another surface's op: the same program and
    /// payload, disjoint bounds, and a scissor that says nothing their own geometry does not.
    ///
    /// The second counterfactual, beside `texture_blocked`, and the measurement R22 was missing:
    /// the audit called the missing instance lane a capability gap and no number in this tree said
    /// what it costs. The op that absorbed them carries them, and this is how many it carries.
    ///
    /// Read it knowing the emitter folds too (`batch/fold.rs`): what it can see is the tail of the
    /// stream, so this counts the boxes that only a whole-stream proof could reach — the ones a
    /// later op was emitted between. Zero therefore means "the emitter had them all", not "the lane
    /// is dead", which is what it meant when the only folder was the planner.
    pub instance_blocked: usize,
}

struct Item {
    op: Op,
    key: u64,
    /// `key` with the texture dropped: equal here and not above means the texture is the only
    /// thing keeping two draws apart.
    key_without_texture: u64,
    /// The lane key of a surface the planner could batch, and where this member sits: equal keys
    /// in one run mean placement is the only thing keeping two draws apart.
    instance: Option<(u64, Placement)>,
    order: usize,
}

pub(crate) struct Output {
    rect: Vec<RectVertex>,
    glyph: Vec<GlyphVertex>,
    path: Vec<RectVertex>,
    image: Vec<ImageVertex>,
    binds: Vec<Arc<ImageGpu>>,
    /// Old image-bind index -> new index.
    bind_map: FxHashMap<u32, u32>,
}

impl Batch {
    /// The batch's vertex buffers as one bounds query argument.
    pub(super) fn verts(&self) -> VertexSlices<'_> {
        VertexSlices {
            rect: &self.rect_verts,
            glyph: &self.glyph_verts,
            path: &self.path_verts,
            image: &self.image_verts,
        }
    }
}

#[cfg(test)]
#[path = "plan/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "plan/page_tests.rs"]
mod page_tests;

#[cfg(test)]
#[path = "plan/order_tests.rs"]
mod order_tests;

#[cfg(test)]
#[path = "plan/instance_tests.rs"]
mod instance_tests;

#[cfg(test)]
#[path = "plan/test_support.rs"]
pub(crate) mod test_support;

impl Batch {
    /// Second phase: partition draws into runs whose members are pairwise
    /// disjoint, sort each run by pipeline/clip key, and merge compatible
    /// draws into one range. Overlapping draws act as order barriers.
    ///
    /// Safety invariant: members of a run have disjoint (one-pixel-padded)
    /// device bounds, so drawing them in any order produces identical pixels.
    /// Runs are emitted in their original sequence, preserving painter order
    /// across any overlap and across layer/target barriers.
    pub(crate) fn plan(&mut self) -> PlanStats {
        // The emitter's open run becomes part of the op it was folding into, so the stream the plan
        // reads is the whole stream.
        self.fold.close(&mut self.ops);
        // A layer that only multiplies its content, and whose content cannot overlap itself, is
        // cheaper as a stage on each member than as a target and an effect draw per box.
        let folded = super::composite::fold_composite_layers(&mut self.ops);
        if folded > 0 {
            riode_core::runtime::frame_trace::event(
                "raster.composite.fold",
                format_args!("layers={folded}"),
            );
        }
        let ops = std::mem::take(&mut self.ops);
        // What the emitter folded is still a draw the scene asked for. `draws_before` is the authored
        // side of the measurement — the gap to `draw_calls` is what II.8 wants reported — so an op
        // carrying placements counts as the boxes it draws, not as the one op that survived.
        let before = ops
            .iter()
            .map(|op| match op {
                Op::SurfaceDirect {
                    instances: Some(rest),
                    ..
                } => 1 + rest.len(),
                _ => 1,
            })
            .sum();
        let mut out = Output {
            rect: Vec::with_capacity(self.rect_verts.len()),
            glyph: Vec::with_capacity(self.glyph_verts.len()),
            path: Vec::with_capacity(self.path_verts.len()),
            image: Vec::with_capacity(self.image_verts.len()),
            binds: Vec::with_capacity(self.image_binds.len()),
            bind_map: FxHashMap::default(),
        };
        let mut new_ops: Vec<Op> = Vec::with_capacity(before);
        let mut run: Vec<Item> = Vec::new();
        // Where the run's draws sit, so proving a newcomer disjoint from them stays proportional to
        // the draws near it rather than to the length of the run.
        let mut index = RunIndex::new();
        let mut order = 0usize;
        let mut stats = RunStats::default();

        // Two timers, gated on the trace like the caller's: the per-op loop and the run flush are
        // the only two halves of this function, and a plan that costs half a frame (it does, on a
        // two-thousand-element batch) has to say which half.
        let traced = riode_core::runtime::frame_trace::enabled();
        let mut loop_ns = 0u64;
        let mut flush_ns = 0u64;
        for op in ops {
            let started = traced.then(std::time::Instant::now);
            let barrier = matches!(op, Op::BeginLayer { .. } | Op::EndLayer { .. });
            if barrier {
                stats.absorb(flush_run(&mut run, self, &mut out, &mut new_ops));
                index.clear();
                new_ops.push(copy_op(&op, self, &mut out));
                continue;
            }
            // A folded surface is one op but several draws, and the run proof is about the *boxes*:
            // registering only the union would swear that nothing sits between two members, which is
            // the opposite of what the union means. So each member registers on its own, exactly as
            // it would have if the emitter had left it as its own op.
            let folded = match &op {
                Op::SurfaceDirect {
                    region,
                    content,
                    instances: Some(rest),
                    ..
                } => Some((*region, *content, &**rest)),
                _ => None,
            };
            let overlapped = match &folded {
                Some((region, content, rest)) => {
                    Op::placements(region, content, Some(rest))
                        .any(|placement| index.overlaps(padded(placement.region)))
                }
                None => index.overlaps(op_bounds(&op, &self.verts())),
            };
            if overlapped {
                stats.absorb(flush_run(&mut run, self, &mut out, &mut new_ops));
                index.clear();
            }
            match &folded {
                Some((region, content, rest)) => {
                    for placement in Op::placements(region, content, Some(rest)) {
                        index.insert(padded(placement.region));
                    }
                }
                None => index.insert(op_bounds(&op, &self.verts())),
            }
            let key = op_key(&op);
            let key_without_texture = op_key_without_texture(&op, key);
            let instance = instance_lane(&op);
            run.push(Item {
                op,
                key,
                key_without_texture,
                instance,
                order,
            });
            order += 1;
            if let Some(started) = started {
                loop_ns += started.elapsed().as_nanos() as u64;
            }
        }
        let flush_started = traced.then(std::time::Instant::now);
        stats.absorb(flush_run(&mut run, self, &mut out, &mut new_ops));
        if let Some(started) = flush_started {
            flush_ns += started.elapsed().as_nanos() as u64;
        }

        self.rect_verts = out.rect;
        self.glyph_verts = out.glyph;
        self.path_verts = out.path;
        self.image_verts = out.image;
        self.image_binds = out.binds;
        self.ops = new_ops;
        // Bounds are recorded for the *planned* ops, after merging: it is the op the executor
        // dispatches that either fits inside its clip or does not, and a merged op covers the
        // union of its members. One pass over the planned stream, not over the input.
        self.op_bounds = self
            .ops
            .iter()
            .map(|op| op_bounds(op, &self.verts()))
            .collect();
        if traced {
            riode_core::runtime::frame_trace::event(
                "raster.plan.split",
                format_args!("ops_ns={loop_ns} flush_ns={flush_ns}"),
            );
        }
        PlanStats {
            draws_before: before,
            draws_after: self.ops.len(),
            merged: stats.merged,
            texture_blocked: stats.texture_blocked,
            instance_blocked: stats.instance_blocked,
        }
    }
}
