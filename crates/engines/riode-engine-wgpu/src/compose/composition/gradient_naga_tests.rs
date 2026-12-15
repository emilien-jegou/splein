// Responsibility: Validates the WGSL the gradient pass emits, in every phase that can carry one.

use super::super::imports::*;
use super::super::test_support;
use super::super::Fusion;
use super::super::{compose_group, GroupPhase};
use riode_core::foundation::{Chain, LayerPaint};

/// A gradient that renders as a solid is worse than no gradient at all, because the call site looks
/// right. This project cannot see pixels, so the composed module is what gets checked: the stop
/// walk, the array materialisation and the `pass-uniforms` slot expansion are all shader text.
#[test]
fn a_gradient_validates_in_every_phase() {
    let paint = LayerPaint {
        surface: Some(Chain::collect([Gradient::linear(
            90.0,
            [(0.0, 0x101014), (0.5, 0x17171C), (1.0, 0x1C1C22)],
        )])),
        ..LayerPaint::default()
    };
    for phase in [
        GroupPhase::Surface,
        GroupPhase::Overlay,
        GroupPhase::Composite,
    ] {
        test_support::validate(
            &format!("gradient {phase:?}"),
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

/// Two gradients in one group is the case the per-pass struct renaming exists for: the same
/// `GradientUniforms` would otherwise be declared twice and the module would not build.
#[test]
fn two_gradients_in_one_group_do_not_collide() {
    let mixed = Chain::collect([
        Gradient::linear(0.0, [(0.0, 0x000000), (1.0, 0xFFFFFF)]),
        Gradient::linear(90.0, [(0.0, 0xFF0000), (1.0, 0x0000FF)]),
    ])
    .with_pass(Gradient::linear(45.0, [(0.0, 0x00FF00), (1.0, 0x000000)]));
    let paint = LayerPaint {
        surface: Some(mixed),
        ..LayerPaint::default()
    };
    test_support::validate(
        "three gradients",
        &compose_group()
            .paint(&paint)
            .phase(GroupPhase::Surface)
            .group(0)
            .fusion(Fusion::Fused)
            .call()
            .wgsl,
    );
}

/// The radial kind walks its own stage; the module must build with it, not
/// just with the linear one the stop walk was written for.
#[test]
fn a_radial_gradient_validates_in_every_phase() {
    let paint = LayerPaint {
        surface: Some(Chain::collect([Gradient::radial(
            64.0,
            (0.5, 0.25),
            [(0.0, 0x101014), (1.0, 0x1C1C22)],
        )])),
        ..LayerPaint::default()
    };
    for phase in [
        GroupPhase::Surface,
        GroupPhase::Overlay,
        GroupPhase::Composite,
    ] {
        test_support::validate(
            &format!("radial gradient {phase:?}"),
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
