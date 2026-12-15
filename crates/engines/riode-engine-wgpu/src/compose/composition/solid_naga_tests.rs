// Responsibility: Validates the WGSL the engine's own solid pass emits, in every phase that can carry one.

use super::super::imports::*;
use super::super::test_support;
use super::super::Fusion;
use super::super::{compose_group, GroupPhase};
use riode_core::foundation::{default_selection_fill, Chain, LayerPaint, Solid};

/// The engine's default selection band is the one material that must never fail to build: it exists
/// precisely for callers who authored nothing, so a wrong field name in it is a selection that is
/// silently invisible and a caller with nothing to compare against. This project cannot see pixels,
/// so it validates the composed module instead.
#[test]
fn the_default_selection_band_validates_in_every_phase() {
    let paint = LayerPaint {
        surface: Some(default_selection_fill()),
        ..LayerPaint::default()
    };
    for phase in [
        GroupPhase::Surface,
        GroupPhase::Overlay,
        GroupPhase::Composite,
    ] {
        test_support::validate(
            &format!("default band {phase:?}"),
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

/// And composed beside a real stage, which is how a selection actually paints: the band's material
/// from `riode-core`, then the app's own outline on top.
#[test]
fn the_default_band_composes_with_a_primitive_stage() {
    let mixed = Chain::collect([Solid::new(0xFF0000)]).with_pass(Stroke::new(1.0, 0xFFFFFF));
    let paint = LayerPaint {
        after_children: Some(mixed),
        ..LayerPaint::default()
    };
    for phase in [GroupPhase::Surface, GroupPhase::Overlay] {
        test_support::validate(
            &format!("default band plus edge {phase:?}"),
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
