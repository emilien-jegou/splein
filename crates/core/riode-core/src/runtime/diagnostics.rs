// Single responsibility: Structured engine telemetry and frame performance diagnostics payload.

use crate::foundation::ResolvedRect;
use crate::tree::DirtyFlags;
use smallvec::SmallVec;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

static RENDERER_TIMING_ENABLED: AtomicBool = AtomicBool::new(false);

/// Enable opt-in renderer child-phase CPU timing while a benchmark recorder is
/// active. Counter collection is independent of this timing flag.
pub fn set_renderer_timing_enabled(enabled: bool) {
    RENDERER_TIMING_ENABLED.store(enabled, Ordering::Relaxed);
}

/// Whether the active application requested renderer child-phase timings.
pub fn renderer_timing_enabled() -> bool {
    RENDERER_TIMING_ENABLED.load(Ordering::Relaxed)
}

/// Complete telemetry snapshot of an executed engine frame.
#[derive(Clone, Debug, Default)]
pub struct FrameDiagnostics {
    pub frame_index: u64,
    /// True when the backend completed this frame's presentation successfully.
    pub presented: bool,
    pub timings: FrameTimings,
    pub invalidation: InvalidationDiagnostics,
    pub layout: LayoutDiagnostics,
    pub spatial: SpatialDiagnostics,
    pub compile: CompileDiagnostics,
    /// What the frame took out of the platform's input queue, by kind.
    ///
    /// Every event here was dispatched to a handler on its own, because nothing coalesces: two
    /// hundred pointer moves that arrived in the tenth of a second a frame took are two hundred
    /// handler runs and two hundred chances to write a signal. That is the baseline a coalescing
    /// policy would be measured against, and it is a count for the same reason the work counters
    /// are — it does not move with the host.
    pub input_events: InputEventCounts,
    /// How long the oldest input this frame dispatched had been waiting when the frame took it.
    ///
    /// The queue is drained by the frame boundary, so this is the part of input latency the engine
    /// owns: from the platform callback that queued the event to the frame that dispatched it. It is
    /// the counter a click that "takes a second to register" is decided by — `timings.input` cannot
    /// see it, because it starts when the queue is already full. `None` on a frame that dispatched
    /// nothing, which is not the same as a zero wait.
    pub input_wait: Option<Duration>,
    /// Generic renderer counters reported by the active presentation backend.
    pub renderer: RendererCounters,
    /// Primitives the active backend sink declined to rasterize (stub
    /// defaults). Non-zero = visible degradation; see
    /// [`crate::scene::SinkDiagnostics`].
    pub sink: crate::scene::SinkDiagnostics,
    /// Optional per-type component body-build timings. This excludes later
    /// layout, compilation, rasterization, and GPU work.
    pub component_builds: Vec<super::ComponentBuildMetric>,
}

/// Per-frame backend counters. Backends report only values they can measure;
/// unsupported counters remain absent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RendererCounters {
    /// Host CPU time spent lowering/caching scene chunks into renderer batches.
    pub scene_build_ns: Option<u64>,
    /// Host CPU time issuing atlas and vertex-buffer upload operations. This is
    /// not a measurement of transfer completion on the GPU.
    pub upload_cpu_ns: Option<u64>,
    /// Host CPU time spent inside `queue.submit` on this frame, which `encode_submit_cpu_ns`
    /// includes whole.
    ///
    /// The half of that number that is the driver's rather than ours: a submit that blocks on a full
    /// queue, on a validation layer or on a stalled device reads here, and a report that cannot see it
    /// reads the stall as our encoding.
    pub submit_cpu_ns: Option<u64>,
    /// Host CPU time spent waiting for a swapchain image — `get_current_texture`, retries included.
    ///
    /// The one stage of a frame that is neither our work nor the GPU's: a compositor throttling, a
    /// swapchain with every image in flight, a surface that has to be reconfigured. A frame that is
    /// expensive here and cheap everywhere else is the shape this exists to make visible.
    pub acquire_cpu_ns: Option<u64>,
    /// Host CPU time between entering the render entry point and the first encoded command: the
    /// frame's *pre-recording* work, as one span.
    ///
    /// A ceiling, not a sibling: `scene_build_ns` and `upload_cpu_ns` happen inside it, and so do the
    /// batch plan, the damage tint and the material ring reservation. It exists because
    /// `frame.raster_ns` carried a fixed residual of ~0.37 ms on a 35-draw frame with no name inside
    /// it, and a report needs subtraction between named spans rather than a guess about wgpu.
    pub pre_encode_cpu_ns: Option<u64>,
    /// Host CPU time spent planning the batch: one decision per op, before any encoding.
    ///
    /// Inside `pre_encode_cpu_ns`, and the reason that span had to be split: at 2 051 ops the plan is
    /// **1.22 ms of a 4.7 ms frame**, so a batching change is judged on this number — it is what
    /// deciding "these 2 051 ops are four draws" costs, against a GPU that draws them in 0.17 ms.
    pub plan_cpu_ns: Option<u64>,
    /// Host CPU time spent creating the view over the acquired swapchain image.
    pub view_cpu_ns: Option<u64>,
    /// Host CPU time spent inside the backend's `present` call itself.
    ///
    /// Distinct from the runtime's `present_ns`, which spans the host's presentation step: this is
    /// the driver call alone, and it is a candidate for a floor that is neither our work nor the
    /// GPU's.
    pub present_call_cpu_ns: Option<u64>,
    /// Host CPU time encoding and submitting GPU commands; not GPU execution.
    pub encode_submit_cpu_ns: Option<u64>,
    pub uploaded_bytes: Option<u64>,
    pub chunk_cache_hits: Option<u64>,
    pub chunk_cache_misses: Option<u64>,
    /// Draw calls the frame issued, of every kind that submits geometry or a blit.
    ///
    /// II.8's denominator: a merge or an instance is only a win against a number. Deliberately
    /// separate from `scene_ops`, which counts the calls the *scene* asked for — the whole point
    /// of batching is that the two differ.
    pub draw_calls: Option<u64>,
    /// Ops a retained chunk re-emitted into the frame, and the vertices copied with them.
    ///
    /// A chunk-cache hit is not a free frame: a replay copies the chunk's vertices into the live
    /// buffers (applying its translation on the way) and rebases every op it holds. `chunk_cache_hits`
    /// counts the frames that pay this; these two count the work. Read beside `scene_ops` and
    /// `rect_vertices`, which describe what the frame ended with — a frame whose replay numbers equal
    /// them was re-emitted entirely from cache, and that is the cost R23 is about.
    pub replayed_ops: Option<u64>,
    pub replayed_vertices: Option<u64>,
    /// Draws the planner absorbed into another draw this frame.
    ///
    /// Reported beside `draw_calls` because the pair is the measurement: what the batching did
    /// (`merged`) and what it still issues (`draw_calls`) against what the scene asked for
    /// (`scene_ops`).
    pub merged_draws: Option<u64>,
    /// Draws the frame skipped because the op's own clip excluded all of its geometry.
    ///
    /// Reported beside `draw_calls` because the pair is what a repaint costs: a partially damaged
    /// chunk replays every op it holds under a `chunk ∩ damage` scissor, and only the ops that
    /// scissor actually intersects reach the rasterizer.
    pub culled_draws: Option<u64>,
    /// Render passes the frame began, of every kind.
    ///
    /// The other denominator II.8 needs, and the one a draw count cannot express: a frame of
    /// cards opens a pass per backdrop level, per fusion group and per composite, so the passes
    /// outnumber the draws. A lower draw count (instancing) cannot reach a cost that is per pass.
    pub passes: Option<u64>,
    pub scene_ops: Option<u64>,
    /// Primitives the frame submitted, in the unit the device processes: vertices / 3 × instances.
    ///
    /// Not derived from the three vertex counters, and this is the counter that says why: a batch of
    /// 1 024 boxes is six vertices of shared unit quad drawn across 1 024 instances, so a vertex sum
    /// reports 2 primitives for a frame that submitted 2 048. A backend that cannot count draws
    /// leaves this absent rather than guessing.
    pub triangles: Option<u64>,
    /// Draws the plan would have merged into a bindless lane it does not have, and into an instance
    /// lane it does not have.
    ///
    /// The counterfactual beside `merged_draws`, and the difference between "the lane fired" and "the
    /// lane was refused, N times". The plan computes both and neither was reported: a frame of cards
    /// of one style is exactly the shape an instance lane would collapse, so a number that cannot say
    /// how many draws it would have taken cannot argue for building it.
    pub texture_blocked_draws: Option<u64>,
    pub instance_blocked_draws: Option<u64>,
    pub rect_vertices: Option<u64>,
    pub glyph_vertices: Option<u64>,
    pub image_vertices: Option<u64>,
    /// Raster images uploaded to the GPU this frame — a still whose bytes were new, and a frame
    /// written into a mutable handle.
    ///
    /// The number a stream is judged by: a clip played through one `SceneImage` is one upload per
    /// frame and one texture for its life, where the same clip drawn as a fresh `ImageSource` per
    /// frame would be one upload *and* one texture each. Read it beside `gpu_bytes`, which should stay
    /// flat while this keeps counting.
    pub images_uploaded: Option<u64>,
    /// Engine-reported live GPU bytes for the process. Optional: only backends
    /// that account for their allocations can report it, and the value covers
    /// the whole process rather than this frame.
    pub gpu_bytes: Option<u64>,
    /// Material compositions built in this frame: a pipeline created mid-frame, because a group of
    /// that signature had never been drawn. The counter the disk pipeline cache is judged by — a
    /// cold start pays them, and what follows a seeded one says what the cache was worth.
    pub compositions: Option<u64>,
    /// CPU time those compositions took, summed.
    pub compose_cpu_ns: Option<u64>,
    /// GPU time of the frame's render passes, per phase.
    ///
    /// `None` when the backend cannot measure it. Read back a frame late — a timestamp pair is
    /// only resolvable once the GPU has executed the passes that wrote it — so this belongs to
    /// `gpu_ns_frame`, not necessarily to the frame carrying the counter.
    pub gpu_ns: Option<GpuPassTimes>,
    /// Which frame `gpu_ns` describes.
    pub gpu_ns_frame: Option<u64>,
    /// What the glyph path did this frame. Absent on backends with no glyph stack.
    ///
    /// `roadmap/architecture-text.md` Phase 0 asks for these numbers before any glyph mode is
    /// designed: whether a mode is worth building depends on how much of a frame is spent rasterizing
    /// glyphs and how often an atlas repack invalidates cached text. Reported per frame because the
    /// answer is a shape (raster work on frames that miss chunk replay), not a total.
    pub glyph: Option<GlyphCounters>,
}

/// The glyph stack's per-frame counts.
///
/// Three groups, and the reason they sit together: the bitmap cache, the atlas and the rasterizer
/// are one pipeline with three failure modes — a miss that rasterizes, a slot that is not resident,
/// and a repack that invalidates every cached vertex. A cost attributed to "text" without all three
/// cannot be acted on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GlyphCounters {
    /// CPU bitmap cache lookups that found the glyph at the requested phase.
    pub bitmap_hits: u64,
    /// Lookups that did not, and went on to rasterize or to the atlas.
    pub bitmap_misses: u64,
    /// Bitmaps held at report time.
    pub bitmap_entries: u64,
    /// Bytes those bitmaps occupy against the adaptive cap.
    pub bitmap_bytes: u64,
    /// Bitmaps evicted to stay under the cap.
    pub bitmap_evictions: u64,
    /// Atlas slot lookups that found the slot live.
    pub atlas_hits: u64,
    /// Coverage bitmaps written into a page.
    pub atlas_inserts: u64,
    /// Slots the atlas holds, across every page.
    pub atlas_entries: u64,
    /// Pages allocated; each 2048² R8 is 4 MB.
    pub atlas_pages: u64,
    /// Times every page was full and the newest one was repacked — the generation bump that
    /// invalidates every cached glyph vertex.
    pub atlas_repacks: u64,
    /// Coverage bytes queued for upload to the atlas this frame.
    pub atlas_upload_bytes: u64,
    /// Glyphs whose pixels are a **colour image** — a bitmap strike, a COLR paint graph — which the
    /// R8 coverage atlas cannot hold and which were therefore drawn as nothing.
    ///
    /// Counted rather than logged once, because the number is what says whether the missing colour
    /// path is theoretical (`roadmap/architecture-text.md` Phase 4) or is painting blanks in a real
    /// app today. A frame that reports this above zero is a frame with invisible text in it.
    pub colour_glyphs: u64,
}

/// GPU time one frame's render passes took, by kind of pass.
///
/// Per phase rather than per pass instance because the question is where a frame's GPU time went:
/// "a layer pass" is an answer, "layer pass #7" is not. `None` means no pass of that kind ran in
/// the frame measured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GpuPassTimes {
    pub scene_ns: Option<u64>,
    pub layer_ns: Option<u64>,
    pub chain_ns: Option<u64>,
    pub composite_ns: Option<u64>,
    pub restore_ns: Option<u64>,
    pub backdrop_ns: Option<u64>,
    pub overlay_ns: Option<u64>,
    pub blit_ns: Option<u64>,
}

impl GpuPassTimes {
    /// Total GPU time the marked passes accounted for. Not the frame's GPU time: unmarked passes
    /// (a driver's own clears, the copy queues) are outside it by definition.
    #[must_use]
    pub fn total_ns(&self) -> u64 {
        [
            self.scene_ns,
            self.layer_ns,
            self.chain_ns,
            self.composite_ns,
            self.restore_ns,
            self.backdrop_ns,
            self.overlay_ns,
            self.blit_ns,
        ]
        .into_iter()
        .flatten()
        .sum()
    }
}

#[derive(Clone, Debug, Default)]
pub struct FrameTimings {
    pub total: Duration,
    /// Tickers advanced: the frame's clock step, before any pass.
    pub reactivity: Duration,
    /// The builtin layout motion (FLIP) advance that runs before layout, and inside what
    /// `reactivity` used to cover alone.
    ///
    /// Split out because it is work, not timekeeping: a frame whose glide costs 40 ms and whose
    /// tickers cost 1 ms was indistinguishable from the reverse.
    pub motion: Duration,
    /// Time between the start of the commit and the start of layout: the reactive drain, the typed
    /// event rounds and the portal reconciliation.
    ///
    /// A breakdown of the commit *and* a stage of the frame, which is why `layout` excludes it:
    /// `layout + drain` is the whole commit, and the sum of every stage is the frame. Reporting the
    /// drain inside `layout` as well is how a partition becomes a double count.
    pub drain: Duration,
    /// Box placement itself, with the drain above taken out of it.
    pub layout: Duration,
    /// Publication and client work between layout and damage: watched geometry, the post-layout
    /// callbacks (a FLIP handler, a follow-up write), the paint drain their writes need, and the
    /// scroll-timeline step.
    ///
    /// Client code — the one stage whose cost belongs to the app rather than to the framework, and
    /// the last one the frame had no name for.
    pub post_layout: Duration,
    pub spatial: Duration,
    pub compile: Duration,
    pub raster: Duration,
    pub present: Duration,
    /// Queued input delivery before the passes: the clock tick, the presence step, the event
    /// dispatch and the task pump.
    ///
    /// Outside every pass, and therefore outside every stage timing the suite had: a handler that
    /// costs 8 ms showed up as part of the frame and as part of nothing.
    pub input: Duration,
    /// Extension overlay injection, plus the extra damage collected for it. Runs between the passes
    /// and the present.
    pub overlay: Duration,
    /// Frame time that no named stage accounts for: `total` minus every span above.
    ///
    /// The number this instrument exists to drive to zero. It is not a stage — it is the admission
    /// that the frame boundary is drawn in the wrong place, and a frame that reports 134 ms of it
    /// (the 2026-12-15 proportion baseline) is a frame nothing on this payload explains.
    pub unattributed: Duration,
    /// Time between successful backend present-call completions; absent when
    /// the backend cannot measure it or this frame did not present. This is not
    /// physical display-refresh cadence.
    pub present_interval: Option<Duration>,
}

/// Events the frame took out of the input queue, by kind.
///
/// The queues dispatch in a stated order — pointer, keys, text, wheels — and every event in each is
/// dispatched on its own. `total` is the number that decides what input delivery cost: a frame that
/// dispatched two hundred moves paid two hundred handler runs whatever its `input` span says, and a
/// coalescing policy would be measured by it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputEventCounts {
    pub pointer: usize,
    pub keys: usize,
    pub wheels: usize,
    /// IME steps and pastes: the two that both arrive by typing and both mutate an editable leaf.
    pub text: usize,
}

impl InputEventCounts {
    /// How many events the frame dispatched, of every kind.
    #[must_use]
    pub fn total(&self) -> usize {
        self.pointer + self.keys + self.wheels + self.text
    }
}

#[derive(Clone, Debug, Default)]
pub struct InvalidationDiagnostics {
    pub flags: DirtyFlags,
    pub nodes_dirtied: usize,
    pub drain_passes: usize,
    pub paint_passes: usize,
    /// Subscriber bindings the pre-layout drain evaluated, and the post-layout paint drain's own
    /// count.
    ///
    /// The proportionality question in counts rather than in microseconds: `nodes_dirtied` says how
    /// many nodes the frame decided to change, these say how many bindings it walked to decide.
    /// When the second number tracks the tree and the first tracks the change, the drain is
    /// O(tree) and no timing is needed to prove it.
    pub reactive_bindings: usize,
    pub paint_bindings: usize,
    /// Nodes the damage walk entered, and the layout disposition decisions the layout pass made
    /// (recompute, cache hit or boundary, summed).
    pub damage_nodes: usize,
    pub layout_visits: usize,
    /// The deepest the reconciler recursed this frame — levels on the stack, not nodes walked.
    ///
    /// `reconcile` and `reconcile_children` are mutually recursive, so this is the shape of a tree
    /// the framework can survive as much as a cost: a page a thousand levels deep aborts the process
    /// on the main thread's stack, and a frame time cannot say so. Zero is a real answer for a frame
    /// that reconciled nothing.
    pub reconcile_depth: usize,
}

#[derive(Clone, Debug, Default)]
pub struct LayoutDiagnostics {
    pub recomputed_nodes: Vec<ResolvedRect>,
    pub cached_nodes: Vec<ResolvedRect>,
    pub boundary_nodes: Vec<ResolvedRect>,
    pub total_nodes: usize,
    /// Every boundary subtree that recomputed this frame, with its own wall time.
    ///
    /// The attribution `timings.layout` cannot give: a frame whose layout costs 300 µs because
    /// one marker subtree relaid out and a frame whose 300 µs are forty cached hits read the same
    /// in the total. One entry per executed boundary, children included in its parent's clock.
    pub subtrees: Vec<SubtreeTiming>,
    pub laid_out: bool,
}

impl LayoutDiagnostics {
    /// How many layout disposition decisions the pass made: one per node it evaluated.
    ///
    /// Recompute, cache hit and boundary are the three answers, and their sum is the work a
    /// motion planner would exist to reduce — a count of the decisions, not of the boxes.
    #[must_use]
    pub fn decisions(&self) -> usize {
        self.recomputed_nodes.len() + self.cached_nodes.len() + self.boundary_nodes.len()
    }
}

/// One boundary subtree that recomputed, and what it cost.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SubtreeTiming {
    /// The subtree's box in screen coordinates, once it has landed.
    pub rect: ResolvedRect,
    /// Wall time spent computing it, children included.
    pub elapsed: Duration,
}

#[derive(Clone, Debug, Default)]
pub struct SpatialDiagnostics {
    pub damaged_rects: SmallVec<[ResolvedRect; 4]>,
    pub removed_rects: Vec<ResolvedRect>,
    pub preserved_canvas_rect: Option<ResolvedRect>,
}

#[derive(Clone, Debug, Default)]
pub struct CompileDiagnostics {
    pub chunks_emitted: usize,
    pub cached_chunks: usize,
    pub stacking_contexts: usize,
    pub commands_emitted: usize,
    pub context_bounds: Vec<ResolvedRect>,
    /// Offscreen layers opened this frame — isolation-bearing chains only
    /// (each one costs a pass boundary + full-surface clear on the wgpu path).
    pub layers_opened: usize,
    /// Direct material stamps this frame (no offscreen involved).
    pub surface_draws: usize,
}

/// Cache-pressure gauge: per-frame snapshot of the engine caches.
///
/// A read-only snapshot of the engine's internal counters.
///
/// One struct rather than a dozen accessors, because the counters are only interpretable
/// together: a live track count that disagrees with the number of nodes springing is the signature
/// of a stale count, `simulated` means nothing without the time scale it was accumulated under,
/// and "is anything animating" is the conjunction of several of them. Reading them one at a time
/// across a frame boundary is how a mismatch gets missed.
///
/// Taken as a single value, so it cannot be a torn read across a frame.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct EngineDiagnostics {
    /// Scaled delta the last frame produced.
    pub last_delta: f32,
    /// Total animation time simulated so far, in seconds.
    pub simulated: f32,
    /// Time banked toward the next animation quantum, in seconds.
    pub accumulated: f32,
    /// The time scale currently applied to deltas.
    pub time_scale: f32,
    /// Whether a forced single-quantum step is still waiting to run.
    pub animation_step_pending: bool,
}
