//! Frame passes between layout and rasterization: damage, compile, bounds.
//!
//! After [`crate::layout`] places boxes, each frame funnels through three passes, in this
//! order — the order is load-bearing, each pass consumes the previous one's output:
//!
//! 0. **Layout motion** ([`run_layout_motion`](layout_motion::run_layout_motion)): decay the
//!    per-box offset a moved box is drawn at — the builtin FLIP. It sits between layout and
//!    damage because the offset is measured against the boxes layout just produced, and the
//!    damage pass below has to cover where a box is *drawn*, not where its slot is.
//! 1. **Damage** ([`DamagePlan::compute`](damage::DamagePlan::compute)): which screen regions
//!    against last frame's committed bounds. New paint is clipped to the active clip;
//!    old bounds stay unclipped so vacated pixels always clear. On resize, the preserved
//!    canvas rect is carved out so stationary content is never redamaged.
//! 2. **Compile** ([`CompileResult::compile`](compile::CompileResult::compile)): turns the
//!    retained tree into a [`Scene`](crate::scene::Scene) of chunks. Builds the stacking
//!    tree (z-index partitioned, stable-sorted so equal z resolves by tree order), culls
//!    in), and replays retained chunks for clean subtrees (`O(1)` bypass).
//! 3. **Bounds** ([`commit_painted_bounds`]): writes every
//!    node's compiled screen-space bounds back into the arena, so next frame's damage has
//!    something to compare against.
//!
//! # Showcase
//!
//! You rarely call these directly — [`crate::runtime::Engine::frame`] runs them — but the
//! diagnostics they produce are the primary way to understand (and test) a frame:
//!
//! ```ignore
//! let report = engine.frame();
//! // What recomputed, in outermost-first order (the root itself is never listed):
//! assert_eq!(report.diagnostics.layout.recomputed_nodes.len(), 1);
//! // What went stale on screen this frame:
//! assert_eq!(report.diagnostics.spatial.damaged_rects.len(), 1);
//! // How many *drawing* commands were emitted (chunk framing excluded):
//! assert!(report.diagnostics.compile.commands_emitted > 0);
//! ```
//!
//! The `tests/pipeline_stage{1..7}_*.rs` suites pin each pass clause by clause —
//! invalidation classes, boundary isolation, damage clustering, overlap repaints,
//! compile culling, raster reuse, present buffer-ages.
//!
//! # Pitfalls
//!
//! - Damage is *conservative by design*: an entry that is merely touching still merges,
//!   and AA fringe is always covered. If your damage rects look "too big" by a pixel,
//!   that pixel is the antialiasing guarantee working.
//! - `commands_emitted` counts `Draw*` only. A frame that emits 5 commands for one red
//!   box is not broken — the other 4 are chunk push/pop framing, deliberately excluded.
//!   still reaches the viewport is a bug the culler specifically refuses to have.

/// Outside dependencies, gathered for the pass modules beside this one — the
/// module-boundary rule: a pass reaches its crate-level imports through here,
/// never through `crate::` from inside the folder.
mod imports {
    pub(super) use crate::anim::config::layout_spring;
    pub(super) use crate::anim::track::ScalarTrack;
    pub(super) use crate::foundation::{Clip, Point, ResolvedRect, Transform};
    pub(super) use crate::render::DamageRegion;
    pub(super) use crate::tree::{
        DirtyFlags, LayoutNode, NodeId, SlotPhase, StaticProof, TreeArena,
    };
}

pub(crate) mod compile;
pub(crate) mod damage;
pub(crate) mod layout_motion;

#[path = "layout_motion_tests.rs"]
mod layout_motion_tests;

pub(crate) use compile::CompileResult;
pub(crate) use damage::{DamageOptions, DamagePlan};
