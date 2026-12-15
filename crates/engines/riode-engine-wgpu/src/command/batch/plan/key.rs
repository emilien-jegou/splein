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

/// A paint chain's key: the addresses of its five pass lists.
///
/// Sound because the key never outlives the paint it names — a plan is built and executed inside
/// one frame, against ops that hold these `Arc`s — so no address can be reused while it is in a
/// key. A persistent (cross-frame) batch cache would need a content id instead.
///
/// Sound *and too fine*, which is why the lane does not use it: two boxes of one `fill=` carry two
/// separately allocated chains, so an address key never makes them equal and the lane would never
/// fire. [`crate::material_pipeline::batched_surface_key`] is what the lane groups on.
pub(super) fn paint_key(paint: &LayerPaint) -> u64 {
    let mut h = FxHasher::default();
    let pointers = [
        paint
            .underlay
            .as_ref()
            .map_or(0, |m| Arc::as_ptr(&m.passes) as usize),
        paint
            .shape
            .as_ref()
            .map_or(0, |s| Arc::as_ptr(&s.passes) as usize),
        paint
            .surface
            .as_ref()
            .map_or(0, |m| Arc::as_ptr(&m.passes) as usize),
        paint
            .after_children
            .as_ref()
            .map_or(0, |a| Arc::as_ptr(&a.passes) as usize),
        paint
            .composite
            .as_ref()
            .map_or(0, |e| Arc::as_ptr(&e.passes) as usize),
    ];
    pointers.hash(&mut h);
    h.finish()
}

/// The same key with the texture dropped: what a bindless lane would let two draws share.
///
/// `op_key` hashes `page`/`bind` because a draw carries one texture, so two glyph runs on
/// different atlas pages — or two images — never merge however alike they are otherwise. This
/// key answers the counterfactual ("would they merge if the texture were a lane?"), and the
/// planner reports how many draws that difference costs per frame. It is a measurement, not a
/// plan: nothing merges on it.
pub(super) fn op_key_without_texture(op: &Op) -> u64 {
    let mut h = FxHasher::default();
    match op {
        Op::Glyphs {
            scissor, linear, ..
        } => {
            2u8.hash(&mut h);
            hash_scissor(scissor, &mut h);
            linear.hash(&mut h);
        }
        Op::Images { scissor, .. } => {
            3u8.hash(&mut h);
            hash_scissor(scissor, &mut h);
        }
        // Every other kind already keys on what it reads, so the two keys agree.
        other => return op_key(other),
    }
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
        Op::Path { scissor, .. } => {
            7u8.hash(&mut h);
            hash_scissor(scissor, &mut h);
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
        Op::Chain { scissor, paint, .. } => {
            5u8.hash(&mut h);
            hash_scissor(scissor, &mut h);
            paint_key(paint).hash(&mut h);
        }
        Op::BeginLayer { .. } | Op::EndLayer { .. } => 6u8.hash(&mut h),
    }
    h.finish()
}

/// Whether a surface paint is one program's single pass that reads nothing but its own uniforms.
///
/// This is the whole predicate the lane needs, and every fact in it is already on the trait rather
/// than declared for it: the program is [`Pass::body`] (a `&'static str`, so identical text is
/// identical program), the payload is `param_lanes()`, and `needs()` is the entire vocabulary a
/// pass has for reading anything but numbers. A pass that samples its content or a capture needs a
/// target of its own per element, which is what an array of slots cannot carry.
///
/// An underlay is refused for a smaller reason: it is a *second phase*, drawn with its own staged
/// geometry, and a batch stamps one phase's group. `draw_bundle` resolves that geometry from the
/// node's box once per bundle, so a batched underlay would hand every element but the first the
/// wrong one.
fn instanceable(paint: &LayerPaint) -> bool {
    paint.underlay.is_none()
        && paint.surface.as_ref().is_some_and(|chain| {
            matches!(chain.passes(), [pass] if pass.needs() == riode_core::foundation::Needs::NONE)
        })
}

/// The lane key of a material surface, and where it sits, when the planner could put it in a
/// batch: the program and its payload, and nothing about where the surface is.
///
/// This is [`op_key_without_texture`]'s shape one kind over. What it drops is `op_key`'s scissor,
/// and that is what makes the grouping possible: `material()` derives a surface's scissor from its
/// own region, so two boxes of the same paint carry *different* scissors and `op_key` can never
/// place them in one group. Dropping it is only sound when the scissor says nothing the geometry
/// does not — a scissor that is the region, or none at all. An ancestor clip tighter than the
/// region is real state one draw cannot hold for two boxes, so it answers `None`.
///
/// It also drops the paint *identity*: what the key names is the program, so the paint the batch
/// stamps need not be any member's — and is the first one's, whose uniforms are staged per element
/// from each member's own box.
///
/// The placement comes back with the key because they are read off the same op and mean nothing
/// apart: a key with no box to draw is not a batch member.
pub(super) fn instance_lane(op: &Op) -> Option<(u64, Placement)> {
    let Op::SurfaceDirect {
        region,
        content,
        paint,
        scissor,
        ..
    } = op
    else {
        return None;
    };
    if !instanceable(paint) || scissor.is_some_and(|clip| clip != *region) {
        return None;
    }
    let mut h = FxHasher::default();
    8u8.hash(&mut h);
    // The one per-element uniform that is *not* the program and *not* the box. Every element's
    // geometry frame carries `paint.boundary`, read off the op's paint — the batch stamps the first
    // member's — so two boxes declaring different boundaries must stay apart even though nothing in
    // their shader differs. Nothing hashed it before because the lane could only ever see one paint;
    // the composition signature is the program, and this is the value beside it.
    paint.boundary.id().to_bits().hash(&mut h);
    // The program, not the paint's address: the two are equal only for the same program, and only
    // the second is equal for two boxes the engine built separately from one `fill=`.
    crate::material_pipeline::batched_surface_key(paint).hash(&mut h);
    Some((
        h.finish(),
        Placement {
            region: *region,
            content: *content,
        },
    ))
}
