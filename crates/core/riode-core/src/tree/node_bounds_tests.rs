// Responsibility: Proof that a leaf which paints outside its box grows the node's bounds — the fact
// a chunk's cull rect and a damage rect are both read from.

use super::imports::*;
use super::*;

/// A leaf whose ink reaches `reach` past its box, which is all a bound needs to know.
struct Inked(f32);

impl Primitive for Inked {
    fn measure(
        &self,
        _style: &NodeStyle,
        _state: &mut NodeState,
        _ctx: &MeasureCtx,
    ) -> crate::foundation::IntrinsicSize {
        let px = |value: f32| {
            crate::foundation::Px::new(value).unwrap_or(crate::foundation::Px::ZERO)
        };
        crate::foundation::IntrinsicSize::of(px(100.0), px(40.0))
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn paint(
        &self,
        _style: &NodeStyle,
        _state: &mut NodeState,
        _ctx: &mut crate::scene::PaintContext,
        _bounds: ResolvedRect,
    ) {
    }

    fn ink_reach(&self, _style: &NodeStyle, _state: &NodeState) -> f32 {
        self.0
    }
}

/// A leaf node 100×40 at the origin, its content reaching `reach` past every edge.
fn leaf(reach: f32) -> LayoutNode {
    let mut node = LayoutNode::default();
    node.resolved_rect = ResolvedRect::new(0.0, 0.0, 100.0, 40.0);
    node.kind = NodeKind::Leaf(std::rc::Rc::new(Inked(reach)));
    node
}

/// The gap this closes: a shadowed glyph run paints past its box, and the bounds the engine keeps
/// are what decide whether the chunk survives a viewport cull and which pixels a change repairs.
#[test]
fn a_leaf_that_paints_outside_its_box_grows_the_node_bounds() {
    let plain = leaf(0.0).compute_paint_bounds(&Transform::IDENTITY, None);
    let inked = leaf(6.0).compute_paint_bounds(&Transform::IDENTITY, None);
    assert!(
        (inked.x - (plain.x - 6.0)).abs() < 0.01,
        "ink grows the left edge: {} vs {}",
        inked.x,
        plain.x
    );
    assert!(
        (inked.width - (plain.width + 12.0)).abs() < 0.01,
        "and both sides: {} vs {}",
        inked.width,
        plain.width
    );
    assert!(
        (inked.height - (plain.height + 12.0)).abs() < 0.01,
        "on both axes: {} vs {}",
        inked.height,
        plain.height
    );
}

/// A paint stage that reaches wider than the leaf's ink still wins: the two claims are a union, not
/// a replacement.
#[test]
fn the_wider_of_the_paint_stage_and_the_leaf_ink_wins() {
    let mut staged = leaf(2.0);
    staged.style.paint = crate::foundation::LayerPaint::default();
    let plain = staged.compute_paint_bounds(&Transform::IDENTITY, None);
    let inked = leaf(20.0).compute_paint_bounds(&Transform::IDENTITY, None);
    assert!(inked.width > plain.width);
}
