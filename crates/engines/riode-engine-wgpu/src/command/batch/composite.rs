// Responsibility: Dropping a layer whose only job is a pointwise composite over content that cannot overlap itself.

//! `opacity=` isolates a node into an offscreen target and multiplies the whole thing by an alpha.
//! That is the correct answer to one question — a *group* alpha is not a per-element alpha wherever
//! the group overlaps itself — and it is a very expensive one: a layer pass, a target, and an effect
//! draw over the whole viewport per node, measured at ~55 µs of CPU against ~1.6 µs for the same box
//! drawn as a plain surface, for a multiply the fragment stage does for nothing.
//!
//! So the question worth asking is the one isolation answers blindly: *does this group overlap
//! itself?* When it does not, multiplying each member is the same picture as multiplying the union —
//! no member can blend against another, so there is nothing for the group to hold together. This file
//! asks that question of the emitted op stream, where the boxes are already in device space, and
//! pushes the composite chain into each member's own paint when the answer is no.
//!
//! Six facts have to hold, and each one is a way the fold could otherwise change a pixel:
//!
//! - the composite chain is **pointwise, normal and self-contained** — every pass `Needs::NONE` with
//!   zero `Reach`, landing `Normal`, reading neither its content nor its parent capture. That is the
//!   formal statement of "applying it to a union = applying it to each part";
//! - the layer's paint does **nothing else** (`underlay`, `shape`, `mask`, `after_children` all
//!   absent): those are phases the composite would have multiplied *together*, and a per-member pass
//!   appended to `surface` scales only the surface;
//! - every op inside is a `SurfaceDirect` — a glyph run, a path or a nested layer has no paint chain
//!   to append a pass to, and a nested layer is its own group;
//! - every member is a **plain surface**: no shape phase, no underlay, and a `surface` chain that
//!   reads no backdrop (a backdrop read only works inside the layer that provides the capture);
//! - the members are **pairwise disjoint** under the same padded bound the batch lanes use;
//! - every member's box is **inside the layer's own box**, so the layer's target was never clipping
//!   anything and dropping it cannot expose a pixel it used to cut.

use super::plan::{padded, RunIndex};
use super::*;

/// Folds every foldable layer in `ops`, returning how many were dropped.
///
/// Runs on the finished op stream, before the planner: a layer is only distinguishable from the
/// content it holds once both are ops, and the disjointness proof needs device-space boxes.
///
/// The first scan is there so the common frame pays one cheap predicate per op and no copy: a page
/// with no composite in it leaves the stream exactly as the emitter wrote it.
pub(super) fn fold_composite_layers(ops: &mut Vec<Op>) -> usize {
    if !ops.iter().any(|op| foldable_layer(op).is_some()) {
        return 0;
    }
    let mut folded = 0;
    let mut out: Vec<Op> = Vec::with_capacity(ops.len());
    let mut index = 0;
    let src = std::mem::take(ops);
    while index < src.len() {
        if let Some(end) = try_fold(&src, index, &mut out) {
            folded += 1;
            index = end + 1;
            continue;
        }
        out.push(src[index].clone());
        index += 1;
    }
    *ops = out;
    folded
}

/// The layer a fold may remove: the stage to push into its members, its box, and its own paint.
struct Foldable<'a> {
    chain: &'a riode_core::foundation::Chain,
    region: ResolvedRect,
    content: ResolvedRect,
    scissor: Option<ResolvedRect>,
    paint: &'a riode_core::foundation::LayerPaint,
}

/// The composite chain of a layer that may be folded, if this op begins one.
///
/// `None` for everything else, which includes every layer that is doing more than a multiply.
fn foldable_layer(op: &Op) -> Option<Foldable<'_>> {
    let Op::BeginLayer {
        region,
        content,
        scissor,
        paint,
        ..
    } = op
    else {
        return None;
    };
    let chain = paint.composite.as_ref()?;
    if !composite_only(paint) || !pointwise(chain, *region) {
        return None;
    }
    Some(Foldable {
        chain,
        region: *region,
        content: *content,
        scissor: *scissor,
        paint,
    })
}

/// Whether the layer's paint states a composite and nothing else.
fn composite_only(paint: &riode_core::foundation::LayerPaint) -> bool {
    paint.underlay.is_none()
        && paint.shape.is_none()
        && paint.after_children.is_none()
        && paint.mask.is_none()
        && !paint.reads_backdrop()
        // The only thing left for `requires_isolation` to have answered yes to: the chain is not the
        // identity, which is the case this file exists for.
        && !paint.composite.as_ref().is_some_and(|chain| chain.is_empty())
}

/// Whether a chain can be applied to a group or to each of its parts and mean the same thing.
///
/// The `Reach` half is what says the stage does not move a pixel: a pass that samples its
/// neighbourhood can find, at the edge of a box, a pixel the box next door owns — which inside the
/// group's target is its own content and outside it is the parent's. Zero reach is the statement that
/// there is no such pixel, and the geo is the box's own, which is the scale any reach is stated in.
fn pointwise(chain: &riode_core::foundation::Chain, region: ResolvedRect) -> bool {
    let geo = riode_core::foundation::Geo::new(
        [region.width, region.height],
        [0.0; 4],
        0.0,
    );
    chain.landing() == riode_core::foundation::BlendMode::Normal
        && !chain.reads_backdrop()
        && !chain.reads_content()
        && chain.reach(&geo) == riode_core::foundation::Reach::ZERO
        && chain
            .passes()
            .iter()
            .all(|pass| pass.needs() == riode_core::foundation::Needs::NONE)
}

/// Tries to fold the layer that begins at `start` into `out`.
///
/// `Some(end)` — the index of the matching `EndLayer` — means the layer's members were pushed onto
/// `out` and neither op was; `None` means nothing was written and the caller emits `start` as it is.
fn try_fold(src: &[Op], start: usize, out: &mut Vec<Op>) -> Option<usize> {
    let fold = foldable_layer(&src[start])?;
    let (chain, region, scissor) = (fold.chain, fold.region, fold.scissor);
    let mut depth = 0usize;
    let mut end = None;
    for (offset, op) in src[start..].iter().enumerate() {
        match op {
            Op::BeginLayer { .. } => depth += 1,
            Op::EndLayer { .. } => {
                depth -= 1;
                if depth == 0 {
                    end = Some(start + offset);
                    break;
                }
            }
            _ => {}
        }
    }
    let end = end?;
    let members = &src[start + 1..end];
    let mut index = RunIndex::new();
    let mut folded: Vec<Op> = Vec::with_capacity(members.len() + 1);
    // The layer's **own** bundle: `begin_layer` stamps `paint`'s phases into the target before the
    // body runs, so the composite multiplies that stamp as well — the isolation, not the stage, is
    // what the fold removes. It is one more member, drawn first, and it covers the layer's own box,
    // which is the region: the disjointness proof below then refuses every body that shares that
    // box with it. That is not an accident of the index, it is the answer — a group whose own paint
    // sits under its content overlaps itself, which is the one question isolation answers.
    if let Some(surface) = fold
        .paint
        .surface
        .as_ref()
        .filter(|chain| !chain.is_empty())
    {
        folded.push(Op::SurfaceDirect {
            region: fold.region,
            content: fold.content,
            paint: riode_core::foundation::LayerPaint {
                surface: Some(compose(surface, chain)),
                boundary: fold.paint.boundary,
                ..riode_core::foundation::LayerPaint::default()
            },
            // The stamp was drawn under the layer's own box, the clip `begin_layer` gives it.
            scissor: Some(fold.region),
            instances: None,
        });
        index.insert(padded(fold.region));
    }
    for op in members {
        let Op::SurfaceDirect {
            region: box_region,
            content,
            paint,
            scissor: member_scissor,
            instances,
        } = op
        else {
            return None;
        };
        if !plain_surface(paint) || !within(*box_region, *content, instances.as_deref(), region) {
            return None;
        }
        // Pairwise disjoint: no two members of the group may blend against each other, or the group
        // alpha and the per-member alpha are different pictures.
        for placement in Op::placements(box_region, content, instances.as_deref()) {
            let bounds = padded(placement.region);
            if index.overlaps(bounds) {
                return None;
            }
            index.insert(bounds);
        }
        let surface = paint.surface.as_ref()?;
        folded.push(Op::SurfaceDirect {
            region: *box_region,
            content: *content,
            paint: riode_core::foundation::LayerPaint {
                surface: Some(compose(surface, chain)),
                ..paint.clone()
            },
            // The layer's own scissor is what the members were drawn under, and a member whose
            // scissor was cleared by the emitter's fold (`batch/fold.rs`) has to inherit it back.
            scissor: member_scissor.or(scissor),
            instances: instances.clone(),
        });
    }
    out.extend(folded);
    Some(end)
}

/// A member that draws one thing, in one paint chain, so one appended pass scales all of it.
fn plain_surface(paint: &riode_core::foundation::LayerPaint) -> bool {
    let Some(surface) = paint.surface.as_ref().filter(|chain| !chain.is_empty()) else {
        return false;
    };
    paint.shape.is_none()
        && paint.underlay.is_none()
        && paint.after_children.is_none()
        && paint.mask.is_none()
        && !surface.reads_backdrop()
}

/// Whether every box `op` draws fits inside `layer`, so the layer's target was not clipping it.
fn within(
    region: ResolvedRect,
    content: ResolvedRect,
    instances: Option<&[Placement]>,
    layer: ResolvedRect,
) -> bool {
    Op::placements(&region, &content, instances).all(|placement| fits(placement.region, layer))
}

fn fits(inner: ResolvedRect, outer: ResolvedRect) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.width <= outer.x + outer.width
        && inner.y + inner.height <= outer.y + outer.height
}

/// One chain with another's passes appended: the stage the layer would have run, moved into the draw.
fn compose(
    surface: &riode_core::foundation::Chain,
    composite: &riode_core::foundation::Chain,
) -> riode_core::foundation::Chain {
    let mut passes = surface.passes().to_vec();
    passes.extend(composite.passes().iter().cloned());
    riode_core::foundation::Chain {
        passes: std::sync::Arc::new(passes),
    }
}

#[cfg(test)]
#[path = "composite_tests.rs"]
mod composite_tests;
