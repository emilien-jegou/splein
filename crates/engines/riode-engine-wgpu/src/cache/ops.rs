use crate::command::Op;

use super::ChunkCache;

impl ChunkCache {
    /// Rebase a cached op's vertex range onto the live buffer lengths.
    /// Image ops shift by both the vertex base and the bind base (the
    /// live batch's `image_binds` was extended before the ops).
    pub fn rebased(
        op: &Op,
        rect_base: u32,
        glyph_base: u32,
        image_base: u32,
        image_bind_base: u32,
    ) -> Op {
        match op.clone() {
            Op::BaseQuads { start, count } => Op::BaseQuads {
                start: start + rect_base,
                count,
            },
            Op::Glyphs {
                start,
                count,
                scissor,
                linear,
            } => Op::Glyphs {
                start: start + glyph_base,
                count,
                scissor,
                linear,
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
            // Filter layers never replay: BeginLayer makes the stream
            // non-rebaseable (`rebaseable_stream`), so `rebase_for`
            // rejects the chunk and it re-emits fresh. Pass through for
            // exhaustiveness; a stale params index is never read.
            Op::BeginLayer {
                region,
                surface_region,
                paint,
            } => Op::BeginLayer {
                region,
                surface_region,
                paint,
            },
            Op::EndLayer {
                start,
                count,
                scissor,
                region,
                surface_region,
                paint,
            } => Op::EndLayer {
                start,
                count,
                scissor,
                region,
                surface_region,
                paint,
            },
            // Material stamps carry a generated quad (no buffer range) and
            // a self-contained paint bundle: nothing to rebase.
            Op::SurfaceDirect {
                region,
                underlay_region,
                paint,
                scissor,
            } => Op::SurfaceDirect {
                region,
                underlay_region,
                paint,
                scissor,
            },
        }
    }

    /// Convert frame-global ranges captured on a cache miss to ranges local
    /// to this cached chunk. `rebased` applies the inverse when replaying.
    pub fn localized(
        op: &Op,
        rect_base: u32,
        glyph_base: u32,
        image_base: u32,
        image_bind_base: u32,
    ) -> Op {
        match op.clone() {
            Op::BaseQuads { start, count } => Op::BaseQuads {
                start: start - rect_base,
                count,
            },
            Op::Glyphs {
                start,
                count,
                scissor,
                linear,
            } => Op::Glyphs {
                start: start - glyph_base,
                count,
                scissor,
                linear,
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
                region,
                surface_region,
                paint,
            } => Op::BeginLayer {
                region,
                surface_region,
                paint,
            },
            Op::EndLayer {
                start,
                count,
                scissor,
                region,
                surface_region,
                paint,
            } => Op::EndLayer {
                start: start - rect_base,
                count,
                scissor,
                region,
                surface_region,
                paint,
            },
            Op::SurfaceDirect {
                region,
                underlay_region,
                paint,
                scissor,
            } => Op::SurfaceDirect {
                region,
                underlay_region,
                paint,
                scissor,
            },
        }
    }
}
