// Responsibility: Batch grouping keys derived from paint and clip state.

use super::*;

fn hash_rect(rect: &ResolvedRect, h: &mut FxHasher) {
    for value in [rect.x, rect.y, rect.width, rect.height] {
        value.to_bits().hash(h);
    }
}

fn hash_scissor(scissor: &Option<ResolvedRect>, h: &mut FxHasher) {
    scissor.is_some().hash(h);
    if let Some(rect) = scissor {
        hash_rect(rect, h);
    }
}

fn paint_key(paint: &LayerPaint) -> u64 {
    let mut h = FxHasher::default();
    let pointers = [
        paint
            .underlay
            .as_ref()
            .map_or(0, |m| Arc::as_ptr(&m.stages) as usize),
        paint
            .shape
            .as_ref()
            .map_or(0, |s| Arc::as_ptr(&s.stages) as usize),
        paint
            .surface
            .as_ref()
            .map_or(0, |m| Arc::as_ptr(&m.stages) as usize),
        paint
            .after_children
            .as_ref()
            .map_or(0, |a| Arc::as_ptr(&a.stages) as usize),
        paint
            .composite
            .as_ref()
            .map_or(0, |e| Arc::as_ptr(&e.stages) as usize),
    ];
    pointers.hash(&mut h);
    h.finish()
}

pub(super) fn op_key(op: &Op) -> u64 {
    let mut h = FxHasher::default();
    match op {
        Op::BaseQuads { .. } => 1u8.hash(&mut h),
        Op::Glyphs {
            scissor,
            linear,
            page,
            ..
        } => {
            2u8.hash(&mut h);
            hash_scissor(scissor, &mut h);
            linear.hash(&mut h);
            page.hash(&mut h);
        }
        Op::Images { scissor, bind, .. } => {
            3u8.hash(&mut h);
            hash_scissor(scissor, &mut h);
            bind.hash(&mut h);
        }
        Op::SurfaceDirect { scissor, paint, .. } => {
            4u8.hash(&mut h);
            hash_scissor(scissor, &mut h);
            paint_key(paint).hash(&mut h);
        }
        Op::AfterChildren { scissor, paint, .. } => {
            5u8.hash(&mut h);
            hash_scissor(scissor, &mut h);
            paint_key(paint).hash(&mut h);
        }
        Op::BeginLayer { .. } | Op::EndLayer { .. } => 6u8.hash(&mut h),
    }
    h.finish()
}
