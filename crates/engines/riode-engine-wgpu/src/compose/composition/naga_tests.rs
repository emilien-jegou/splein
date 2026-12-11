// Responsibility: Validates the WGSL the composer emits for real paints, with a real compiler.

use super::imports::*;
use super::test_support::{self, compose_all, Probe};
use super::{compose_group, group_count, GroupPhase};
use riode_core::foundation::{BlendMode, Chain, LayerPaint, Pass};
use super::super::Fusion;

fn surface_of(passes: Vec<Probe>) -> LayerPaint {
    LayerPaint {
        surface: Some(Chain::from_boxes(
            passes.into_iter().map(|pass| Box::new(pass) as Box<dyn Pass>).collect(),
        )),
        ..LayerPaint::default()
    }
}

/// A rounded squircle with a fill and a rim: the shape of every card.
pub(super) fn card() -> LayerPaint {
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
    test_support::validate("card surface", &compose_group(&card(), GroupPhase::Surface, 0, Fusion::Fused).wgsl);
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
        &compose_group(&paint, GroupPhase::Composite, 0, Fusion::Fused).wgsl,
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
        &compose_group(&paint, GroupPhase::Composite, 0, Fusion::Fused).wgsl,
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
fn a_gamma_space_group_validates_and_wraps_once() {
    // No shape: a shape pass is linear, and mixing it in would close the group on the space
    // change rather than test the wrapper.
    let paint = LayerPaint {
        surface: Some(Chain::from_boxes(vec![
            Box::new(Probe::gamma()) as Box<dyn Pass>,
            Box::new(Probe::gamma()),
        ])),
        // A gamma group lands a real blend too, so the epilogue follows the decode.
        composite: Some(Chain::from_boxes(vec![
            Box::new(Probe::gamma()) as Box<dyn Pass>,
            Box::new(BlendMode::Screen),
        ])),
        ..LayerPaint::default()
    };
    assert_eq!(group_count(&paint, GroupPhase::Surface, Fusion::Fused), 1);
    let surface = compose_group(&paint, GroupPhase::Surface, 0, Fusion::Fused);
    assert_eq!(surface.wgsl.matches("= to_gamma_space(payload.color)").count(), 1);
    assert_eq!(surface.wgsl.matches("= to_linear_space(payload.color)").count(), 1);
    test_support::validate("gamma surface", &surface.wgsl);
    let composite = compose_group(&paint, GroupPhase::Composite, 0, Fusion::Fused);
    test_support::validate("gamma composite", &composite.wgsl);
}

#[test]
fn a_linear_group_carries_no_space_adaptation() {
    let paint = surface_of(vec![Probe::plain(), Probe::plain()]);
    let composed = compose_group(&paint, GroupPhase::Surface, 0, Fusion::Fused);
    assert!(!composed.wgsl.contains("to_gamma_space"));
}

#[test]
fn a_shape_only_paint_validates_in_all_three_phases() {
    let paint = LayerPaint {
        shape: Some(riode_core::foundation::ShapeContainer::new(Squircle::new(20.0))),
        ..LayerPaint::default()
    };
    for phase in [
        GroupPhase::Surface,
        GroupPhase::Overlay,
        GroupPhase::Composite,
    ] {
        test_support::validate(
            &format!("shape-only {phase:?}"),
            &compose_group(&paint, phase, 0, Fusion::Fused).wgsl,
        );
    }
}

#[test]
fn a_glass_card_validates_in_every_phase() {
    let paint = LayerPaint {
        shape: Some(Shape::superellipse(24.0, 4.0)),
        surface: Some(Chain::from_boxes(vec![
            Box::new(Fill::solid(0xFF8C00)) as Box<dyn Pass>
        ])),
        composite: Some(Chain::from_boxes(vec![
            Box::new(Glass::builder().frost(20.0).build())
                as Box<dyn Pass>,
        ])),
        ..LayerPaint::default()
    };
    for phase in [
        GroupPhase::Surface,
        GroupPhase::Overlay,
        GroupPhase::Composite,
    ] {
        test_support::validate(
            &format!("glass {phase:?}"),
            &compose_group(&paint, phase, 0, Fusion::Fused).wgsl,
        );
    }
}

/// The Verbatim backend is a different WGSL file, so validating the baseline bundle says nothing
/// about it — and it is the one whose edge ramp was rewritten when coverage moved into the
/// prelude.
#[test]
fn a_verbatim_glass_card_validates_in_every_phase() {
    let paint = LayerPaint {
        shape: Some(Shape::rounded(24.0)),
        composite: Some(Chain::from_boxes(vec![Box::new(
            Glass::builder()
                .backend(GlassBackend::Verbatim)
                .frost(20.0)
                .build(),
        ) as Box<dyn Pass>])),
        ..LayerPaint::default()
    };
    for phase in [
        GroupPhase::Surface,
        GroupPhase::Overlay,
        GroupPhase::Composite,
    ] {
        test_support::validate(
            &format!("verbatim glass {phase:?}"),
            &compose_group(&paint, phase, 0, Fusion::Fused).wgsl,
        );
    }
}

/// The invariant II.7.3 exists for: one edge decision, not one per primitive.
///
/// Every primitive used to carry its own ramp — `clamp(0.5 - dist, 0.0, 1.0)` in fill, stroke and
/// the shadow passes, `1.0 - smoothstep(-0.5, 0.5, d)` in the glass ports. Each was a one-device-
/// pixel edge that silently stopped being one the moment the field was measured in other units,
/// and there was no single place to fix that. Coverage now comes from the prelude's
/// `sdf_coverage`, so the composed module for any real paint must call it and must not contain a
/// hand-rolled ramp of its own.
#[test]
fn no_paint_ships_its_own_anti_aliasing_ramp() {
    let paints: Vec<(&str, LayerPaint)> = vec![
        ("filled card", card()),
        (
            "shadow",
            LayerPaint {
                shape: Some(Shape::rounded(18.0)),
                composite: Some(Chain::from_boxes(vec![Box::new(
                    Shadow::elevation(8.0).normal(),
                ) as Box<dyn Pass>])),
                ..LayerPaint::default()
            },
        ),
        (
            "baseline glass",
            LayerPaint {
                shape: Some(Shape::rounded(24.0)),
                composite: Some(Chain::from_boxes(vec![Box::new(
                    Glass::builder().frost(20.0).build(),
                ) as Box<dyn Pass>])),
                ..LayerPaint::default()
            },
        ),
        (
            "verbatim glass",
            LayerPaint {
                shape: Some(Shape::rounded(24.0)),
                composite: Some(Chain::from_boxes(vec![Box::new(
                    Glass::builder()
                        .backend(GlassBackend::Verbatim)
                        .frost(20.0)
                        .build(),
                ) as Box<dyn Pass>])),
                ..LayerPaint::default()
            },
        ),
    ];
    for (name, paint) in paints {
        for phase in [
            GroupPhase::Surface,
            GroupPhase::Overlay,
            GroupPhase::Composite,
        ] {
            let wgsl = compose_group(&paint, phase, 0, Fusion::Fused).wgsl;
            assert!(
                wgsl.contains("fn sdf_coverage("),
                "{name} {phase:?} must get the shared coverage facility"
            );
            assert!(
                !wgsl.contains("smoothstep(-0."),
                "{name} {phase:?} still ramps its own edge"
            );
            let without_prelude = wgsl.replace(super::edge_coverage::COVERAGE, "");
            assert_eq!(
                coverage_ramps(&without_prelude),
                0,
                "{name} {phase:?} computes a coverage ramp outside the prelude"
            );
        }
    }
}

/// How many coverage ramps a module carries: `clamp(0.5 - <distance>, 0.0, 1.0)`.
///
/// The discriminator is the shape, not the literal: a *distance* is one term, so the span up to
/// the clamp's first argument boundary contains no comma. A sheen or penumbra ramp over an
/// expression (`clamp(0.5 - dot(local, direction) / reach, 0.0, 1.0)`) has one and is not an edge —
/// which is exactly the distinction that was invisible while every primitive wrote its own
/// one-pixel ramp inline.
fn coverage_ramps(wgsl: &str) -> usize {
    const OPEN: &str = "clamp(0.5 - ";
    const CLOSE: &str = ", 0.0, 1.0)";
    let mut rest = wgsl;
    let mut found = 0;
    while let Some(at) = rest.find(OPEN) {
        rest = &rest[at + OPEN.len()..];
        let Some(end) = rest.find(CLOSE) else { break };
        if !rest[..end].contains(',') {
            found += 1;
        }
        rest = &rest[end..];
    }
    found
}
