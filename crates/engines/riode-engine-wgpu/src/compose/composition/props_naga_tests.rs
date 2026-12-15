// Responsibility: Validates the composed WGSL the RSX-facing named props produce.

use super::super::imports::*;
use super::super::test_support;
use super::super::Fusion;
use super::super::{compose_group, GroupPhase};
use riode_core::dsl::ApplyGroupProp;
use riode_core::foundation::{Color, LayerPaint};
use riode_primitives::props::StrokeBottomProp;

/// A side rule is a band cut from the box's interior, and the only way to know its shader compiles
/// and reads the right lanes is to compose it: `params` writes the mask as a number, and a mask that
/// landed in the wrong lane paints nothing at all.
#[test]
fn a_side_rule_composes_over_the_box() {
    let mut paint = LayerPaint::default();
    StrokeBottomProp::new(1.0, Color::hex(0x33333A)).apply_group(&mut paint);
    assert!(
        paint.after_children.is_some(),
        "a rule is drawn over the box, not under it"
    );
    // Only the phase it lands in has passes: the others have an empty group list, which is the
    // composer saying "nothing to draw here" rather than something to validate.
    for fusion in [Fusion::Fused, Fusion::OnePerPass] {
        test_support::validate(
            &format!("side rule {fusion:?}"),
            &compose_group()
                .paint(&paint)
                .phase(GroupPhase::Overlay)
                .group(0)
                .fusion(fusion)
                .call()
                .wgsl,
        );
    }
}

/// `blur=8` and `outline=2` are the RSX names of two stages that already existed. What they add is a
/// *slot*, and a prop landing in the wrong slot is a shader that still composes and paints nothing —
/// which is the failure this file exists to catch, because nothing else can.
#[test]
fn the_named_props_reach_their_slots() {
    let mut paint = LayerPaint::default();
    BlurProp::new(8.0).apply_group(&mut paint);
    OutlineProp::new(2.0, Color::hex(0x0078D6), 2.0).apply_group(&mut paint);
    assert!(
        paint.composite.is_some(),
        "blur is a backdrop pass: composite"
    );
    assert!(
        paint.after_children.is_some(),
        "an outline is drawn over the box, not under it"
    );
    for phase in [
        GroupPhase::Surface,
        GroupPhase::Overlay,
        GroupPhase::Composite,
    ] {
        test_support::validate(
            &format!("named props {phase:?}"),
            &compose_group()
                .paint(&paint)
                .phase(phase)
                .group(0)
                .fusion(Fusion::Fused)
                .call()
                .wgsl,
        );
    }
}

/// Two of the same prop cannot be written on one element, but they can arrive from two sources — a
/// component's own `blur` and its caller's — so the chain appends and the composer renumbers.
#[test]
fn the_same_prop_twice_appends_rather_than_replacing() {
    let mut paint = LayerPaint::default();
    BlurProp::new(8.0).apply_group(&mut paint);
    BlurProp::new(2.0).apply_group(&mut paint);
    let chain = paint.composite.as_ref().expect("a composite chain");
    assert_eq!(chain.passes().len(), 2, "the second blur is appended");
    test_support::validate(
        "double blur",
        &compose_group()
            .paint(&paint)
            .phase(GroupPhase::Composite)
            .group(0)
            .fusion(Fusion::Fused)
            .call()
            .wgsl,
    );
}
