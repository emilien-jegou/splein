//! Retained tree: the arena of nodes every pass reads and writes.
//!
//! The tree is the engine's shared memory. The reconciler builds it, layout places it,
//! damage/compile read it, input mutates slices of it — so its shape *is* the coupling
//! map of the whole crate. Read this module when any pass misbehaves; the bug is usually
//! a field here being written by the wrong pass or read at the wrong time.
//!
//! # The leaf contract
//!
//! [`Primitive`] is the polymorphic leaf capability set the engine calls — it is the
//! *only* extension point a leaf element needs. Each method maps to one frame phase:
//! `measure`/`min_content` → layout, `paint` → compile/emit, `update_bindings` → the
//! scheduler's react pass, selection/content capabilities → input and
//! selection, `reconcile` → structural diffing (return a [`LeafChange`] with the dirty
//! flags a content change re-opens), `as_any` → same-type reconciliation. A
//! third-party element implements it, wraps itself in [`PrimitiveDef`], and reaches every
//! pass with zero engine or macro changes; the element builders live aboveders
//! live in `riode-primitives` on exactly the same terms.
//!
//! # The pieces
//!
//! - [`TreeArena`]: generational arena (`insert`/`remove`, hierarchy, key lookup,
//!   absolute transforms). `NodeId` is index + generation — stale handles fail loudly
//!   instead of aliasing recycled slots.
//! - [`LayoutNode`]: style + geometry + [`NodeState`]. `resolved_rect` is the layout
//!   box (parent space); `absolute_rect` the stored screen box; `effective_transform`
//!   folds declared + pose + compositor overrides.
//! - [`NodeState`]: per-node runtime state, **grouped by owning domain** —
//!   [`CoreState`] (dirty/cache/bindings/presence/keys/light: the tree's own),
//!   [`InputState`] (handlers/focus), opaque leaf state (see [`LeafStateSlot`]),
//!   [`SceneState`] (retained chunk), [`PaintState`] (committed bounds).
//!   Each group moves with the code that owns it if this ever splits again.
//! - [`DirtyFlags`]: `MEASURE` (reshape), `LAYOUT` (replace), `PAINT` (repaint),
//!   `SCROLL` (paint-class offset shift: moves transforms, never boxes),
//!   are paint-only; content is measure; structure goes through reconciliation.
//! - [`mark_node_dirty`]: upward invalidation to layout boundaries. Prefer it over
//!   touching flags by hand — it maintains the boundary protocol.
//!
//! # Showcase
//!
//! ```ignore
//! use riode::prelude::*;
//! use riode::runtime::Engine;
//! use riode::tree::{DirtyFlags, NodeId};
//!
//! let mut engine = Engine::headless(400, 300);
//! engine.mount(group().width(400.0).height(300.0).key("root"));
//! engine.frame();
//!
//! // Read geometry through the query API (preferred over reaching into the arena):
//! let r = engine.rect("root").expect("mounted");
//! assert_eq!((r.width, r.height), (400.0, 300.0));
//!
//! // Dirty by hand only when no signal owns the change (tests, tooling):
//! engine.with_arena(|arena, root| {
//!     arena.mark_dirty(root, DirtyFlags::PAINT);
//! });
//! ```
//!
//! # Module map
//!
//! | Module | Holds |
//! |--------|-------|
//! | [`arena`] | [`TreeArena`], hierarchy, key registry lookups, absolute math |
//! | [`node`] | [`LayoutNode`], [`PaintLayer`], stacking/opacity/transform queries |
//! | [`state`] | [`NodeState`] + the five domain groups |
//! | [`slot_phase`] | [`SlotPhase`]: what a live slot is doing, derived from the runs it carries |
//! | [`style`] | [`NodeStyle`]: width/height/layout/margin/appearance/z/hit-test |
//! | [`binding`] | [`NodeBindings`]: reactive property evaluators (width/pose/fill/…) |
//! | [`kind`] | [`NodeKind`] (Group/Leaf) + [`Primitive`] trait |
//! | [`flags`] / [`invalidation`] / [`cache`] / [`registry`] / [`router`] / [`id`] | [`DirtyFlags`], [`mark_node_dirty`], [`LayoutCache`], [`KeyRegistry`], [`SubscriberRouter`], [`NodeId`] |
//!
//! # Pitfalls
//!
//! - `with_arena` hands out a read-only `&TreeArena`. It used to hand out a mutable one; the
//!   mutable door is `TreeArena::edit_style` (style only) and `get_mut` is `pub(crate)`, so a crate
//!   outside the tree cannot reach identity, kind, reactive handles or dirty flags at all.
//! - `SUBTREE_DIRTY` propagates upward; `PAINT`/`SCROLL` do not need layout. Marking `LAYOUT`
//!   when only paint changed forces a full pass for nothing — check
//!   `tests/pipeline_stage1_invalidation.rs` for the class table.
//! - Cached content layouts (the leaf's opaque state) are shared `Arc`s: clearing
//!   one node's cache must not mutate the layout another node still reads.

mod imports {
    pub(super) use crate::foundation::{Clip, Outsets, Point, ResolvedRect, Transform};
}

mod bounds;
pub mod arena;
pub mod binding;
pub mod cache;
pub mod flags;
pub mod id;
pub mod invalidation;
pub mod kind;
pub mod primitive_adapter;
pub mod node;
pub mod pose;
pub mod presence_report;
pub mod rect_epoch;
pub mod registry;
pub mod router;
pub mod shape_watch;
pub mod slot_phase;
pub mod state;
pub mod style;

pub use arena::{ChildIter, TreeArena};
pub use presence_report::{PendingPresence, PresenceCompletion, PresencePhase};
pub use binding::NodeBindings;
pub use cache::LayoutCache;
pub use flags::DirtyFlags;
pub use id::NodeId;
pub use invalidation::mark_node_dirty;
pub use kind::{EditOutcome, LeafChange, PrimitiveDirt, MeasureCtx, NodeKind, Primitive};
pub use primitive_adapter::{PrimitiveAdapter, PaintCall, PrimitiveRefit, PrimitiveShape};
pub use node::{LayoutNode, PaintLayer};
pub use registry::KeyRegistry;
pub use router::{SubscriberCounts, SubscriberRouter};
pub(crate) use slot_phase::SlotPhase;
pub use state::{CoreState, InputState, LeafStateSlot, NodeState, PaintState, SceneState};
pub use style::NodeStyle;

#[cfg(test)]
#[path = "node_bounds_tests.rs"]
mod node_bounds_tests;
#[cfg(test)]
#[path = "node_camera_tests.rs"]
mod node_camera_tests;
#[cfg(test)]
#[path = "key_registry_tests.rs"]
mod key_registry_tests;
