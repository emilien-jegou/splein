// Responsibility: Pins the layer geometry rules and the resolution decision they serve.

use super::*;

/// The chain has to reach the radius a pass declares, and stop at the capture's limit.
///
/// It used to be sized by the *layer region* while the snapshot texture kept surface
/// dimensions, so a small card on a large surface allocated its chain from the card and
/// `blur_lod` quietly saturated at whatever the card's halving limit was.
#[test]
fn the_chain_reaches_the_declared_radius() {
    // Nothing asked for: level 0 only.
    assert_eq!(ScenePassExecutor::backdrop_mips(1024, 760, 0.0), 0);
    assert_eq!(
        ScenePassExecutor::backdrop_mips(1024, 760, riode_primitives::CAPTURE_SIGMA),
        0
    );
    // `frost: 20` at dpr 1 is sigma 7: level 1 + log2(7 / 3.95) = 1.83, so two levels.
    assert_eq!(ScenePassExecutor::backdrop_mips(1024, 760, 7.0), 2);
    // More radius never means fewer levels.
    let mut last = 0;
    for sigma in [2.0f32, 4.0, 7.0, 16.0, 32.0, 64.0, 128.0] {
        let mips = ScenePassExecutor::backdrop_mips(1024, 760, sigma);
        assert!(mips >= last, "sigma {sigma} asked for {mips} levels after {last}");
        last = mips;
    }
    // A small card on a big surface is no longer the constraint.
    assert!(
        ScenePassExecutor::backdrop_mips(1024, 760, 400.0)
            > crate::renderer::layers::max_mips(60, 60),
        "a 60 px region capped the chain of a 1024 px capture"
    );
    // And the capture's own halving limit caps it.
    assert_eq!(
        ScenePassExecutor::backdrop_mips(4, 4, 1e6),
        crate::renderer::layers::max_mips(4, 4)
    );
}

/// A declared resolution sizes the target and only reaches the plain composite.
///
/// The decision is a refusal with a reason, not a silent clamp: a composite chain samples its
/// content from inside its own pass, in that pass's coordinate space, so shrinking the target
/// under it would change what the chain reads rather than how finely it is stored.
#[test]
fn a_resolution_is_honored_only_where_the_composite_can_reconstruct_it() {
    use riode::foundation::Chain;
    use riode_primitives::effects::Opacity;
    let region = ResolvedRect::new(10.0, 20.0, 100.0, 50.0);
    let plain = LayerPaint {
        resolution: 0.5,
        ..LayerPaint::default()
    };
    assert_eq!(
        ScenePassExecutor::layer_resolution(&plain, &region, false),
        0.5,
        "a plain composite states its filter, so the node may declare its own resolution"
    );
    let chained = LayerPaint {
        composite: Some(Chain::from(Opacity::new(0.5))),
        ..plain.clone()
    };
    assert_eq!(
        ScenePassExecutor::layer_resolution(&chained, &region, false),
        1.0,
        "a composite chain still assumes one texel per device pixel"
    );
    // An unspecified resolution is device resolution, however the field was left.
    assert_eq!(
        ScenePassExecutor::layer_resolution(&LayerPaint::default(), &region, false),
        1.0
    );
    // A layer holding another layer cannot be scaled under it either: the child's backdrop
    // snapshot is a copy, and a copy does not resample.
    assert_eq!(
        ScenePassExecutor::layer_resolution(&plain, &region, true),
        1.0
    );
    // A backdrop reader samples a surface-sized capture in absolute device px, and its
    // snapshot is a copy out of the parent.
    let reader = LayerPaint {
        surface: Some(Chain::from(riode_primitives::primitives::Blur::new(8.0))),
        ..plain.clone()
    };
    assert_eq!(
        ScenePassExecutor::layer_resolution(&reader, &region, false),
        1.0
    );

    // Above device resolution is honoured up to twice, where the composite's box spans the
    // footprint, and refused past it rather than averaged over a narrower one.
    let supersampled = LayerPaint {
        resolution: 2.0,
        ..LayerPaint::default()
    };
    assert_eq!(
        ScenePassExecutor::layer_resolution(&supersampled, &region, false),
        2.0,
        "a 2x node still has a box filter that spans its footprint"
    );
    let too_fine = LayerPaint {
        resolution: 2.5,
        ..LayerPaint::default()
    };
    assert_eq!(
        ScenePassExecutor::layer_resolution(&too_fine, &region, false),
        1.0,
        "2.5x was honoured without a box that reaches past three texels per axis"
    );

    // The target, not only the decision: half the texels over the same device rect.
    let target = ScenePassExecutor::layer_target(&region, true, 1024, 760, 0.5);
    assert_eq!((target.width, target.height), (50, 25));
    assert_eq!((target.device_width, target.device_height), (100.0, 50.0));
    assert_eq!(target.resolution(), 0.5);
    let supersampled = ScenePassExecutor::layer_target(&region, true, 1024, 760, 2.0);
    assert_eq!((supersampled.width, supersampled.height), (200, 100));
    assert_eq!(
        (supersampled.device_width, supersampled.device_height),
        (100.0, 50.0)
    );
    let native = ScenePassExecutor::layer_target(&region, true, 1024, 760, 1.0);
    assert_eq!((native.width, native.height), (100, 50));
    assert!(!native.is_scaled(), "1:1 must not be a scaled target");
}

/// A retained slot must be sized like the target it was copied out of.
///
/// These were rounded by different rules — the target ceils its far edge, the retained slot
/// truncated its width — so a fractional card was copied from a target one column wider than
/// the texture it was stored in, and the missing column came and went as the card's fractional
/// part swept. A one-pixel flicker on a sliding panel, from two roundings of one rect.
#[test]
fn a_retained_slot_is_sized_like_the_target_it_copies() {
    for geometry in [
        (214.7, 12.25, 215.8, 146.4),
        (0.0, 0.0, 100.0, 50.0),
        (10.4, 20.4, 0.4, 0.4),
        (827.8, 199.944, 182.8, 168.0),
    ] {
        let region = ResolvedRect::new(geometry.0, geometry.1, geometry.2, geometry.3);
        let target = ScenePassExecutor::layer_target(&region, true, 1024, 760, 1.0);
        assert_eq!(
            retained_extent(&region),
            (target.width, target.height),
            "region {region:?} is stored at a different size than it is rendered into"
        );
    }
}
