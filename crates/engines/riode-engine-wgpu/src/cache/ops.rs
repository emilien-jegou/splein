use super::imports::*;
use super::translate::{clip_op, translate_op};
use super::ChunkBases;
use super::ChunkCache;

/// Whether the op carries a vertex range (and an image bind) that a rebase shifts.
fn is_draw(op: &Op) -> bool {
    matches!(
        op,
        Op::BaseQuads { .. } | Op::Glyphs { .. } | Op::Path { .. } | Op::Images { .. }
    )
}

/// Rebases one draw op's vertex range onto (`add`) or off (`sub`) the live
/// buffer bases: each kind shifts by its own buffer's base, an image draw's
/// bind by the bind base too. Only the four draw kinds reach it.
fn shift_draw(mut op: Op, bases: ChunkBases, add: bool) -> Op {
    let ChunkBases {
        rect,
        glyph,
        path,
        image,
        image_bind,
    } = bases;
    let shift = |value: u32, delta: u32| {
        if add {
            value + delta
        } else {
            value - delta
        }
    };
    match &mut op {
        Op::BaseQuads { start, .. } => *start = shift(*start, rect),
        Op::Path { start, .. } => *start = shift(*start, path),
        Op::Glyphs { start, .. } => *start = shift(*start, glyph),
        Op::Images { start, bind, .. } => {
            *start = shift(*start, image);
            *bind = shift(*bind, image_bind);
        }
        _ => {}
    }
    op
}

impl ChunkCache {
    /// Rebase a cached op's vertex range onto the live buffer lengths.
    /// Image ops shift by both the vertex base and the bind base (the
    /// live batch's `image_binds` was extended before the ops).
    pub(crate) fn rebased(
        op: &Op,
        bases: ChunkBases,
        translation: Option<Point>,
        clip: Option<ResolvedRect>,
    ) -> Op {
        let rect_base = bases.rect;
        if is_draw(op) {
            let out = shift_draw(op.clone(), bases, true);
            return clip_op(translate_op(out, translation), clip);
        }
        let out = match op.clone() {
            // Layer regions, scissors, and paint are device-space values
            // captured at bake time; `chunk_key` pins placement, origin, and
            // scale, so an exact-placement replay reproduces them unchanged.
            Op::BeginLayer {
                id,
                region,
                content,
                paint,
                clear_start,
                clear_count,
                revision,
                ordinal,
                cacheable,
                scissor,
                ..
            } => Op::BeginLayer {
                id,
                region,
                content,
                scissor,
                paint,
                fresh: false,
                clear_start: clear_start + rect_base,
                clear_count,
                revision,
                ordinal,
                cacheable,
            },
            // `start` indexes `rect_verts` (the composite quad written by
            // `end_layer`), so it must shift back exactly like `BaseQuads`.
            // `localized` subtracted the frame-global base on insertion;
            // without the matching add here a replayed layer samples an
            // unrelated earlier quad (the damage base fill), which is visible
            // as wrong/ghosted layer composites on every cache hit.
            Op::EndLayer {
                start,
                count,
                scissor,
                region,
                content,
                paint,
            } => Op::EndLayer {
                start: start + rect_base,
                count,
                scissor,
                region,
                content,
                paint,
            },
            // Chain stamps carry a generated quad (no buffer range) and
            // a self-contained paint bundle: nothing to rebase.
            Op::SurfaceDirect {
                region,
                content,
                paint,
                scissor,
            } => Op::SurfaceDirect {
                region,
                content,
                paint,
                scissor,
            },
            Op::Chain {
                region,
                paint,
                scissor,
            } => Op::Chain {
                region,
                paint,
                scissor,
            },
            // A draw op above the `is_draw` check is unreachable, so the
            // match only carries the layer and stamp kinds.
            other => other,
        };
        clip_op(translate_op(out, translation), clip)
    }

    /// Convert frame-global ranges captured on a cache miss to ranges local
    /// to this cached chunk. `rebased` applies the inverse when replaying.
    pub(crate) fn localized(op: &Op, bases: ChunkBases, translation: Option<Point>) -> Op {
        let rect_base = bases.rect;
        if is_draw(op) {
            let out = shift_draw(op.clone(), bases, false);
            return translate_op(out, translation);
        }
        let out = match op.clone() {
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
                id,
                region,
                content,
                scissor,
                paint,
                fresh,
                clear_start: clear_start - rect_base,
                clear_count,
                revision,
                ordinal,
                cacheable,
            },
            Op::EndLayer {
                start,
                count,
                scissor,
                region,
                content,
                paint,
            } => Op::EndLayer {
                start: start - rect_base,
                count,
                scissor,
                region,
                content,
                paint,
            },
            Op::SurfaceDirect {
                region,
                content,
                paint,
                scissor,
            } => Op::SurfaceDirect {
                region,
                content,
                paint,
                scissor,
            },
            Op::Chain {
                region,
                paint,
                scissor,
            } => Op::Chain {
                region,
                paint,
                scissor,
            },
            // A draw op above the `is_draw` check is unreachable.
            other => other,
        };
        translate_op(out, translation.map(|t| Point::new(-t.x, -t.y)))
    }
}
