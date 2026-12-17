// Single responsibility: Painter-ordered pointer hit resolution producing a bubbling hit chain.

use crate::dsl::axis::AxisBits;
use crate::foundation::{Clip, Geo, Point, ResolvedRect, Transform};
use crate::tree::node::PaintLayer;
use crate::tree::NodeId;
use crate::tree::TreeArena;

/// One entry in a hit chain: a node under the pointer, plus why it matched.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct HitNode {
    pub id: NodeId,
    /// The node's box in absolute window coordinates, which is what a gesture offset from.
    pub bounds: ResolvedRect,
}

/// How a node participates in pointer hit testing.
///
/// `Auto` is the default: handler-less nodes are skipped by the router's target
/// search, so decorative wrappers never swallow input meant for the control inside.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum HitTest {
    /// Default participation: skipped by target search when handler-less.
    #[default]
    Auto,
    /// Solid even without handlers: absorbs hits so clicks on dead space never
    /// ghost through to nodes beneath (menus, modals). Acts as an implicit stop.
    Opaque,
    /// Invisible to collision: the subtree is skipped as if it were not there.
    Passthrough,
}

/// Nodes under a point, ordered topmost first, ending at the root.
///
/// Ordering mirrors `compile_stacking_context` exactly, in reverse: the topmost painted
/// stacking context is tested first, then the node's own children in reverse document order,
/// then the negative-z contexts. A chain that disagreed with paint order would deliver clicks
/// to whatever is drawn last rather than what is drawn on top.
pub fn hit_chain(arena: &TreeArena, root: NodeId, point: Point) -> Vec<HitNode> {
    let mut out = Vec::new();
    if arena.is_valid(root) {
        collect(
            arena,
            root,
            Transform::IDENTITY,
            HitQuery { point, clip: None },
            &mut out,
        );
    }
    out
}

/// Whether the point is inside the silhouette the box paints, `point` being in the box's own frame.
///
/// A rectangle is the common case and costs one comparison: a box that states no shape answers from
/// its bounds alone, which is what every node did before this existed. A box that *does* state one —
/// `rounded=12`, `shape="squircle 24"`, four different corners — is hit only where it is drawn, so a
/// click on the visual corner of a rounded card belongs to whatever shows through it. The geometry is
/// resolved by the same call the painter makes ([`crate::foundation::LayerPaint::resolve_shape_geo`]),
/// because a hit region that disagreed with the paint would be a second, differently-wrong answer.
fn inside_shape(style: &crate::tree::style::NodeStyle, local: Point, size: ResolvedRect) -> bool {
    if style.paint.shape.is_none() {
        return true;
    }
    let geo = style
        .paint
        .resolve_shape_geo(Geo::new([size.width, size.height], [0.0; 4], 0.0));
    geo.contains_point(local)
}

/// Whether a point falls inside a node once its clip is applied.
///
/// `clip` is the active ancestor clip in absolute coordinates. Honouring it is what keeps a
/// view that has been clipped out of its parent from swallowing clicks meant for whatever is
/// actually visible beneath it.
#[inline]
fn contains_clipped(bounds: &ResolvedRect, clip: Option<Clip>, point: Point) -> bool {
    if bounds.is_empty() || !bounds.contains(point) {
        return false;
    }
    // A clip with no area admits nothing. `contains` is inclusive at the edge, so a
    // clip that collapsed to nothing sitting exactly on the point would otherwise
    // answer yes — which is how a child scrolled entirely away stayed clickable on
    // the window's top-left pixel, stealing the click from whatever is really there.
    clip.is_none_or(|c| c.contains_point(point))
}

/// Appends `id`'s subtree to `out` in reverse painter order, stopping at the first hit.
///
/// Returns whether anything under this subtree was hit. An ancestor still joins the chain
/// when one of its descendants was hit, because the point has to lie inside the ancestor for
/// the descendant to be visible at all; that is what makes the result a chain rather than a
/// single node, and it is what lets a press bubble.
#[derive(Clone, Copy)]
struct HitQuery {
    point: Point,
    clip: Option<Clip>,
}

struct ChildLayers {
    above: Vec<(i32, NodeId)>,
    below: Vec<(i32, NodeId)>,
    flow: Vec<NodeId>,
}

/// The three frames one node contributes to the walk: where its box is, where its children are, and
/// where the clip its children inherit lands.
struct NodeFrame {
    /// The node's own frame — its pose, and a plane's camera **not** applied.
    own: Transform,
    /// The frame its children are placed in, which for a plane is the projection of world units.
    children: Transform,
    /// The node's own hit box, in window coordinates.
    bounds: ResolvedRect,
    /// The clip the children inherit.
    clip: Option<Clip>,
}

fn node_bounds(
    arena: &TreeArena,
    id: NodeId,
    parent_tx: Transform,
    active_clip: Option<Clip>,
) -> NodeFrame {
    let node = arena.get(id);
    // Where the box is drawn: a gliding node must be clickable where the user
    // sees it, not where layout already put its slot.
    let painted = node.painted_rect();
    let placed = parent_tx.multiply(&Transform::from_translation(painted.x, painted.y));
    let children = placed.multiply(&node.effective_transform());
    // The box the node *is* is in its own frame, never in the one its camera projects: a plane's
    // hit region is where the plane sits, not where the world inside it has been panned to.
    let own = placed.multiply(&node.own_transform());
    let bounds = node.compute_visual_bounds(&own, active_clip);
    let axes = node.style.clip;
    let next_clip = if axes.any() {
        // A plane's clip cuts the projected content it holds, so the box it is intersected with is
        // the projected one.
        let box_rect = node.compute_layout_bounds(&children);
        // A clip that cuts one axis must stay reachable on the other: hit testing reads the same
        // axes the scissor does, or a shadow escaping a horizontally-clipped strip would be drawn
        // and not clickable.
        Some(active_clip.map_or_else(|| axes.bound(&box_rect), |c| axes.narrow(c, &box_rect)))
    } else {
        active_clip
    };
    NodeFrame {
        own,
        children,
        bounds,
        clip: next_clip,
    }
}

fn child_layers(arena: &TreeArena, id: NodeId) -> ChildLayers {
    let mut above = Vec::new();
    let mut below = Vec::new();
    let mut flow = Vec::new();
    let isolate = arena.get(id).style.isolate_children;
    for child_id in arena.each_child(id) {
        let child = arena.get(child_id);
        if !(child.creates_stacking_context() || isolate || child.owns_paint_window()) {
            flow.push(child_id);
            continue;
        }
        match child.paint_layer() {
            PaintLayer::Above(z) => above.push((z, child_id)),
            PaintLayer::Below(z) => below.push((z, child_id)),
        }
    }
    above.reverse();
    above.sort_by_key(|a| std::cmp::Reverse(a.0));
    below.reverse();
    below.sort_by_key(|a| std::cmp::Reverse(a.0));
    ChildLayers { above, below, flow }
}

fn collect(
    arena: &TreeArena,
    id: NodeId,
    parent_tx: Transform,
    query: HitQuery,
    out: &mut Vec<HitNode>,
) -> bool {
    let HitQuery {
        point,
        clip: active_clip,
    } = query;
    // Passthrough nodes are invisible to collision themselves, but their children
    // are still hittable: the node never joins the chain, so it can neither
    // swallow input nor observe it (DOM `pointer-events: none` semantics).
    // Not drawn, not reachable: `visibility: hidden` in a browser is unhittable for the same
    // reason, and "can the user see and reach it" is one question with one answer.
    if !arena.get(id).contributes_paint() {
        return false;
    }
    // A leaver is out of interaction the moment removal is decided: no clicks
    // on a ghost, whatever its handlers still say.
    if arena.get(id).state.core.leaving.is_some() {
        return false;
    }
    let passthrough = arena.get(id).style.hit_test == HitTest::Passthrough;
    // A box placed on the window is outside the page's clips, so it is reachable where it is drawn —
    // the same rule the compile pass applies, read from the same predicate. Rebinding here rather
    // than inside `node_bounds` is what makes the node's own containment test agree with the clip its
    // children inherit: one answer, computed once, used by both.
    let active_clip = if arena.get(id).escapes_ancestor_clips() {
        None
    } else {
        active_clip
    };
    let NodeFrame {
        own,
        children: child_tx,
        bounds,
        clip: next_clip,
    } = node_bounds(arena, id, parent_tx, active_clip);
    let ChildLayers { above, below, flow } = child_layers(arena, id);
    // The deepest hit found so far, and whether there was one at all. Only the first
    // sibling subtree hit counts: it is the topmost, so anything after it is beneath.
    let child_query = HitQuery {
        point,
        clip: next_clip,
    };
    let deepest = collect_layer(
        arena,
        above.into_iter().map(|(_, child_id)| child_id),
        child_tx,
        child_query,
        out,
    )
    .or_else(|| collect_layer(arena, flow.into_iter().rev(), child_tx, child_query, out))
    .or_else(|| {
        collect_layer(
            arena,
            below.into_iter().map(|(_, child_id)| child_id),
            child_tx,
            child_query,
            out,
        )
    });

    if deepest.is_some() {
        // A descendant was hit. Join the chain behind it if this node is under the point too,
        // which is what lets the event reach ancestors. Passthrough nodes never join.
        if !passthrough
            && contains_clipped(&bounds, active_clip, point)
            && inside_shape(&arena.get(id).style, local_point(own, point), bounds)
        {
            out.push(HitNode { id, bounds });
        }
        return true;
    }

    if passthrough {
        return false;
    }

    // T3.4: a disabled box is itself unhittable — the chain still descended,
    // so its children are reachable, but the box never joins the chain.
    if arena
        .get(id)
        .state
        .input
        .axes
        .as_ref()
        .is_some_and(AxisBits::is_disabled)
    {
        return false;
    }

    if contains_clipped(&bounds, active_clip, point)
        && inside_shape(&arena.get(id).style, local_point(own, point), bounds)
    {
        out.push(HitNode { id, bounds });
        return true;
    }
    false
}

fn collect_layer(
    arena: &TreeArena,
    children: impl Iterator<Item = NodeId>,
    parent_tx: Transform,
    query: HitQuery,
    out: &mut Vec<HitNode>,
) -> Option<(NodeId, ResolvedRect)> {
    for child_id in children {
        if collect(arena, child_id, parent_tx, query, out) {
            return out.first().map(|hit| (hit.id, hit.bounds));
        }
    }
    None
}

/// The window point as the box sees it: origin at its own top-left corner, before its own transform.
///
/// A rotated or scaled box is hit where it is *drawn*, so the test runs in the frame the shape is
/// declared in. An uninvertible transform (a degenerate scale) leaves the point where it is: the
/// silhouette is then collapsed to nothing anyway, and answering from the rectangle is the safer
/// error — a box that vanishes should not take the clicks of everything behind it with it.
fn local_point(child_tx: Transform, point: Point) -> Point {
    child_tx
        .inverse()
        .map_or(point, |inverse| inverse.transform_point(point))
}

/// The keyed node on top at a point, for callers that only need the target.
pub fn top_key(arena: &TreeArena, root: NodeId, point: Point) -> Option<crate::foundation::Key> {
    hit_chain(arena, root, point)
        .into_iter()
        .find_map(|hit| arena.get(hit.id).key.clone())
}

#[cfg(test)]
#[path = "hit_tests.rs"]
mod tests;
