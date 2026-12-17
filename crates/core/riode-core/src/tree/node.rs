// Responsibility: Retained arena node aggregating style, geometry, and runtime state.

use crate::foundation::{Camera, Geo, Key, ResolvedRect, Size, Transform, ZIndex};
use crate::pipeline::layout_motion::LayoutOffset;
use crate::scene::RectSettle;
use crate::tree::kind::NodeKind;
use crate::tree::state::NodeState;
use crate::tree::style::NodeStyle;
use std::{
    cell::Cell,
    ops::{Deref, DerefMut},
    rc::Rc,
};

/// Named component boundary retained on its root layout node for downstream
/// work attribution. `instance` is the hook-scope identity, when available.
///
/// `manifest` is the component's own [`ComponentArg`](crate::dsl::component_manifest::ComponentArg)
/// list — the props its tag accepts, as its `#[component]` wrote them. It rides here rather than in a
/// name → manifest registry because the wrapper names its props type, so the constant is in scope at
/// the boundary: the reader asks the *node* what it is, and the answer travels with the instance. A
/// component with no props (a custom scope, a generic one) carries the empty slice, which costs
/// nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentOwner {
    pub type_name: &'static str,
    pub instance: Option<Rc<str>>,
    pub manifest: &'static [crate::dsl::component_manifest::ComponentArg],
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PaintLayer {
    Below(i32),
    Above(i32),
}

impl PaintLayer {
    #[inline(always)]
    pub fn z(self) -> i32 {
        match self {
            Self::Below(z) | Self::Above(z) => z,
        }
    }
}

#[derive(Default)]
pub struct LayoutNode {
    /// The identity this node was bound under, if any.
    ///
    /// Crate-only, read through [`Self::key`]: identity is written by the reconciler
    /// (`TreeArena::bind_key` and the build that binds a node), never by a consumer that found the
    /// node — a key overwritten from outside merges or steals another subtree's per-key hook state.
    pub(crate) key: Option<Key>,
    pub component_owner: Option<ComponentOwner>,
    /// The hook scope whose body produced this node — the one owner record a removal consults.
    ///
    /// A body has no node while it runs, so everything a hook allocates (signals, effects, cells,
    /// tasks) is filed in the runtime under the scope the body was entered in. This field is how a
    /// removal finds that scope again: a body's `use_exit` departure, its `hook_states` entry, its
    /// `keyed_hook_states` slots — all of it is keyed by this value, and nothing else in the tree
    /// knows it.
    ///
    /// Two element kinds stamp it. A `#[component]` stamps the scope its body ran in. A keyed list
    /// row stamps the scope `enter_keyed` minted, on every top-level element the row produced, so
    /// the runtime counts *nodes* against a scope and disposes the scope's state when the last one
    /// leaves. That count is why a row of four boxes does not lose its state when the first of the
    /// four is purged.
    pub(crate) owner_scope: Option<crate::reactive::scope_identity::ScopeIdentity>,
    pub kind: NodeKind,
    pub style: NodeStyle,
    pub resolved_rect: ResolvedRect,
    pub absolute_rect: ResolvedRect,
    pub transform: Transform,
    /// The camera this node projects its subtree with, when it is a plane.
    ///
    /// A camera is not a transform: its matrix depends on the box (`Camera::plane_transform` folds
    /// the origin term through the centre of the box the engine scales about), so it cannot be stated
    /// as a `transform=` prop and resolved at build. It rides here and [`Self::effective_transform`]
    /// composes it, which is why every consumer — compile, partition, stacking, damage, hit testing —
    /// sees a plane's projection without knowing what a plane is.
    pub camera: Option<Camera>,
    pub abs_tx: Cell<Transform>,
    pub abs_tx_frame: Cell<u64>,
    pub state: NodeState,
    pub rect_settle: RectSettle,
    /// The displacement this box is drawn at while layout catches up on it.
    ///
    /// Seeded by the layout pass the moment it overwrites a box whose origin
    /// changed, decayed by the engine's layout-motion step, and read through
    /// [`Self::painted_rect`] by every consumer of "where is this box on
    /// screen". `None` — a box that is not moving — costs one discriminant and
    /// keeps the placement arithmetic bit-identical to a build without the
    /// feature.
    pub(crate) layout_offset: Option<LayoutOffset>,
    /// Set by [`crate::layout::forget`]: the next placement of this box reads it as new, so the
    /// delta it would have glided from is not measured. Consumed by that placement.
    pub forget_layout: bool,
}

impl LayoutNode {
    /// Whether this node re-resolves its whole layout from a closure every drain.
    ///
    /// One group-layout binding answers every layout field the box can state live (margin, padding,
    /// flow, clip, mode, band), so a box that pays for it pays for all of them. A probe or a tool asks
    /// this to know whether a stated value is a number or a per-frame read — the difference the
    /// static-path work exists to make visible.
    pub fn has_group_layout_binding(&self) -> bool {
        self.state
            .core
            .bindings
            .store()
            .is_some_and(|store| store.group_layout.is_some())
    }

    /// The identity this node was bound under, if any.
    ///
    /// The read half of [`Self::key`]: consumers name a node, they do not re-key it.
    pub fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    pub fn new(kind: NodeKind) -> Self {
        Self {
            key: None,
            component_owner: None,
            owner_scope: None,
            kind,
            style: NodeStyle::default(),
            resolved_rect: ResolvedRect::ZERO,
            absolute_rect: ResolvedRect::ZERO,
            transform: Transform::IDENTITY,
            camera: None,
            abs_tx: Cell::new(Transform::IDENTITY),
            abs_tx_frame: Cell::new(0),
            state: NodeState::default(),
            rect_settle: RectSettle::default(),
            layout_offset: None,
            forget_layout: false,
        }
    }

    #[inline(always)]
    pub fn is_group(&self) -> bool {
        self.kind.is_group()
    }

    #[inline(always)]
    pub fn is_selectable(&self) -> bool {
        self.kind.is_selectable()
    }

    #[inline(always)]
    pub fn is_layout_boundary(&self) -> bool {
        !self.style.position.is_absolute()
            && matches!(self.style.width, Size::Fixed(_))
            && matches!(self.style.height, Size::Fixed(_))
    }

    /// Whether this box's own size is resolved without reading its content.
    ///
    /// The question boundary *selection* asks, and a weaker one than [`Self::is_layout_boundary`]:
    /// a `w="fill" h=260` card is not a fixed boundary, but nothing inside it can change its size
    /// either — the width came from the parent's content box and the height was stated. So a change
    /// confined to its subtree cannot move the card, and the frame that relaid the whole document
    /// for one keystroke in such a card was doing so for want of this distinction, not for want of
    /// correctness.
    pub fn bounds_content(&self) -> bool {
        self.style.width.measures_content() || self.style.height.measures_content()
    }

    #[inline(always)]
    pub fn content(&self) -> Option<String> {
        self.kind.content()
    }

    #[inline(always)]
    pub fn is_content_empty(&self) -> bool {
        self.content().is_none_or(|s| s.is_empty())
    }

    #[inline(always)]
    pub fn content_len(&self) -> usize {
        self.content().map_or(0, |s| s.len())
    }

    #[inline(always)]
    pub fn effective_transform(&self) -> Transform {
        let combined = match self.camera {
            // The plane's own pose first, then the projection of the space it holds.
            Some(camera) => camera
                .plane_transform((self.resolved_rect.width, self.resolved_rect.height))
                .multiply(&self.transform),
            None => self.transform,
        };
        self.about_centre(combined)
    }

    /// The node's own frame: its pose, and **not** the projection its children are drawn in.
    ///
    /// A plane's camera projects what is *inside* it — the children are placed in world units and
    /// the matrix is what turns those units into window points. The plane's own box is still stated
    /// in layout space, and geometry that asks "where is this box" has to answer without the
    /// projection: hit testing a plane through its own camera put the clickable canvas wherever the
    /// world happened to have been panned to, and after a few pans the pile of screen the pointer
    /// was over stopped being the plane at all (`examples/draw`: a canvas that stopped panning).
    #[inline(always)]
    pub fn own_transform(&self) -> Transform {
        self.about_centre(self.transform)
    }

    /// A linear transform about the box's own centre, which is the origin a scale rotates around.
    #[inline(always)]
    fn about_centre(&self, combined: Transform) -> Transform {
        let linear = Transform {
            tx: 0.0,
            ty: 0.0,
            ..combined
        };
        if linear == Transform::IDENTITY {
            return combined;
        }
        let (cx, cy) = (
            self.resolved_rect.width * 0.5,
            self.resolved_rect.height * 0.5,
        );
        Transform {
            tx: combined.tx + cx - (combined.a * cx + combined.c * cy),
            ty: combined.ty + cy - (combined.b * cx + combined.d * cy),
            ..combined
        }
    }

    /// The box this node is drawn at: its layout rect, displaced by any
    /// layout-motion offset still in flight.
    ///
    /// The one accessor every geometry consumer reads — damage, compile, the
    /// stacking walk, hit testing, the absolute-transform chain — so a box that
    /// is gliding can never be painted in one place, damaged in another and
    /// clicked in a third. `resolved_rect` stays layout's answer: it is what
    /// the layout pass writes and what a client measures against
    /// (`ElementRef::rect`), because a client sampling its own animated
    /// position would chase its own tail.
    ///
    /// With nothing in flight this returns `resolved_rect` untouched — no
    /// addition is performed — so a still tree compiles, damages and hit-tests
    /// bit-identically to a build without the builtin.
    #[inline(always)]
    pub fn painted_rect(&self) -> ResolvedRect {
        crate::pipeline::layout_motion::painted_rect(self)
    }

    /// Whether this node draws anything at all: the one predicate the paint walk, the hit chain and
    /// the focus walk share, so a node that is not drawn cannot be clicked or tabbed to either.
    ///
    /// Two facts, because they are two: `visible` is the node's own pixels, `presence` is whether it
    /// holds a slot at all.
    #[inline(always)]
    pub fn contributes_paint(&self) -> bool {
        self.style.visible && self.state.core.presence.occupies_space()
    }

    #[inline(always)]
    pub fn creates_stacking_context(&self) -> bool {
        !self.style.z_index.is_auto() || self.style.is_overlay
    }

    /// Whether this node can be baked and replayed on its own even though it paints no window.
    ///
    /// The boundary the tree already knows from layout (`runtime/boundary.rs`): a box whose own size
    /// is resolved *without reading its content* cannot be moved by anything beneath it, so what is
    /// under it can be retained and replayed while a sibling changes. A `w="fill" h=260` card is the
    /// shape; a text leaf, which measures its content, is not.
    ///
    /// Whether a boundary is *sound* at a given place is not this predicate's question — a chunk root
    /// and an inline sibling stop interleaving, and an in-pass `stroke=` band would land under it. Both
    /// conditions live in one place, `pipeline/compile/chunk_rule.rs`, which every walk that decides
    /// chunk membership calls.
    #[inline(always)]
    pub fn splits_content_chunk(&self) -> bool {
        !self.style.position.is_absolute() && !self.bounds_content() && self.contributes_paint()
    }

    /// Whether this node paints a stage over its own children, which only matters for paint order when
    /// that stage stays inside the node's own chunk (`compile::chunk_rule::band_in_pass`).
    #[inline(always)]
    pub fn paints_over_children(&self) -> bool {
        self.style.paint.after_children.is_some()
    }

    /// Whether this node paints in a window of its own — its own chunk — rather than inline into its
    /// parent's stream.
    ///
    /// Two facts say so. A node that clips, or that hangs absolute, paints in a box the enclosing
    /// chunk's bounds do not describe, so compiling it inline interleaves its pixels with whatever
    /// else that chunk holds — a later-sibling scrollbar thumb compiled inline into the root chunk
    /// painted under the rows a content group had already spawned.
    ///
    /// Every walk that decides chunk membership reads this one predicate: the two paint walks
    /// (`Partition::collect`, `compile_node_hierarchy`, `build_stacking_tree`) and the hit walk
    /// (`child_layers`), which must agree with them or a click lands on whatever the paint order
    /// says is not there.
    #[inline(always)]
    pub fn owns_paint_window(&self) -> bool {
        self.style.clip.any() || self.style.position.is_absolute()
    }

    /// Whether this node's ancestors' clips describe nothing it paints.
    ///
    /// One case: a box placed against the window (`position="fixed"`). It is already outside the
    /// page's layout, so it is outside the page's clips too — a toast anchored to the window edge is
    /// not clipped by the scroll box it is written inside, which is the whole reason an author
    /// chooses `fixed` over `absolute`. Everything else inherits: an inner box's clip is a promise
    /// to its descendants.
    ///
    /// The compile pass, the recursive reference walk and the hit walk all read this, so paint and
    /// reachability cannot disagree about which boxes the page's clips still reach.
    #[inline(always)]
    pub fn escapes_ancestor_clips(&self) -> bool {
        self.style.position.is_fixed()
    }

    #[inline]
    pub fn paint_layer(&self) -> PaintLayer {
        let z = if self.style.is_overlay {
            self.style.z_index.level().max(ZIndex::OVERLAY.level())
        } else {
            self.style.z_index.level()
        };
        if z < 0 {
            PaintLayer::Below(z)
        } else {
            PaintLayer::Above(z)
        }
    }

    pub fn geo(&self) -> Geo {
        Geo::new([self.resolved_rect.width, self.resolved_rect.height],
            [0.0; 4],
            0.0,
        )
    }
}

impl Deref for LayoutNode {
    type Target = NodeStyle;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        &self.style
    }
}

impl DerefMut for LayoutNode {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.style
    }
}
