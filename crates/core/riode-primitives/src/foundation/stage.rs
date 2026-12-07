// Responsibility: The stage table — which shader body each paint names, and the source that backs
// it. The one place a stage name becomes WGSL.

use riode::foundation::pass::StageId;

use super::imports::*;
use super::solid::{EXIT_FADE_WGSL, SOLID_WGSL};

/// The body a pass compiles: its own, when it ships one, else its stage's.
///
/// One door for the composer, so a pass that carries a body and a pass that names a stage are the
/// same question at the call site.
pub fn body_of(pass: &dyn riode::foundation::Pass) -> &'static str {
    pass.own_body().unwrap_or_else(|| stage_source(pass.stage()))
}

/// The shader body a stage name stands for.
///
/// `NONE` (and any name this table does not know) is an empty source: a blend mode contributes no
/// body, and a stand-in written by a test compiles nothing. The lookup is a `match` rather than a
/// map so a new paint cannot register a stage without a line here — the price of a source that is
/// named in one crate and defined in another.
pub fn stage_source(stage: StageId) -> &'static str {
    match stage.name() {
        "solid" => SOLID_WGSL,
        "exit-fade" => EXIT_FADE_WGSL,
        "stroke" => STROKE_WGSL,
        "outset-stroke" => OUTSET_STROKE_WGSL,
        "fill" => FILL_WGSL,
        "gradient" => GRADIENT_WGSL,
        "radial-gradient" => RADIAL_GRADIENT_WGSL,
        "glass-baseline" => baseline::WGSL,
        "glass-verbatim" => verbatim::WGSL,
        "mask-box" => MASK_BOX_WGSL,
        "mask-ellipse" => MASK_ELLIPSE_WGSL,
        "mask-band" => MASK_BAND_WGSL,
        "blur" => BLUR_WGSL,
        "shadow" => SHADOW_STAGE_WGSL,
        "rounded-rect" => ROUNDED_RECT_WGSL,
        "squircle" => SQUIRCLE_WGSL,
        "opacity" => OPACITY_WGSL,
        "color-matrix" => COLOR_MATRIX_WGSL,
        // The blend library is not a pass body: it is the shared prelude a blend group is
        // composed against, and it is exposed here so the composer reads one table.
        "blend" => BLEND_LIBRARY_WGSL,
        _ => "",
    }
}

#[cfg(test)]
#[path = "stage_tests.rs"]
mod tests;
