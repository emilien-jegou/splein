// Responsibility: The inspector's data model — what one inspected box is, how boxes are sampled from the arena, and how a hover point picks one.

use riode_core::dsl::axis::AxisReport;
use riode_core::dsl::component_manifest::ComponentArg;
use riode_core::dsl::AppliedProp;
use riode_core::foundation::{concrete, Chain, Color, Key, ResolvedRect, Solid};
use riode_core::tree::{NodeId, NodeKind, PendingPresence, TreeArena};

/// One box the inspector knows about, in absolute window coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct InspectedBox {
    /// The box's absolute layout rect: what an outline draws and a hover hits.
    pub rect: ResolvedRect,
    /// What the box is: its component's type name, its key, or its kind.
    pub role: String,
    /// The solid colour the box's own surface paints, when it paints one.
    pub fill: Option<Color>,
    /// The props this box applied, in `(ORDER, NAME)` order — the layering decision the tag does
    /// not show, with ties marked where `ORDER` alone did not settle it.
    pub props: Vec<AppliedProp>,
    /// The arguments the box's own component declares, as its `#[component]` wrote them — the other
    /// half of the inspector's surface, beside the `@` state and the applied props.
    ///
    /// Read off the node, not looked up: the component boundary stows its props type's `MANIFEST`
    /// where it lands, so naming a component needs no registry and a component's own arguments cost
    /// no per-component code. Empty for a box that is not a component's root.
    pub manifest: &'static [ComponentArg],
    /// What this box is still animating, when it is on its way out or on its way in.
    ///
    /// The one fact a frame cannot show and a trace log makes tedious: a departure that is slow and a
    /// departure that has hung look identical on screen. `None` is a box at rest.
    pub presence: Option<PendingPresence>,
    /// The axes this box declares, with where each value comes from and what it reads.
    ///
    /// The half of the surface a `@name` condition depends on and the view cannot show: `Unbound` is
    /// a condition nobody feeds, `Published` is one a body drives, `Written` is a statement the call
    /// site made once. Empty for a box that claims no state.
    pub axes: Vec<AxisReport>,
}

/// The boxes an overlay frame outlines: non-empty, inside the viewport, in paint order.
///
/// Depth-first pre-order, which is document order — a later box paints over an
/// earlier one, so the hover pick reads the list back to front.
pub fn sample_boxes(arena: &TreeArena, root: NodeId, viewport: ResolvedRect) -> Vec<InspectedBox> {
    let mut boxes = Vec::new();
    visit(arena, root, viewport, &mut boxes);
    boxes
}

/// Depth-first pre-order walk collecting one [`InspectedBox`] per paintable box.
fn visit(arena: &TreeArena, id: NodeId, viewport: ResolvedRect, out: &mut Vec<InspectedBox>) {
    let node = arena.get(id);
    let rect = node.absolute_rect;
    if !rect.is_empty() && intersects(rect, viewport) {
        out.push(InspectedBox {
            rect,
            role: role_of(arena, id, node.key()),
            fill: fill_of(node.style.paint.surface.as_ref()),
            props: node.style.props.clone(),
            manifest: node
                .component_owner
                .as_ref()
                .map_or(&[], |owner| owner.manifest),
            axes: node.state.axes_report(),
            presence: arena.pending_presence(id),
        });
    }
    for child in arena.children(id) {
        visit(arena, child, viewport, out);
    }
}

/// The role a node reports: its component's type name, else its key, else its kind.
fn role_of(arena: &TreeArena, id: NodeId, key: Option<&Key>) -> String {
    if let Some(owner) = arena.component_owner(id) {
        return owner.type_name.to_string();
    }
    if let Some(key) = key {
        return key.as_str().to_string();
    }
    match &arena.get(id).kind {
        NodeKind::Group => "group".to_string(),
        NodeKind::Leaf(_) => "leaf".to_string(),
    }
}

/// The first `Solid` pass of the surface chain, named rather than asked about.
///
/// The paint ABI carries no value type, so nothing in a pass answers "what colour are you"; the tool
/// that must know says which paint it is looking for and downcasts. Non-solid surfaces (a gradient,
/// glass) report no fill because they are not `Solid`, not because they declined to say.
fn fill_of(surface: Option<&Chain>) -> Option<Color> {
    let chain = surface?;
    chain
        .passes()
        .iter()
        .find_map(|pass| concrete::<Solid>(pass.as_ref()).map(|solid| solid.color))
}

/// Whether `point` is inside `rect` — the one containment test the picker
/// needs, written here because `ResolvedRect` carries none.
pub fn contains(rect: ResolvedRect, x: f32, y: f32) -> bool {
    x >= rect.x && x < rect.right() && y >= rect.y && y < rect.bottom()
}

/// Whether two rects overlap at all (touching edges do not count).
fn intersects(a: ResolvedRect, b: ResolvedRect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

/// The box a hover at `(x, y)` reports: the last (topmost, in paint order)
/// sampled box containing the point.
pub fn pick_at(boxes: &[InspectedBox], x: f32, y: f32) -> Option<usize> {
    boxes
        .iter()
        .rposition(|box_| contains(box_.rect, x, y))
}
