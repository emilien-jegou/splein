// Responsibility: Proof that a paint bundle's two reaches — how far it paints and how far it samples
// — are answered from the same set of phases, so neither can silently drop a slot.

use super::{Chain, Geo, LayerPaint, Outsets, Pass, PassExt, Reach, ShapeContainer};

const GEO: Geo = Geo {
    size: [100.0, 80.0],
    corners: [0.0; 4],
    exponent: 0.0,
    density: 1.0,
};

/// A pass that paints `out` past every edge and samples `read` beyond that, which is what a frost
/// or a lens does: it reads the backdrop and writes a displaced version of it.
struct Reachful {
    out: f32,
    read: f32,
}

impl Pass for Reachful {
    fn param_lanes(&self) -> usize {
        0
    }

    fn params(&self, _geo: &Geo, _lanes: &mut [f32]) {}

    fn reach(&self, _geo: &Geo) -> Reach {
        Reach {
            inset: Outsets::all(self.read),
            outset: Outsets::all(self.out),
        }
    }
}

#[test]
fn a_colour_chain_reaches_in_both_directions() {
    let paint = LayerPaint {
        surface: Some(Chain::collect([Reachful { out: 3.0, read: 40.0 }])),
        ..LayerPaint::default()
    };
    assert_eq!(paint.outsets(&GEO), Outsets::all(3.0));
    assert_eq!(paint.sampling_insets(&GEO), Outsets::all(40.0));
}

/// The shape slot holds `Pass` values like every other phase, and a shape pass can paint outward —
/// `shape={ShapeContainer::new(Stroke::new(8.0, …))}` is the typed door. A shape pass that is
/// missing from `outsets` is a band clipped off by the layer region, the draw quad and the damage
/// rect at once, so the two folds have to answer from the same slots.
#[test]
fn a_shape_pass_reaches_like_a_colour_pass_does() {
    let paint = LayerPaint {
        shape: Some(ShapeContainer::new(Reachful { out: 4.0, read: 12.0 })),
        ..LayerPaint::default()
    };
    assert_eq!(
        paint.outsets(&GEO),
        Outsets::all(4.0),
        "a shape pass that paints 4 px outward grows the paint box by 4 px"
    );
    assert_eq!(
        paint.sampling_insets(&GEO),
        Outsets::all(12.0),
        "and it is already counted when it samples"
    );
}

/// The two reaches are a union across phases, not a max within one: a shadow in the underlay and a
/// ring in `after_children` each contribute the side they reach, and neither hides the other.
#[test]
fn every_phase_contributes_to_the_paint_box() {
    let paint = LayerPaint {
        underlay: Some(Chain::collect([Reachful { out: 24.0, read: 0.0 }])),
        after_children: Some(Chain::collect([Reachful { out: 6.0, read: 0.0 }])),
        composite: Some(Chain::collect([Reachful { out: 2.0, read: 8.0 }])),
        ..LayerPaint::default()
    };
    assert_eq!(paint.outsets(&GEO), Outsets::all(24.0));
    assert_eq!(paint.sampling_insets(&GEO), Outsets::all(8.0));
}

/// A pass that declares itself the identity, the way `Opacity(1.0)` does.
struct Noop;

impl Pass for Noop {
    fn param_lanes(&self) -> usize {
        0
    }

    fn params(&self, _geo: &Geo, _lanes: &mut [f32]) {}

    fn identity(&self) -> bool {
        true
    }
}

/// A composite chain that is the identity opens no layer.
///
/// This is the whole point of `Pass::identity`: isolation used to be decided by "does a composite
/// chain exist", so `opacity=1.0` cost an offscreen target, a layer pass, a composite pass and an
/// effect draw per node — for a multiply by one. The chain has to say something now.
#[test]
fn an_identity_composite_opens_no_layer() {
    let paint = LayerPaint {
        composite: Some(Chain::collect([Noop])),
        ..LayerPaint::default()
    };
    assert!(
        !paint.requires_isolation(),
        "a chain of identity passes lands what painting in the parent pass lands"
    );
}

/// And one that is not the identity still does, which is the only case where the group-alpha
/// question arises at all.
#[test]
fn a_composite_that_does_something_still_isolates() {
    let paint = LayerPaint {
        composite: Some(Chain::collect([Reachful {
            out: 2.0,
            read: 8.0,
        }])),
        ..LayerPaint::default()
    };
    assert!(paint.requires_isolation());
}

/// Mixing one real pass into an otherwise identity chain isolates: the fold is the conjunction, not
/// the first pass's answer.
#[test]
fn one_real_pass_in_the_chain_is_enough_to_isolate() {
    let chain = Chain::collect([Noop]).with_pass(Reachful {
        out: 0.0,
        read: 0.0,
    });
    assert!(chain.passes().len() == 2, "the fixture states two passes");
    assert!(!chain.is_identity());
    let paint = LayerPaint {
        composite: Some(chain),
        ..LayerPaint::default()
    };
    assert!(paint.requires_isolation());
}

/// An empty chain is the identity, and a chain of nothing but normal blends over identity passes is
/// still one — the blend arm asks the mode *and* the pass.
#[test]
fn a_normal_blend_over_an_identity_pass_is_still_the_identity() {
    use crate::foundation::BlendMode;
    assert!(Chain::collect([Noop.blend(BlendMode::Normal)]).is_identity());
    assert!(!Chain::collect([Noop.blend(BlendMode::Multiply)]).is_identity());
}
