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
