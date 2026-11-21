// Single responsibility: The bundle of optional stage chains a node carries.
//
// `shape`, `material`, `overlay`, and `effect` always travel together — from
// reconciliation through compile, the scene stream, and into the engine — and
// every hop used to re-list them as four parallel `Option` fields, cloning
// each one separately. They are one value with one identity, so they cross
// every boundary as one field.

use crate::foundation::{Effect, Material, Overlay, ShapeContainer};
use std::fmt;

/// What a node paints: the four optional stage chains, as one value.
///
/// Equality is identity of the shared chains (each field compares by `Arc`
/// pointer, see the field types), so a `LayerPaint` compares and clones as
/// cheaply as its parts did — it just can no longer be partially copied or
/// dropped at a pipeline boundary.
#[derive(Clone, Default, PartialEq)]
pub struct LayerPaint {
    pub shape: Option<ShapeContainer>,
    pub material: Option<Material>,
    pub overlay: Option<Overlay>,
    pub effect: Option<Effect>,
}

impl LayerPaint {
    /// Whether any chain carries paint at all.
    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.shape.as_ref().is_none_or(|s| s.is_empty())
            && self.material.as_ref().is_none_or(|m| m.is_empty())
            && self.overlay.as_ref().is_none_or(|o| o.is_empty())
            && self.effect.as_ref().is_none_or(|e| e.is_empty())
    }

    /// Whether the bundle's own semantics demand offscreen isolation.
    ///
    /// Presence alone is not isolation. A plain chain — shapes, fills, whole
    /// premultiplied stage compositions — produces pixels equivalent to a
    /// layer stamped over transparent and composited back, so it paints
    /// directly into its parent pass (`DrawMaterial`). Isolation is forced
    /// only when the bundle reads beyond itself: the backdrop (`Effect`,
    /// non-separable blend modes), an overlay pass drawn above the node's
    /// children, or an author-declared isolation (`NodeStyle::has_layer`,
    /// checked by the compiler alongside this predicate).
    ///
    /// This is the semantic half of the layer decision. The engine keeps the
    /// strategic half (offscreen texture vs direct draw); neither side leans
    /// on the other's vocabulary.
    #[inline(always)]
    pub fn requires_isolation(&self) -> bool {
        self.effect.as_ref().is_some_and(|e| !e.is_empty())
            || self.overlay.is_some()
            || self
                .shape
                .as_ref()
                .is_some_and(|s| !s.is_empty() && s.stages.iter().any(|st| st.requires_backdrop()))
            || self.material.as_ref().is_some_and(|m| {
                !m.is_empty() && m.stages().iter().any(|st| st.requires_backdrop())
            })
    }

    /// Identity of all four chains, for cross-frame cache keys.
    #[inline]
    pub fn ptr_eq(&self, other: &Self) -> bool {
        self.shape == other.shape
            && self.material == other.material
            && self.overlay == other.overlay
            && self.effect == other.effect
    }
}

impl fmt::Debug for LayerPaint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LayerPaint")
            .field("shape", &self.shape)
            .field("material", &self.material)
            .field("overlay", &self.overlay)
            .field("effect", &self.effect)
            .finish()
    }
}
