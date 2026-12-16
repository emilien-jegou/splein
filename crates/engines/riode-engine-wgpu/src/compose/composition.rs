// Responsibility: Compiles a group of passes into one WGSL module, for every paint phase.

mod imports {
    pub(super) use super::super::blend::BLEND_LIBRARY_WGSL;
    #[cfg(test)]
    pub(super) use riode_primitives::props::{BlurProp, OutlineProp};
    #[cfg(test)]
    pub(super) use riode_primitives::{
        Fill, Glass, GlassBackend, Gradient, MaskBand, MaskBox, MaskDots, MaskEllipse, MaskInset,
        MaskPolygon, MaskStroke, OutsetStroke, Shadow, Shape, Squircle, Stroke,
    };
}

use self::imports::*;
use riode_core::foundation::{Approximation, BlendMode, Chain, Geo, LayerPaint, Mask, Pass, Space};

/// `f32` lanes in the composed `ElementGeo`, and therefore the size every layout binding for
/// it must declare. The struct lives in WGSL; this mirrors it for the host, and the test at
/// the bottom of this file fails if the two ever disagree.
pub const ELEMENT_GEO_LANES: usize = 20;

/// The capture chain's constants, derived from the kernel that builds the chain: the tap
/// spacing it runs with, and the sigma per doubling that follows from it.
///
/// Declared once, in [`capture`], and injected into the downsample shader. A second copy of
/// this number is how a frost drew the capture level's grid for three commits.
pub use self::capture::CAPTURE_SIGMA;
pub use self::capture::TAP_SPACING as CAPTURE_TAP_SPACING;
pub use self::capture::{
    accumulated_group, assert_band_limited, capture_group, level_sigma_in_texels,
};

/// Bytes one element's geometry occupies in the ring: the stride an instance array's elements are
/// apart, and the size the engine stages one element into.
pub use self::surface::GEO_SLOT_BYTES;
/// The generated quad's vertex count, shared by the shader that indexes its corners and the draw
/// that issues them. See the declaration for why the two cannot be two numbers.
pub use self::surface::SURFACE_VERTICES;

mod assembly;

use self::assembly::Header;
mod capture;

#[path = "composition/partition.rs"]
mod partition;

use self::partition::{group_bounds, passes_of};

#[path = "composition/fusion.rs"]
mod fusion;

pub use self::fusion::Fusion;

#[path = "composition/lowering.rs"]
mod lowering;

#[path = "composition/masks.rs"]
mod masks;

#[path = "composition/prelude.rs"]
mod prelude;

mod surface;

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

/// How many elements one draw stamps, and where the shader finds each one's blocks.
///
/// A draw's geometry and payload normally arrive as one dynamic-offset uniform each: one element,
/// one draw. A batch stamps N elements with one draw, which a dynamic offset cannot express — the
/// *shader* has to pick, and the only thing that tells it which element it is drawing is
/// `@builtin(instance_index)`. So the other arm makes both blocks arrays of ring slots and the
/// shader indexes them. The slots are the ring's own stride, which is why a batch is N consecutive
/// slots and an array is the whole address.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lane {
    /// One element per draw: geometry and payload are dynamic-offset uniforms.
    #[default]
    One,
    /// N elements per draw: both blocks are storage arrays of ring slots.
    Instances,
}

impl Lane {
    /// Whether a module built for this lane reads its blocks out of arrays.
    pub fn is_instanced(self) -> bool {
        matches!(self, Lane::Instances)
    }
}

/// The ring's slot alignment, and therefore the stride between one instance's payload and the
/// next.
///
/// One definition with two readers, because they have to agree: the composer pads the shader's
/// `ParamSlot` out to it, and the engine's ring hands out slots one of these apart
/// (`renderer/buffers/uniforms.rs::alloc_uniform_offset`). A shader padded to a different stride
/// than the ring allocates reads the neighbouring instance's parameters — which draws, so it is a
/// wrong picture rather than an error.
pub const PARAM_SLOT_BYTES: usize = 256;

/// Bytes one instance's payload occupies, for a group whose block is `total_uniform_size` bytes.
pub fn param_slot_bytes(total_uniform_size: usize) -> usize {
    total_uniform_size.max(16).div_ceil(PARAM_SLOT_BYTES) * PARAM_SLOT_BYTES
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

/// How many draws a phase fuses into.
///
/// A chain of N passes is not N draws. Consecutive passes share one draw until one of them
/// needs something the draw cannot provide: the group's own colour as a texture
/// (`Needs::isolate`), the layer's content where the phase does not already bind it
/// (`Needs::content` in surface and overlay), or a different colour space, whose wrapper is a
/// property of the whole group. The boundary is the *only* place a group closes.
#[must_use]
pub fn group_count(paint: &LayerPaint, phase: GroupPhase, fusion: Fusion) -> usize {
    group_bounds(paint, phase, fusion).len()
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
    /// How many elements the module's draw stamps, and how it addresses them.
    pub lane: Lane,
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
#[bon::builder]
pub fn compose_group(
    paint: &LayerPaint,
    phase: GroupPhase,
    group: usize,
    fusion: Fusion,
) -> ComposedGroup {
    compose_lane()
        .paint(paint)
        .phase(phase)
        .group(group)
        .fusion(fusion)
        .lane(Lane::One)
        .mask_cut(riode_core::scene::command::MaskCut::Surface)
        .call()
}

/// [`compose_group`] for a draw that stamps a batch: `lane` decides whether the group's geometry
/// and payload are dynamic-offset uniforms or arrays of ring slots.
#[must_use]
#[allow(clippy::too_many_arguments)] // the group's identity, spelled once: one call site
#[bon::builder]
pub fn compose_lane(
    paint: &LayerPaint,
    phase: GroupPhase,
    group: usize,
    fusion: Fusion,
    lane: Lane,
    /// Where this group's mask is cut, as the tree decided it. A default of `Surface` is what every
    /// caller that has no layer wants: an in-pass node is cut in-pass by definition.
    #[builder(default)]
    mask_cut: riode_core::scene::command::MaskCut,
) -> ComposedGroup {
    let all = passes_of(paint, phase);
    let bounds = group_bounds(paint, phase, fusion);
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
            GroupPhase::Composite => paint
                .composite
                .as_ref()
                .map_or(BlendMode::Normal, Chain::landing),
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
    let mask = masks::phase(paint, phase, mask_cut).filter(|_| last);
    let mask_passes = mask.map(Mask::passes).unwrap_or_default();
    let reads_backdrop = passes
        .iter()
        .any(|pass| pass.needs().backdrop.is_some() || !pass.blend_mode().is_normal())
        || mask.is_some_and(Mask::needs_capture);
    let needs_capture = passes.iter().any(|pass| pass.needs().backdrop.is_some())
        || mask.is_some_and(Mask::needs_capture);

    let mut wgsl = String::with_capacity(4096);
    if passes.iter().any(|pass| !pass.blend_mode().is_normal()) || !landing.is_normal() {
        wgsl.push_str(BLEND_LIBRARY_WGSL);
        wgsl.push('\n');
    }
    let total_uniform_size = assembly::push_module_header(
        &mut wgsl,
        phase,
        Header {
            gamma,
            input,
            needs_capture,
            lane,
        },
        passes,
        &mask_passes,
    );
    if gamma {
        wgsl.push_str(prelude::GAMMA_IN);
    }
    lowering::push_calls(&mut wgsl, passes);
    if gamma {
        wgsl.push_str(prelude::GAMMA_OUT);
    }
    // The mask runs after the phase's own passes and before the epilogue: it cuts whatever the
    // phase produced, including the gamma round trip's decoded colour.
    if let Some(mask) = mask {
        let mask_lane = masks::lane_offset(total_uniform_size, mask);
        masks::push(&mut wgsl, mask, passes.len(), mask_lane);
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
        lane,
        approximations,
    }
}

/// Fills one group's parameter lanes for `phase`, in declaration order.
///
/// Lanes and not bytes: a pass reports numbers and this hands it the room for them. The slice must
/// be `total_uniform_size / 4` long, which is the same number the shader's uniform block declares.
#[allow(clippy::too_many_arguments)] // paint, phase, group, geo, the lanes, fusion: all of it
#[bon::builder]
pub fn write_group_uniforms(
    paint: &LayerPaint,
    phase: GroupPhase,
    group: usize,
    geo: &Geo,
    lanes: &mut [f32],
    fusion: Fusion,
    /// The same cut the module was composed with. If the two disagree the shader reads lanes nobody
    /// wrote, which is a mask of zeros rather than an error.
    #[builder(default)]
    mask_cut: riode_core::scene::command::MaskCut,
) -> usize {
    let all = passes_of(paint, phase);
    let bounds = group_bounds(paint, phase, fusion);
    let written = lowering::write_params(&all[bounds[group].clone()], geo, lanes);
    let last = group + 1 == bounds.len();
    if let (Some(mask), true) = (masks::phase(paint, phase, mask_cut), last) {
        return masks::write_params(mask, geo, lanes, written);
    }
    written
}

/// The pass count of each fusion group of a phase, in draw order.
///
/// The runner asks this only when tracing: it is the one place that can say how many authored
/// passes a single draw carries, and a census without it cannot tell a fused chain from a lost
/// pass. `group_count` is this, summed by length.
pub fn group_pass_counts(paint: &LayerPaint, phase: GroupPhase, fusion: Fusion) -> Vec<u32> {
    group_bounds(paint, phase, fusion)
        .into_iter()
        .map(|range| u32::try_from(range.len()).unwrap_or(u32::MAX))
        .collect()
}

#[path = "composition/geo_frame.rs"]
mod geo_frame;
pub use self::geo_frame::ElementGeoFrame;

#[path = "composition/declaration.rs"]
mod declaration;
#[path = "composition/edge_coverage.rs"]
mod edge_coverage;
#[path = "composition/sampling.rs"]
mod sampling;
#[path = "composition/test_support.rs"]
mod test_support;

#[cfg(test)]
#[path = "composition/scheduler_tests.rs"]
mod scheduler_tests;

#[cfg(test)]
#[path = "composition/naga_tests.rs"]
mod naga_tests;

#[cfg(test)]
mod naga_suites;

#[cfg(test)]
#[path = "composition/module_tests.rs"]
mod module_tests;
