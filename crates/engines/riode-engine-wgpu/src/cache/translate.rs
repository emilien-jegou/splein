// Responsibility: Spatial rebasing of cached chunk ops under translation.

use super::imports::*;

fn shift_rect(rect: ResolvedRect, dx: f32, dy: f32) -> ResolvedRect {
    ResolvedRect::builder()
        .x(rect.x + dx)
        .y(rect.y + dy)
        .width(rect.width)
        .height(rect.height)
        .build()
}

fn shift_opt(rect: &Option<ResolvedRect>, dx: f32, dy: f32) -> Option<ResolvedRect> {
    rect.map(|r| shift_rect(r, dx, dy))
}

/// A planned batch under a translation: every box of a cached chunk moves with it, not just the
/// op's own.
fn shift_placements(instances: Option<Placements>, t: Point) -> Option<Placements> {
    instances.map(|placements| {
        placements
            .iter()
            .map(|placement| Placement {
                region: shift_rect(placement.region, t.x, t.y),
                content: shift_rect(placement.content, t.x, t.y),
            })
            .collect()
    })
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
        Op::Path {
            start,
            count,
            scissor,
        } => Op::Path {
            start,
            count,
            scissor: shift_opt(&scissor, t.x, t.y),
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
            mask_cut,
        } => Op::BeginLayer {
            id,
            region: shift_rect(region, t.x, t.y),
            content: shift_rect(content, t.x, t.y),
            scissor: shift_opt(&scissor, t.x, t.y),
            paint,
            mask_cut,
            fresh,
            clear_start,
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
            start,
            count,
            scissor: shift_opt(&scissor, t.x, t.y),
            region: shift_rect(region, t.x, t.y),
            content: shift_rect(content, t.x, t.y),
            paint,
        },
        Op::SurfaceDirect {
            region,
            content,
            paint,
            scissor,
            instances,
        } => Op::SurfaceDirect {
            region: shift_rect(region, t.x, t.y),
            content: shift_rect(content, t.x, t.y),
            scissor: shift_opt(&scissor, t.x, t.y),
            paint,
            instances: shift_placements(instances, t),
        },
        Op::Chain {
            region,
            content,
            paint,
            scissor,
        } => Op::Chain {
            region: shift_rect(region, t.x, t.y),
            content: shift_rect(content, t.x, t.y),
            paint,
            scissor: shift_opt(&scissor, t.x, t.y),
        },
    }
}

/// Narrows every cached op's scissor to the frame's repaint clip.
///
/// A cached stream is clip-free — one emission serves every damage rect — so replay is where the
/// per-clip scissor is applied. The rule is one line because the op enum already says which kinds
/// carry a scissor: `BaseQuads` is the only draw without one, and the layer pair carries two
/// different questions in the same field, which is why they are named below.
pub(super) fn clip_op(mut op: Op, clip: Option<ResolvedRect>) -> Op {
    let Some(clip) = clip else {
        return op;
    };
    let narrower = |scissor: &mut Option<ResolvedRect>| {
        let current = scissor.take();
        *scissor = Some(current.map_or(clip, |rect| rect.intersect(&clip)));
    };
    match &mut op {
        Op::Glyphs { scissor, .. }
        | Op::Images { scissor, .. }
        | Op::Path { scissor, .. }
        | Op::SurfaceDirect { scissor, .. }
        | Op::Chain { scissor, .. } => narrower(scissor),
        // `EndLayer`'s scissor bounds the composite, exactly like a draw.
        Op::EndLayer { scissor, .. } => narrower(scissor),
        // `BeginLayer`'s is the layer *cull*, not a draw bound: the executor binds it as
        // `scissor: _` and decides "skip this layer outright" from it, so narrowing it here is what
        // keeps a replayed layer that sits outside the damage from being captured at all. Capture
        // itself is unscissored, which is what makes a retained composite reusable across clips.
        Op::BeginLayer { scissor, .. } => narrower(scissor),
        Op::BaseQuads { .. } => {}
    }
    op
}
