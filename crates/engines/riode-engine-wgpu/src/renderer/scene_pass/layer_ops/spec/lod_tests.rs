// Responsibility: Pins the level a backdrop read names against the chain the frame builds.

use super::*;

/// The level the plan records is the level the chain is sized with.
///
/// `blur_lod` in the shader and `capture_level` here are the same derivation, and the chain is
/// the ceiling of it: a read that names level 3 in a chain of two levels would be a plan that
/// promises a texture the frame never built, so the two are pinned together rather than each
/// being checked against its own idea of the number.
#[test]
fn the_level_a_read_names_is_the_one_the_chain_is_sized_with() {
    use super::super::super::super::super::compose::GroupPhase;
    use riode_core::foundation::Chain;
    // Level 0 is the sharp copy: a radius below one doubling of the kernel reads it.
    assert_eq!(ScenePassExecutor::capture_level(0.0), 0.0);
    assert_eq!(
        ScenePassExecutor::capture_level(super::super::super::super::super::compose::CAPTURE_SIGMA),
        0.0
    );
    assert_eq!(
        ScenePassExecutor::capture_level(
            super::super::super::super::super::compose::CAPTURE_SIGMA * 2.0
        ),
        2.0,
        "one doubling of sigma above the kernel's own is one level past level 0"
    );
    for sigma in [1.0f32, 3.512, 7.0, 20.0, 64.0] {
        assert_eq!(
            ScenePassExecutor::backdrop_mips(1024, 760, sigma),
            ScenePassExecutor::capture_level(sigma).ceil() as u32,
            "the chain and the level it is built for disagree at sigma {sigma}"
        );
    }

    let content = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(320.0)
        .height(200.0)
        .build();
    let frosted = LayerPaint {
        composite: Some(Chain::from(riode_primitives::primitives::Blur::new(8.0))),
        ..LayerPaint::default()
    };
    let sigma = ScenePassExecutor::backdrop_sigma(&frosted, &content, 1.0);
    let composite =
        ScenePassExecutor::phase_lod(&frosted, GroupPhase::Composite, &content, 1.0, 1.0)
            .expect("a frost that samples the backdrop names a level");
    assert_eq!(
        composite.lod,
        ScenePassExecutor::capture_level(sigma),
        "the recorded level is the derivation, not a second rounding of it"
    );
    assert_eq!(
        ScenePassExecutor::backdrop_mips(1024, 760, sigma),
        composite.lod.ceil() as u32,
        "the read names a level the chain the frame builds actually has"
    );
    // The phase that draws no reader names nothing, which is what keeps a level live only while
    // something samples it.
    assert_eq!(
        ScenePassExecutor::phase_lod(&frosted, GroupPhase::Surface, &content, 1.0, 1.0),
        None
    );
    assert_eq!(
        ScenePassExecutor::phase_lod(
            &LayerPaint::default(),
            GroupPhase::Composite,
            &content,
            1.0,
            1.0
        ),
        None
    );
    // A capture on a coarser grid holds the same device radius one level lower.
    let coarse = ScenePassExecutor::phase_lod(&frosted, GroupPhase::Composite, &content, 1.0, 0.5)
        .expect("the same reader");
    assert_eq!(
        coarse.lod,
        ScenePassExecutor::capture_level(sigma * 0.5),
        "a half-resolution parent puts the same radius one level down, not one up"
    );
}

/// The chain the frame builds reaches every level a phase read names, underlay included.
///
/// `capture_mips` is sized from the per-phase reads, so this pins the contract on the two fns it
/// is made of: the sizing fold sees the underlay's sigma, and the depth that fold produces is the
/// ceiling of the widest `phase_lod` — the same numbers the plan records.
#[test]
fn the_chain_reaches_the_level_an_underlay_read_names() {
    use super::super::super::super::super::compose::GroupPhase;
    use riode_core::foundation::Chain;
    let content = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(320.0)
        .height(200.0)
        .build();
    // The only backdrop reader is the underlay. Before the sizing fold took it in, the chain was
    // sized at zero levels and the shader clamped the read to the sharp copy.
    let underlaid = LayerPaint {
        underlay: Some(Chain::from(riode_primitives::primitives::Blur::new(8.0))),
        ..LayerPaint::default()
    };
    let sigma = ScenePassExecutor::backdrop_sigma(&underlaid, &content, 1.0);
    assert!(
        sigma > 0.0,
        "an underlay blur takes part in the sizing fold"
    );
    let read = ScenePassExecutor::phase_lod(&underlaid, GroupPhase::Surface, &content, 1.0, 1.0)
        .expect("the underlay read names a level");
    assert_eq!(
        ScenePassExecutor::backdrop_mips(1024, 760, sigma),
        read.lod.ceil() as u32,
        "the chain is as deep as the underlay read"
    );
    // A paint whose widest reader is not the phase that reads it: the depth follows the widest.
    let mixed = LayerPaint {
        underlay: Some(Chain::from(riode_primitives::primitives::Blur::new(4.0))),
        composite: Some(Chain::from(riode_primitives::primitives::Blur::new(32.0))),
        ..LayerPaint::default()
    };
    let composite = ScenePassExecutor::phase_lod(&mixed, GroupPhase::Composite, &content, 1.0, 1.0)
        .expect("the composite read names a level");
    assert_eq!(
        ScenePassExecutor::backdrop_mips(
            1024,
            760,
            ScenePassExecutor::backdrop_sigma(&mixed, &content, 1.0)
        ),
        composite.lod.ceil() as u32,
        "the chain is as deep as the widest read, whichever phase declares it"
    );
}
