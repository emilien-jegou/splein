// Single responsibility: Where a positioned box lands, and the region it is kept inside.

use super::imports::*;
use crate::dsl::boundary::Boundary;
use crate::foundation::Anchors;

/// Keeps a placed box inside `region`, in window coordinates.
///
/// The trailing edge gives way first: a box that hangs out on the right is moved left, which is the
/// only direction that keeps it visible. A box *bigger* than the region cannot be kept inside at all,
/// so its leading edge stays where the placement put it — hanging off the trailing side, where the
/// author's own coordinate at least still describes the visible corner.
pub(crate) fn clamp_into(abs: Point, size: (f32, f32), region: ResolvedRect) -> Point {
    let x = if size.0 > region.width {
        abs.x
    } else {
        abs.x.min(region.x + region.width - size.0).max(region.x)
    };
    let y = if size.1 > region.height {
        abs.y
    } else {
        abs.y.min(region.y + region.height - size.1).max(region.y)
    };
    Point::new(x, y)
}

/// Files the one case `within=` cannot answer: a box larger than the region it was told to stay in.
///
/// Silence would be the worst answer here, because the box is placed *somewhere* and looks deliberate.
/// The registry collapses repeats, so a view that says it every frame costs one record.
pub(crate) fn report_oversized(
    node: NodeId,
    boundary: &Boundary,
    size: (f32, f32),
    region: ResolvedRect,
) {
    if size.0 <= region.width && size.1 <= region.height {
        return;
    }
    crate::runtime::incident::note(
        crate::runtime::incident::IncidentKind::Parse,
        "layout",
        format!(
            "`within=` {boundary:?}: the box is {}×{} and the region is {}×{}, so it cannot be kept \
             inside it and was placed at its own coordinate",
            size.0, size.1, region.width, region.height
        ),
    );
    let _ = node;
}

/// Computes child resolved bounds for absolute positioning anchored relative to parent.
pub(crate) fn resolve_absolute_child(
    node: &LayoutNode,
    insets: Anchors,
    (parent_width, parent_height): (f32, f32),
    (desired_w, desired_h): (f32, f32),
) -> ResolvedRect {
    // The containing block is the box this one is placed in, so its width is the reference a share
    // in the margin takes.
    let m = node.style.margin.resolved(Some(parent_width));
    let anchor = node.style.anchor.unwrap_or(Anchor::TopLeft);

    // An inset wins on the axis it states; `anchor` supplies the axis no inset states. That is the
    // same precedence the DSL states elsewhere — a specific coordinate over a default alignment,
    // like `self-align` over `items` — and it is why `anchor` needed no companion prop for the point
    // form: the inset's *name* is the edge it moves. Both spellings meet in `Anchors`, so this is the
    // only reader and there is one ladder behind both.
    let (x, width) = insets.across(
        anchor,
        AxisMetrics::new(
            parent_width,
            desired_w,
            (m.left.points().get(), m.right.points().get()),
        ),
    );
    let (y, height) = insets.down(
        anchor,
        AxisMetrics::new(
            parent_height,
            desired_h,
            (m.top.points().get(), m.bottom.points().get()),
        ),
    );

    ResolvedRect::builder()
        .x(x)
        .y(y)
        .width(width)
        .height(height)
        .build()
}

#[cfg(test)]
mod tests {
    use super::super::imports::*;
    use super::*;

    #[test]
    fn oversized_end_anchored_child_stays_at_the_start_margin() {
        let mut node = LayoutNode::default();
        node.style.anchor = Some(Anchor::BottomRight);
        node.style.margin = Margin::sides()
            .top(6.0)
            .right(0.0)
            .bottom(0.0)
            .left(4.0)
            .call();

        let rect = resolve_absolute_child(&node, Anchors::default(), (20.0, 20.0), (30.0, 40.0));

        assert_eq!(rect.x, 4.0);
        assert_eq!(rect.y, 6.0);
    }

    #[test]
    fn oversized_center_matches_anchor_helper_without_margins() {
        let mut node = LayoutNode::default();
        node.style.anchor = Some(Anchor::Center);

        let rect = resolve_absolute_child(&node, Anchors::default(), (20.0, 20.0), (30.0, 40.0));

        assert_eq!(rect.x, 0.0);
        assert_eq!(rect.y, 0.0);
        assert_eq!(
            Anchor::Center.offset_in([20.0, 20.0], [30.0, 40.0]),
            (0.0, 0.0)
        );
    }
}
