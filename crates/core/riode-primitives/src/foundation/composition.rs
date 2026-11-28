// Responsibility: Compiles a group of passes into one WGSL module, for every paint phase.

mod imports {
    pub(super) use crate::primitives::blend::BLEND_LIBRARY_WGSL;
    #[cfg(test)]
    pub(super) use crate::primitives::{Fill, Glass, GlassBackend, Shape, Shadow, Squircle, Stroke};
}

use self::imports::*;
use riode::foundation::{
    Approximation, BlendMode, Chain, Geo, LayerPaint, Pass, ShapeContainer, Space,
};

/// `f32` lanes in the composed `ElementGeo`, and therefore the size every layout binding for
/// it must declare. The struct lives in WGSL; this mirrors it for the host, and the test at
/// the bottom of this file fails if the two ever disagree.
pub const ELEMENT_GEO_LANES: usize = 18;

/// The capture chain's constants, derived from the kernel that builds the chain: the tap
/// spacing it runs with, and the sigma per doubling that follows from it.
///
/// Declared once, in [`capture`], and injected into the downsample shader. A second copy of
/// this number is how a frost drew the capture level's grid for three commits.
pub use self::capture::CAPTURE_SIGMA;
pub use self::capture::TAP_SPACING as CAPTURE_TAP_SPACING;
pub use self::capture::{assert_band_limited, level_sigma_in_texels};

/// The bind group a surface or overlay group's capture lives in.
///
/// The material path always binds group 0 (geo) and then the uniform buffer when the group
/// declares uniforms, so the capture takes the group after them. One rule, shared with the
/// pipeline that builds the layout, because a mismatch is a pipeline-layout error at first
/// draw rather than anything the type system sees.
#[must_use]
pub fn capture_group(uniform_size: usize) -> u32 {
    if uniform_size > 0 {
        2
    } else {
        1
    }
}

mod assembly;
mod capture;

#[path = "composition/lowering.rs"]
mod lowering;

#[path = "composition/prelude.rs"]
mod prelude;

/// Which phase a group belongs to.
///
/// It decides three things and nothing else: where the payload's colour comes from (the
/// passes' own accumulation, or the layer's content), whether the capture is bound, and which
/// vertex path draws the quad. The `pass_apply` contract is identical in all three.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GroupPhase {
    /// The node's surface, over its background and under its children.
    Surface,
    /// The overlay drawn above the node's children.
    Overlay,
    /// Composition of an isolated layer onto its parent.
    Composite,
}

/// The bind group a group's accumulated colour lives in, when it reads one.
///
/// It follows the capture: a group that begins from the previous group's output samples it in
/// the group after whatever the capture took. `needs_capture` is the same flag that decided
/// [`capture_group`], so the two cannot disagree about the layout.
#[must_use]
pub fn accumulated_group(uniform_size: usize, needs_capture: bool) -> u32 {
    capture_group(uniform_size) + u32::from(needs_capture)
}

/// What a group starts its colour from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GroupInput {
    /// The phase's own base: transparent for the surface and overlay phases, the layer's
    /// content for composite. A first group, and the only group when nothing splits.
    Base,
    /// The group before it, sampled as a texture: what `Needs::isolate` asked for.
    Accumulated,
}

/// Forces every pass of a phase into a group of its own, for reference-mode rendering.
///
/// A global rather than a parameter because the partition has two readers -- the composer, which
/// builds one module per group, and the runner, which draws one pass per group -- and the two must
/// agree or a chain draws the wrong module. Fusion is an optimization, so the way to prove it does
/// not change the picture is to be able to turn it off: with this on, every pass materialises, and
/// a probe can compare the result against the fused frame.
///
/// Off unless something asks. Costs one atomic load per partition.
pub fn force_one_group_per_pass(on: bool) {
    ONE_GROUP_PER_PASS.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The reference-mode partition: one group per authored pass, so nothing fuses.
fn one_group_per_pass() -> bool {
    ONE_GROUP_PER_PASS.load(std::sync::atomic::Ordering::Relaxed)
}

static ONE_GROUP_PER_PASS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// How many draws a phase fuses into.
///
/// A chain of N passes is not N draws. Consecutive passes share one draw until one of them
/// needs something the draw cannot provide: the group's own colour as a texture
/// (`Needs::isolate`), the layer's content where the phase does not already bind it
/// (`Needs::content` in surface and overlay), or a different colour space, whose wrapper is a
/// property of the whole group. The boundary is the *only* place a group closes.
#[must_use]
pub fn group_count(paint: &LayerPaint, phase: GroupPhase) -> usize {
    group_bounds(paint, phase).len()
}

/// One module for one group: what the pipeline cache builds and the runner draws.
pub struct ComposedGroup {
    pub wgsl: String,
    pub total_uniform_size: usize,
    /// Whether the group reads the parent capture (or lands a blend against it).
    pub reads_backdrop: bool,
    /// Whether any pass samples the parent capture, which is what decides whether the phase
    /// binds it at all. Narrower than `reads_backdrop`: a non-normal landing needs the parent
    /// target to blend *into*, not a capture to sample.
    pub needs_capture: bool,
    /// What the group's `payload.color` starts from.
    pub input: GroupInput,
    /// How the group lands on its target: the blend of the chain's final pass.
    pub landing: BlendMode,
    /// The space the body is written in, which the wrapper adapts to and from.
    pub space: Space,
    /// Every approximation the group's passes declared, deduplicated in declaration order.
    pub approximations: Vec<Approximation>,
}

/// Compiles one fusion group of `paint`'s passes for `phase`.
///
/// `group` indexes [`group_count`]; a single-group phase is group 0 and composes to exactly
/// the module one fused chain always produced.
///
/// # Panics
///
/// Panics if `group` is out of range: the runner iterates `0..group_count`, so an out-of-range
/// index is a scheduler bug rather than user input.
#[must_use]
pub fn compose_group(paint: &LayerPaint, phase: GroupPhase, group: usize) -> ComposedGroup {
    let all = passes_of(paint, phase);
    let bounds = group_bounds(paint, phase);
    let range = bounds[group].clone();
    let passes = &all[range];
    let input = if group == 0 {
        GroupInput::Base
    } else {
        GroupInput::Accumulated
    };
    let last = group + 1 == bounds.len();
    // Only the phase's last group lands on the target: an intermediate group *is* the
    // accumulation the next one reads, so it must not blend with what it replaces.
    let landing = if last {
        match phase {
            GroupPhase::Composite => {
                paint.composite.as_ref().map_or(BlendMode::Normal, Chain::landing)
            }
            GroupPhase::Surface | GroupPhase::Overlay => BlendMode::Normal,
        }
    } else {
        BlendMode::Normal
    };
    // One space per group, by construction: `group_bounds` closes a group whenever the space
    // changes, so the first pass decides for all of them.
    let space = match passes.first().map(|pass| pass.space()) {
        Some(space) => space,
        None => Space::Linear,
    };
    let gamma = space == Space::Gamma;
    let approximations = declaration::approximations(passes);
    let reads_backdrop = passes
        .iter()
        .any(|pass| pass.needs().backdrop.is_some() || !pass.blend_mode().is_normal());
    let needs_capture = passes.iter().any(|pass| pass.needs().backdrop.is_some());

    let mut wgsl = String::with_capacity(4096);
    if passes.iter().any(|pass| !pass.blend_mode().is_normal()) || !landing.is_normal() {
        wgsl.push_str(BLEND_LIBRARY_WGSL);
        wgsl.push('\n');
    }
    let total_uniform_size =
        assembly::push_module_header(&mut wgsl, phase, gamma, input, needs_capture, &passes);
    if gamma {
        wgsl.push_str(prelude::GAMMA_IN);
    }
    lowering::push_calls(&mut wgsl, &passes);
    if gamma {
        wgsl.push_str(prelude::GAMMA_OUT);
    }

    match phase {
        GroupPhase::Composite => {
            let mode_id = if landing.is_normal() {
                -1
            } else {
                landing as i32
            };
            lowering::push_composite_epilogue(&mut wgsl, mode_id);
            wgsl.push_str("}\n");
        }
        GroupPhase::Surface | GroupPhase::Overlay => {
            wgsl.push_str("\n    return payload.color;\n}\n");
        }
    }

    ComposedGroup {
        wgsl,
        total_uniform_size,
        reads_backdrop,
        needs_capture,
        input,
        landing,
        space,
        approximations,
    }
}

/// Streams one group's uniform bytes for `phase`, in declaration order.
pub fn write_group_uniforms(
    paint: &LayerPaint,
    phase: GroupPhase,
    group: usize,
    geo: &Geo,
    buffer: &mut [u8],
) -> usize {
    let all = passes_of(paint, phase);
    let bounds = group_bounds(paint, phase);
    lowering::write_uniforms(&all[bounds[group].clone()], geo, buffer)
}

/// The pass count of each fusion group of a phase, in draw order.
///
/// The runner asks this only when tracing: it is the one place that can say how many authored
/// passes a single draw carries, and a census without it cannot tell a fused chain from a lost
/// pass. `group_count` is this, summed by length.
pub fn group_pass_counts(paint: &LayerPaint, phase: GroupPhase) -> Vec<u32> {
    group_bounds(paint, phase)
        .into_iter()
        .map(|range| range.len() as u32)
        .collect()
}

/// The fusion partition of a phase: half-open ranges into [`passes_of`].
///
/// One group until a pass needs what the open draw cannot give it. `Space` is compared against
/// the group's *first* pass, because the wrapper belongs to the group: two passes in different
/// spaces cannot share one body.
fn group_bounds(paint: &LayerPaint, phase: GroupPhase) -> Vec<std::ops::Range<usize>> {
    let all = passes_of(paint, phase);
    if one_group_per_pass() {
        // Reference mode: every pass materialises, so a probe can compare this frame against the
        // fused one and prove the partition changed nothing.
        return (0..all.len()).map(|index| index..index + 1).collect();
    }
    if all.is_empty() {
        // A phase with no passes is still one (empty) group: the runner iterates
        // `0..group_count` and a zero count would mean a draw that never happens.
        return vec![0..0];
    }
    let mut bounds = Vec::new();
    let mut start = 0usize;
    for index in 1..all.len() {
        let needs = all[index].needs();
        let space_changed = all[index].space() != all[start].space();
        // The composite phase binds the layer's content for every group, so a content read
        // never forces a boundary there; in the other phases the content texture only exists
        // outside the group being drawn.
        let content_splits = needs.content && phase != GroupPhase::Composite;
        if needs.isolate || content_splits || space_changed {
            bounds.push(start..index);
            start = index;
        }
    }
    if start < all.len() {
        bounds.push(start..all.len());
    }
    bounds
}

/// The passes of one phase, in paint order. Shape passes come first: their `resolve_geo`
/// output is the geometry every later pass reads.
fn passes_of<'a>(paint: &'a LayerPaint, phase: GroupPhase) -> Vec<&'a dyn Pass> {
    let shape = |shape: &'a ShapeContainer| {
        shape
            .passes()
            .iter()
            .map(|pass| &**pass as &'a dyn Pass)
            .collect::<Vec<_>>()
    };
    match phase {
        GroupPhase::Surface => {
            let mut passes = paint.shape.as_ref().map_or_else(Vec::new, shape);
            if let Some(chain) = paint.surface.as_ref() {
                passes.extend(chain.passes().iter().map(|pass| &**pass as &dyn Pass));
            }
            passes
        }
        GroupPhase::Overlay => {
            let mut passes = paint.shape.as_ref().map_or_else(Vec::new, shape);
            if let Some(chain) = paint.after_children.as_ref() {
                passes.extend(chain.passes().iter().map(|pass| &**pass as &dyn Pass));
            }
            passes
        }
        GroupPhase::Composite => paint
            .composite
            .as_ref()
            .map_or_else(Vec::new, |chain| {
                chain.passes().iter().map(|pass| &**pass as &dyn Pass).collect()
            }),
    }
}

#[path = "composition/declaration.rs"]
mod declaration;
#[path = "composition/sampling.rs"]
mod sampling;
#[path = "composition/edge_coverage.rs"]
mod edge_coverage;
#[path = "composition/test_support.rs"]
mod test_support;

#[cfg(test)]
#[path = "composition/scheduler_tests.rs"]
mod scheduler_tests;

#[cfg(test)]
#[path = "composition/naga_tests.rs"]
mod naga_tests;

#[cfg(test)]
mod tests {
    use super::ELEMENT_GEO_LANES;

    /// The emitted block carries the host's derived sigma.
    ///
    /// This used to guard a literal in two places. The number is now generated into the module
    /// from `capture::CAPTURE_SIGMA`, so the check is that the generation still runs -- and that
    /// the value it emits is one a level can be read at all: a level holding under sigma 1.5 of
    /// its own texels reconstructs as its grid, which is what `frost 20` drew.
    #[test]
    fn the_lod_block_carries_the_derived_sigma() {
        let block = super::prelude::lod_block();
        assert!(
            block.contains(&format!("const CAPTURE_SIGMA: f32 = {};", super::CAPTURE_SIGMA)),
            "the lod block must declare CAPTURE_SIGMA as {}",
            super::CAPTURE_SIGMA
        );
        assert!(
            super::level_sigma_in_texels() >= 1.5,
            "a capture level holds sigma {} of its own texels: a single-tap read draws the \
             level's grid instead of a blur",
            super::level_sigma_in_texels()
        );
    }

    #[test]
    fn element_geo_lane_count_matches_the_declared_struct() {
        let prelude = super::prelude::PAYLOAD;
        let start = prelude.find("struct ElementGeo").expect("ElementGeo declared");
        let end = start + prelude[start..].find("};").expect("struct closed");
        let lanes = prelude[start..end].lines().filter(|line| line.contains(": f32,")).count();
        assert_eq!(lanes, ELEMENT_GEO_LANES);
    }
}
