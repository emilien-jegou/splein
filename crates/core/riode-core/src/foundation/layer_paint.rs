// Single responsibility: The bundle of phase-ordered paint attached to a node.

use crate::foundation::{AfterChildren, Effect, Geo, Material, Outsets, ShapeContainer, Stage};
use std::fmt;

/// What a node paints, grouped by when each phase runs in the layer cycle.
///
/// Equality is identity of the shared chains (each field compares by `Arc`
/// pointer, see the field types), so a `LayerPaint` compares and clones as
/// cheaply as its parts did, and crosses pipeline boundaries as one value.
#[derive(Clone, Default, PartialEq)]
pub struct LayerPaint {
    /// Drawn before the node's surface and children (e.g. a shadow).
    pub underlay: Option<Material>,
    /// The node's own shape and surface material.
    pub shape: Option<ShapeContainer>,
    pub surface: Option<Material>,
    /// Drawn after the node's children, within its isolated layer.
    pub after_children: Option<AfterChildren>,
    /// Post-process and blend work applied when the isolated layer is composited.
    pub composite: Option<Effect>,
}

impl LayerPaint {
    /// How far the bundle paints beyond its node box, per edge.
    ///
    /// Every phase is folded through the same `Stage::outsets` contract, so a
    /// stroke in `surface` and a shadow in `underlay` need no separate story.
    /// Composite stages are deliberately absent: they read outside the node
    /// (backdrop sampling), they do not paint outside it — their reach bounds
    /// the backdrop snapshot, and growing the box by it would enlarge the
    /// effect's own silhouette.
    pub fn outsets(&self, geo: &Geo) -> Outsets {
        self.stages()
            .fold(Outsets::ZERO, |outsets, stage| outsets.max(stage.outsets(geo)))
    }

    /// Every stage the bundle paints, in phase order.
    fn stages(&self) -> impl Iterator<Item = &dyn Stage> {
        let shape = self
            .shape
            .iter()
            .flat_map(|shape| shape.stages().iter().map(|s| &**s as &dyn Stage));
        let underlay = self
            .underlay
            .iter()
            .flat_map(|m| m.stages().iter().map(|s| &**s as &dyn Stage));
        let surface = self
            .surface
            .iter()
            .flat_map(|m| m.stages().iter().map(|s| &**s as &dyn Stage));
        let after_children = self
            .after_children
            .iter()
            .flat_map(|o| o.stages().iter().map(|s| &**s as &dyn Stage));
        shape
            .chain(underlay)
            .chain(surface)
            .chain(after_children)
    }

    pub fn resolve_shape_geo(&self, mut geo: Geo) -> Geo {
        if let Some(shape) = self.shape.as_ref() {
            shape.resolve_geo(&mut geo);
        }
        geo
    }

    /// Whether any chain carries paint at all.
    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.shape.as_ref().is_none_or(|s| s.is_empty())
            && self.underlay.as_ref().is_none_or(|m| m.is_empty())
            && self.surface.as_ref().is_none_or(|m| m.is_empty())
            && self.after_children.as_ref().is_none_or(|o| o.is_empty())
            && self.composite.as_ref().is_none_or(|e| e.is_empty())
    }

    /// Whether any phase samples the backdrop (not just its own content).
    ///
    /// A backdrop-reading layer must be rebuilt over its whole extent on
    /// partial-repaint frames: its source is the parent target, which is only
    /// populated inside the current repaint clip.
    pub fn reads_backdrop(&self) -> bool {
        self.composite
            .as_ref()
            .is_some_and(|e| e.requires_backdrop())
            || self
                .underlay
                .as_ref()
                .is_some_and(|m| m.stages().iter().any(|s| s.requires_backdrop()))
            || self
                .shape
                .as_ref()
                .is_some_and(|s| !s.is_empty() && s.stages.iter().any(|st| st.requires_backdrop()))
            || self
                .surface
                .as_ref()
                .is_some_and(|m| m.stages().iter().any(|s| s.requires_backdrop()))
    }

    /// Whether the bundle's own semantics demand offscreen isolation.
    ///
    /// Presence alone is not isolation. A plain chain — shapes, fills, whole
    /// premultiplied stage compositions — produces pixels equivalent to a
    /// layer stamped over transparent and composited back, so it paints
    /// directly into its parent pass (`DrawSurface`). Isolation is forced
    /// only when the bundle reads beyond itself: the backdrop (`composite`,
    /// non-separable blend modes), an after-children pass drawn above the node's
    /// children, or an author-declared isolation (`NodeStyle::has_layer`,
    /// checked by the compiler alongside this predicate).
    ///
    /// This is the semantic half of the layer decision. The engine keeps the
    /// strategic half (offscreen texture vs direct draw); neither side leans
    /// on the other's vocabulary.
    #[inline(always)]
    /// True when the paint chain needs an offscreen pass. `after_children`
    /// is deliberately excluded: it is emitted as a direct overlay after
    /// children when the subtree has no separate chunks, and only forces a
    /// layer for context-bearing subtrees (see `compile::hierarchy`).
    pub fn requires_isolation(&self) -> bool {
        self.composite.as_ref().is_some_and(|e| !e.is_empty())
            || self.underlay.as_ref().is_some_and(|m| {
                !m.is_empty() && m.stages().iter().any(|st| st.requires_backdrop())
            })
            || self
                .shape
                .as_ref()
                .is_some_and(|s| !s.is_empty() && s.stages.iter().any(|st| st.requires_backdrop()))
            || self.surface.as_ref().is_some_and(|m| {
                !m.is_empty() && m.stages().iter().any(|st| st.requires_backdrop())
            })
    }

    /// Identity of every phase chain, for cross-frame cache keys.
    #[inline]
    pub fn ptr_eq(&self, other: &Self) -> bool {
        self.underlay == other.underlay
            && self.shape == other.shape
            && self.surface == other.surface
            && self.after_children == other.after_children
            && self.composite == other.composite
    }
}

impl fmt::Debug for LayerPaint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LayerPaint")
            .field("shape", &self.shape)
            .field("underlay", &self.underlay)
            .field("surface", &self.surface)
            .field("after_children", &self.after_children)
            .field("composite", &self.composite)
            .finish()
    }
}
