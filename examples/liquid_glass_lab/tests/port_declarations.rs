// Responsibility: Asserts the real ports' declared contract, rather than a model of it.

//! `pass_lists.rs` builds §3's rows as `SpecPass` doubles, which means it checks the scheduler
//! against a description of the ports and not against the ports. This file closes the half of
//! that gap which needs no GPU: it reads each lab's own `Pass` declaration and asserts the
//! properties §3 requires of a converted reference.
//!
//! The three that matter are the ones that fail silently:
//!
//! - a port that its reference blurs must declare a **radius**. `backdrop_blurred(uv, sigma)` with
//!   a sigma of zero reads the sharp capture, so a port whose constant was left at zero draws a
//!   lens with no frost and nothing fails -- the frost grid's class of bug. Android's lab is the
//!   one exception and states it: its reference documents `blurRadiusDp == 0` as the case where
//!   `vibrancy()` fuses into the lens, so zero is the configuration being demonstrated, not a
//!   constant someone forgot;
//! - a port that samples *outside* its box must declare an **inset**, or the capture stops at the
//!   box and the rim reads the snapshot's margin;
//! - a port whose body is written in linear light must say `Space::Linear`. §3's `space` column
//!   describes the *reference's* maths (Kit's `srgbToLch`, RN's grades); the ports decode once
//!   themselves, so declaring `Gamma` would make the composer wrap an already-linear body and
//!   adapt it twice.

use liquid_glass_lab::labs::{LabAndroid, LabKit, LabMac26, LabMac27};
use riode::foundation::{Chain, Geo, LayerPaint, Pass, Space};
use riode_primitives::{group_count, GroupPhase};
use riode_primitives::Fusion;

/// A card-sized geometry, so a port that fits its reach to the shape reports what it means.
fn geo() -> Geo {
    Geo::new(200.0, 120.0, [24.0; 4], 0.0)
}

fn paint(pass: Box<dyn Pass>) -> LayerPaint {
    LayerPaint {
        composite: Some(Chain::from_boxes(vec![pass])),
        ..LayerPaint::default()
    }
}

fn widest(outsets: riode::foundation::Outsets) -> f32 {
    outsets
        .left
        .max(outsets.top)
        .max(outsets.right)
        .max(outsets.bottom)
}

fn check(name: &str, pass: &dyn Pass, blurs: bool) {
    let geo = geo();
    assert!(
        pass.needs().backdrop.is_some(),
        "{name}: every port here samples the capture, so it must declare `Needs::backdrop`"
    );
    if blurs {
        assert!(
            pass.backdrop_sigma(&geo) > 0.0,
            "{name}: declares a backdrop read but asks for no blur -- `backdrop_blurred(uv, 0.0)` \
             reads the sharp capture, which is a lens without frost and a test that passes"
        );
    }
    assert!(
        widest(pass.reach(&geo).inset) > 0.0,
        "{name}: samples the backdrop but declares no sampling inset, so its capture stops at \
         the node box"
    );
    assert_eq!(
        pass.space(),
        Space::Linear,
        "{name}: the port decodes once in its own body, so the composer must not also wrap it"
    );
}

#[test]
fn every_port_declares_the_contract_its_reference_needs() {
    // `blurs` is the reference's own claim: three of the four frost their panel, and Android's
    // lab demonstrates the `blurRadiusDp == 0` path where its vibrancy stage fuses into the lens.
    check("android", &LabAndroid::new(), false);
    check("kit", &LabKit::new(), true);
    check("rn26", &LabMac26::new(), true);
    check("rn27", &LabMac27::new(), true);
}

/// One pass, one draw: the four ports are single composite passes now, and the scheduler is what
/// says so. §3's per-reference pass *lists* are pinned separately in `pass_lists.rs`; what this
/// asserts is that the shipped ports are the ones that fuse into one group, not the doubles.
#[test]
fn each_shipped_port_fuses_into_one_draw() {
    for (name, paint) in [
        ("android", paint(Box::new(LabAndroid::new()))),
        ("kit", paint(Box::new(LabKit::new()))),
        ("rn26", paint(Box::new(LabMac26::new()))),
        ("rn27", paint(Box::new(LabMac27::new()))),
    ] {
        assert_eq!(
            group_count(&paint, GroupPhase::Composite, Fusion::Fused),
            1,
            "{name}: one composite pass is one draw; a second group means a boundary nothing \
             asked for"
        );
    }
}
