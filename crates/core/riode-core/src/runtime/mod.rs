//! Engine orchestration: the frame, the scheduler, and everything a frame reports.
//!
//! [`Engine`] is the single-point facade the outside world talks to. Inside, each frame
//! runs the same passes in the same order ([`frame::run_frame_passes`]):
//!
//! 1. **Tick** — advance the clock; tickers integrate.
//! 2. **Input** — dispatch queued pointer/key events ([`pointer_input`]).
//! 3. **React** — drain dirty subscribers into node bindings; reconcile structural changes.
//! 4. **Layout** — [`FrameScheduler::commit_frame`]: boundaries or full pass.
//! 5. **Post-layout** — client callbacks that must see fresh geometry (FLIP sampling).
//! 6. **Damage → compile → bounds** — the [`crate::pipeline`] passes.
//! 7. **Report** — [`FrameReport`] with stats + full [`FrameDiagnostics`].
//!
//! # Showcase
//!
//! Headless (tests, benchmarks, tooling) — no window, no backend:
//!
//! ```ignore
//! use riode::prelude::*;
//! use riode::runtime::{Engine, FrameReport};
//!
//! let mut engine = Engine::headless(400, 300);
//! let count = engine.signal("1".to_string());
//! engine.mount(
//!     group().width(400.0).height(300.0)
//!         .children([/* element builders */]),
//! );
//! engine.frame();                       // warmup: mount, lay out, paint everything
//!
//! count.set("2".to_string());           // one write…
//! let FrameReport { stats, diagnostics: diag, .. } = engine.frame();
//! assert!(stats.laid_out);              // …re-laid out (content remeasures)…
//! assert_eq!(diag.layout.recomputed_nodes.len(), 1); // …exactly that content’s box…
//! assert_eq!(diag.spatial.damaged_rects.len(), 1);   // …and repainted exactly once.
//! ```
//!
//! Geometry reads go through [`node_query::NodeQuery`] (`engine.rect(key)` for the
//! laid-out box, `engine.absolute_rect(key)` for the tight projected box, `engine.transform(key)`
//! for the painted transform, `engine.hit_test(x, y)` down the same path as real pointer
//! events). For scripted interaction + pixels, prefer the `Harness`
//! (`riode_tiny_skia::testing`) over driving `Engine` by hand.
//!
//! # Module map
//!
//! | Module | Holds |
//! |--------|-------|
//! | [`engine`] | [`Engine`]: mount/resize/frame/input queueing, arena + scene ownership |
//! | [`scheduler`] | [`FrameScheduler`]: reactive drainage, boundary collection, layout dispatch |
//! | [`frame`] | [`frame::run_frame_passes`]: the pass sequence itself |
//! | [`boundary`] | Layout boundary collection + nested-boundary pruning |
//! | [`node_query`] | [`node_query::NodeQuery`]: key-based geometry reads |
//! | [`pointer_input`] | Event queue → router dispatch bridge |
//! | [`diagnostics`] / [`report`] | [`FrameDiagnostics`], [`FrameReport`], and friends |
//!
//! # Pitfalls
//!
//! - `engine.frame()` on an idle tree does almost nothing (no layout, no damage, zero
//!   commands) — that invariant is pinned by `tests/pipeline_stage5_compile.rs`, and any
//!   commit that breaks it has a performance bug, not a test bug.
//! - `Engine::headless` builds without any UI attached; `Engine::new` takes one.
//!   tests that skip `headless` shape tofu.
//! - `with_arena` hands out a read-only `&TreeArena` plus one `NodeId` — it is for
//!   diagnostics and tests, and it cannot mutate. A pass that needs writes grows a narrow
//!   `TreeArena` method instead of reaching through it.

pub use clock::now_secs;
pub use component_metrics::{set_component_build_metrics_enabled, ComponentBuildMetric};
pub use deferred::DeferredNodes;
pub use diagnostics::{
    renderer_timing_enabled, set_renderer_timing_enabled, CompileDiagnostics, EngineDiagnostics,
    FrameDiagnostics, FrameTimings, GlyphCounters, GpuPassTimes, InputEventCounts,
    InvalidationDiagnostics, LayoutDiagnostics, RendererCounters, SpatialDiagnostics, SubtreeTiming,
};
#[cfg(feature = "devtools")]
pub use engine::DevAxis;
pub use engine::Engine;
pub use incident::{Incident, IncidentKind, Site};
pub use report::FrameReport;
pub use scheduler::{FrameScheduler, FrameStats};
pub use semantic_markers::{
    probe as semantic_probe, set_demanded_markers,
    take_frame_samples as take_semantic_marker_samples, Marker, MarkerSamples,
    Probe as SemanticProbe,
};

mod imports {
    pub(super) use crate::dsl::{cleanup::purge_node, presence_exit::ExitRun};
    pub(super) use crate::tree::{DirtyFlags, NodeId, SlotPhase};
    pub(super) use crate::foundation::narrow;
    // What the scroll-timeline step's fixture builds a tree from. Gathered here rather than in the
    // test file because a module states its outside dependencies once, in its `mod.rs`.
    #[cfg(test)]
    pub(super) use crate::anim::scroll_range::{crossing, TimelineRange};
    #[cfg(test)]
    pub(super) use crate::dsl::presence::ExitTargets;
    #[cfg(test)]
    pub(super) use crate::dsl::{ChildSegment, Element, ContainerDef, ScrollTimeline};
    #[cfg(test)]
    pub(super) use crate::foundation::{Key, Position, Sizing, Size, Transform};
}

pub mod boundary;
pub(crate) mod callback_budget;
pub mod clock;
pub(crate) mod component_metrics;
pub(crate) mod instances;
pub mod deferred;
pub mod diagnostics;
pub mod engine;
#[cfg(test)]
#[path = "engine_teardown_tests.rs"]
mod engine_teardown_tests;
#[cfg(test)]
#[path = "session_isolation_tests.rs"]
mod session_isolation_tests;
#[cfg(test)]
#[path = "frame_counters_tests.rs"]
mod frame_counters_tests;
#[cfg(test)]
#[path = "boundary_tests.rs"]
mod boundary_tests;
pub mod frame;
pub mod frame_profile;
pub mod frame_trace;
pub mod incident;
pub mod node_query;
pub mod panic;
pub mod pointer_input;
pub mod presence_step;
pub mod report;
pub mod scheduler;
pub mod scroll_timeline_step;
pub mod semantic_markers;
