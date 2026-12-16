//! Flexbox layout: from size intents to placed boxes.
//!
//! Every node declares an *intent* ([`Size`](crate::foundation::Size) pixels,
//! `Fit` content, `Fill` leftover, `Percent` ratio); this module
//! resolves intents into `resolved_rect`s top-down, then reports what it did in a
//! [`LayoutResult`]. It never paints and never reads pixels — content is measured through
//! shaping callbacks, not rasterized.
//!
//! # How a frame lays out
//!
//! 1. **Measure** (`measure`, `group_measure`, `min_size`): bottom-up intrinsic sizes —
//!    how big each subtree *wants* to be, including paragraphs measured at candidate widths
//!    and CSS `min-*: auto` shrink floors.
//! 2. **Allocate** (`allocate_main`, `allocate_cross`, `allocate_absolute`): top-down
//!    distribution of the parent's box along the main axis (weighted `fill`/shrink with margin
//!    preservation), cross-axis alignment, and anchored absolute children.
//! 3. **Report** (`report`): every recomputed node and every cache hit lands in
//!    [`LayoutResult`], which is what the boundary/isolation tests assert on.
//!
//! The entry point is [`layout_node_full`]; the
//! scheduler calls it once for a full pass or once per layout boundary for isolated
//! passes (see [`crate::runtime::scheduler`]).
//!
//! # Showcase
//!
//! Layout is declarative — you state intents, the engine places boxes:
//!
//! ```ignore
//! use riode::prelude::*;
//!
//! group()
//!     .direction(Direction::Horizontal)   // main axis: x
//!     .width(600.0)
//!     .height(100.0)
//!     .gap(8.0)                           // fixed spacing between children
//!     .alignment(Alignment::Center)       // cross axis: y
//!     .children([
//!         group().width(50.0).height(100.0),          // fixed: exactly 50
//!         group().width(Size::fill()).height(100.0),  // fill: 600 − 50 − 8
//!         group().width(Size::fit()).height(100.0)    // fit: content width
//!             .children([/* element leaves */]),
//!     ])
//! ```
//!
//! # Caching contract
//!
//! A node whose constraints and inputs are unchanged is served from
//! [`LayoutCache`](crate::tree::LayoutCache) without remeasuring — the `record_cached`
//! entries in [`LayoutResult`]. Fixed-size subtrees are layout *boundaries*: dirt inside
//! them never escapes, so a counter ticking in one card can't relayout the page. Tests in
//! `tests/pipeline_stage2_layout.rs` pin every clause of this contract.
//!
//! # Pitfalls
//!
//! - `Fill` inside an unbounded (`Fit`) parent resolves against infinity and clamps —
//!   usually to zero. A fill child that vanishes almost always has an unbounded ancestor.
//! - Content measurement needs a *final* width before heights are derived; the engine
//!   resolves cross sizes first for exactly this reason. Custom [`Primitive`](crate::tree::Primitive)s must
//!   honor the same order in `measure` or wrapped content above them mismeasures.

/// Outside dependencies, gathered for the passes beside this one — the module-boundary rule: a
/// pass reaches its crate-level imports through here, never through `crate::` from inside the
/// folder.
mod imports {
    // `Flex` is not here any more: the share of the free space a box claims is part of its size
    // (`Size::Fill { weight }`), and nothing in the layout pass names the type now that the `fit`
    // promotion is gone — only `NodeStyle::flex` returns one, one module over.
    pub(super) use crate::dsl::ElementRef;
    pub(super) use crate::foundation::{
        Alignment, Anchor, ArrangerRef, Available, AxisMetrics, Bound, ChildBox, Constraints,
        DesiredSize, Direction, Distribution, Floor, Intrinsic, IntrinsicSize, LayoutPresence,
        Margin, Pack, Padding, Point, Position, Px, ResolvedRect, Room, Sharing, Size, Slot, Track,
        TrackList, Wrap,
    };
    pub(super) use crate::runtime::frame_profile::component_work_span;
    pub(super) use crate::tree::kind::MeasureCtx;
    pub(super) use crate::tree::{
        DirtyFlags, LayoutCache, LayoutNode, NodeId, NodeStyle, TreeArena,
    };
    // The report attributes time per subtree (`report::SubtreeLayout`), and the pass times
    // boundaries as it reaches them.
    #[cfg(test)]
    pub(super) use crate::dsl::place::Coord;
    #[cfg(test)]
    pub(super) use crate::foundation::ZIndex;
    #[cfg(test)]
    pub(super) use crate::input::hit::hit_chain;
    #[cfg(test)]
    pub(super) use crate::reactive::ambient_guard;
    #[cfg(test)]
    pub(super) use crate::reactive::ReactiveRuntime;
    #[cfg(test)]
    pub(super) use crate::tree::NodeKind;
    pub(super) use std::time::{Duration, Instant};
}

pub(crate) mod allocate_absolute;
pub(crate) mod allocate_cross;
pub(crate) mod allocate_main;
pub(crate) mod bands;
pub(crate) mod baseline;
pub(crate) mod buckets;
pub(crate) mod cross;
pub(crate) mod custom;
pub(crate) mod desired;
pub(crate) mod engine;
pub(crate) mod grid;
pub(crate) mod group_measure;
pub(crate) mod intrinsics;
pub(crate) mod masonry;
pub(crate) mod measure;
pub(crate) mod min_size;
pub(crate) mod placement_order;
pub(crate) mod prepare;
pub(crate) mod report;
pub(crate) mod share;
pub(crate) mod tracks;
pub(crate) mod transaction;
pub(crate) mod wrap;

pub(crate) mod forget;

pub(crate) use engine::layout_node_full;
pub(crate) use report::LayoutResult;

// The only two names an app writes in this module: a transaction window and a
// forget. Every pass in here (`engine`, `measure`, `allocate_*`, `report`) is
// the frame's own arithmetic and is crate-private — the module is public for its
// two verbs, not for its machinery.
pub use forget::forget;
pub use transaction::transaction;

#[cfg(test)]
#[path = "purity_tests.rs"]
mod purity_tests;

#[cfg(test)]
#[path = "overlay_tests.rs"]
mod overlay_tests;

#[cfg(test)]
#[path = "world_placement_tests.rs"]
mod world_placement_tests;

#[cfg(test)]
#[path = "placement_epoch_tests.rs"]
mod placement_epoch_tests;
