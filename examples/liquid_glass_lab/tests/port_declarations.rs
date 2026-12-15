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

use liquid_glass_lab::labs::{LabAndroid, LabGlassen, LabKit, LabMac26, LabMac27, LabScrollEdge};
use riode::foundation::{Approximation, Chain, Geo, LayerPaint, Pass, Space};
use riode_engine_wgpu::compose::{group_count, Fusion, GroupPhase};

/// A card-sized geometry, so a port that fits its reach to the shape reports what it means.
fn geo() -> Geo {
    Geo::new([200.0, 120.0], [24.0; 4], 0.0)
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
    // The orb samples its scene at exactly the position it asks for: its refraction *is* the
    // blur, so a sigma of zero is the reference, not a constant left behind.
    check("glassen", &LabGlassen::new(), false);
    check("kit", &LabKit::new(), true);
    check("rn26", &LabMac26::new(), true);
    check("rn27", &LabMac27::new(), true);
    // The variable blur *is* a pyramid read: its whole body is one `backdrop_blurred` call whose
    // sigma comes from the ramp, so it must declare a radius or the band is sharp.
    check("scroll_edge", &LabScrollEdge::new(), true);
}

/// Whether a body carries the sRGB transfer pair — decode **and** encode: `2.4` is the decode
/// exponent and `0.41666…` is `1/2.4`, the encode one. Both, because a port with only one of them
/// is not round-tripping anything.
fn carries_an_srgb_pair(body: &str) -> bool {
    body.contains("2.4") && body.contains("0.41666666666")
}

/// Whether a body reads a fixed pyramid level by name (`log2` of the capture size, i.e. the top
/// mip) rather than asking `backdrop_blurred` for a sigma. That is a level whose sigma is not the
/// one any tap asked for, which is exactly what `SubLevelTap` declares.
fn reads_a_fixed_level(body: &str) -> bool {
    body.contains("floor(log2(")
}

/// A shortcut taken silently and one taken deliberately look identical in the output, so the
/// declaration is checked against the source that would have to earn it — the same pairing
/// `every_body_that_encodes_says_so` holds over the shipped paints, applied to the four ports a
/// reference is transcribed into.
///
/// This is the test that would have caught A3 before a human read the shader: a port that adds an
/// sRGB pair (or starts reading a fixed level) without saying so fails here, and one that claims
/// an approximation its body no longer takes fails too.
#[test]
fn every_port_declares_the_approximations_its_body_takes() {
    for (name, pass) in [
        ("android", Box::new(LabAndroid::new()) as Box<dyn Pass>),
        ("glassen", Box::new(LabGlassen::new())),
        ("kit", Box::new(LabKit::new())),
        ("rn26", Box::new(LabMac26::new())),
        ("rn27", Box::new(LabMac27::new())),
        ("scroll_edge", Box::new(LabScrollEdge::new())),
    ] {
        let declared = pass.approximations();
        assert_eq!(
            carries_an_srgb_pair(pass.body()),
            declared.contains(&Approximation::EncodedBody),
            "{name}: a body that encodes to gamma must declare `EncodedBody`, and a body that \
             does not must not claim it"
        );
        assert_eq!(
            reads_a_fixed_level(pass.body()),
            declared.contains(&Approximation::SubLevelTap),
            "{name}: a body that names a pyramid level must declare `SubLevelTap`"
        );
        // And the declaration reaches the trace: a group prints what its passes admit to, so a
        // silent shortcut is a *visible* one on the frame line.
        let composed = riode_engine_wgpu::compose::compose_group()
            .paint(&paint(pass))
            .phase(GroupPhase::Composite)
            .group(0)
            .fusion(Fusion::Fused)
            .call();
        assert!(
            composed.declaration().contains("encoded-body")
                == declared.contains(&Approximation::EncodedBody),
            "{name}: the composed group declares what its passes declared: {}",
            composed.declaration()
        );
    }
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
