// Responsibility: Validates the WGSL the composer emits for a masked paint, in the phase that owns it.

use super::super::imports::*;
use super::super::naga_tests::card;
use super::super::test_support;
use super::super::{compose_group, write_group_uniforms, Fusion, GroupPhase};
use riode_core::foundation::{Chain, LayerPaint, Mask, Pass};

/// A paint cut four ways at once: every operator, and a feather on two stages.
fn masked(composite: bool) -> LayerPaint {
    let mut paint = card();
    paint.mask = Some(
        Mask::new(MaskEllipse::new().feather(6.0))
            .union(MaskBox::new(12.0))
            .intersect(MaskBand::new(0.7, 18.0))
            .subtract(MaskEllipse::new().feather(2.0)),
    );
    if composite {
        paint.composite = Some(Chain::from_boxes(vec![
            Box::new(Shadow::elevation(8.0).normal()) as Box<dyn Pass>,
        ]));
    }
    paint
}

/// Every operator a mask can combine with has to compile in the phase it lands in.
///
/// A mask is generated code inside a group whose uniform lanes are numbered by position, so the
/// two failure modes are a body that does not resolve and a stage reading the previous stage's
/// lanes. Naga catches the first; the lane order is pinned by
/// `a_mask_numbers_its_lanes_after_the_passes`.
#[test]
fn a_masked_paint_validates_in_the_phase_it_lands_in() {
    // No composite chain: the mask cuts the surface.
    test_support::validate(
        "masked surface",
        &compose_group()
            .paint(&masked(false))
            .phase(GroupPhase::Surface)
            .group(0)
            .fusion(Fusion::Fused)
            .call()
            .wgsl,
    );
    // A composite chain moves it to the composite, where the whole layer content is cut.
    test_support::validate(
        "masked composite",
        &compose_group()
            .paint(&masked(true))
            .phase(GroupPhase::Composite)
            .group(0)
            .fusion(Fusion::Fused)
            .call()
            .wgsl,
    );
    // And it must not leak into a phase it does not belong to.
    assert!(
        !compose_group()
            .paint(&masked(true))
            .phase(GroupPhase::Surface)
            .group(0)
            .fusion(Fusion::Fused)
            .call()
            .wgsl
            .contains("mask_cov"),
        "the mask was emitted in the surface phase of a paint whose composite owns it"
    );
}

/// A polygon stage compiles, and takes its own lane block.
///
/// Two corners per lane is the packing the stage writes and the shader reads back with `i / 2`, and
/// a concave outline — the star — is the case a winding test gets wrong and a crossing count does
/// not. Neither is visible to the type system, so the body has to be compiled here: naga is what
/// catches a lane read out of a `vec4`'s bounds or a loop bound the uniform cannot express.
#[test]
fn a_polygon_stage_validates_in_the_phase_it_lands_in() {
    let mut paint = card();
    paint.mask = Some(
        Mask::new(MaskPolygon::new([
            (50.0, 0.0),
            (64.0, 35.0),
            (100.0, 38.0),
            (72.0, 62.0),
            (80.0, 100.0),
            (50.0, 78.0),
            (20.0, 100.0),
            (28.0, 62.0),
            (0.0, 38.0),
            (36.0, 35.0),
        ]))
        .union(MaskPolygon::new([(0.0, 0.0), (100.0, 0.0), (50.0, 100.0)])),
    );
    test_support::validate(
        "masked polygon surface",
        &compose_group()
            .paint(&paint)
            .phase(GroupPhase::Surface)
            .group(0)
            .fusion(Fusion::Fused)
            .call()
            .wgsl,
    );
    // Each stage's struct is numbered after the phase's passes and after the stage before it, so a
    // mask carrying a polygon twice declares it twice rather than redefining one.
    let group = compose_group()
        .paint(&paint)
        .phase(GroupPhase::Surface)
        .group(0)
        .fusion(Fusion::Fused)
        .call();
    assert_eq!(
        group.wgsl.matches("struct PolygonUniforms_").count(),
        2,
        "two polygon stages, two numbered structs"
    );
}

/// A content cut lands in the composite, and the same paint's surface does not.
///
/// The pair is the thing that must never disagree: cutting in both phases squares the coverage, so a
/// half-transparent mask darkens at its edge, and cutting in neither is a mask that does nothing. The
/// tree says which; these are the two answers the composer takes.
#[test]
fn a_content_cut_lands_in_the_composite_only() {
    use crate::compose::compose_lane;
    use crate::compose::Lane;
    use riode_core::scene::command::MaskCut;

    let mut paint = card();
    paint.mask = Some(Mask::new(MaskPolygon::new([
        (50.0, 0.0),
        (100.0, 100.0),
        (0.0, 100.0),
    ])));
    let compose = |phase, cut| {
        compose_lane()
            .paint(&paint)
            .phase(phase)
            .group(0)
            .fusion(Fusion::Fused)
            .lane(Lane::One)
            .mask_cut(cut)
            .call()
            .wgsl
    };
    let content = compose(GroupPhase::Composite, MaskCut::Content);
    test_support::validate("content cut", &content);
    assert!(content.contains("mask_cov"), "the composite cuts the layer");
    let surface = compose(GroupPhase::Surface, MaskCut::Content);
    assert!(
        !surface.contains("mask_cov"),
        "and the surface it composites does not cut it a second time"
    );
    // The same paint told the other way is the in-pass shape a canvas draws.
    let in_pass = compose(GroupPhase::Surface, MaskCut::Surface);
    test_support::validate("surface cut", &in_pass);
    assert!(in_pass.contains("mask_cov"), "an in-pass node cuts its surface");
}

/// A stroke and an inset compile, and compose with the stages around them.
///
/// A stroke measures distance to a *segment* and an inset to a rect it synthesises from four
/// percentages; both are new bodies rather than new values, so naga is the only thing that can say
/// they resolve. Combining them with a polygon is the case a silhouette actually uses: a bubble is
/// an inset body plus a triangular tail.
#[test]
fn a_stroke_and_an_inset_validate_together() {
    let mut paint = card();
    paint.mask = Some(
        Mask::new(MaskInset::new([0.0, 0.0, 18.0, 0.0]).radius(15.0))
            .union(MaskPolygon::new([(50.0, 82.0), (24.0, 100.0), (24.0, 82.0)]))
            .intersect(MaskStroke::new(1.5, [(0.0, 100.0), (100.0, 0.0)])),
    );
    test_support::validate(
        "stroke and inset",
        &compose_group()
            .paint(&paint)
            .phase(GroupPhase::Surface)
            .group(0)
            .fusion(Fusion::Fused)
            .call()
            .wgsl,
    );
}

/// The lattice compiles, and it composes with a box the way a page would write one.
///
/// `dots` is the only stage whose body *rounds*: the nearest lattice point is one `round` per axis,
/// which is a builtin naga has to accept in the phase's dialect. Wrapping it in a box is not
/// decoration — a dot background is a card's fill cut to a lattice, and the pair is the only way to
/// see that two different bodies share one uniform block layout.
#[test]
fn a_lattice_validates_and_composes_with_a_box() {
    let mut paint = card();
    paint.mask = Some(Mask::new(MaskBox::relative(12.0)).intersect(
        MaskDots::new(8.0, 1.1).offset(-3.5, 2.25),
    ));
    test_support::validate(
        "lattice",
        &compose_group()
            .paint(&paint)
            .phase(GroupPhase::Surface)
            .group(0)
            .fusion(Fusion::Fused)
            .call()
            .wgsl,
    );
}

/// The mask's stage uniforms start where the phase's own passes stop.
///
/// Both sides are position-derived: [`compose_group`] numbers the lanes from the group's total
/// size, [`write_group_uniforms`] writes into the buffer at the offset the passes reached. A mask
/// stage reading a pass's lane, or leaving its own half-written, is silent in the type system —
/// so the two are checked against the bytes they actually produce.
#[test]
fn a_mask_numbers_its_lanes_after_the_passes() {
    use riode_core::foundation::Geo;

    let paint = masked(false);
    let group = compose_group()
        .paint(&paint)
        .phase(GroupPhase::Surface)
        .group(0)
        .fusion(Fusion::Fused)
        .call();
    let mask = paint.mask.as_ref().expect("the paint carries a mask");

    // The lane the shader reads its first stage from is the byte offset the host writes it to.
    let lane = super::super::masks::lane_offset(group.total_uniform_size, mask);
    let mut lanes = vec![0.0f32; group.total_uniform_size / 4];
    let written = write_group_uniforms()
        .paint(&paint)
        .phase(GroupPhase::Surface)
        .group(0)
        .geo(&Geo::default())
        .lanes(&mut lanes)
        .fusion(Fusion::Fused)
        .call();
    assert_eq!(
        written,
        group.total_uniform_size / 4,
        "the lanes written must fill the block the shader declares"
    );
    assert_eq!(
        lane * 16,
        group.total_uniform_size - super::super::masks::uniform_bytes(mask),
        "the mask's first lane must follow the passes' lanes"
    );
    // And the stage bodies must be numbered after the passes, not from zero again.
    let mask_body = group
        .wgsl
        .find("var mask_cov")
        .expect("a mask body was emitted");
    let authored = paint
        .surface
        .as_ref()
        .map_or(0, |chain| chain.passes().len());
    let calls = group.wgsl[..mask_body].matches("_apply(").count();
    assert!(
        calls >= authored,
        "the passes' calls must precede the mask body"
    );
}
