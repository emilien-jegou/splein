// Responsibility: Validates emitted WGSL for glass and shape coverage cases.

use super::*;

#[test]
fn a_glass_card_validates_in_every_phase() {
    let paint = LayerPaint {
        shape: Some(Shape::superellipse(24.0, 4.0)),
        surface: Some(Chain::from_boxes(vec![
            Box::new(Fill::solid(0xFF8C00)) as Box<dyn Pass>
        ])),
        composite: Some(Chain::from_boxes(vec![
            Box::new(Glass::builder().frost(20.0).build()) as Box<dyn Pass>,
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
                composite: Some(Chain::from_boxes(vec![
                    Box::new(Shadow::elevation(8.0).normal()) as Box<dyn Pass>,
                ])),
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
            let wgsl = compose_group()
                .paint(&paint)
                .phase(phase)
                .group(0)
                .fusion(Fusion::Fused)
                .call()
                .wgsl;
            assert!(
                wgsl.contains("fn sdf_coverage("),
                "{name} {phase:?} must get the shared coverage facility"
            );
            assert!(
                !wgsl.contains("smoothstep(-0."),
                "{name} {phase:?} still ramps its own edge"
            );
            let without_prelude = wgsl.replace(super::super::edge_coverage::COVERAGE, "");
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
