// Responsibility: Spatial rebasing of cached chunk ops under translation.

use super::imports::*;

fn shift_rect(rect: ResolvedRect, dx: f32, dy: f32) -> ResolvedRect {
    ResolvedRect::new(rect.x + dx, rect.y + dy, rect.width, rect.height)
}

fn shift_opt(rect: &Option<ResolvedRect>, dx: f32, dy: f32) -> Option<ResolvedRect> {
    rect.map(|r| shift_rect(r, dx, dy))
}

pub(super) fn translate_op(op: Op, translation: Option<Point>) -> Op {
    let Some(t) = translation else {
        return op;
    };
    match op {
        Op::BaseQuads { start, count } => Op::BaseQuads { start, count },
        Op::Glyphs {
            start,
            count,
            scissor,
            linear,
            page,
        } => Op::Glyphs {
            start,
            count,
            scissor: shift_opt(&scissor, t.x, t.y),
            linear,
            page,
        },
        Op::Images {
            start,
            count,
            scissor,
            bind,
        } => Op::Images {
            start,
            count,
            scissor: shift_opt(&scissor, t.x, t.y),
            bind,
        },
        Op::BeginLayer {
            id,
            region,
            surface_region,
            paint,
            fresh,
            clear_start,
            clear_count,
            revision,
            cacheable,
        } => Op::BeginLayer {
            id,
            region: shift_rect(region, t.x, t.y),
            surface_region: shift_rect(surface_region, t.x, t.y),
            paint,
            fresh,
            clear_start,
            clear_count,
            revision,
            cacheable,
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
            scissor: shift_opt(&scissor, t.x, t.y),
            region: shift_rect(region, t.x, t.y),
            surface_region: shift_rect(surface_region, t.x, t.y),
            paint,
        },
        Op::SurfaceDirect {
            region,
            underlay_region,
            paint,
            scissor,
        } => Op::SurfaceDirect {
            region: shift_rect(region, t.x, t.y),
            underlay_region: shift_rect(underlay_region, t.x, t.y),
            paint,
            scissor: shift_opt(&scissor, t.x, t.y),
        },
        Op::AfterChildren {
            region,
            paint,
            scissor,
        } => Op::AfterChildren {
            region: shift_rect(region, t.x, t.y),
            paint,
            scissor: shift_opt(&scissor, t.x, t.y),
        },
    }
}

/// Narrows every cached draw's scissor to the frame's repaint clip. A cached
/// stream is clip-free (one emission serves every damage rect), so replay is
/// where the per-clip scissor list is applied.
pub(super) fn clip_op(op: Op, clip: Option<ResolvedRect>) -> Op {
    let Some(clip) = clip else {
        return op;
    };
    let narrower =
        |scissor: Option<ResolvedRect>| Some(scissor.map_or(clip, |rect| rect.intersect(&clip)));
    match op {
        Op::Glyphs {
            start,
            count,
            scissor,
            linear,
            page,
        } => Op::Glyphs {
            start,
            count,
            scissor: narrower(scissor),
            linear,
            page,
        },
        Op::Images {
            start,
            count,
            scissor,
            bind,
        } => Op::Images {
            start,
            count,
            scissor: narrower(scissor),
            bind,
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
            scissor: narrower(scissor),
        },
        Op::AfterChildren {
            region,
            paint,
            scissor,
        } => Op::AfterChildren {
            region,
            paint,
            scissor: narrower(scissor),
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
            scissor: narrower(scissor),
            region,
            surface_region,
            paint,
        },
        other => other,
    }
}
