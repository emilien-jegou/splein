// Responsibility: Assembles one group's passes into WGSL: which declarations a phase gets, and
// the prologue its passes are called from.

use super::*;

/// The declarations every composed module opens with.
///
/// One place decides which prelude blocks a phase gets, because two of them are conditional,
/// and a binding declared without its reader -- or a reader declared without its binding -- is a
/// pipeline-layout error at the first draw rather than anything the type system sees.
#[allow(clippy::too_many_arguments)] // what a phase's header is made of, in one place
pub(super) fn push_module_header(
    wgsl: &mut String,
    phase: GroupPhase,
    gamma: bool,
    input: GroupInput,
    needs_capture: bool,
    passes: &[&dyn Pass],
    mask: &[&dyn Pass],
) -> usize {
    wgsl.push_str(prelude::PAYLOAD);
    wgsl.push_str(edge_coverage::COVERAGE);
    wgsl.push_str(&prelude::lod_block());
    match phase {
        GroupPhase::Composite => wgsl.push_str(prelude::COMPOSITE_HEADER),
        GroupPhase::Surface | GroupPhase::Overlay => wgsl.push_str(prelude::SURFACE_VERTEX),
    }
    if gamma {
        wgsl.push_str(prelude::SPACE_ADAPT);
    }
    let total_uniform_size = lowering::push_declarations(wgsl, passes)
        + lowering::push_indexed_declarations(wgsl, mask, passes.len());
    // The composite path already spends group 1 on the two textures and the sampler.
    let uniform_binding = match phase {
        GroupPhase::Composite => 3,
        GroupPhase::Surface | GroupPhase::Overlay => 0,
    };
    lowering::push_uniform_declaration(wgsl, uniform_binding, total_uniform_size);
    // The surface and overlay phases take the capture in the group after their uniforms: the
    // material path's geo and uniform groups are cached, and a capture is per-layer. The
    // composite phase already has it in group 1.
    if needs_capture && phase != GroupPhase::Composite {
        wgsl.push_str(&prelude::surface_capture(capture_group(total_uniform_size)));
    }
    // The composite phase always declares a capture (its group 1 is the content/capture pair),
    // so it always gets the blur helper; the other phases only when a pass asks for one.
    if needs_capture || phase == GroupPhase::Composite {
        wgsl.push_str(&prelude::blur_block());
    }
    // An accumulated read follows the capture, and the composite phase takes it as its own
    // group past the four bindings it already spends.
    let accumulated_binding = match phase {
        GroupPhase::Composite => Some(2),
        GroupPhase::Surface | GroupPhase::Overlay => {
            (input == GroupInput::Accumulated)
                .then(|| accumulated_group(total_uniform_size, needs_capture))
        }
    };
    if let Some(group) = accumulated_binding {
        wgsl.push_str(&prelude::accumulated(group));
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
    if input == GroupInput::Accumulated {
        wgsl.push_str(prelude::ACCUMULATED_COLOR);
    }
    total_uniform_size
}
