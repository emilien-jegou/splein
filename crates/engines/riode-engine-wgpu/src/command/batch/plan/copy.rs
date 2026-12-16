// Responsibility: One op's copy into the planned output: vertex ranges and binds.

use super::Output;
use super::*;

fn copy_rect(out: &mut Output, src: &Batch, start: u32, count: u32) -> u32 {
    let start = start as usize;
    let end = start + count as usize;
    let new_start = counts::fitted(out.rect.len());
    out.rect.extend_from_slice(&src.rect_verts[start..end]);
    new_start
}

fn copy_glyph(out: &mut Output, src: &Batch, start: u32, count: u32) -> u32 {
    let start = start as usize;
    let end = start + count as usize;
    let new_start = counts::fitted(out.glyph.len());
    out.glyph.extend_from_slice(&src.glyph_verts[start..end]);
    new_start
}

fn copy_image(out: &mut Output, src: &Batch, start: u32, count: u32) -> u32 {
    let start = start as usize;
    let end = start + count as usize;
    let new_start = counts::fitted(out.image.len());
    out.image.extend_from_slice(&src.image_verts[start..end]);
    new_start
}

fn copy_path(out: &mut Output, src: &Batch, start: u32, count: u32) -> u32 {
    let start = start as usize;
    let end = start + count as usize;
    let new_start = counts::fitted(out.path.len());
    out.path.extend_from_slice(&src.path_verts[start..end]);
    new_start
}

pub(crate) fn copy_op(op: &Op, src: &Batch, out: &mut Output) -> Op {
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
        Op::Path {
            start,
            count,
            scissor,
        } => Op::Path {
            start: copy_path(out, src, *start, *count),
            count: *count,
            scissor: *scissor,
        },
        Op::Images {
            start,
            count,
            scissor,
            bind,
        } => {
            let new_bind = *out.bind_map.entry(*bind).or_insert_with(|| {
                let index = counts::fitted(out.binds.len());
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
        op if matches!(op, Op::BeginLayer { .. } | Op::EndLayer { .. }) => {
            copy_layer_op(op, src, out)
        }
        other => other.clone(),
    }
}

/// Layers copy as one unit: the clear quad rides the layer's own range, the
/// paint bundle is cloned, and the identity fields are copied verbatim.
fn copy_layer_op(op: &Op, src: &Batch, out: &mut Output) -> Op {
    // Only the layer kinds reach it (`copy_op` dispatches); the match is
    // exhaustive over those two and copies the paint bundle by reference.
    debug_assert!(matches!(op, Op::BeginLayer { .. } | Op::EndLayer { .. }));
    match op {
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
            mask_cut,
        } => Op::BeginLayer {
            id: *id,
            region: *region,
            content: *content,
            scissor: *scissor,
            paint: paint.clone(),
            mask_cut: *mask_cut,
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
            instances,
        } => Op::SurfaceDirect {
            region: *region,
            content: *content,
            paint: paint.clone(),
            scissor: *scissor,
            instances: instances.clone(),
        },
        Op::Chain {
            region,
            content,
            paint,
            scissor,
        } => Op::Chain {
            region: *region,
            content: *content,
            paint: paint.clone(),
            scissor: *scissor,
        },
        other => other.clone(),
    }
}
