// Responsibility: Where a mask cuts — the tree's answer for a node with children, and its cost.

use super::layer_decision;
use crate::foundation::{Chain, Geo, LayerPaint, Mask, Pass};
use crate::scene::command::MaskCut;

/// A coverage stage: enough of a pass for the paint bundle, and no shader body — what these tests
/// ask is *which phase* anything gets, never what it draws.
struct Coverage;

impl Pass for Coverage {
    fn param_lanes(&self) -> usize {
        0
    }

    fn params(&self, _geo: &Geo, _lanes: &mut [f32]) {}
}

/// A paint whose only content is a mask.
fn masked() -> LayerPaint {
    let mut paint = LayerPaint::default();
    paint.mask = Some(Mask::new(Coverage));
    paint
}

/// A paint that carries a composite chain, the way `opacity=` does.
fn chained() -> LayerPaint {
    let mut paint = masked();
    paint.composite = Some(Chain::collect([Coverage]));
    paint
}

/// A mask on a node with children opens the layer and cuts its content.
///
/// The children are why: a surface stage paints the node's own box, and nothing it does reaches
/// paint a child laid down after it. So the mask has to cut the layer the children live in, which
/// means a target and a composite program — the cost this rule exists to pay only where it buys
/// something.
#[test]
fn a_mask_over_children_opens_the_layer_and_cuts_its_content() {
    let (needs_layer, direct_paint, _, cut) = layer_decision(&masked(), false, true, false);
    assert!(needs_layer, "a mask over children isolates");
    assert!(!direct_paint, "and does not also stamp a surface");
    assert_eq!(cut, MaskCut::Content);
}

/// The same mask on a node that paints only itself is cut in-pass, and costs no target.
///
/// That is the half a canvas lives on: a shape is a childless masked surface, one quad and a
/// uniform, and it must not open a layer for a cut that can be made where the paint is drawn.
#[test]
fn a_mask_over_a_surface_only_stays_in_pass() {
    let mut paint = masked();
    paint.surface = Some(Chain::collect([Coverage]));
    let (needs_layer, direct_paint, _, cut) = layer_decision(&paint, false, false, false);
    assert!(!needs_layer, "one quad, no target");
    assert!(direct_paint, "the surface stamps in-pass");
    assert_eq!(cut, MaskCut::Surface, "and the mask cuts that surface");
}

/// A composite chain already meant "the layer is what this paint produced", so a mask on one cuts
/// the content with or without children — the answer the composer used to infer from the chain.
#[test]
fn a_composite_chain_keeps_the_content_cut() {
    let (needs_layer, _, _, cut) = layer_decision(&chained(), false, false, false);
    assert!(needs_layer, "a chain that reads its own pixels isolates");
    assert_eq!(cut, MaskCut::Content);

    // And a childless, chainless leaf that asked for a layer keeps cutting its own surface.
    let (needs_layer, _, _, cut) = layer_decision(&masked(), true, false, false);
    assert!(needs_layer, "`has_layer` is the node asking for one");
    assert_eq!(cut, MaskCut::Surface);
}

/// A paint with no mask is unaffected: the rule is about the mask, not the children.
#[test]
fn a_node_without_a_mask_is_decided_as_before() {
    let mut paint = LayerPaint::default();
    paint.surface = Some(Chain::collect([Coverage]));
    let (needs_layer, direct_paint, _, cut) = layer_decision(&paint, false, true, false);
    assert!(!needs_layer);
    assert!(direct_paint);
    assert_eq!(cut, MaskCut::Surface);
}
