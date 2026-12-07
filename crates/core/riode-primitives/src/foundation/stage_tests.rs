// Responsibility: Regression tests for the stage table — every paint's name resolves to the body it
// declares, and a name nobody registered resolves to nothing.

use riode::foundation::pass::StageId;

use super::stage_source;

/// The point of a name in one crate and a source in another: the two must agree for every paint
/// that has a body. A stage name that resolves to nothing compiles a pass with no `pass_apply`,
/// which naga reports as a link error far from the paint that named it.
#[test]
fn every_paint_stage_resolves_to_a_body() {
    let named = [
        "solid",
        "exit-fade",
        "stroke",
        "outset-stroke",
        "fill",
        "gradient",
        "radial-gradient",
        "glass-baseline",
        "glass-verbatim",
        "mask-box",
        "mask-ellipse",
        "mask-band",
        "blur",
        "shadow",
        "rounded-rect",
        "squircle",
        "opacity",
        "color-matrix",
    ];

    for name in named {
        let source = stage_source(StageId::of(name));
        assert!(
            source.contains("fn pass_apply"),
            "stage `{name}` resolved to no pass body"
        );
    }
}

/// A pass with no body — a blend mode, a test's stand-in — names nothing, and nothing is what the
/// table returns. The composer treats an empty source as "this pass contributes no code".
#[test]
fn an_unnamed_stage_resolves_to_nothing() {
    assert_eq!(stage_source(StageId::NONE), "");
    assert_eq!(stage_source(StageId::of("not-a-stage")), "");
}

/// The gradient's two kinds are two stages: they walk different code over the same lanes.
#[test]
fn a_gradients_kinds_are_two_stages() {
    assert_ne!(
        stage_source(StageId::of("gradient")),
        stage_source(StageId::of("radial-gradient"))
    );
}
