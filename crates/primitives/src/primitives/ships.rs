// Responsibility: The one list of paints this library ships, for the properties that must hold of all
// of them.

// A property that holds of every paint (does a body that encodes to gamma say so, does a declared
// reach cover what the body paints) used to be written against a list in the *test*, which means a
// new paint was covered only if its author remembered to edit a file in another crate. This is that
// list, next to the paints: adding a paint adds a line here, and every all-paints property starts
// covering it.

use crate::primitives::{
    Blend, Blur, ColorMatrix, Fill, Glass, GlassBackend, Gradient, MaskBand, MaskBox, MaskEllipse,
    Opacity, OutsetStroke, RoundedRect, Shadow, Squircle, Stroke,
};
use riode_core::foundation::Pass;

/// Every paint this library ships, by the name a failure message should print, with one
/// representative instance.
///
/// **One instance per paint, not per setting.** The properties written against this list are the
/// ones that hold of a paint *as such*, so a variant that differs only in its numbers (a second
/// gradient, a different sigma) adds nothing and costs a line. Where a variant changes the *shape* of
/// the body it is its own entry — `glass.verbatim` against `glass.baseline` is the shipped example,
/// and it is the one a hand-written list had already learned to carry.
///
/// Shapes are here too (`rounded-rect`, `squircle`): they are [`Pass`]es that write geometry rather
/// than paint it, and the properties above are about bodies, so they belong in the same list.
#[must_use]
pub fn ships() -> Vec<(&'static str, Box<dyn Pass>)> {
    vec![
        ("fill", Box::new(Fill::solid(0xFF8C00))),
        (
            "fill.gradient.linear",
            Box::new(Gradient::linear(45.0, [(0.0, 0xFFFFFF), (1.0, 0x000000)])),
        ),
        (
            "fill.gradient.radial",
            Box::new(Gradient::radial(12.0, (0.5, 0.5), [(0.0, 0xFFFFFF), (1.0, 0x000000)])),
        ),
        ("stroke", Box::new(Stroke::new(1.5, 0xFFFFFF))),
        ("stroke.outset", Box::new(OutsetStroke::new(2.0, 0x0078D6, 2.0))),
        ("shape.rounded-rect", Box::new(RoundedRect::rounded(8.0))),
        ("shape.squircle", Box::new(Squircle::new(8.0))),
        ("mask.box", Box::new(MaskBox::new(8.0))),
        ("mask.ellipse", Box::new(MaskEllipse::new())),
        ("mask.band", Box::new(MaskBand::new(0.5, 8.0))),
        ("blur", Box::new(Blur::new(4.0))),
        ("effects.opacity", Box::new(Opacity::new(0.5))),
        ("effects.color-matrix", Box::new(ColorMatrix::brightness(1.2))),
        ("shadow", Box::new(Shadow::elevation(8.0).normal())),
        ("blend", Box::new(Blend::normal())),
        ("glass.baseline", Box::new(Glass::builder().frost(20.0).build())),
        (
            "glass.verbatim",
            Box::new(Glass::builder().backend(GlassBackend::Verbatim).frost(20.0).build()),
        ),
    ]
}
