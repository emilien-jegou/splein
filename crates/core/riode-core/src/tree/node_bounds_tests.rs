// Responsibility: Proof that a leaf which paints outside its box grows the node's bounds — the fact
// a chunk's cull rect and a damage rect are both read from.

use super::imports::*;
use super::*;

use super::super::foundation::{Chain, Geo, LayerPaint, Pass, Reach};

/// A leaf whose ink reaches `reach` past its box, which is all a bound needs to know.
struct Inked(f32);

impl Primitive for Inked {
    fn measure(
        &self,
        _style: &NodeStyle,
        _state: &mut NodeState,
        _ctx: &MeasureCtx,
    ) -> crate::foundation::IntrinsicSize {
        let px =
            |value: f32| crate::foundation::Px::new(value).unwrap_or(crate::foundation::Px::ZERO);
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
    node.resolved_rect = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(100.0)
        .height(40.0)
        .build();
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

/// A shadow offset 8 px down and blurred 32 reaches 40 past the bottom edge and 24 past the top, and
/// those are two different distances. So does this stage, which stands for it.
struct Dropped;

impl Primitive for Dropped {
    fn measure(
        &self,
        _style: &NodeStyle,
        _state: &mut NodeState,
        _ctx: &MeasureCtx,
    ) -> crate::foundation::IntrinsicSize {
        crate::foundation::IntrinsicSize::default()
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
}

impl Pass for Dropped {
    fn param_lanes(&self) -> usize {
        0
    }

    fn params(&self, _geo: &Geo, _lanes: &mut [f32]) {}

    /// 24 up, 40 down, 24 across — one edge is not the other.
    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::painting(Outsets {
            left: 24.0,
            top: 24.0,
            right: 24.0,
            bottom: 40.0,
        })
    }
}

/// A stage's reach is per edge, and the bounds are what a damage rect is cut from: flattening it to
/// its widest edge repaints the untouched band on every other side, every frame. A drop shadow is
/// the ordinary case — it is the reason the reach is per edge at all.
#[test]
fn a_paint_stage_that_reaches_one_way_grows_that_side_only() {
    let mut node = leaf(0.0);
    node.style.paint = LayerPaint {
        underlay: Some(Chain::collect([Dropped])),
        ..LayerPaint::default()
    };
    let bounds = node.compute_paint_bounds(&Transform::IDENTITY, None);
    // The box is 100×40 at the origin, and every edge carries the one logical px of AA.
    assert!(
        (bounds.y - -25.0).abs() < 0.01,
        "the top edge is at {}, not 24 + AA above the box: a 24 px reach must not be read as 40",
        bounds.y
    );
    assert!(
        (bounds.bottom() - (40.0 + 41.0)).abs() < 0.01,
        "the bottom edge is at {}, not 40 + AA below the box",
        bounds.bottom()
    );
    assert!(
        (bounds.x - -25.0).abs() < 0.01,
        "the sides reach 24 + AA: {}",
        bounds.x
    );
}
