// Responsibility: Validates the WGSL a floating outline emits, in every phase that can carry one.

use super::super::imports::*;
use super::super::test_support;
use super::super::Fusion;
use super::super::{compose_group, GroupPhase};
use riode_core::foundation::{Chain, LayerPaint, Pass};

/// A focus ring is an edge hairline plus an outline floating a gap outside the box. It is also the
/// one pass that resolves its own silhouette against `geo.content_*` instead of the coverage
/// region, so a wrong field name is a shader that never builds — and this project cannot see it.
#[test]
fn an_outset_ring_validates_in_every_phase() {
    let paint = LayerPaint {
        shape: Some(Shape::rounded(10.0)),
        after_children: Some(Chain::from_boxes(vec![
            Box::new(Stroke::new(1.0, 0xFFFFFF)) as Box<dyn Pass>,
            Box::new(OutsetStroke::new(2.0, 0x0078D6, 2.0).radius(10.0)),
        ])),
        ..LayerPaint::default()
    };
    for phase in [
        GroupPhase::Surface,
        GroupPhase::Overlay,
        GroupPhase::Composite,
    ] {
        test_support::validate(
            &format!("outset ring {phase:?}"),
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

/// Two rings in one chain is the case the composer's per-pass numbering exists for: the uniform
/// struct and the entry point are renamed per index, and a shared name is a duplicate definition.
#[test]
fn two_floating_rings_in_one_chain_validate() {
    let paint = LayerPaint {
        after_children: Some(Chain::from_boxes(vec![
            Box::new(OutsetStroke::new(2.0, 0x0078D6, 2.0)) as Box<dyn Pass>,
            Box::new(OutsetStroke::new(1.0, 0xFFFFFF, 0.0)),
        ])),
        ..LayerPaint::default()
    };
    for phase in [GroupPhase::Surface, GroupPhase::Overlay] {
        test_support::validate(
            &format!("double ring {phase:?}"),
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
