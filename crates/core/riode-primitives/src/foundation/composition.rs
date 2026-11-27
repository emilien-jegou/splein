// Responsibility: Compiles a group of passes into one WGSL module, for every paint phase.

use crate::primitives::blend::BLEND_LIBRARY_WGSL;
use riode::foundation::{BlendMode, Chain, Geo, LayerPaint, Pass, ShapeContainer};

/// `f32` lanes in the composed `ElementGeo`, and therefore the size every layout binding for
/// it must declare. The struct lives in WGSL; this mirrors it for the host, and the test at
/// the bottom of this file fails if the two ever disagree.
pub const ELEMENT_GEO_LANES: usize = 18;

/// Sigma, in level-0 texels, that each level of a capture chain adds. The composed prelude
/// declares the same constant for `blur_lod`; the test below fails if the two disagree.
pub const CAPTURE_SIGMA: f32 = 0.6;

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
    /// How the group lands on its target: the blend of the chain's final pass.
    pub landing: BlendMode,
}

/// Compiles `paint`'s passes for `phase` into one module.
pub fn compose_group(paint: &LayerPaint, phase: GroupPhase) -> ComposedGroup {
    let passes = passes_of(paint, phase);
    let landing = match phase {
        GroupPhase::Composite => paint.composite.as_ref().map_or(BlendMode::Normal, Chain::landing),
        GroupPhase::Surface | GroupPhase::Overlay => BlendMode::Normal,
    };
    let reads_backdrop = passes
        .iter()
        .any(|pass| pass.needs().backdrop.is_some() || !pass.blend_mode().is_normal());
    let needs_capture = passes.iter().any(|pass| pass.needs().backdrop.is_some());

    let mut wgsl = String::with_capacity(4096);
    if passes.iter().any(|pass| !pass.blend_mode().is_normal()) || !landing.is_normal() {
        wgsl.push_str(BLEND_LIBRARY_WGSL);
        wgsl.push('\n');
    }
    wgsl.push_str(prelude::PAYLOAD);
    match phase {
        GroupPhase::Composite => wgsl.push_str(prelude::COMPOSITE_HEADER),
        GroupPhase::Surface | GroupPhase::Overlay => wgsl.push_str(prelude::SURFACE_VERTEX),
    }

    let total_uniform_size = lowering::push_declarations(&mut wgsl, &passes);
    // The composite path already spends group 1 on the two textures and the sampler.
    let uniform_binding = match phase {
        GroupPhase::Composite => 3,
        GroupPhase::Surface | GroupPhase::Overlay => 0,
    };
    lowering::push_uniform_declaration(&mut wgsl, uniform_binding, total_uniform_size);

    // The surface and overlay phases take the capture in the group after their uniforms: the
    // material path's geo and uniform groups are cached, and a capture is per-layer. The
    // composite phase already has it in group 1.
    if needs_capture && phase != GroupPhase::Composite {
        wgsl.push_str(&prelude::surface_capture(capture_group(total_uniform_size)));
    }

    match phase {
        GroupPhase::Composite => wgsl.push_str(prelude::COMPOSITE_PROLOGUE),
        GroupPhase::Surface | GroupPhase::Overlay => {
            wgsl.push_str(prelude::SURFACE_PROLOGUE);
            if needs_capture {
                wgsl.push_str(prelude::SURFACE_BACKDROP);
            }
        }
    }
    lowering::push_calls(&mut wgsl, &passes);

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
        landing,
    }
}

/// Streams every pass's uniform bytes for `phase`, in declaration order.
pub fn write_group_uniforms(
    paint: &LayerPaint,
    phase: GroupPhase,
    geo: &Geo,
    buffer: &mut [u8],
) -> usize {
    lowering::write_uniforms(&passes_of(paint, phase), geo, buffer)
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

#[cfg(test)]
mod tests {
    use super::ELEMENT_GEO_LANES;

    /// The host's lane count must match the struct the shaders actually declare: a stale
    /// `min_binding_size` is accepted at creation and only fails at pipeline build, as
    /// "ResourceBinding { group: 0, binding: 0 } is not available in the pipeline layout".
    /// The engine derives a chain's depth from this number and the shader maps a requested
    /// blur onto a level with it, so a drifted constant silently changes every radius.
    #[test]
    fn capture_sigma_matches_the_declared_constant() {
        let prelude = super::prelude::PAYLOAD;
        assert!(
            prelude.contains(&format!("const CAPTURE_SIGMA: f32 = {};", super::CAPTURE_SIGMA)),
            "the prelude must declare CAPTURE_SIGMA as {}",
            super::CAPTURE_SIGMA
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
