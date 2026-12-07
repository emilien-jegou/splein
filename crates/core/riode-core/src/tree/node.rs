// Responsibility: Retained arena node aggregating style, geometry, and runtime state.

use crate::foundation::{Clip, Geo, Key, Point, ResolvedRect, Size, Transform, ZIndex};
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentOwner {
    pub type_name: &'static str,
    pub instance: Option<Rc<str>>,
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
    pub kind: NodeKind,
    pub style: NodeStyle,
    pub resolved_rect: ResolvedRect,
    pub absolute_rect: ResolvedRect,
    pub transform: Transform,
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
            kind,
            style: NodeStyle::default(),
            resolved_rect: ResolvedRect::ZERO,
            absolute_rect: ResolvedRect::ZERO,
            transform: Transform::IDENTITY,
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
        let combined = self.transform;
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

    pub const AA_PAD: f32 = 1.0;

    pub fn compute_visual_bounds(&self, tx: &Transform, active_clip: Option<Clip>) -> ResolvedRect {
        let (w, h) = (self.resolved_rect.width, self.resolved_rect.height);
        let corners = [
            Point::new(0.0, 0.0),
            Point::new(w, 0.0),
            Point::new(0.0, h),
            Point::new(w, h),
        ];
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for corner in corners {
            let p = tx.transform_point(corner);
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        let bounds = ResolvedRect::new(
            min_x - Self::AA_PAD,
            min_y - Self::AA_PAD,
            (max_x - min_x) + 2.0 * Self::AA_PAD,
            (max_y - min_y) + 2.0 * Self::AA_PAD,
        );
        active_clip.map_or(bounds, |clip| clip.restrict(&bounds))
    }

    /// Painted bounds: the node box grown by every outward-painting stage
    /// (`Stroke::outsets`, `Shadow::outsets`, …), then transformed. Hit
    /// testing intentionally continues to use `compute_visual_bounds`.
    pub fn compute_paint_bounds(
        &self,
        tx: &Transform,
        active_clip: Option<ResolvedRect>,
    ) -> ResolvedRect {
        let geo = self.geo();
        let boxed = ResolvedRect::new(0.0, 0.0, geo.width(), geo.height());
        let reached = self.style.paint.outsets(&geo).grow(&boxed);
        let corners = [
            Point::new(reached.x, reached.y),
            Point::new(reached.right(), reached.y),
            Point::new(reached.x, reached.bottom()),
            Point::new(reached.right(), reached.bottom()),
        ];
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for corner in corners {
            let p = tx.transform_point(corner);
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        let bounds = ResolvedRect::new(
            min_x - Self::AA_PAD,
            min_y - Self::AA_PAD,
            max_x - min_x + 2.0 * Self::AA_PAD,
            max_y - min_y + 2.0 * Self::AA_PAD,
        );
        active_clip.map_or(bounds, |clip| bounds.intersect(&clip))
    }

    fn project_aa(tx: &Transform, rect: ResolvedRect, pad: f32) -> ResolvedRect {
        let corners = [
            Point::new(rect.x, rect.y),
            Point::new(rect.x + rect.width, rect.y),
            Point::new(rect.x, rect.y + rect.height),
            Point::new(rect.x + rect.width, rect.y + rect.height),
        ];
        let (mut min_x, mut min_y) = (f32::MAX, f32::MAX);
        let (mut max_x, mut max_y) = (f32::MIN, f32::MIN);
        for corner in corners {
            let p = tx.transform_point(corner);
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        ResolvedRect::new(
            min_x - pad,
            min_y - pad,
            (max_x - min_x) + 2.0 * pad,
            (max_y - min_y) + 2.0 * pad,
        )
    }

    pub fn compute_layout_bounds(&self, tx: &Transform) -> ResolvedRect {
        let (w, h) = (self.resolved_rect.width, self.resolved_rect.height);
        Self::project_aa(tx, ResolvedRect::new(0.0, 0.0, w, h), 0.0)
    }

    pub fn geo(&self) -> Geo {
        Geo::new(
            self.resolved_rect.width,
            self.resolved_rect.height,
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
