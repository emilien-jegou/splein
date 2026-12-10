// Responsibility: Validates the module a batched draw uses — one quad, N elements, addressed by
// instance index.

use super::super::imports::*;
use riode::foundation::LayerPaint;
use super::super::naga_tests::card;
use super::super::test_support;
use super::super::{compose_group, compose_lane, Fusion, GroupPhase, Lane};

/// The payload stride a batch stages into: the ring's alignment, which is what
/// `renderer/buffers/uniforms.rs::alloc_uniform_offset` hands out and what the shader pads its
/// `ParamSlot` out to.
fn batch_stride(total_uniform_size: usize) -> u32 {
    u32::try_from(total_uniform_size.max(16).div_ceil(256) * 256).expect("a stride a u32 can hold")
}

/// The lane R22's draw uses: geometry and payload read out of ring slots by instance index.
///
/// This is the gate the item was rewritten to have. The change is a *shader* change — the planner
/// already groups — so what has to be proved without a device is that the module the composer emits
/// for a batch is a module a compiler accepts: the storage array's element stride, the flat varying
/// carrying the instance index where a fragment shader cannot read a vertex builtin, and the
/// accessor every pass call goes through all have to line up, and a mistake in any of them is a
/// shader that never compiles.
#[test]
fn a_batched_surface_card_validates() {
    let paint = card();
    let single = compose_group(&paint, GroupPhase::Surface, 0, Fusion::Fused);
    let batched = compose_lane(
        &paint,
        GroupPhase::Surface,
        0,
        Fusion::Fused,
        Lane::Instances {
            stride: batch_stride(single.total_uniform_size),
        },
    );
    test_support::validate("batched card surface", &batched.wgsl);
    assert!(batched.lane.is_instanced());
    for needle in [
        "@builtin(instance_index)",
        "array<GeoSlot>",
        "array<ParamSlot>",
        "inst_params[instance].data[",
        // The fragment stage's half: it cannot read `instance_index`, so the index and the box
        // both arrive through the flat varying it was handed.
        "geo = inst_geo[instance].geometry;",
    ] {
        assert!(
            batched.wgsl.contains(needle),
            "a batched module does not carry `{needle}`:\n{}",
            batched.wgsl
        );
    }
    // The block a single draw binds is not in it: a module that still declared `uniforms` would be
    // reading one slot for every instance.
    assert!(
        !batched.wgsl.contains("var<uniform> uniforms"),
        "a batched module still declares the per-draw uniform block"
    );
}

/// A group with no payload at all: the array is declared only when there is something to put in it,
/// and the box still has to arrive per instance.
#[test]
fn a_batched_group_with_no_payload_validates() {
    let paint = LayerPaint::default();
    let batched = compose_lane(
        &paint,
        GroupPhase::Surface,
        0,
        Fusion::Fused,
        Lane::Instances { stride: 256 },
    );
    assert_eq!(batched.total_uniform_size, 0, "this probe assumed no payload");
    test_support::validate("batched empty surface", &batched.wgsl);
}
