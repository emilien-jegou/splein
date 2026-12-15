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
pub(super) fn op_key_without_texture(op: &Op, key: u64) -> u64 {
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
        // Every other kind already keys on what it reads, so the two keys agree — and the caller
        // has just computed that key, so it is handed over rather than hashed a second time.
        _ => return key,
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

/// Whether a surface paint is a group that reads nothing but its own uniforms.
///
/// Every fact in this is already on the trait rather than declared for it: the program is
/// [`Pass::body`] (a `&'static str`, so identical text is identical program), the payload is
/// `param_lanes()`, and `needs()` is the entire vocabulary a pass has for reading anything but
/// numbers. A pass that samples its content or a capture needs a target of its own per element,
/// which is what an array of slots cannot carry — so the rule is *no pass of the surface phase
/// reads anything*, not *the chain is one pass*.
///
/// It used to be the latter, and that refused the case the lane exists for: `fill=` puts a stage in
/// `surface`, so a box with a `fill` and a stage of its own has **two** passes there, and the
/// planner answered `None` for every one of them while the two fused into the one group a batch
/// stamps. Measured, `material_density.scenario.shader` at 2 048 boxes: `frame.draw_calls` 2051,
/// `frame.instance_blocked` 0.
///
/// An underlay is refused for a smaller reason: it is a *second phase*, drawn with its own staged
/// geometry, and a batch stamps one phase's group. `draw_bundle` resolves that geometry from the
/// node's box once per bundle, so a batched underlay would hand every element but the first the
/// wrong one.
fn instanceable(paint: &LayerPaint) -> bool {
    if paint.underlay.is_some() {
        return false;
    }
    // A paint with no `surface` chain is not a material surface at all; it emits rect quads and
    // belongs to the vertex-range merge.
    let Some(surface) = paint.surface.as_ref().filter(|chain| !chain.is_empty()) else {
        return false;
    };
    let shape_bare = paint
        .shape
        .as_ref()
        .is_none_or(|shape| shape.passes().iter().all(|pass| reads_nothing(&**pass)));
    shape_bare && surface.passes().iter().all(|pass| reads_nothing(&**pass))
}

/// Whether a pass reads nothing outside its own uniforms.
fn reads_nothing(pass: &dyn riode_core::foundation::Pass) -> bool {
    pass.needs() == riode_core::foundation::Needs::NONE
}

/// The numbers a batched group reads out of its *paint*, hashed.
///
/// A batch stages one element per member and resolves each element's geometry from that member's own
/// box, but every element's payload block is written from the op's single paint: a pass's params are
/// the op's, not the member's. Two boxes therefore share a draw only when those params agree as well
/// as the program does — two `fill=`s of different colours are one program and two payloads, and
/// folding them paints both in the first one's colour.
///
/// Hashed through `Pass::params` rather than by comparing paints: that is the function the renderer
/// stages with, so a pass whose lanes the paint does not determine cannot slip past. The box it is
/// asked for is canonical — what a pass reads off the box is resolved per element anyway, and all
/// this has to separate is two paints.
fn hash_payload(paint: &LayerPaint, h: &mut FxHasher) {
    let geo = riode_core::foundation::Geo::new([0.0; 2], [0.0; 4], 0.0);
    let mut stack = [0.0f32; 16];
    let mut hash_pass = |pass: &dyn riode_core::foundation::Pass, h: &mut FxHasher| {
        let count = pass.param_lanes();
        if count == 0 {
            return;
        }
        let mut heap;
        let lanes: &mut [f32] = if count <= stack.len() {
            &mut stack[..count]
        } else {
            heap = vec![0.0f32; count];
            &mut heap[..]
        };
        lanes.fill(0.0);
        pass.params(&geo, lanes);
        for lane in lanes.iter() {
            lane.to_bits().hash(h);
        }
    };
    // Every chain one batched group stamps: the surface phase's, and the shape's, which fuses into
    // the same group. `instanceable` has already refused an underlay, the one other phase a surface
    // draws with.
    for pass in paint
        .surface
        .as_ref()
        .map_or(&[][..], |chain| chain.passes())
    {
        hash_pass(&**pass, h);
    }
    for pass in paint.shape.as_ref().map_or(&[][..], |shape| shape.passes()) {
        hash_pass(&**pass, h);
    }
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
/// It also drops the paint *identity*: what the key names is the program together with the payload
/// the paint writes, so the paint the batch stamps need not be any member's — and is the first one's,
/// whose geometry is staged per element from each member's own box while its params are the group's.
///
/// The placement comes back with the key because they are read off the same op and mean nothing
/// apart: a key with no box to draw is not a batch member.
/// The lane key of a material surface, when one draw could carry several of them.
///
/// Everything the draw reads that is not "where the box is" — and nothing about where the box is.
/// The two callers differ only in what they can additionally check: the planner holds a whole op, so
/// it can also read the op's scissor (`instance_lane`); the emitter holds the paint and the box, so it
/// checks the scissor itself (`Batch::push_surface`). Splitting the key out is what keeps one answer
/// to "is this the same program" for the two places that fold surfaces.
pub(crate) fn surface_lane_key(paint: &LayerPaint) -> Option<u64> {
    if !instanceable(paint) {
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
    // And the numbers that program reads, for the reason `hash_payload` gives: the program is what
    // the members have in common, not the only thing the draw stamps.
    hash_payload(paint, &mut h);
    Some(h.finish())
}

/// [`surface_lane_key`] for a whole op: the same key, and the box it draws, when the op's own scissor
/// says nothing a batch cannot.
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
    if scissor.is_some_and(|clip| clip != *region) {
        return None;
    }
    let key = surface_lane_key(paint)?;
    Some((
        key,
        Placement {
            region: *region,
            content: *content,
        },
    ))
}
