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

/// A coarse capture reaches the same device radius in fewer levels, not in more.
///
/// `backdrop_mips` is stated in capture texels, so the caller converts: a capture under a parent
/// at half resolution holds a level every *two* device pixels, and the level a device radius
/// lands on is one lower. Converting the sigma and not the level, or neither, is what would
/// silently widen every blur under a resolved parent.
#[test]
fn a_coarse_capture_reaches_the_same_radius_in_fewer_levels() {
    for sigma in [8.0f32, 16.0, 32.0] {
        let native = ScenePassExecutor::backdrop_mips(1024, 760, sigma);
        let half = ScenePassExecutor::backdrop_mips(1024, 760, sigma * 0.5);
        assert_eq!(
            half,
            native - 1,
            "sigma {sigma} device px needs {native} levels at one texel per pixel and {half} at \
             half: a capture on a coarser grid halves the levels, it does not add one"
        );
    }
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
        ScenePassExecutor::layer_resolution(&plain, &region, true),
        0.5,
        "a plain composite states its filter, so the node may declare its own resolution"
    );
    let chained = LayerPaint {
        composite: Some(Chain::from(Opacity::new(0.5))),
        ..plain.clone()
    };
    assert_eq!(
        ScenePassExecutor::layer_resolution(&chained, &region, true),
        1.0,
        "a composite chain still assumes one texel per device pixel"
    );
    // An unspecified resolution is device resolution, however the field was left.
    assert_eq!(
        ScenePassExecutor::layer_resolution(&LayerPaint::default(), &region, true),
        1.0
    );
    // A backdrop reader is honoured: what it *samples* is the parent's capture on the parent's
    // grid, so the ratio it declares is its own fragment grid and nothing about it is a copy.
    let reader = LayerPaint {
        surface: Some(Chain::from(riode_primitives::primitives::Blur::new(8.0))),
        ..plain.clone()
    };
    assert_eq!(
        ScenePassExecutor::layer_resolution(&reader, &region, true),
        0.5,
        "a reader's own resolution does not change the capture it reads"
    );
    // A target with no grid of its own to shrink: the declaration is refused rather than dropped,
    // which is the whole point of deciding it here instead of in `layer_target`.
    assert_eq!(
        ScenePassExecutor::layer_resolution(&plain, &region, false),
        1.0,
        "a surface-sized target cannot hold a smaller grid, so it must not claim to"
    );

    // Above device resolution is honoured up to twice, where the composite's box spans the
    // footprint, and refused past it rather than averaged over a narrower one.
    let supersampled = LayerPaint {
        resolution: 2.0,
        ..LayerPaint::default()
    };
    assert_eq!(
        ScenePassExecutor::layer_resolution(&supersampled, &region, true),
        2.0,
        "a 2x node still has a box filter that spans its footprint"
    );
    let too_fine = LayerPaint {
        resolution: 8.5,
        ..LayerPaint::default()
    };
    assert_eq!(
        ScenePassExecutor::layer_resolution(&too_fine, &region, true),
        1.0,
        "8.5x was honoured without a box that reaches past nine texels per axis"
    );
    // Everything the box does span is honoured, including the ratios it used to refuse.
    for honoured in [2.5f32, 3.0, 4.0, 5.0, 8.0] {
        let paint = LayerPaint {
            resolution: honoured,
            ..LayerPaint::default()
        };
        assert_eq!(
            ScenePassExecutor::layer_resolution(&paint, &region, true),
            honoured,
            "{honoured}x is inside the box the composite spans and was refused"
        );
    }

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

/// A reader that samples `reach` px past its own box, wherever in the bundle it lives.
#[derive(Clone, Copy)]
pub(super) struct SamplingReader(pub(super) f32);

impl riode::foundation::Pass for SamplingReader {
    fn wgsl(&self) -> &'static str {
        "fn pass_apply(payload: ptr<function, FragmentPayload>) {}\n"
    }
    fn uniform_size(&self) -> usize {
        0
    }
    fn write_uniforms(&self, _geo: &Geo, _buffer: &mut [u8]) {}
    fn needs(&self) -> riode::foundation::Needs {
        riode::foundation::Needs::backdrop(true)
    }
    fn reach(&self, _geo: &Geo) -> riode::foundation::Reach {
        riode::foundation::Reach::sampling(Outsets::all(self.0))
    }
}

/// A painter that draws `outset` px past its box and reads nothing: `reach.outset`.
#[derive(Clone, Copy)]
struct OutwardPainter(f32);

impl riode::foundation::Pass for OutwardPainter {
    fn wgsl(&self) -> &'static str {
        "fn pass_apply(payload: ptr<function, FragmentPayload>) {}\n"
    }
    fn uniform_size(&self) -> usize {
        0
    }
    fn write_uniforms(&self, _geo: &Geo, _buffer: &mut [u8]) {}
    fn reach(&self, _geo: &Geo) -> riode::foundation::Reach {
        riode::foundation::Reach::painting(Outsets::all(self.0))
    }
}

/// The capture box is the union of every phase's declared inset, not the composite's alone.
///
/// It was `paint.composite` and a phase special case, so a `surface`, `after_children` or
/// `underlay` pass that reads the parent capture got a snapshot with no room for its outward
/// taps and sampled the margin: whatever the recycled snapshot texture still held. The visible
/// form of this bug is a black block at the edge a lens reads through, which is why the rule is
/// checked here — one rect, five phases — rather than left to a render that might miss it.
#[test]
fn a_capture_has_room_for_every_phase_that_samples_it() {
    use riode::foundation::Chain;
    let region = ResolvedRect::new(40.0, 30.0, 100.0, 60.0);
    let content = region;
    let reach = 18.0;
    let reader = || Chain::from(SamplingReader(reach));
    let phases: [(&str, LayerPaint); 5] = [
        (
            "underlay",
            LayerPaint {
                underlay: Some(reader()),
                ..LayerPaint::default()
            },
        ),
        (
            "surface",
            LayerPaint {
                surface: Some(reader()),
                ..LayerPaint::default()
            },
        ),
        (
            "after_children",
            LayerPaint {
                after_children: Some(reader()),
                ..LayerPaint::default()
            },
        ),
        (
            "composite",
            LayerPaint {
                composite: Some(reader()),
                ..LayerPaint::default()
            },
        ),
        (
            "mask",
            LayerPaint {
                mask: Some(riode::foundation::Mask::new(SamplingReader(reach))),
                ..LayerPaint::default()
            },
        ),
    ];
    for (phase, paint) in phases {
        let rect = ScenePassExecutor::backdrop_rect(&paint, &region, &content, 1.0);
        assert_eq!(
            rect,
            region.outset(Outsets::all(reach)),
            "a {phase} backdrop reader got no room for its {reach} px of taps: {rect:?}"
        );
    }

    // Painting outward is not sampling outward: the capture stays the layer's own box.
    let painter = LayerPaint {
        composite: Some(Chain::from(OutwardPainter(40.0))),
        ..LayerPaint::default()
    };
    assert_eq!(
        ScenePassExecutor::backdrop_rect(&painter, &region, &content, 1.0),
        region,
        "a pass that paints outward enlarged the capture it never reads"
    );

    // dpr scales the taps into device px, because the copy happens in device px.
    let surface = LayerPaint {
        surface: Some(reader()),
        ..LayerPaint::default()
    };
    assert_eq!(
        ScenePassExecutor::backdrop_rect(&surface, &region, &content, 2.0),
        region.outset(Outsets::all(reach * 2.0)),
    );
}
