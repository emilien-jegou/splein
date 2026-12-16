// Responsibility: Places a paint's mask in one phase and emits its coverage stages into that group.

use super::lowering::{aligned, call_with, pass_bytes};
use super::GroupPhase;
use riode_core::foundation::{Geo, LayerPaint, Mask, MaskOp};

/// Whether `phase` is the one a mask lands in, for this paint.
///
/// One phase only, and the choice is made by the paint's own shape rather than by the engine's
/// decision to isolate: a bundle with a composite chain is cut at its *composite*, so the mask
/// applies to everything the layer produced; a bundle without one is cut at its surface, which is
/// what it paints. Applying it in both would square the coverage on an isolated node.
///
/// `cut` is what the tree decided: `Content` for a layer whose mask has to cut everything it
/// produced (a node with children), `Surface` for a node that paints only itself. Both answers are
/// read here rather than inferred, because a mask that opened its own layer has no composite chain
/// to infer from.
pub(super) fn phase(
    paint: &LayerPaint,
    phase: GroupPhase,
    cut: riode_core::scene::command::MaskCut,
) -> Option<&Mask> {
    let mask = paint.mask.as_ref().filter(|mask| !mask.is_empty())?;
    // The cut lands where the content it cuts is produced. The tree says so for a mask that opened
    // its own layer — a node with children produced the whole layer, so only the composite can cut
    // it — and a composite chain says the same thing for the paints that already had one.
    let layered = cut == riode_core::scene::command::MaskCut::Content
        || paint
            .composite
            .as_ref()
            .is_some_and(|chain| !chain.is_empty());
    let target = if layered {
        GroupPhase::Composite
    } else {
        GroupPhase::Surface
    };
    (phase == target).then_some(mask)
}

/// Emits a mask's stages and the alpha multiply, after the phase's own passes.
///
/// Each stage runs against a *scratch* payload whose colour starts at zero, so what it leaves in
/// `alpha` is its coverage and nothing else. The stages combine by [`MaskOp`] into one scalar and
/// the frame's colour — premultiplied — is scaled by it, which is what makes a mask a cut rather
/// than a fade of the wreath around it.
pub(super) fn push(wgsl: &mut String, mask: &Mask, base: usize, start: usize) {
    let stages = mask.stages();
    if stages.is_empty() {
        return;
    }
    wgsl.push_str("\n    var mask_cov = 0.0;\n    var mask_payload = payload;\n");
    let mut offset = start;
    for (index, stage) in stages.iter().enumerate() {
        wgsl.push_str("    mask_payload.color = vec4<f32>(0.0);\n    ");
        wgsl.push_str(&call_with(
            base + index,
            stage.pass.body(),
            pass_bytes(&*stage.pass),
            offset,
            "&mask_payload",
        ));
        wgsl.push('\n');
        let combine = match stage.op {
            MaskOp::Set => "    mask_cov = mask_payload.color.a;\n",
            MaskOp::Union => "    mask_cov = max(mask_cov, mask_payload.color.a);\n",
            MaskOp::Intersect => "    mask_cov = min(mask_cov, mask_payload.color.a);\n",
            MaskOp::Subtract => "    mask_cov = mask_cov * (1.0 - mask_payload.color.a);\n",
        };
        wgsl.push_str(combine);
        offset += aligned(pass_bytes(&*stage.pass)) / 16;
    }
    // Premultiplied: scaling alpha alone would brighten what survives, so the colour scales too.
    wgsl.push_str("    payload.color = payload.color * clamp(mask_cov, 0.0, 1.0);\n");
}

/// The lane a mask's first stage reads, given the group's whole uniform size.
pub(super) fn lane_offset(total: usize, mask: &Mask) -> usize {
    total.saturating_sub(uniform_bytes(mask)) / 16
}

/// Bytes a mask's stage uniforms occupy, aligned the way the group's block lays them out.
pub(super) fn uniform_bytes(mask: &Mask) -> usize {
    mask.stages()
        .iter()
        .map(|stage| aligned(pass_bytes(&*stage.pass)))
        .sum()
}

/// Fills a mask's stage parameters after the phase's own passes and returns the lanes used.
///
/// The order and the alignment have to be the ones [`push`] numbered the lanes with: a mask stage
/// reading its neighbour's parameters is the kind of bug a picture shows and a type never will.
pub(super) fn write_params(mask: &Mask, geo: &Geo, lanes: &mut [f32], start: usize) -> usize {
    let mut offset = start;
    for stage in mask.stages() {
        let count = stage.pass.param_lanes();
        if count > 0 {
            stage.pass.params(geo, &mut lanes[offset..offset + count]);
            offset += aligned(pass_bytes(&*stage.pass)) / 4;
        }
    }
    offset
}
