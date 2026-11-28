use super::imports::*;
use super::translate::{clip_op, translate_op};
use super::ChunkBases;
use super::ChunkCache;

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
        let ChunkBases {
            rect: rect_base,
            glyph: glyph_base,
            image: image_base,
            image_bind: image_bind_base,
        } = bases;
        let out = match op.clone() {
            Op::BaseQuads { start, count } => Op::BaseQuads {
                start: start + rect_base,
                count,
            },
            Op::Glyphs {
                start,
                count,
                scissor,
                linear,
                page,
            } => Op::Glyphs {
                start: start + glyph_base,
                count,
                scissor,
                linear,
                page,
            },
            Op::Images {
                start,
                count,
                scissor,
                bind,
            } => Op::Images {
                start: start + image_base,
                count,
                scissor,
                bind: bind + image_bind_base,
            },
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
        };
        clip_op(translate_op(out, translation), clip)
    }

    /// Convert frame-global ranges captured on a cache miss to ranges local
    /// to this cached chunk. `rebased` applies the inverse when replaying.
    pub(crate) fn localized(op: &Op, bases: ChunkBases, translation: Option<Point>) -> Op {
        let ChunkBases {
            rect: rect_base,
            glyph: glyph_base,
            image: image_base,
            image_bind: image_bind_base,
        } = bases;
        let out = match op.clone() {
            Op::BaseQuads { start, count } => Op::BaseQuads {
                start: start - rect_base,
                count,
            },
            Op::Glyphs {
                start,
                count,
                scissor,
                linear,
                page,
            } => Op::Glyphs {
                start: start - glyph_base,
                count,
                scissor,
                linear,
                page,
            },
            Op::Images {
                start,
                count,
                scissor,
                bind,
            } => Op::Images {
                start: start - image_base,
                count,
                scissor,
                bind: bind - image_bind_base,
            },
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
        };
        translate_op(out, translation.map(|t| Point::new(-t.x, -t.y)))
    }
}
