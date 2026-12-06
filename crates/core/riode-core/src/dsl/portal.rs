// Responsibility: The `<portal>` element — declarative content routed into a portal anchor elsewhere in the tree.

use std::rc::Rc;

use super::CoreProps;
use super::children::{ChildSegment, flatten_segments};
use super::element::{Element, ElementNode, IntoElement};
use super::imports::*;
use super::portal_ref::PortalRef;
use super::reconcile_ctx::ReconcileCtx;

/// Renders `children` into the portal anchor `on` instead of here.
///
/// The anchor is an ordinary element bound to the same [`PortalRef`] — a
/// group with `ref={...}`. The children become that element's children: they
/// position in its coordinate space, paint with its layer, and take hits
/// through its ancestors, while their reactivity stays in this scope.
///
/// One `<portal>` owns an anchor at a time; a second live `<portal>` on the
/// same handle is rejected. Imperative writes (`PortalRef::mount`) compose
/// with the declarative content — both drive the same child list through the
/// same owner.
pub fn portal(on: PortalRef, children: Vec<Element>) -> Element {
    Element::new(PortalElement {
        on: Some(on),
        segments: vec![ChildSegment::Static(children)],
    })
}

/// Starts a `<portal on={…}>` from RSX.
///
/// The macro lowers the tag to `build().on(…).child_segments(…)`. The children
/// keep their control-flow segments (`<if>`, `<for>`, `{…}`) and are flattened
/// in the authoring scope — the scope that wrote them — so their hooks and
/// signal reads belong to the component that declared the portal, not to the
/// anchor's subtree.
pub fn build() -> PortalBuilder {
    PortalBuilder {
        on: None,
        segments: Vec::new(),
    }
}

/// The in-progress `<portal>`: an anchor and the segments routed into it.
///
/// Every setter is the attribute and child lowering of one RSX tag, so the
/// builder is written by the macro rather than by hand.
pub struct PortalBuilder {
    on: Option<PortalRef>,
    segments: Vec<ChildSegment>,
}

impl PortalBuilder {
    /// The anchor this portal writes into (`on=anchor`).
    pub fn on(mut self, on: PortalRef) -> Self {
        self.on = Some(on);
        self
    }

    /// The children, as segments, in source order (`<if>`, `<for>`, elements).
    pub fn child_segments(mut self, segments: Vec<ChildSegment>) -> Self {
        self.segments = segments;
        self
    }
}

impl IntoElement for PortalBuilder {
    fn into_element(self) -> Element {
        Element::new(PortalElement {
            on: self.on,
            segments: self.segments,
        })
    }
}

struct PortalElement {
    on: Option<PortalRef>,
    segments: Vec<ChildSegment>,
}

impl ElementNode for PortalElement {
    fn key(&self) -> Option<Key> {
        None
    }

    fn core_props(&self) -> &CoreProps {
        &CoreProps::ZERO
    }

    fn reconcile(&self, ctx: &mut ReconcileCtx<'_>, existing: Option<NodeId>) -> NodeId {
        // A portal claims a node and hands its content to an anchor registry that speaks the tree's
        // own primitives, so it takes the privileged accessors like a group does.
        let (runtime, arena, _router) = ctx.parts_mut();
        let id = existing.unwrap_or_else(|| arena.insert(LayoutNode::default()));
        // The marker owns no content of its own, so it must not claim a slot:
        // a flow child in a `<col gap=8>` would insert a blank row's worth of
        // spacing between its neighbours, and centring would count it. Out of
        // flow, zero-sized and invisible to hits, it is only a claim token.
        {
            let node = arena.get_mut(id);
            node.style.position = Position::Absolute;
            node.style.hit_test = HitTest::Passthrough;
        }
        let Some(on) = &self.on else {
            trace_missing_anchor();
            return id;
        };
        // A dynamic segment invokes builders, and a builder is a component body
        // fragment: it needs the ambient hook scope, exactly like a group's
        // children flattening does.
        let has_dynamics = self
            .segments
            .iter()
            .any(|s| matches!(s, ChildSegment::Dynamic(_)));
        let children = if has_dynamics {
            crate::reactive::Cx::new(Rc::clone(runtime))
                .enter(|| flatten_segments(&self.segments))
        } else {
            flatten_segments(&self.segments)
        };
        // The marker node doubles as the claim token: a rebuilt portal keeps
        // its node (and its claim); a rival portal gets a different node and
        // is rejected; a dead owner's node is invalid and may be replaced —
        // and its content is dropped with it by the drain.
        on.claim_declarative(id, arena, children);
        arena.mark_dirty(id, DirtyFlags::MEASURE | DirtyFlags::LAYOUT | DirtyFlags::PAINT);
        id
    }
}

/// A `<portal>` without `on=` renders nothing and says so: the tag is the
/// escape hatch for content that lands elsewhere, and there is nowhere to land.
fn trace_missing_anchor() {
    tracing::error!("riode: `<portal>` needs `on={{anchor}}`; rendering nothing");
}
