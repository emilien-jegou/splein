// Responsibility: Second-phase draw planning: reorder disjoint runs and merge compatible draws.

use super::*;
use rustc_hash::{FxHashMap, FxHasher};
use std::hash::{Hash, Hasher};

#[path = "plan/bounds.rs"]
mod bounds;
#[path = "plan/key.rs"]
mod key;
#[path = "plan/run.rs"]
mod run;
use bounds::op_bounds;
use key::{op_key, op_key_without_texture};
use run::{flush_run, RunStats};

/// Result counters for one planning pass.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PlanStats {
    pub draws_before: usize,
    pub draws_after: usize,
    pub merged: usize,
    /// Draws that a bindless lane would have merged and the per-draw texture bind did not: two
    /// glyph runs on different atlas pages, or two images, alike in everything else.
    pub texture_blocked: usize,
}

struct Item {
    op: Op,
    bounds: ResolvedRect,
    key: u64,
    /// `key` with the texture dropped: equal here and not above means the texture is the only
    /// thing keeping two draws apart.
    key_without_texture: u64,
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

pub(in crate::command::batch::plan) fn copy_op(op: &Op, src: &Batch, out: &mut Output) -> Op {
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
            scissor,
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
            scissor: *scissor,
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
        let mut stats = RunStats::default();

        for op in ops {
            let barrier = matches!(op, Op::BeginLayer { .. } | Op::EndLayer { .. });
            if barrier {
                stats.absorb(flush_run(&mut run, self, &mut out, &mut new_ops));
                new_ops.push(copy_op(&op, self, &mut out));
                continue;
            }
            let bounds = op_bounds(&op, &self.rect_verts, &self.glyph_verts, &self.image_verts);
            if run.iter().any(|item| item.bounds.intersects(&bounds)) {
                stats.absorb(flush_run(&mut run, self, &mut out, &mut new_ops));
            }
            let key = op_key(&op);
            let key_without_texture = op_key_without_texture(&op);
            run.push(Item {
                op,
                bounds,
                key,
                key_without_texture,
                order,
            });
            order += 1;
        }
        stats.absorb(flush_run(&mut run, self, &mut out, &mut new_ops));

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
            merged: stats.merged,
            texture_blocked: stats.texture_blocked,
        }
    }
}

#[cfg(test)]
#[path = "plan/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "plan/page_tests.rs"]
mod page_tests;
