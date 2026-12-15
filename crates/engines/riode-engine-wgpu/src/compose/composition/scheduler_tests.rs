// Responsibility: Pins the fusion partition and the per-group modules the runner draws.

use super::test_support::{composite, surface, Probe};
use super::Fusion;
use super::{accumulated_group, capture_group, compose_group, group_count, GroupInput, GroupPhase};
use riode_core::foundation::{BlendMode, LayerPaint};

#[test]
fn passes_that_need_nothing_fuse_into_one_group() {
    let paint = surface(vec![Probe::plain(), Probe::plain(), Probe::plain()]);
    assert_eq!(group_count(&paint, GroupPhase::Surface, Fusion::Fused), 1);
    let group = compose_group()
        .paint(&paint)
        .phase(GroupPhase::Surface)
        .group(0)
        .fusion(Fusion::Fused)
        .call();
    assert_eq!(group.input, GroupInput::Base);
    assert!(!group.wgsl.contains("accumulated_tex"));
}

#[test]
fn isolate_closes_the_group_before_it() {
    let paint = surface(vec![Probe::plain(), Probe::isolate(), Probe::plain()]);
    assert_eq!(group_count(&paint, GroupPhase::Surface, Fusion::Fused), 2);
    let first = compose_group()
        .paint(&paint)
        .phase(GroupPhase::Surface)
        .group(0)
        .fusion(Fusion::Fused)
        .call();
    let second = compose_group()
        .paint(&paint)
        .phase(GroupPhase::Surface)
        .group(1)
        .fusion(Fusion::Fused)
        .call();
    assert_eq!(first.input, GroupInput::Base);
    assert_eq!(second.input, GroupInput::Accumulated);
    // The second group reads the first group's output in the group after its uniforms.
    let expected = accumulated_group(second.total_uniform_size, second.needs_capture);
    assert!(
        second.wgsl.contains(&format!(
            "@group({expected}) @binding(0) var accumulated_tex"
        )),
        "accumulated must be bound at group {expected}:\n{}",
        second.wgsl
    );
    // A group that is not the chain's last does not land a blend: it *is* the accumulation.
    assert_eq!(first.landing, BlendMode::Normal);
}

#[test]
fn content_splits_surface_but_not_composite() {
    let passes = || vec![Probe::plain(), Probe::content()];
    assert_eq!(
        group_count(&surface(passes()), GroupPhase::Surface, Fusion::Fused),
        2
    );
    // The composite phase already binds the layer's content for every group.
    assert_eq!(
        group_count(&composite(passes()), GroupPhase::Composite, Fusion::Fused),
        1
    );
}

#[test]
fn a_space_change_closes_the_group() {
    let paint = surface(vec![Probe::plain(), Probe::gamma()]);
    assert_eq!(group_count(&paint, GroupPhase::Surface, Fusion::Fused), 2);
}

#[test]
fn only_the_last_group_lands_the_chains_blend() {
    let paint = composite(vec![
        Probe::plain(),
        Probe::isolate(),
        Probe::landing(BlendMode::Multiply),
    ]);
    assert_eq!(group_count(&paint, GroupPhase::Composite, Fusion::Fused), 2);
    assert_eq!(
        compose_group()
            .paint(&paint)
            .phase(GroupPhase::Composite)
            .group(0)
            .fusion(Fusion::Fused)
            .call()
            .landing,
        BlendMode::Normal
    );
    assert_eq!(
        compose_group()
            .paint(&paint)
            .phase(GroupPhase::Composite)
            .group(1)
            .fusion(Fusion::Fused)
            .call()
            .landing,
        BlendMode::Multiply
    );
}

#[test]
fn an_empty_phase_is_one_empty_group() {
    let paint = LayerPaint::default();
    assert_eq!(group_count(&paint, GroupPhase::Surface, Fusion::Fused), 1);
    assert_eq!(
        compose_group()
            .paint(&paint)
            .phase(GroupPhase::Surface)
            .group(0)
            .fusion(Fusion::Fused)
            .call()
            .total_uniform_size,
        0
    );
}

#[test]
fn capture_group_follows_the_uniform_block() {
    // Every group in these tests declares 16 bytes of uniforms, so the capture takes group 2.
    assert_eq!(capture_group(16), 2);
    assert_eq!(capture_group(0), 1);
    assert_eq!(accumulated_group(16, true), 3);
    assert_eq!(accumulated_group(16, false), 2);
}
