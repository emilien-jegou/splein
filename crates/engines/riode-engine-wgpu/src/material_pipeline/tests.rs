// Responsibility: The pipeline cache's own probes: what a signature has to name, and what a key has
// to keep apart.

use super::*;
use riode_core::foundation::{Chain, Geo, LayerPaint, Pass};

struct TestStage(&'static str, usize);

impl Pass for TestStage {
    fn body(&self) -> &'static str {
        self.0
    }
    fn param_lanes(&self) -> usize {
        self.1
    }
    fn params(&self, _geo: &Geo, _buffer: &mut [f32]) {}
}

fn paint(source: &'static str) -> LayerPaint {
    LayerPaint {
        surface: Some(Chain::collect([TestStage(source, 0)])),
        ..LayerPaint::default()
    }
}

#[test]
fn equal_stage_code_shares_one_composition_across_allocations() {
    let mut cache = MaterialPipelineCache::default();
    let (sig_a, shader_a) = cache.compose(&paint("%shared%"), GroupPhase::Surface, 0, Fusion::Fused, Lane::One, riode_core::scene::command::MaskCut::Surface);
    let (sig_b, shader_b) = cache.compose(&paint("%shared%"), GroupPhase::Surface, 0, Fusion::Fused, Lane::One, riode_core::scene::command::MaskCut::Surface);
    assert_eq!(sig_a, sig_b);
    assert!(
        Arc::ptr_eq(&shader_a, &shader_b),
        "same stage code must reuse the composed shader"
    );
}

/// A stage's declared space is emitted into the module as gamma wrapping, so it is part of the
/// signature — or two paints differing only there would share one module.
///
/// This is the fact the two hand-written enumerations disagreed on: the chunk key hashed body,
/// lanes, needs and blend, and so did this one, and `compose_group` reads a fifth (`space`) when
/// it decides whether to wrap the module. Both now ask `foundation::hash_descriptor`.
#[test]
fn a_declared_space_reaches_the_signature() {
    struct Gamma(&'static str);
    impl Pass for Gamma {
        fn body(&self) -> &'static str {
            self.0
        }
        fn param_lanes(&self) -> usize {
            0
        }
        fn params(&self, _geo: &Geo, _buffer: &mut [f32]) {}
        fn space(&self) -> riode_core::foundation::Space {
            riode_core::foundation::Space::Gamma
        }
    }
    let linear = paint("%same%");
    let mut gamma = paint("%same%");
    gamma.surface = Some(Chain::collect([Gamma("%same%")]));
    assert_ne!(
        composition_signature(&linear, GroupPhase::Surface, 0, Fusion::Fused, Lane::One, riode_core::scene::command::MaskCut::Surface),
        composition_signature(&gamma, GroupPhase::Surface, 0, Fusion::Fused, Lane::One, riode_core::scene::command::MaskCut::Surface),
        "a module wrapped in gamma reused the linear one"
    );
}

/// A batched module is different code for the same passes, so it is a different signature —
/// which is also a different pipeline, since every key in this cache is a signature. A cache
/// that answered one lane's module for the other's draw would hand a compiled pipeline a
/// bind group layout it was not built against.
#[test]
fn the_lane_reaches_the_signature() {
    let paint = paint("%lane%");
    assert_ne!(
        composition_signature(&paint, GroupPhase::Surface, 0, Fusion::Fused, Lane::One, riode_core::scene::command::MaskCut::Surface),
        composition_signature(
            &paint,
            GroupPhase::Surface,
            0,
            Fusion::Fused,
            Lane::Instances,
            riode_core::scene::command::MaskCut::Surface
        ),
        "a batched module reused the single-element one"
    );
}

#[test]
fn different_stage_code_gets_a_distinct_signature() {
    let first = paint("%one%");
    let second = paint("%two%");
    assert_ne!(
        composition_signature(&first, GroupPhase::Surface, 0, Fusion::Fused, Lane::One, riode_core::scene::command::MaskCut::Surface),
        composition_signature(&second, GroupPhase::Surface, 0, Fusion::Fused, Lane::One, riode_core::scene::command::MaskCut::Surface)
    );
}
