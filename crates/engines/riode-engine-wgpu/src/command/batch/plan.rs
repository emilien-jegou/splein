// Responsibility: Second-phase draw planning: reorder disjoint runs and merge compatible draws.

use super::*;
use rustc_hash::{FxHashMap, FxHasher};
use std::hash::{Hash, Hasher};

#[path = "plan/bounds.rs"]
mod bounds;
#[path = "plan/key.rs"]
mod key;
use bounds::op_bounds;
use key::op_key;

/// Result counters for one planning pass.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PlanStats {
    pub draws_before: usize,
    pub draws_after: usize,
    pub merged: usize,
}

struct Item {
    op: Op,
    bounds: ResolvedRect,
    key: u64,
    order: usize,
}

struct Output {
    rect: Vec<RectVertex>,
    glyph: Vec<GlyphVertex>,
    image: Vec<ImageVertex>,
    binds: Vec<Arc<ImageGpu>>,
    /// Old image-bind index -> new index.
    bind_map: FxHashMap<u32, u32>,
}

fn copy_rect(out: &mut Output, src: &Batch, start: u32, count: u32) -> u32 {
    let start = start as usize;
    let end = start + count as usize;
    let new_start = out.rect.len() as u32;
    out.rect.extend_from_slice(&src.rect_verts[start..end]);
    new_start
}

fn copy_glyph(out: &mut Output, src: &Batch, start: u32, count: u32) -> u32 {
    let start = start as usize;
    let end = start + count as usize;
    let new_start = out.glyph.len() as u32;
    out.glyph.extend_from_slice(&src.glyph_verts[start..end]);
    new_start
}

fn copy_image(out: &mut Output, src: &Batch, start: u32, count: u32) -> u32 {
    let start = start as usize;
    let end = start + count as usize;
    let new_start = out.image.len() as u32;
    out.image.extend_from_slice(&src.image_verts[start..end]);
    new_start
}

fn copy_op(op: &Op, src: &Batch, out: &mut Output) -> Op {
    match op {
        Op::BaseQuads { start, count } => Op::BaseQuads {
            start: copy_rect(out, src, *start, *count),
            count: *count,
        },
        Op::Glyphs {
            start,
            count,
            scissor,
            linear,
            page,
        } => Op::Glyphs {
            start: copy_glyph(out, src, *start, *count),
            count: *count,
            scissor: *scissor,
            linear: *linear,
            page: *page,
        },
        Op::Images {
            start,
            count,
            scissor,
            bind,
        } => {
            let new_bind = *out.bind_map.entry(*bind).or_insert_with(|| {
                let index = out.binds.len() as u32;
                out.binds.push(src.image_binds[*bind as usize].clone());
                index
            });
            Op::Images {
                start: copy_image(out, src, *start, *count),
                count: *count,
                scissor: *scissor,
                bind: new_bind,
            }
        }
        Op::BeginLayer {
            id,
            region,
            content,
            paint,
            fresh,
            clear_start,
            clear_count,
            revision,
            ordinal,
            cacheable,
        } => Op::BeginLayer {
            id: *id,
            region: *region,
            content: *content,
            paint: paint.clone(),
            fresh: *fresh,
            clear_start: copy_rect(out, src, *clear_start, *clear_count),
            clear_count: *clear_count,
            revision: *revision,
            ordinal: *ordinal,
            cacheable: *cacheable,
        },
        Op::EndLayer {
            start,
            count,
            scissor,
            region,
            content,
            paint,
        } => Op::EndLayer {
            start: copy_rect(out, src, *start, *count),
            count: *count,
            scissor: *scissor,
            region: *region,
            content: *content,
            paint: paint.clone(),
        },
        Op::SurfaceDirect {
            region,
            content,
            paint,
            scissor,
        } => Op::SurfaceDirect {
            region: *region,
            content: *content,
            paint: paint.clone(),
            scissor: *scissor,
        },
        Op::Chain {
            region,
            paint,
            scissor,
        } => Op::Chain {
            region: *region,
            paint: paint.clone(),
            scissor: *scissor,
        },
    }
}

/// Appends `next` to `last` when both are the same mergeable draw kind.
fn try_merge(last: &mut Op, next: &Op) -> bool {
    match (last, next) {
        (Op::BaseQuads { count, .. }, Op::BaseQuads { count: add, .. })
        | (Op::Glyphs { count, .. }, Op::Glyphs { count: add, .. })
        | (Op::Images { count, .. }, Op::Images { count: add, .. }) => {
            *count += *add;
            true
        }
        _ => false,
    }
}

fn flush_run(run: &mut Vec<Item>, src: &Batch, out: &mut Output, new_ops: &mut Vec<Op>) -> usize {
    if run.is_empty() {
        return 0;
    }
    run.sort_by_key(|item| (item.key, item.order));
    let mut merged = 0;
    let mut last_key: Option<u64> = None;
    for item in run.drain(..) {
        let copied = copy_op(&item.op, src, out);
        if last_key == Some(item.key)
            && new_ops
                .last_mut()
                .is_some_and(|last| try_merge(last, &copied))
        {
            merged += 1;
            continue;
        }
        last_key = Some(item.key);
        new_ops.push(copied);
    }
    merged
}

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
        let ops = std::mem::take(&mut self.ops);
        let before = ops.len();
        let mut out = Output {
            rect: Vec::with_capacity(self.rect_verts.len()),
            glyph: Vec::with_capacity(self.glyph_verts.len()),
            image: Vec::with_capacity(self.image_verts.len()),
            binds: Vec::with_capacity(self.image_binds.len()),
            bind_map: FxHashMap::default(),
        };
        let mut new_ops: Vec<Op> = Vec::with_capacity(before);
        let mut run: Vec<Item> = Vec::new();
        let mut order = 0usize;
        let mut merged = 0usize;

        for op in ops {
            let barrier = matches!(op, Op::BeginLayer { .. } | Op::EndLayer { .. });
            if barrier {
                merged += flush_run(&mut run, self, &mut out, &mut new_ops);
                new_ops.push(copy_op(&op, self, &mut out));
                continue;
            }
            let bounds = op_bounds(&op, &self.rect_verts, &self.glyph_verts, &self.image_verts);
            if run.iter().any(|item| item.bounds.intersects(&bounds)) {
                merged += flush_run(&mut run, self, &mut out, &mut new_ops);
            }
            let key = op_key(&op);
            run.push(Item {
                op,
                bounds,
                key,
                order,
            });
            order += 1;
        }
        merged += flush_run(&mut run, self, &mut out, &mut new_ops);

        self.rect_verts = out.rect;
        self.glyph_verts = out.glyph;
        self.image_verts = out.image;
        self.image_binds = out.binds;
        self.ops = new_ops;
        // Bounds are recorded for the *planned* ops, after merging: it is the op the executor
        // dispatches that either fits inside its clip or does not, and a merged op covers the
        // union of its members. One pass over the planned stream, not over the input.
        self.op_bounds = self
            .ops
            .iter()
            .map(|op| op_bounds(op, &self.rect_verts, &self.glyph_verts, &self.image_verts))
            .collect();
        PlanStats {
            draws_before: before,
            draws_after: self.ops.len(),
            merged,
        }
    }

}

#[cfg(test)]
#[path = "plan/tests.rs"]
mod tests;
