// Responsibility: Validates the WGSL the composer emits for real paints, with a real compiler.

use super::imports::*;
use super::test_support::{self, compose_all, Probe};
use super::{compose_group, GroupPhase};
use riode::foundation::{BlendMode, Chain, LayerPaint, Pass};

/// A rounded squircle with a fill and a rim: the shape of every card.
fn card() -> LayerPaint {
    let mut paint = LayerPaint {
        shape: Some(Shape::superellipse(24.0, 4.0)),
        ..LayerPaint::default()
    };
    paint.surface = Some(Chain::from_boxes(vec![
        Box::new(Fill::solid(0xFF8C00)) as Box<dyn Pass>,
        Box::new(Stroke::new(1.5, 0xFFFFFF)),
    ]));
    paint
}

#[test]
fn a_fused_surface_card_validates() {
    test_support::validate("card surface", &compose_group(&card(), GroupPhase::Surface, 0).wgsl);
}

#[test]
fn a_composite_with_a_shadow_validates() {
    let paint = LayerPaint {
        shape: Some(Shape::rounded(18.0)),
        composite: Some(Chain::from_boxes(vec![Box::new(Shadow::elevation(8.0).normal())])),
        ..LayerPaint::default()
    };
    test_support::validate(
        "shadow composite",
        &compose_group(&paint, GroupPhase::Composite, 0).wgsl,
    );
}

#[test]
fn a_composite_landing_a_blend_validates() {
    let paint = LayerPaint {
        shape: Some(Shape::rounded(18.0)),
        composite: Some(Chain::from_boxes(vec![
            Box::new(Shadow::elevation(6.0)) as Box<dyn Pass>,
            Box::new(BlendMode::Multiply),
        ])),
        ..LayerPaint::default()
    };
    test_support::validate(
        "multiply composite",
        &compose_group(&paint, GroupPhase::Composite, 0).wgsl,
    );
}

#[test]
fn every_group_of_a_split_chain_validates() {
    // A split chain is the case a single module never exercised: the second group samples the
    // first one's output, so its bindings and its prologue have to agree about that texture.
    let paint = LayerPaint {
        shape: Some(Shape::rounded(12.0)),
        surface: Some(Chain::from_boxes(
            vec![
                Box::new(Fill::solid(0xFFFFFF)) as Box<dyn Pass>,
                Box::new(Probe::isolate()),
                Box::new(Fill::solid(0x101010)),
            ],
        )),
        ..LayerPaint::default()
    };
    let groups = compose_all(&paint, GroupPhase::Surface);
    assert_eq!(groups.len(), 2);
    for (index, wgsl) in groups.iter().enumerate() {
        test_support::validate(&format!("split surface group {index}"), wgsl);
    }
}

#[test]
fn a_shape_only_paint_validates_in_all_three_phases() {
    let paint = LayerPaint {
        shape: Some(riode::foundation::ShapeContainer::new(Squircle::new(20.0))),
        ..LayerPaint::default()
    };
    for phase in [
        GroupPhase::Surface,
        GroupPhase::Overlay,
        GroupPhase::Composite,
    ] {
        test_support::validate(
            &format!("shape-only {phase:?}"),
            &compose_group(&paint, phase, 0).wgsl,
        );
    }
}
