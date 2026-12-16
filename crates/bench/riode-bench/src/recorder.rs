// Responsibility: Records client benchmark frames, markers, and metadata.
//! Client-side benchmark markers and asynchronous engine-frame recording.
//!
//! Applications keep ownership of their UI and actions. Register
//! [`BenchExtension`] with `AppConfig::extension`, keep the returned
//! [`BenchHandle`], and use the handle to mark scenario/action boundaries.

use crate::store::BenchStore;

use riode_core::app::AppExtension;
use riode_core::runtime::{FrameDiagnostics, Marker};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::Path,
    process::Command,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, SyncSender, TrySendError},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

const RECORD_QUEUE_CAPACITY: usize = 256;
const RSS_SAMPLE_INTERVAL_FRAMES: u64 = 30;
/// The fewest frames a measured window collects, whatever its duration says.
///
/// A duration alone gives an expensive frame very few samples — a 167 ms frame fits nine of them into
/// a 1.5 s window, and a p95 over nine samples is nearly a maximum. The floor is what keeps the tail
/// statistics of a slow rung comparable with those of a fast one.
const MIN_WINDOW_FRAMES: u64 = 20;
const MAX_SUMMARY_METADATA_KEYS: usize = 256;
const MAX_SUMMARY_METADATA_VALUE_BYTES: usize = 4096;
const MAX_SUMMARY_ACTION_NAMES: usize = 256;
const MAX_ACTION_SAMPLES_PER_NAME: usize = 4096;
const MAX_SUMMARY_SCENARIOS: usize = 64;

pub(crate) enum Record {
    Frame(Box<FrameRecord>),
    StartupFrame(u64),
    Event(EventRecord),
    Finish(SyncSender<()>),
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct FrameRecord {
    pub frame_id: u64,
    pub total_ns: u64,
    pub reactivity_ns: u64,
    /// Tickers and the builtin layout motion, split from what `layout_ns` covers: the glide is
    /// work, and the drain it used to sit beside is work of a different kind.
    pub motion_ns: u64,
    /// The reactive drain, typed event rounds and portal reconciliation before layout.
    pub drain_ns: u64,
    pub layout_ns: u64,
    /// Publication and client work between layout and damage: watched geometry, post-layout
    /// callbacks, the paint drain they need and the scroll-timeline step.
    pub post_layout_ns: u64,
    pub spatial_ns: u64,
    /// Queued input delivery before the passes: clock tick, presence step, dispatch, task pump.
    pub input_ns: u64,
    /// Extension overlay injection, between the passes and the present.
    pub overlay_ns: u64,
    /// Frame time no named stage accounts for: `total_ns` minus every span above.
    ///
    /// Stored as a column rather than derived in a report, because it is the frame telling on
    /// itself: a large residual is a bug in the instrumentation, visible in every table without
    /// anyone subtracting by hand.
    pub unattributed_ns: u64,
    pub compile_ns: u64,
    pub raster_ns: u64,
    pub present_ns: u64,
    pub present_interval_ns: Option<u64>,
    /// How far past the run's own frame budget that interval landed: zero when the frame was on time.
    ///
    /// `present_interval_ns` is a gap between two present calls. A deadline is a gap measured against
    /// the interval the run asked for, so this is the subtraction that turns one into the other, and
    /// it is where a p99 becomes usable: the p99 of a gap over a ninety-frame window is a single
    /// frame, while the *fraction* of frames that overran is a summary of the window.
    ///
    /// Absent when either side is unknown — a backend that cannot measure presents, or a run with no
    /// interval to compare against. A miss cannot be reported as a zero.
    pub present_overrun_ns: Option<u64>,
    /// Events the frame dispatched out of the platform's input queues, of every kind.
    ///
    /// A count, for the same reason the work counters are: two hundred pointer moves delivered in one
    /// frame are two hundred handler runs whether the frame took two milliseconds or twenty. Read
    /// beside `input_ns`, which says what they cost here, and beside `dirtied_nodes`, which says how
    /// much of the tree they touched.
    pub input_events: u64,
    /// How long the oldest event this frame dispatched had already been waiting when the frame took
    /// it, and that wait plus the frame whole.
    ///
    /// The engine stamps each event as the platform queues it, so the wait is measured from the
    /// callback rather than from the queue's drain — `input_ns` cannot see it, because that span
    /// starts once the queue is already full. `input_latency_ns` adds the frame to it because the
    /// frame that takes an event is the frame that has to paint its consequence: the click that
    /// "takes a second to register" is a small wait beside a slow frame at least as often as it is
    /// a slow wake, and the pair is what tells the two apart.
    ///
    /// Both absent on a frame that dispatched no input, which is not the same as a zero wait.
    pub input_wait_ns: Option<u64>,
    pub input_latency_ns: Option<u64>,
    /// The deepest the reconciler recursed this frame: levels of `reconcile` on the stack.
    ///
    /// Not a node count. A subtree a thousand levels deep overran the main thread's stack and took
    /// the process with it, so the depth a build survives is a limit worth knowing, and a frame time
    /// cannot say which rung of a ladder stopped coming back.
    pub reconcile_depth: u64,
    /// Allocations the process made during this frame, and the bytes asked for.
    ///
    /// The instrument the snapshot-sharing question needs: resident bytes sampled once every few
    /// seconds cannot see a frame that allocates and frees the same working set, and a structural
    /// change that shares subtrees instead of copying them moves this number, not that one.
    pub allocations: Option<u64>,
    pub allocated_bytes: Option<u64>,
    pub scene_build_ns: Option<u64>,
    pub upload_cpu_ns: Option<u64>,
    pub encode_submit_cpu_ns: Option<u64>,
    /// The submission half of `encode_submit_cpu_ns`: `queue.submit`, the part of it the driver owns.
    pub renderer_submit_cpu_ns: Option<u64>,
    /// Wait for a swapchain image, retries included: neither our work nor the GPU's.
    pub renderer_acquire_cpu_ns: Option<u64>,
    /// The backend's pre-recording span: everything between the render entry point and the first
    /// encoded command. A ceiling for `scene_build_ns` and `upload_cpu_ns`, never a sibling.
    pub renderer_pre_encode_cpu_ns: Option<u64>,
    /// The batch plan's own CPU time, inside the pre-encode span (see `RendererCounters::plan_cpu_ns`).
    pub renderer_plan_cpu_ns: Option<u64>,
    /// Creating the view over the acquired image, and the backend's own `present` call.
    pub renderer_view_cpu_ns: Option<u64>,
    pub renderer_present_call_cpu_ns: Option<u64>,
    /// Nodes the layout pass evaluated, which is the denominator `frame.layout_ns` never had.
    ///
    /// Distinct from `layout_visits` on purpose, and the distinction is the whole audit: visits are the
    /// *regions* the box report keeps (outermost recomputed boxes plus cache hits), so a page of nested
    /// boxes reports one visit for a subtree that evaluated hundreds of nodes. Dividing a duration by
    /// visits reads a per-region price; dividing it by this reads a per-node one.
    pub layout_nodes: u64,
    /// Nodes the frame decided to change, bindings the drains walked to decide it, nodes the damage
    /// plan entered, and the regions layout reported (outermost recomputed boxes plus cache hits).
    ///
    /// The proportionality measurement in counts: `dirtied_nodes` is what the change touched,
    /// `reactive_bindings` is what it cost to find out, and a pair whose second member tracks the
    /// tree while the first tracks the change is an O(tree) drain.
    pub dirtied_nodes: u64,
    pub reactive_bindings: u64,
    pub paint_bindings: u64,
    pub damage_nodes: u64,
    pub layout_visits: u64,
    pub laid_out: bool,
    pub damage_rects: u64,
    pub chunks: u64,
    pub commands: u64,
    pub cached_chunks: u64,
    pub layers: u64,
    pub surface_draws: u64,
    pub renderer_uploaded_bytes: Option<u64>,
    pub renderer_chunk_cache_hits: Option<u64>,
    pub renderer_chunk_cache_misses: Option<u64>,
    pub renderer_scene_ops: Option<u64>,
    /// Material compositions built in this frame (see `RendererCounters::compositions`), and the
    /// CPU time they took: the pair that says what a pipeline cache was worth.
    pub renderer_compositions: Option<u64>,
    pub compose_cpu_ns: Option<u64>,
    /// Draws the frame issued, against `renderer_scene_ops`: the merge ratio II.8 is about.
    pub renderer_draw_calls: Option<u64>,
    /// Passes the frame began, against `renderer_draw_calls`: the half of the work a draw count
    /// cannot express, because a card frame opens several passes per draw.
    pub renderer_passes: Option<u64>,
    /// Primitives the frame submitted, as the engine counted them at the draw: vertices / 3 across
    /// the draw's instances. Absent on runs recorded before the engine counted it, which is what
    /// `frame_triangles` falls back for.
    pub renderer_triangles: Option<u64>,
    pub renderer_rect_vertices: Option<u64>,
    pub renderer_glyph_vertices: Option<u64>,
    pub renderer_image_vertices: Option<u64>,
    /// Draws the plan absorbed into another draw, and draws the frame skipped because the op's own
    /// clip excluded its geometry.
    ///
    /// Recorded beside the draw count because the three numbers are one measurement: what the
    /// batching did, what the repaint no longer paid for, and what the frame still issued. A change
    /// that lowers `renderer_draw_calls` without moving either of these did not batch anything.
    pub renderer_merged_draws: Option<u64>,
    /// Draws a bindless lane and an instance lane would each have taken, and the per-draw path kept
    /// apart. Read against `renderer_merged_draws`: that is what batching did, these are what the two
    /// lanes it does not have would have done.
    pub renderer_texture_blocked: Option<u64>,
    pub renderer_instance_blocked: Option<u64>,
    pub renderer_culled_draws: Option<u64>,
    /// Vertices a retained chunk re-emitted this frame, copied back into the live buffers.
    ///
    /// CPU work a chunk-cache hit does not make free, and the one replay cost the suite could not
    /// see: read it against `renderer_rect_vertices`, since a frame whose replay equals its geometry
    /// was re-emitted entirely from cache.
    pub renderer_replayed_vertices: Option<u64>,
    /// GPU time of the frame's passes, per phase, as the backend measured it.
    ///
    /// A frame late by construction: a timestamp pair is only readable once the GPU has run the
    /// pass that wrote it, and waiting for that inside the frame would stall what is measured.
    /// `gpu_ns_frame` names the frame these spans describe, so a report never attributes them to
    /// the wrong one. All `None` when the backend cannot measure GPU time.
    pub gpu_scene_ns: Option<u64>,
    pub gpu_layer_ns: Option<u64>,
    pub gpu_chain_ns: Option<u64>,
    pub gpu_composite_ns: Option<u64>,
    pub gpu_restore_ns: Option<u64>,
    pub gpu_backdrop_ns: Option<u64>,
    pub gpu_overlay_ns: Option<u64>,
    pub gpu_blit_ns: Option<u64>,
    pub gpu_ns_frame: Option<u64>,
}

/// Primitives a frame submitted, in the unit the GPU actually processes.
///
/// The engine's own count when the run has one. It is the honest number: a batch is a shared unit
/// quad drawn across N instances, so the vertex buffers hold six vertices for a thousand primitives,
/// and a vertex sum over three reported 2 for a frame that submitted 2 048 — an arithmetic answer to
/// a question about a different frame.
///
/// The projection is kept for runs recorded before the counter existed, because that is what makes
/// an old baseline still comparable with a new one. It reads as a *floor* on any frame that batched
/// anything, and the doc says so rather than pretending the two spellings agree. A frame missing any
/// of the three vertex counters and the counted column has no answer rather than a partial sum, so an
/// absent counter never reads as a small frame.
#[must_use]
pub fn frame_triangles(frame: &FrameRecord) -> Option<u64> {
    if let Some(counted) = frame.renderer_triangles {
        return Some(counted);
    }
    let rects = frame.renderer_rect_vertices?;
    let glyphs = frame.renderer_glyph_vertices?;
    let images = frame.renderer_image_vertices?;
    Some((rects + glyphs + images) / 3)
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct EventRecord {
    pub elapsed_ns: u64,
    pub frame_id: u64,
    pub kind: String,
    pub name: String,
    pub value: Option<BenchValue>,
}

/// A bounded, typed value attached to a client metadata or counter event.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum BenchValue {
    Bool(bool),
    I64(i64),
    U64(u64),
    F64(f64),
    String(String),
}

impl BenchValue {
    fn is_numeric(&self) -> bool {
        matches!(self, Self::I64(_) | Self::U64(_) | Self::F64(_))
    }
}

impl From<bool> for BenchValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<i64> for BenchValue {
    fn from(value: i64) -> Self {
        Self::I64(value)
    }
}

impl From<i32> for BenchValue {
    fn from(value: i32) -> Self {
        Self::I64(value.into())
    }
}

impl From<i16> for BenchValue {
    fn from(value: i16) -> Self {
        Self::I64(value.into())
    }
}

impl From<i8> for BenchValue {
    fn from(value: i8) -> Self {
        Self::I64(value.into())
    }
}

impl From<u32> for BenchValue {
    fn from(value: u32) -> Self {
        Self::U64(value.into())
    }
}

impl From<u16> for BenchValue {
    fn from(value: u16) -> Self {
        Self::U64(value.into())
    }
}

impl From<u8> for BenchValue {
    fn from(value: u8) -> Self {
        Self::U64(value.into())
    }
}

impl From<usize> for BenchValue {
    fn from(value: usize) -> Self {
        Self::U64(value as u64)
    }
}

impl From<u64> for BenchValue {
    fn from(value: u64) -> Self {
        Self::U64(value)
    }
}

impl From<f64> for BenchValue {
    fn from(value: f64) -> Self {
        Self::F64(value)
    }
}

impl From<f32> for BenchValue {
    fn from(value: f32) -> Self {
        Self::F64(value.into())
    }
}

impl From<String> for BenchValue {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl From<&str> for BenchValue {
    fn from(value: &str) -> Self {
        Self::String(value.to_owned())
    }
}

/// (treatment, value, action) key for a treatment action series.
pub(crate) type TreatmentKey = (String, String);
pub(crate) type ActionStart = (String, u64, Option<TreatmentKey>);
pub(crate) type TreatmentSampleKey = (String, String, String);

#[derive(Serialize)]
pub struct Summary {
    pub schema_version: u32,
    pub dropped_records: u64,
    pub frame_count: usize,
    pub event_count: usize,
    pub metrics: BTreeMap<String, SummaryDistribution>,
    #[serde(default)]
    pub startup_frame_total_ns: Vec<u64>,
    pub actions: BTreeMap<String, SummaryDistribution>,
    pub action_to_present: BTreeMap<String, SummaryDistribution>,
    pub action_samples: BTreeMap<String, Vec<f64>>,
    pub action_present_samples: BTreeMap<String, Vec<f64>>,
    pub treatment_action_samples: Vec<TreatmentActionSeries>,
    pub process_memory: Option<ProcessMemorySummary>,
    pub system_metrics: BTreeMap<String, SummaryDistribution>,
    pub semantic_metrics: BTreeMap<String, SemanticMetricSummary>,
    pub marker_availability: BTreeMap<String, MarkerAvailabilitySummary>,
    pub milestones: BTreeMap<String, MilestoneSummary>,
    pub timeseries: BTreeMap<String, Vec<TimeseriesPoint>>,
    pub metadata: BTreeMap<String, BenchValue>,
    pub scenarios_started: BTreeSet<String>,
    pub scenarios_ended: BTreeSet<String>,
    pub incomplete_actions: usize,
    pub active_treatments: BTreeSet<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TimeseriesPoint {
    pub sample_index: u64,
    pub frame_id: u64,
    pub value: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TreatmentActionSeries {
    pub treatment: String,
    pub value: String,
    pub action: String,
    pub samples: Vec<f64>,
}

#[derive(Clone, Debug, Deserialize)]
struct TimeseriesPolicy {
    metric: String,
    every_frames: u64,
    max_points: usize,
}

#[derive(Serialize, Deserialize)]
pub struct SemanticMetricSummary {
    pub unit: &'static str,
    pub direction: &'static str,
    pub capability: &'static str,
    pub distribution: SummaryDistribution,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct MilestoneSummary {
    pub elapsed_ns: u64,
    pub origin: String,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum MarkerAvailabilitySummary {
    Available,
    Unavailable { reason: String },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProcessMemorySummary {
    pub source: &'static str,
    pub sample_count: usize,
    pub baseline_bytes: u64,
    pub mean_bytes: f64,
    pub peak_bytes: u64,
    pub end_bytes: u64,
    /// PSS series: shared pages split between mappers, summed across processes
    /// this approximates physical use. The headline cross-process number.
    #[serde(default)]
    pub proportional_baseline_bytes: u64,
    #[serde(default)]
    pub proportional_mean_bytes: f64,
    #[serde(default)]
    pub proportional_peak_bytes: u64,
    #[serde(default)]
    pub proportional_end_bytes: u64,
    /// USS series: private pages only — what sharing can actually eliminate.
    #[serde(default)]
    pub unique_baseline_bytes: u64,
    #[serde(default)]
    pub unique_mean_bytes: f64,
    #[serde(default)]
    pub unique_peak_bytes: u64,
    #[serde(default)]
    pub unique_end_bytes: u64,
}

#[derive(Serialize, Deserialize)]
pub struct SummaryDistribution {
    pub count: usize,
    pub mean: f64,
    pub min: f64,
    pub p50: f64,
    pub p90: f64,
    pub p95: f64,
    pub p99: f64,
    pub max: f64,
}

/// A cloneable client handle for scenario and action markers.
#[derive(Clone)]
pub struct BenchHandle {
    sender: SyncSender<Record>,
    started: Instant,
    frame_id: Arc<AtomicU64>,
    dropped: Arc<AtomicU64>,
    run_id: String,
    action_sequence: Arc<AtomicU64>,
    milestones: Arc<Mutex<MilestoneState>>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Milestone {
    WindowAppeared,
    FirstRender,
    VisualSettled,
}

impl Milestone {
    pub const fn id(self) -> &'static str {
        match self {
            Self::WindowAppeared => "window_appeared",
            Self::FirstRender => "first_render",
            Self::VisualSettled => "visual_settled",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MilestoneOrigin {
    Client,
    Engine,
    Backend,
}

impl MilestoneOrigin {
    const fn id(self) -> &'static str {
        match self {
            Self::Client => "client",
            Self::Engine => "engine",
            Self::Backend => "backend",
        }
    }
}

#[derive(Default)]
struct MilestoneState {
    emitted: BTreeSet<Milestone>,
    last: Option<Milestone>,
}

impl BenchHandle {
    /// The run ID used for this handle's records.
    pub fn run_id(&self) -> &str {
        &self.run_id
    }

    /// Mark the beginning of a named scenario.
    pub fn scenario_start(&self, id: impl Into<String>) {
        self.event("scenario_start", id);
    }

    /// Mark the end of a named scenario.
    pub fn scenario_end(&self, id: impl Into<String>) {
        self.event("scenario_end", id);
    }

    /// Mark the beginning of a named action.
    pub fn action_start(&self, name: impl Into<String>) -> ActionToken {
        let name = name.into();
        let sequence = self.action_sequence.fetch_add(1, Ordering::Relaxed) + 1;
        self.action_event("action_start", &name, sequence);
        ActionToken {
            sequence,
            name,
            run_id: self.run_id.clone(),
        }
    }

    /// End the action represented by its unique token, even when same-name
    /// actions overlap or finish out of order.
    pub fn action_end(&self, token: ActionToken) -> Result<(), String> {
        if token.run_id != self.run_id {
            return Err("action token belongs to a different benchmark run".into());
        }
        self.action_event("action_end", &token.name, token.sequence);
        Ok(())
    }

    /// Record a lifecycle milestone at the instant its origin can observe it.
    ///
    /// Each milestone is valid once per run and the declared order is
    /// `window_appeared`, `first_render`, `visual_settled`. The origin is
    /// persisted with the event; unsupported lifecycle events should be omitted.
    pub fn milestone(&self, milestone: Milestone, origin: MilestoneOrigin) -> Result<(), String> {
        let mut state = self
            .milestones
            .lock()
            .map_err(|_| "milestone state lock was poisoned".to_owned())?;
        if !state.emitted.insert(milestone) {
            return Err(format!(
                "milestone {} was emitted more than once",
                milestone.id()
            ));
        }
        if state.last.is_some_and(|last| milestone <= last) {
            state.emitted.remove(&milestone);
            return Err(format!("milestone {} is out of order", milestone.id()));
        }
        state.last = Some(milestone);
        self.send(Record::Event(EventRecord {
            elapsed_ns: duration_ns(self.started.elapsed()),
            frame_id: self.frame_id.load(Ordering::Relaxed),
            kind: "milestone".to_owned(),
            name: milestone.id().to_owned(),
            value: Some(BenchValue::String(origin.id().to_owned())),
        }));
        Ok(())
    }

    /// Start a named action and end it automatically when the returned guard
    /// leaves scope. Use [`BenchAction::finish`] to close it explicitly.
    #[must_use = "dropping the action guard immediately records a near-zero action"]
    pub fn action(&self, name: impl Into<String>) -> BenchAction<'_> {
        let name = name.into();
        let token = self.action_start(name);
        BenchAction {
            handle: self,
            token: Some(token),
            active: true,
        }
    }

    /// Mark the beginning of a named treatment and attach its typed value.
    ///
    /// Treatments cannot overlap; call [`BenchHandle::treatment_end`] before
    /// beginning another treatment.
    pub fn treatment_start(
        &self,
        name: impl Into<String>,
        value: impl Into<BenchValue>,
    ) -> Result<(), String> {
        self.typed_event("treatment_start", name.into(), value.into(), false)
    }

    /// Mark the end of the active treatment.
    pub fn treatment_end(&self, name: impl Into<String>) -> Result<(), String> {
        let name = name.into();
        if name.is_empty() || name.len() > 128 {
            return Err("treatment name must contain 1..=128 UTF-8 bytes".into());
        }
        self.send(Record::Event(EventRecord {
            elapsed_ns: duration_ns(self.started.elapsed()),
            frame_id: self.frame_id.load(Ordering::Relaxed),
            kind: "treatment_end".to_owned(),
            name,
            value: None,
        }));
        Ok(())
    }

    /// Attach a bounded typed metadata value to the current scenario/frame.
    ///
    /// Names are limited to 128 bytes and string values to 4096 bytes.
    pub fn set_metadata(
        &self,
        name: impl Into<String>,
        value: impl Into<BenchValue>,
    ) -> Result<(), String> {
        self.typed_event("metadata", name.into(), value.into(), false)
    }

    /// Record a numeric domain-specific counter correlated to the current frame.
    ///
    /// Counter names are limited to 128 bytes.
    pub fn counter(
        &self,
        name: impl Into<String>,
        value: impl Into<BenchValue>,
    ) -> Result<(), String> {
        self.typed_event("counter", name.into(), value.into(), true)
    }

    /// Flush all queued records and wait for the run to be finalized in Fjall.
    ///
    /// Call this after the target application exits. It consumes the handle
    /// so the writer can close deterministically.
    pub fn finish(self) {
        let (ack, finished) = mpsc::sync_channel(0);
        if self.sender.send(Record::Finish(ack)).is_ok() {
            _ = finished.recv();
        }
    }

    fn event(&self, kind: &'static str, name: impl Into<String>) {
        self.send(Record::Event(EventRecord {
            elapsed_ns: duration_ns(self.started.elapsed()),
            frame_id: self.frame_id.load(Ordering::Relaxed),
            kind: kind.to_owned(),
            name: name.into(),
            value: None,
        }));
    }

    fn action_event(&self, kind: &'static str, name: &str, sequence: u64) {
        self.send(Record::Event(EventRecord {
            elapsed_ns: duration_ns(self.started.elapsed()),
            frame_id: self.frame_id.load(Ordering::Relaxed),
            kind: kind.to_owned(),
            name: name.to_owned(),
            value: Some(BenchValue::U64(sequence)),
        }));
    }

    fn typed_event(
        &self,
        kind: &'static str,
        name: String,
        value: BenchValue,
        numeric_only: bool,
    ) -> Result<(), String> {
        if name.is_empty() || name.len() > 128 {
            return Err("client metric name must contain 1..=128 UTF-8 bytes".into());
        }
        if matches!(&value, BenchValue::String(value) if value.len() > 4096) {
            return Err("client string value exceeds the 4096-byte limit".into());
        }
        if matches!(value, BenchValue::F64(value) if !value.is_finite()) {
            return Err("client floating-point values must be finite".into());
        }
        if numeric_only && !value.is_numeric() {
            return Err("client counter values must be numeric".into());
        }
        self.send(Record::Event(EventRecord {
            elapsed_ns: duration_ns(self.started.elapsed()),
            frame_id: self.frame_id.load(Ordering::Relaxed),
            kind: kind.to_owned(),
            name,
            value: Some(value),
        }));
        Ok(())
    }

    fn send(&self, record: Record) {
        if let Err(error) = self.sender.try_send(record) {
            if matches!(error, TrySendError::Full(_) | TrySendError::Disconnected(_)) {
                self.dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

/// Opaque identity for one action interval, returned by [`BenchHandle::action_start`].
pub struct ActionToken {
    sequence: u64,
    name: String,
    run_id: String,
}

/// Scope guard for a benchmark action started with [`BenchHandle::action`].
pub struct BenchAction<'a> {
    handle: &'a BenchHandle,
    token: Option<ActionToken>,
    active: bool,
}

impl BenchAction<'_> {
    /// End the action now rather than at scope exit.
    pub fn finish(mut self) {
        self.close();
    }

    fn close(&mut self) {
        if self.active {
            if let Some(token) = self.token.take() {
                drop(self.handle.action_end(token));
            }
            self.active = false;
        }
    }
}

impl Drop for BenchAction<'_> {
    fn drop(&mut self) {
        self.close();
    }
}

/// App extension that records frame metrics without blocking the frame thread.
///
/// Each frame record captures engine phase timings and generic compile/layout
/// counters. The bounded writer reports any records dropped under backpressure
/// in the stored run summary when all handles are dropped.
pub struct BenchExtension {
    handle: BenchHandle,
    window: Option<FrameWindow>,
    demanded_markers: Vec<Marker>,
    observed_markers: BTreeSet<Marker>,
    resize_ramp: Option<ResizeRampState>,
    window_appearance_status_recorded: bool,
    /// Whether this run has already recorded whether the PMU is readable here.
    pmu_status_recorded: bool,
    first_render: bool,
    demanded_metrics: BTreeSet<String>,
    process_cpu_start: Option<(Instant, u64, u64)>,
    process_started_at: Option<Instant>,
    gpu_sampler: Option<NvidiaGpuSampler>,
    /// The hardware counters attached for the current window, where the host allows them.
    ///
    /// Attached on the first *measured* frame rather than at run start, so the warmup frames a
    /// scenario spends composing its materials are not counted as workload.
    #[cfg(target_os = "linux")]
    pmu_sampler: Option<crate::counters::PmuSampler>,
    /// Whether this host already refused the counters, so the probe is not repeated per frame.
    #[cfg(target_os = "linux")]
    pmu_refused: bool,
    backend_device: Option<String>,
    startup_frames_seen: u64,
    startup_frame_limit: u64,
    /// Allocation totals as of the previous frame's record, for this frame's delta.
    allocation_baseline: Option<(u64, u64)>,
    /// A workload-supplied per-frame hook with engine access, run before the frame's own work.
    driver: Option<Box<dyn FnMut(&mut riode_core::runtime::Engine)>>,
}

struct NvidiaGpuSampler {
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl NvidiaGpuSampler {
    fn start(handle: BenchHandle, preferred_device: Option<String>) -> Option<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let worker = thread::Builder::new()
            .name("riode-bench-gpu-telemetry".into())
            .spawn(move || gpu_telemetry_loop(handle, preferred_device, worker_stop))
            .ok()?;
        Some(Self {
            stop,
            thread: Some(worker),
        })
    }

    fn stop_sampling(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for NvidiaGpuSampler {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.thread.take() {
            drop(worker.join());
        }
    }
}

struct ResizeRampState {
    from: (u32, u32),
    to: (u32, u32),
    duration: Duration,
    started: Option<Instant>,
    requested: Option<(u32, u32)>,
}

#[derive(serde::Deserialize)]
struct ResizeRampConfig {
    from: (u32, u32),
    to: (u32, u32),
    duration_secs: f64,
}

struct FrameWindow {
    scenario_id: String,
    warmup_frames: u64,
    sample_frames: u64,
    /// How long the measured window runs for, when it closes on time rather than on the frame cap.
    ///
    /// A frame count alone makes a cheap workload's window a blink: forty frames of a small tree
    /// finish in fifty milliseconds, which is too short to look at and too short to be a sample of
    /// anything. The duration is the window; the count is the ceiling that stops a fast one running
    /// forever.
    sample_seconds: Option<f64>,
    frames_seen: u64,
    measured_frames: u64,
    /// When the first measured frame was recorded, for [`Self::sample_seconds`].
    measured_from: Option<Instant>,
    started: bool,
    stop: bool,
}

#[bon::bon]
impl BenchExtension {
    /// Create a recorder that marks one scenario after warmup and exits the
    /// desktop event loop after exactly `sample_frames` recorded frames.
    #[builder]
    pub fn create_bounded(
        store_root: impl AsRef<Path>,
        run_id: &str,
        scenario_id: impl Into<String>,
        warmup_frames: u64,
        sample_frames: u64,
        /// The window's duration; omitted means the frame cap alone closes it.
        sample_seconds: Option<f64>,
    ) -> std::io::Result<(Self, BenchHandle)> {
        if sample_frames == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "sample_frames must be greater than zero",
            ));
        }
        if sample_seconds.is_some_and(|seconds| !(seconds.is_finite() && seconds > 0.0)) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "sample_seconds must be a positive duration",
            ));
        }
        Self::create_inner(
            store_root.as_ref(),
            run_id,
            Some(FrameWindow {
                scenario_id: scenario_id.into(),
                warmup_frames,
                sample_frames,
                sample_seconds,
                frames_seen: 0,
                measured_frames: 0,
                measured_from: None,
                started: false,
                stop: false,
            }),
        )
    }

    fn create_inner(
        store_root: &Path,
        run_id: &str,
        window: Option<FrameWindow>,
    ) -> std::io::Result<(Self, BenchHandle)> {
        let demanded_markers = demanded_markers_from_environment()?;
        let resize_ramp = std::env::var("RIODE_BENCH_RESIZE_RAMP")
            .ok()
            .map(|value| {
                let config: ResizeRampConfig = serde_json::from_str(&value).map_err(|error| {
                    std::io::Error::other(format!("parse resize ramp: {error}"))
                })?;
                if config.duration_secs <= 0.0 || !config.duration_secs.is_finite() {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "resize ramp duration must be positive and finite",
                    ));
                }
                Ok(ResizeRampState {
                    from: config.from,
                    to: config.to,
                    duration: Duration::from_secs_f64(config.duration_secs),
                    started: None,
                    requested: None,
                })
            })
            .transpose()?;
        let demanded_metrics = demanded_metrics_from_environment()?;
        let pacing_hz = std::env::var("RIODE_BENCH_PACING_HZ")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(60);
        let extension_demanded_metrics = demanded_metrics.clone().unwrap_or_default();
        let retained_actions = retained_actions_from_environment()?;
        let action_limit = action_sample_limit_from_environment()?;
        let writer_demanded_markers = demanded_markers.clone();
        let has_retention_contract = std::env::var_os("RIODE_BENCH_TIMESERIES").is_some();
        let timeseries = timeseries_from_environment()?;
        let store = BenchStore::open(store_root).map_err(std::io::Error::other)?;
        store.ensure_run(run_id).map_err(std::io::Error::other)?;
        let (sender, receiver) = mpsc::sync_channel(RECORD_QUEUE_CAPACITY);
        let dropped = Arc::new(AtomicU64::new(0));
        let worker_dropped = Arc::clone(&dropped);
        let worker_run_id = run_id.to_owned();
        thread::Builder::new()
            .name("riode-bench-writer".into())
            .spawn(move || {
                writer_loop(
                    receiver,
                    WriterConfig {
                        store,
                        run_id: worker_run_id,
                        dropped: worker_dropped,
                        timeseries_policy: timeseries,
                        demanded_metrics,
                        retained_actions,
                        action_limit,
                        demanded_markers: writer_demanded_markers,
                        retain_raw_chunks: !has_retention_contract,
                    },
                )
            })?;

        let handle = BenchHandle {
            sender,
            started: Instant::now(),
            frame_id: Arc::new(AtomicU64::new(0)),
            dropped,
            run_id: run_id.to_owned(),
            action_sequence: Arc::new(AtomicU64::new(0)),
            milestones: Arc::new(Mutex::new(MilestoneState::default())),
        };
        riode_core::runtime::set_renderer_timing_enabled(true);
        riode_core::runtime::set_demanded_markers(&demanded_markers);
        Ok((
            Self {
                handle: handle.clone(),
                window,
                demanded_markers,
                observed_markers: BTreeSet::new(),
                resize_ramp,
                window_appearance_status_recorded: false,
                pmu_status_recorded: false,
                first_render: false,
                demanded_metrics: extension_demanded_metrics,
                process_cpu_start: None,
                process_started_at: None,
                gpu_sampler: None,
                #[cfg(target_os = "linux")]
                pmu_sampler: None,
                #[cfg(target_os = "linux")]
                pmu_refused: false,
                backend_device: None,
                startup_frames_seen: 0,
                startup_frame_limit: pacing_hz,
                allocation_baseline: None,
                driver: None,
            },
            handle,
        ))
    }

    /// Installs a per-frame hook with engine access, run before each frame's own work.
    ///
    /// The one thing a workload cannot do from inside a view: hand the engine input. A page can write
    /// a signal, but an event is what a platform sends, and a workload that measures what input
    /// delivery costs has to send some. The hook runs before the frame, so events it queues are
    /// dispatched by the frame it queued them for — the same order a real device gets.
    ///
    /// One per run, because two hooks driving the same engine are two experiments in one run.
    pub fn drive_with(
        &mut self,
        driver: impl FnMut(&mut riode_core::runtime::Engine) + 'static,
    ) {
        self.driver = Some(Box::new(driver));
    }

    /// Allocations the process made since the previous frame's record: this frame's share.
    ///
    /// The first frame of a run has no predecessor to subtract, and reports nothing rather than every
    /// allocation the process has ever made.
    fn take_frame_allocations(&mut self) -> Option<(u64, u64)> {
        let (count, bytes) = crate::allocations::totals();
        let previous = self.allocation_baseline.replace((count, bytes));
        previous.map(|(count_before, bytes_before)| {
            (
                count.saturating_sub(count_before),
                bytes.saturating_sub(bytes_before),
            )
        })
    }

    /// The interval this run paces to, which is the deadline a present is late against.
    ///
    /// `startup_frame_limit` is the budget already resolved from the surface's refresh rate and the
    /// scenario's pacing, so this is not a second opinion on it. A run with no resolved rate at all
    /// answers nothing, and the frame reports no overrun rather than an invented one.
    fn present_target_ns(&self) -> Option<u64> {
        (self.startup_frame_limit > 0).then(|| 1_000_000_000 / self.startup_frame_limit)
    }

    /// Attaches the hardware counters for the current window, once.
    ///
    /// Called as the last warmup frame closes — the last moment before the first measured frame's
    /// work — and again on every measured frame, where a sampler is already present and the call is
    /// a no-op. One `perf` attach covers the whole window, so the measurement costs one process per
    /// scenario rather than one per frame, and the warmup frames the scenario spends composing its
    /// materials are outside the count.
    ///
    /// A scenario with *no* warmup has no last warmup frame to attach on, so its counters start with
    /// the first measured frame's record and cover one frame fewer than the window reports — the one
    /// case where the per-frame rate is low by 1/N. Every workload here declares a warmup.
    #[cfg(target_os = "linux")]
    fn attach_pmu(&mut self) {
        if !self.demands_pmu() || self.pmu_sampler.is_some() || self.pmu_refused {
            return;
        }
        match crate::counters::PmuSampler::start() {
            Ok(sampler) => self.pmu_sampler = Some(sampler),
            Err(reason) => {
                // A refusal is a property of the host, not of the frame, so it is learned once. Left
                // unremembered, every measured frame would retry four `perf_event_open` calls and
                // write a metadata record — inside the window, during the frames it is timing.
                self.pmu_refused = true;
                drop(
                    self.handle
                        .set_metadata("pmu_measurement", format!("unavailable: {reason}")),
                );
            }
        }
    }

    /// Whether any window should attach the hardware counters.
    ///
    /// One attach measures all four events, so one demanded metric turns the whole group on: the
    /// cost is a process and four counters, and reading three of them is the same attach as four.
    #[cfg(target_os = "linux")]
    fn demands_pmu(&self) -> bool {
        self.demanded_metrics
            .iter()
            .any(|metric| metric.starts_with("system.pmu_"))
    }

    fn demands_process_cpu(&self) -> bool {
        self.demanded_metrics.contains("system.process_cpu_user_ns")
            || self
                .demanded_metrics
                .contains("system.process_cpu_system_ns")
            || self
                .demanded_metrics
                .contains("system.process_cpu_utilization_pct")
    }

    /// Set the process-entry instant before handing this extension to the app.
    /// When demanded, startup latency ends at the first successful presentation.
    pub fn set_process_started_at(&mut self, started_at: Instant) {
        self.process_started_at = Some(started_at);
    }

    fn observe_window_visibility(&mut self, visibility: Option<bool>) {
        if self.window_appearance_status_recorded {
            return;
        }
        match visibility {
            Some(true) => {
                let status = match self
                    .handle
                    .milestone(Milestone::WindowAppeared, MilestoneOrigin::Backend)
                {
                    Ok(()) => "available: native visibility query returned true".to_owned(),
                    Err(error) => format!(
                        "unavailable: native visibility was reported but milestone was rejected: {error}"
                    ),
                };
                self.window_appearance_status_recorded = true;
                drop(self.handle.set_metadata("window_appeared_status", status));
            }
            Some(false) => {}
            None => {
                self.window_appearance_status_recorded = true;
                drop(self.handle.set_metadata(
                    "window_appeared_status",
                    "unavailable: platform does not expose native window visibility",
                ));
            }
        }
    }
    fn mark_first_render(&mut self, diagnostics: &FrameDiagnostics) {
        if !diagnostics.presented
            || self.first_render
            || self
                .handle
                .milestone(Milestone::FirstRender, MilestoneOrigin::Engine)
                .is_err()
        {
            return;
        }
        self.first_render = true;
        if !self
            .demanded_metrics
            .contains("system.process_start_to_first_render_ns")
        {
            return;
        }
        let Some(started_at) = self.process_started_at.take() else {
            drop(self.handle.set_metadata(
                "process_startup_status",
                "unavailable: client did not supply process main-entry instant",
            ));
            return;
        };
        drop(self.handle.counter(
            "system.process_start_to_first_render_ns",
            duration_ns(started_at.elapsed()),
        ));
        drop(self.handle.set_metadata(
            "process_startup_status",
            "available: process main entry to successful presentation",
        ));
    }
}

/// Records one window's hardware counters, divided by the frames they cover.
///
/// Per frame because a window's length is a property of the scenario and not of the work: 600 frames
/// and 900 frames of the same scene should report the same instruction count, and the report can then
/// compare a scenario against itself across a code change without knowing whether frames were dropped.
/// An event the host multiplexed out is simply absent — never a zero, which would read as a win.
#[cfg(target_os = "linux")]
fn record_pmu_counters(handle: &BenchHandle, counters: &BTreeMap<String, u64>, frames: u64) {
    let per_frame = frames.max(1) as f64;
    for (event, metric) in [
        ("instructions", "system.pmu_instructions_per_frame"),
        ("branches", "system.pmu_branches_per_frame"),
        ("cycles", "system.pmu_cycles_per_frame"),
        ("cache-misses", "system.pmu_cache_misses_per_frame"),
    ] {
        if let Some(value) = counters.get(event) {
            drop(handle.counter(metric, *value as f64 / per_frame));
        }
    }
}

fn finish_process_cpu_measurement(
    handle: &BenchHandle,
    demanded_metrics: &BTreeSet<String>,
    process_cpu_start: &mut Option<(Instant, u64, u64)>,
) {
    let Some((started, user_start, system_start)) = process_cpu_start.take() else {
        return;
    };
    let Some((user_end, system_end)) = process_cpu_times_ns() else {
        drop(handle.set_metadata("process_cpu_status", "unavailable: getrusage failed"));
        return;
    };
    let wall_ns = duration_ns(started.elapsed());
    let user_ns = user_end.saturating_sub(user_start);
    let system_ns = system_end.saturating_sub(system_start);
    let total_cpu_ns = user_ns.saturating_add(system_ns);
    for (metric, value) in [
        ("system.process_cpu_user_ns", user_ns),
        ("system.process_cpu_system_ns", system_ns),
    ] {
        if demanded_metrics.contains(metric) {
            drop(handle.counter(metric, value));
        }
    }
    if demanded_metrics.contains("system.process_cpu_utilization_pct") && wall_ns > 0 {
        drop(handle.counter(
            "system.process_cpu_utilization_pct",
            total_cpu_ns as f64 / wall_ns as f64 * 100.0,
        ));
    }
    drop(handle.set_metadata("process_cpu_status", "available: getrusage(RUSAGE_SELF)"));
}

impl AppExtension for BenchExtension {
    fn on_startup_phase(&mut self, phase: riode_core::app::StartupPhase, elapsed: Duration) {
        let metric = match phase {
            riode_core::app::StartupPhase::Logging => "system.startup_logging_ns",
            riode_core::app::StartupPhase::Window => "system.startup_window_ns",
            riode_core::app::StartupPhase::UiBuild => "system.startup_ui_build_ns",
            riode_core::app::StartupPhase::Backend => "system.startup_backend_ns",
            riode_core::app::StartupPhase::HotReload => "system.startup_hot_reload_ns",
        };
        if self.demanded_metrics.contains(metric) {
            drop(self.handle.counter(metric, duration_ns(elapsed)));
        }
    }

    fn on_update(&mut self, engine: &mut riode_core::runtime::Engine) -> bool {
        if let Some(driver) = self.driver.as_mut() {
            driver(engine);
        }
        self.window.as_ref().is_some_and(|window| !window.stop)
    }

    fn on_window(
        &mut self,
        surface: &dyn riode_core::app::Surface,
        _engine: &mut riode_core::runtime::Engine,
    ) {
        // Visibility and the refresh rate are the surface's; both are what the seam asks for.
        self.observe_window_visibility(surface.is_visible());
        if self.startup_frames_seen == 0 {
            if let Some(refresh_millihz) = surface.refresh_rate_millihertz() {
                let display_hz = (refresh_millihz as f64 / 1000.0).round().max(1.0);
                let pacing_hz = std::env::var("RIODE_BENCH_PACING_HZ")
                    .ok()
                    .and_then(|value| value.parse::<f64>().ok())
                    .filter(|value| *value > 0.0)
                    .unwrap_or(display_hz);
                let budget_hz = display_hz.min(pacing_hz);
                self.startup_frame_limit = crate::stats::whole(budget_hz.round());
                drop(self.handle.set_metadata("display_refresh_hz", display_hz));
                drop(
                    self.handle
                        .set_metadata("startup_frame_budget_hz", budget_hz),
                );
            }
        }
        let Some(ramp) = self.resize_ramp.as_mut() else {
            return;
        };
        let sample_window_open = self
            .window
            .as_ref()
            .is_none_or(|frame_window| frame_window.frames_seen >= frame_window.warmup_frames);
        if !sample_window_open {
            return;
        }
        let started = *ramp.started.get_or_insert_with(Instant::now);
        let progress =
            (started.elapsed().as_secs_f64() / ramp.duration.as_secs_f64()).clamp(0.0, 1.0);
        // The ramp's ends are pixel sizes and the interpolation is a widening
        // `f64`; coming back is the one narrowing in this function, clamped to a
        // pixel before the cast.
        let interpolate = |from: u32, to: u32| {
            let value = (f64::from(from) + (f64::from(to) - f64::from(from)) * progress)
                .round()
                .clamp(1.0, f64::from(u32::MAX));
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped to 1..=u32::MAX one line up, so the cast is a floor"
            )]
            let pixels = value as u32;
            pixels
        };
        let size = (
            interpolate(ramp.from.0, ramp.to.0),
            interpolate(ramp.from.1, ramp.to.1),
        );
        if ramp.requested != Some(size) {
            ramp.requested = Some(size);
            surface.request_size(size.0, size.1);
        }
    }

    fn on_backend_startup_phase(
        &mut self,
        timing: riode_core::app::runner::backend::BackendStartupPhaseTiming,
    ) {
        let metric = match timing.phase {
            riode_core::app::runner::backend::BackendStartupPhase::WgpuInstanceSurface => {
                "system.startup_wgpu_instance_surface_ns"
            }
            riode_core::app::runner::backend::BackendStartupPhase::AdapterSelection => {
                "system.startup_adapter_selection_ns"
            }
            riode_core::app::runner::backend::BackendStartupPhase::DeviceRequest => {
                "system.startup_device_request_ns"
            }
            riode_core::app::runner::backend::BackendStartupPhase::SurfaceSetup => {
                "system.startup_surface_setup_ns"
            }
            riode_core::app::runner::backend::BackendStartupPhase::RendererPipelines => {
                "system.startup_renderer_pipelines_ns"
            }
            riode_core::app::runner::backend::BackendStartupPhase::RendererResources => {
                "system.startup_renderer_resources_ns"
            }
        };
        if self.demanded_metrics.contains(metric) {
            drop(self.handle.counter(metric, duration_ns(timing.elapsed)));
        }
        // Bytes are recorded only when the backend accounted for the phase; the
        // byte metric is independent of the duration metric being demanded.
        if let Some(bytes) = timing.allocated_bytes {
            let bytes_metric = match timing.phase {
                riode_core::app::runner::backend::BackendStartupPhase::RendererPipelines => {
                    "system.startup_renderer_pipelines_gpu_bytes"
                }
                riode_core::app::runner::backend::BackendStartupPhase::RendererResources => {
                    "system.startup_renderer_resources_gpu_bytes"
                }
                _ => return,
            };
            if self.demanded_metrics.contains(bytes_metric) {
                drop(self.handle.counter(bytes_metric, bytes));
            }
        }
    }

    fn on_backend_startup(&mut self, info: &riode_core::app::runner::BackendStartupInfo) {
        drop(
            self.handle
                .set_metadata("backend_renderer", info.renderer.as_str()),
        );
        if let Some(device) = &info.device {
            drop(self.handle.set_metadata("backend_device", device.as_str()));
        }
        if let Some(driver) = &info.device_driver {
            drop(
                self.handle
                    .set_metadata("backend_device_driver", driver.as_str()),
            );
        }
        if let Some(surface) = &info.surface {
            drop(
                self.handle
                    .set_metadata("backend_surface", surface.as_str()),
            );
        }
        if let Some(width) = info.surface_width_px {
            drop(self.handle.set_metadata("backend_surface_width_px", width));
        }
        if let Some(height) = info.surface_height_px {
            drop(
                self.handle
                    .set_metadata("backend_surface_height_px", height),
            );
        }
        if let Some(scale_factor) = info.scale_factor {
            drop(
                self.handle
                    .set_metadata("backend_scale_factor", scale_factor),
            );
        }
        drop(
            self.handle
                .set_metadata("backend_software_rendering", info.software_rendering),
        );
        self.backend_device = info.device.clone();
    }

    fn on_frame(&mut self, diagnostics: &FrameDiagnostics) {
        // Stamp before the milestone so a first-render event belongs to this frame.
        self.handle
            .frame_id
            .store(diagnostics.frame_index, Ordering::Relaxed);
        self.mark_first_render(diagnostics);
        let frame_id = diagnostics.frame_index;
        if self.startup_frames_seen < self.startup_frame_limit {
            self.handle
                .send(Record::StartupFrame(duration_ns(diagnostics.timings.total)));
            self.startup_frames_seen += 1;
        }
        // Drain warmup samples too, so no warmup work reaches the measured interval.
        let marker_samples = riode_core::runtime::take_semantic_marker_samples();
        if self.window.is_some() {
            self.record_window_frame(diagnostics, marker_samples);
        } else {
            self.record_unwindowed_frame(diagnostics, marker_samples, frame_id);
        }
    }

    fn should_exit(&self) -> bool {
        self.window.as_ref().is_some_and(|window| window.stop)
    }
}

impl Drop for BenchExtension {
    fn drop(&mut self) {
        if !self.window_appearance_status_recorded {
            drop(self.handle.set_metadata(
                "window_appeared_status",
                "unavailable: native API did not report the window visible",
            ));
        }
        if self
            .demanded_metrics
            .contains("system.process_start_to_first_render_ns")
            && !self.first_render
        {
            drop(self.handle.set_metadata(
                "process_startup_status",
                "unavailable: no successful presentation was observed",
            ));
        }
        for marker in &self.demanded_markers {
            let status = if self.observed_markers.contains(marker) {
                "available"
            } else {
                "unavailable"
            };
            drop(
                self.handle
                    .set_metadata(format!("marker_status.{}", marker.id()), status),
            );
        }
        // A window that ends early — a timeout, an error, an app that exits — leaves the hardware
        // counters attached and never read. Every other absence in this recorder is a sentence, and
        // these are the numbers the run existed for, so the drop has to say so rather than leave a
        // reader to conclude the CPU retired nothing.
        #[cfg(target_os = "linux")]
        if let Some(sampler) = self.pmu_sampler.take() {
            let frames = self
                .window
                .as_ref()
                .map(|window| window.measured_frames)
                .unwrap_or(0);
            drop(self.handle.set_metadata(
                "pmu_measurement",
                format!(
                    "unavailable: the window closed after {frames} measured frames, before its \
                     counters were read"
                ),
            ));
            // Not recorded as metrics on purpose: a partial window's per-frame rate is not this
            // scenario's rate, and the refusal above already says which frames went uncounted.
            drop(sampler.finish());
        }
        riode_core::runtime::set_renderer_timing_enabled(false);
        riode_core::runtime::set_demanded_markers(&[]);
    }
}

fn demanded_markers_from_environment() -> std::io::Result<Vec<Marker>> {
    let value = match std::env::var("RIODE_BENCH_MARKERS") {
        Ok(value) => value,
        Err(std::env::VarError::NotPresent) => return Ok(Vec::new()),
        Err(error) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("invalid RIODE_BENCH_MARKERS: {error}"),
            ));
        }
    };
    let mut markers = Vec::new();
    for id in value.split(',').filter(|id| !id.trim().is_empty()) {
        let id = id.trim();
        let marker = Marker::from_id(id).ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("unknown demanded semantic marker {id:?}"),
            )
        })?;
        if markers.contains(&marker) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("duplicate demanded semantic marker {id:?}"),
            ));
        }
        markers.push(marker);
    }
    Ok(markers)
}

fn timeseries_from_environment() -> std::io::Result<Vec<TimeseriesPolicy>> {
    let value = match std::env::var("RIODE_BENCH_TIMESERIES") {
        Ok(value) => value,
        Err(std::env::VarError::NotPresent) => return Ok(Vec::new()),
        Err(error) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("invalid RIODE_BENCH_TIMESERIES: {error}"),
            ));
        }
    };
    let policies: Vec<TimeseriesPolicy> = serde_json::from_str(&value).map_err(|error| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("invalid RIODE_BENCH_TIMESERIES: {error}"),
        )
    })?;
    let mut names = BTreeSet::new();
    for policy in &policies {
        if policy.metric.trim().is_empty()
            || policy.every_frames == 0
            || policy.max_points == 0
            || !names.insert(policy.metric.as_str())
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!(
                    "invalid or duplicate timeseries declaration {:?}",
                    policy.metric
                ),
            ));
        }
    }
    Ok(policies)
}

fn demanded_metrics_from_environment() -> std::io::Result<Option<BTreeSet<String>>> {
    let value = match std::env::var("RIODE_BENCH_METRICS") {
        Ok(value) => value,
        Err(std::env::VarError::NotPresent) => return Ok(None),
        Err(error) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("invalid RIODE_BENCH_METRICS: {error}"),
            ));
        }
    };
    let metrics: BTreeSet<_> = value
        .split(',')
        .map(str::trim)
        .filter(|metric| !metric.is_empty())
        .map(str::to_owned)
        .collect();
    Ok(Some(metrics))
}

fn retained_actions_from_environment() -> std::io::Result<Option<BTreeSet<String>>> {
    let value = match std::env::var("RIODE_BENCH_ACTIONS") {
        Ok(value) => value,
        Err(std::env::VarError::NotPresent) => return Ok(None),
        Err(error) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("invalid RIODE_BENCH_ACTIONS: {error}"),
            ));
        }
    };
    let actions: BTreeSet<_> = value
        .split(',')
        .map(str::trim)
        .filter(|action| !action.is_empty())
        .map(str::to_owned)
        .collect();
    Ok(Some(actions))
}

fn action_sample_limit_from_environment() -> std::io::Result<usize> {
    match std::env::var("RIODE_BENCH_ACTION_LIMIT") {
        Ok(value) => value
            .parse::<usize>()
            .ok()
            .filter(|limit| *limit > 0)
            .ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "RIODE_BENCH_ACTION_LIMIT must be a positive integer",
                )
            }),
        Err(std::env::VarError::NotPresent) => Ok(MAX_ACTION_SAMPLES_PER_NAME),
        Err(error) => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("invalid RIODE_BENCH_ACTION_LIMIT: {error}"),
        )),
    }
}

impl BenchExtension {
    fn record_window_frame(
        &mut self,
        diagnostics: &FrameDiagnostics,
        marker_samples: riode_core::runtime::MarkerSamples,
    ) {
        let (started_scenario, warmup_frame, attach_counters) = {
            let Some(window) = &mut self.window else {
                return;
            };
            window.frames_seen += 1;
            // The last warmup frame's record is the last thing that happens before the work of the
            // first measured frame, so it is where the hardware counters have to start. Attached a
            // frame later — after the first measured frame has been through the pipeline — every
            // window counts N-1 frames of work and divides by N, a rate that depends on how long
            // the window is.
            let attach = window.frames_seen == window.warmup_frames;
            if window.frames_seen <= window.warmup_frames || window.stop {
                (None, true, attach)
            } else if window.started {
                (None, false, attach)
            } else {
                window.started = true;
                (Some(window.scenario_id.clone()), false, attach)
            }
        };
        if attach_counters {
            // Guarded inside the branch, not around it: the flag is read on every platform so it is
            // not an unused variable where the counters do not exist.
            #[cfg(target_os = "linux")]
            self.attach_pmu();
        }
        if warmup_frame {
            // Warmup is not workload: the frame is counted (that is what `frames_seen` is for) and
            // goes no further — no samples, no chunk, no metrics.
            return;
        }
        self.observed_markers.extend(
            self.demanded_markers
                .iter()
                .copied()
                .filter(|marker| marker_samples.duration_ns(*marker).is_some()),
        );
        if let Some(scenario_id) = started_scenario {
            self.start_window_measurement(&scenario_id);
        }
        #[cfg(target_os = "linux")]
        self.attach_pmu();
        let allocations = self.take_frame_allocations();
        let present_target_ns = self.present_target_ns();
        let handle = &self.handle;
        let completed = {
            let window = self.window.as_mut().expect("window checked above");
            let next_measured = window.measured_frames + 1;
            let recorded_at = Instant::now();
            window.measured_from.get_or_insert(recorded_at);
            // Either bound closes the window: the cap stops a cheap workload from sampling for
            // longer than it took, and the duration stops an expensive one from sampling fewer
            // frames than a percentile needs.
            let elapsed = window.sample_seconds.zip(window.measured_from).is_some_and(
                |(seconds, from)| recorded_at.duration_since(from).as_secs_f64() >= seconds,
            );
            let closing = next_measured == window.sample_frames
                || (elapsed && next_measured >= MIN_WINDOW_FRAMES);
            // The closing frame is sampled whether or not it lands on the interval: a window that
            // closes on the clock can end between two interval samples, and the peak it exists to
            // report is the peak of the frames it actually recorded.
            let sample_rss = window.measured_frames == 0
                || next_measured.is_multiple_of(RSS_SAMPLE_INTERVAL_FRAMES)
                || closing;
            Self::send_frame(handle, diagnostics, allocations, present_target_ns);
            Self::send_semantic_markers(handle, marker_samples, &self.demanded_markers);
            if sample_rss {
                record_process_memory(handle);
                record_gpu_bytes(handle, diagnostics);
            }
            window.measured_frames += 1;
            if closing {
                window.stop = true;
                Some(window.scenario_id.clone())
            } else {
                None
            }
        };
        if let Some(scenario_id) = completed {
            if let Some(sampler) = &self.gpu_sampler {
                sampler.stop_sampling();
            }
            // The window is over, so the counters stop here rather than at process exit: a run that
            // plays two scenarios would otherwise divide three scenarios' instructions by one
            // scenario's frames.
            #[cfg(target_os = "linux")]
            if let Some(sampler) = self.pmu_sampler.take() {
                let frames = self
                    .window
                    .as_ref()
                    .map(|window| window.measured_frames)
                    .unwrap_or(0);
                let reading = sampler.finish();
                drop(
                    self.handle
                        .set_metadata("pmu_measurement", reading.status(frames)),
                );
                record_pmu_counters(&self.handle, &reading.counters, frames);
            }
            finish_process_cpu_measurement(
                &self.handle,
                &self.demanded_metrics,
                &mut self.process_cpu_start,
            );
            self.handle.scenario_end(scenario_id);
        }
    }

    fn start_window_measurement(&mut self, scenario_id: &str) {
        self.handle.scenario_start(scenario_id.to_owned());
        if self.demands_process_cpu() {
            self.process_cpu_start =
                process_cpu_times_ns().map(|(user, system)| (Instant::now(), user, system));
            if self.process_cpu_start.is_none() {
                drop(self.handle.set_metadata(
                    "process_cpu_status",
                    "unavailable: platform process CPU accounting is unsupported",
                ));
            }
        }
        // Whether the hardware counters are readable is a fact about this host, so it is recorded
        // once per run rather than per sample: retired instructions, branches, cycles and cache
        // misses are the suite's most stable numbers — they barely move between two runs of the same
        // workload — and they are also the ones a locked-down kernel can turn into a silent zero.
        // The absence is stored as a sentence naming the refusal, so a report never mistakes "could
        // not read" for "measured nothing".
        #[cfg(target_os = "linux")]
        if !self.pmu_status_recorded {
            self.pmu_status_recorded = true;
            drop(
                self.handle
                    .set_metadata("pmu_status", crate::counters::probe().status()),
            );
        }
        if self.demanded_metrics.contains("system.gpu_utilization_pct")
            && self.gpu_sampler.is_none()
        {
            self.gpu_sampler =
                NvidiaGpuSampler::start(self.handle.clone(), self.backend_device.clone());
            if self.gpu_sampler.is_none() {
                drop(self.handle.set_metadata(
                    "gpu_telemetry_status",
                    "unavailable: could not start the telemetry worker",
                ));
            }
        }
    }

    fn record_unwindowed_frame(
        &mut self,
        diagnostics: &FrameDiagnostics,
        marker_samples: riode_core::runtime::MarkerSamples,
        frame_id: u64,
    ) {
        self.observed_markers.extend(
            self.demanded_markers
                .iter()
                .copied()
                .filter(|marker| marker_samples.duration_ns(*marker).is_some()),
        );
        let allocations = self.take_frame_allocations();
        let present_target_ns = self.present_target_ns();
        let handle = &self.handle;
        Self::send_frame(handle, diagnostics, allocations, present_target_ns);
        Self::send_semantic_markers(handle, marker_samples, &self.demanded_markers);
        if frame_id == 1 || frame_id.is_multiple_of(RSS_SAMPLE_INTERVAL_FRAMES) {
            record_process_memory(handle);
            record_gpu_bytes(handle, diagnostics);
        }
    }

    fn send_semantic_markers(
        handle: &BenchHandle,
        samples: riode_core::runtime::MarkerSamples,
        demanded: &[Marker],
    ) {
        for marker in demanded {
            // Zero calls in this frame is a measured zero. Run-level support
            // remains separate in marker_status and requires at least one
            // actual probe invocation during the sample window.
            drop(handle.counter(
                format!("marker.{}", marker.id()),
                samples.duration_ns(*marker).unwrap_or(0),
            ));
            drop(handle.counter(
                format!("marker.{}.calls", marker.id()),
                samples.calls(*marker),
            ));
        }
    }

    fn send_frame(
        handle: &BenchHandle,
        diagnostics: &FrameDiagnostics,
        allocations: Option<(u64, u64)>,
        present_target_ns: Option<u64>,
    ) {
        let frame_id = diagnostics.frame_index;
        let timings = &diagnostics.timings;
        let layout = &diagnostics.layout;
        let spatial = &diagnostics.spatial;
        let compile = &diagnostics.compile;
        let gpu = diagnostics.renderer.gpu_ns;
        let present_interval_ns = timings.present_interval.map(duration_ns);
        // A deadline is an interval against a budget, so the two must be present together: a miss
        // invented from a missing budget would read as a late frame that was never measured late.
        let present_overrun_ns = present_interval_ns
            .zip(present_target_ns)
            .map(|(interval, target)| interval.saturating_sub(target));
        handle.send(Record::Frame(Box::new(FrameRecord {
            frame_id,
            total_ns: duration_ns(timings.total),
            reactivity_ns: duration_ns(timings.reactivity),
            motion_ns: duration_ns(timings.motion),
            drain_ns: duration_ns(timings.drain),
            layout_ns: duration_ns(timings.layout),
            post_layout_ns: duration_ns(timings.post_layout),
            spatial_ns: duration_ns(timings.spatial),
            input_ns: duration_ns(timings.input),
            overlay_ns: duration_ns(timings.overlay),
            unattributed_ns: duration_ns(timings.unattributed),
            compile_ns: duration_ns(timings.compile),
            raster_ns: duration_ns(timings.raster),
            present_ns: duration_ns(timings.present),
            present_interval_ns,
            present_overrun_ns,
            input_events: diagnostics.input_events.total() as u64,
            input_wait_ns: diagnostics.input_wait.map(duration_ns),
            input_latency_ns: diagnostics
                .input_wait
                .map(|wait| duration_ns(wait + timings.total)),
            reconcile_depth: diagnostics.invalidation.reconcile_depth as u64,
            allocations: allocations.map(|(count, _)| count),
            allocated_bytes: allocations.map(|(_, bytes)| bytes),
            scene_build_ns: diagnostics.renderer.scene_build_ns,
            upload_cpu_ns: diagnostics.renderer.upload_cpu_ns,
            encode_submit_cpu_ns: diagnostics.renderer.encode_submit_cpu_ns,
            renderer_submit_cpu_ns: diagnostics.renderer.submit_cpu_ns,
            renderer_acquire_cpu_ns: diagnostics.renderer.acquire_cpu_ns,
            renderer_pre_encode_cpu_ns: diagnostics.renderer.pre_encode_cpu_ns,
            renderer_plan_cpu_ns: diagnostics.renderer.plan_cpu_ns,
            renderer_view_cpu_ns: diagnostics.renderer.view_cpu_ns,
            renderer_present_call_cpu_ns: diagnostics.renderer.present_call_cpu_ns,
            layout_nodes: layout.total_nodes as u64,
            dirtied_nodes: diagnostics.invalidation.nodes_dirtied as u64,
            reactive_bindings: diagnostics.invalidation.reactive_bindings as u64,
            paint_bindings: diagnostics.invalidation.paint_bindings as u64,
            damage_nodes: diagnostics.invalidation.damage_nodes as u64,
            layout_visits: diagnostics.invalidation.layout_visits as u64,
            laid_out: layout.laid_out,
            damage_rects: spatial.damaged_rects.len() as u64,
            chunks: compile.chunks_emitted as u64,
            commands: compile.commands_emitted as u64,
            cached_chunks: compile.cached_chunks as u64,
            layers: compile.layers_opened as u64,
            surface_draws: compile.surface_draws as u64,
            renderer_uploaded_bytes: diagnostics.renderer.uploaded_bytes,
            renderer_chunk_cache_hits: diagnostics.renderer.chunk_cache_hits,
            renderer_chunk_cache_misses: diagnostics.renderer.chunk_cache_misses,
            renderer_scene_ops: diagnostics.renderer.scene_ops,
            renderer_draw_calls: diagnostics.renderer.draw_calls,
            renderer_passes: diagnostics.renderer.passes,
            renderer_compositions: diagnostics.renderer.compositions,
            compose_cpu_ns: diagnostics.renderer.compose_cpu_ns,
            renderer_triangles: diagnostics.renderer.triangles,
            renderer_rect_vertices: diagnostics.renderer.rect_vertices,
            renderer_glyph_vertices: diagnostics.renderer.glyph_vertices,
            renderer_image_vertices: diagnostics.renderer.image_vertices,
            renderer_merged_draws: diagnostics.renderer.merged_draws,
            renderer_texture_blocked: diagnostics.renderer.texture_blocked_draws,
            renderer_instance_blocked: diagnostics.renderer.instance_blocked_draws,
            renderer_culled_draws: diagnostics.renderer.culled_draws,
            renderer_replayed_vertices: diagnostics.renderer.replayed_vertices,
            gpu_scene_ns: gpu.and_then(|times| times.scene_ns),
            gpu_layer_ns: gpu.and_then(|times| times.layer_ns),
            gpu_chain_ns: gpu.and_then(|times| times.chain_ns),
            gpu_composite_ns: gpu.and_then(|times| times.composite_ns),
            gpu_restore_ns: gpu.and_then(|times| times.restore_ns),
            gpu_backdrop_ns: gpu.and_then(|times| times.backdrop_ns),
            gpu_overlay_ns: gpu.and_then(|times| times.overlay_ns),
            gpu_blit_ns: gpu.and_then(|times| times.blit_ns),
            gpu_ns_frame: diagnostics.renderer.gpu_ns_frame,
        })));
        if diagnostics.timings.present_interval.is_some() {
            handle.event("frame_present", "");
        }
    }
}

pub(crate) struct WriterConfig {
    store: BenchStore,
    run_id: String,
    dropped: Arc<AtomicU64>,
    timeseries_policy: Vec<TimeseriesPolicy>,
    demanded_metrics: Option<BTreeSet<String>>,
    retained_actions: Option<BTreeSet<String>>,
    action_limit: usize,
    demanded_markers: Vec<Marker>,
    retain_raw_chunks: bool,
}

struct Writer {
    store: BenchStore,
    run_id: String,
    dropped: Arc<AtomicU64>,
    timeseries_policy: Vec<TimeseriesPolicy>,
    demanded_metrics: Option<BTreeSet<String>>,
    retained_actions: Option<BTreeSet<String>>,
    action_limit: usize,
    demanded_markers: Vec<Marker>,
    retain_raw_chunks: bool,
    demanded_frame_metrics: Option<BTreeSet<&'static str>>,
    frame_count: usize,
    event_count: usize,
    metric_samples: BTreeMap<&'static str, Vec<f64>>,
    startup_frame_total_ns: Vec<u64>,
    semantic_metric_samples: BTreeMap<String, Vec<f64>>,
    marker_availability: BTreeMap<String, String>,
    milestones: BTreeMap<String, MilestoneSummary>,
    timeseries: BTreeMap<String, Vec<TimeseriesPoint>>,
    marker_sample_frames: BTreeMap<String, BTreeSet<u64>>,
    metadata: BTreeMap<String, BenchValue>,
    scenarios_started: BTreeSet<String>,
    scenarios_ended: BTreeSet<String>,
    active_treatments: BTreeSet<String>,
    active_treatment: Option<TreatmentKey>,
    treatment_action_samples: BTreeMap<TreatmentSampleKey, Vec<f64>>,
    action_starts: HashMap<u64, ActionStart>,
    action_samples: BTreeMap<String, Vec<f64>>,
    pending_action_presents: Vec<(String, u64, u64)>,
    action_present_samples: BTreeMap<String, Vec<f64>>,
    process_rss_samples: Vec<u64>,
    process_pss_samples: Vec<u64>,
    process_uss_samples: Vec<u64>,
    system_metric_samples: BTreeMap<String, Vec<f64>>,
    frames: Vec<FrameRecord>,
    events: Vec<EventRecord>,
    frame_chunk_id: u64,
    event_chunk_id: u64,
}

const FRAME_METRIC_NAMES: &[&str] = &[
    "total_ns",
    "reactivity_ns",
    "motion_ns",
    "drain_ns",
    "input_ns",
    "overlay_ns",
    "unattributed_ns",
    "dirtied_nodes",
    "reactive_bindings",
    "paint_bindings",
    "damage_nodes",
    "layout_visits",
    "layout_ns",
    "post_layout_ns",
    "spatial_ns",
    "compile_ns",
    "raster_ns",
    "present_ns",
    "present_interval_ns",
    "present_overrun_ns",
    "missed_deadline",
    "input_events",
    "input_wait_ns",
    "input_latency_ns",
    "reconcile_depth",
    "allocations",
    "allocated_bytes",
    "scene_build_ns",
    "upload_cpu_ns",
    "encode_submit_cpu_ns",
    "layout_nodes",
    "damage_rects",
    "chunks",
    "commands",
    "cached_chunks",
    "layers",
    "surface_draws",
    "renderer_uploaded_bytes",
    "renderer_chunk_cache_hits",
    "renderer_chunk_cache_misses",
    "renderer_scene_ops",
    "renderer_draw_calls",
    "renderer_passes",
    "renderer_submit_cpu_ns",
    "renderer_acquire_cpu_ns",
    "renderer_pre_encode_cpu_ns",
    "renderer_plan_cpu_ns",
    "renderer_view_cpu_ns",
    "renderer_present_call_cpu_ns",
    "renderer_rect_vertices",
    "renderer_glyph_vertices",
    "renderer_image_vertices",
    "renderer_merged_draws",
    "renderer_texture_blocked",
    "renderer_instance_blocked",
    "renderer_culled_draws",
    "renderer_replayed_vertices",
    "renderer_triangles",
    "renderer_compositions",
    "compose_cpu_ns",
    "gpu_scene_ns",
    "gpu_layer_ns",
    "gpu_chain_ns",
    "gpu_composite_ns",
    "gpu_restore_ns",
    "gpu_backdrop_ns",
    "gpu_overlay_ns",
    "gpu_blit_ns",
];

/// Work counters whose metric id differs from the frame column that holds them.
///
/// The two spellings answer different questions and both are right. A *column* names the subsystem
/// that measured it (`renderer_draw_calls`), because that is what a frame record is a list of. A
/// *metric id* names the question a scenario asks (`frame.draw_calls`), because that is what a
/// report claims. Keeping them apart is what lets the id stay short without the record lying about
/// where the number came from.
const FRAME_METRIC_ALIASES: &[(&str, &str)] = &[
    ("triangles", "renderer_triangles"),
    ("submit_cpu_ns", "renderer_submit_cpu_ns"),
    ("acquire_cpu_ns", "renderer_acquire_cpu_ns"),
    ("pre_encode_ns", "renderer_pre_encode_cpu_ns"),
    ("plan_ns", "renderer_plan_cpu_ns"),
    ("view_ns", "renderer_view_cpu_ns"),
    ("present_call_ns", "renderer_present_call_cpu_ns"),
    ("passes", "renderer_passes"),
    ("draw_calls", "renderer_draw_calls"),
    ("scene_ops", "renderer_scene_ops"),
    ("uploaded_bytes", "renderer_uploaded_bytes"),
    ("compositions", "renderer_compositions"),
    ("merged_draws", "renderer_merged_draws"),
    ("texture_blocked", "renderer_texture_blocked"),
    ("instance_blocked", "renderer_instance_blocked"),
    ("culled_draws", "renderer_culled_draws"),
    ("replayed_vertices", "renderer_replayed_vertices"),
];

/// The metric id a collected column is summarised under — the inverse of [`FRAME_METRIC_ALIASES`].
///
/// Collection gates on the column a frame record holds (`renderer_draw_calls`); a summary is read
/// back by metric id (`frame.draw_calls`), because that is what a scenario demands and a report
/// names. So the summary has to be keyed by the id: keyed by the column, every aliased work counter
/// is stored under a spelling no scenario can demand and no report can ask for, and the run is
/// refused as "missing demanded metric" with the number sitting in the store beside it.
pub fn metric_id_name(column: &'static str) -> &'static str {
    FRAME_METRIC_ALIASES
        .iter()
        .find(|(_, held)| *held == column)
        .map_or(column, |(alias, _)| *alias)
}

impl Writer {
    fn new(config: WriterConfig) -> Self {
        let demanded_frame_metrics = config
            .demanded_metrics
            .as_ref()
            .map(|demanded| demanded_columns(demanded.iter().map(String::as_str)));
        // Every declared series starts present and empty, so a window that never had the frame that
        // would answer one still stores the answer rather than failing validation for a missing key.
        let timeseries = config
            .timeseries_policy
            .iter()
            .map(|policy| (policy.metric.clone(), Vec::new()))
            .collect();
        Self {
            store: config.store,
            run_id: config.run_id,
            dropped: config.dropped,
            timeseries_policy: config.timeseries_policy,
            demanded_metrics: config.demanded_metrics,
            retained_actions: config.retained_actions,
            action_limit: config.action_limit,
            demanded_markers: config.demanded_markers,
            retain_raw_chunks: config.retain_raw_chunks,
            demanded_frame_metrics,
            frame_count: 0,
            event_count: 0,
            metric_samples: BTreeMap::new(),
            startup_frame_total_ns: Vec::new(),
            semantic_metric_samples: BTreeMap::new(),
            marker_availability: BTreeMap::new(),
            milestones: BTreeMap::new(),
            timeseries,
            marker_sample_frames: BTreeMap::new(),
            metadata: BTreeMap::new(),
            scenarios_started: BTreeSet::new(),
            scenarios_ended: BTreeSet::new(),
            active_treatments: BTreeSet::new(),
            active_treatment: None,
            treatment_action_samples: BTreeMap::new(),
            action_starts: HashMap::new(),
            action_samples: BTreeMap::new(),
            pending_action_presents: Vec::new(),
            action_present_samples: BTreeMap::new(),
            process_rss_samples: Vec::new(),
            process_pss_samples: Vec::new(),
            process_uss_samples: Vec::new(),
            system_metric_samples: BTreeMap::new(),
            frames: Vec::with_capacity(256),
            events: Vec::with_capacity(256),
            frame_chunk_id: 0,
            event_chunk_id: 0,
        }
    }

    fn note_drop(&self, count: u64) {
        self.dropped.fetch_add(count, Ordering::Relaxed);
    }

    fn run(mut self, receiver: mpsc::Receiver<Record>) {
        while let Ok(record) = receiver.recv() {
            match record {
                Record::Frame(frame) => self.on_frame(*frame),
                Record::StartupFrame(total_ns) => self.startup_frame_total_ns.push(total_ns),
                Record::Event(event) => self.on_event(event),
                Record::Finish(ack) => {
                    self.flush_if_retained();
                    self.write_summary();
                    _ = ack.send(());
                    return;
                }
            }
        }
        self.flush_if_retained();
        self.write_summary();
    }

    fn on_frame(&mut self, frame: FrameRecord) {
        self.frame_count += 1;
        collect_frame_metrics(
            &frame,
            &mut self.metric_samples,
            self.demanded_frame_metrics.as_ref(),
        );
        self.sample_frame_timeseries(&frame);
        if !self.retain_raw_chunks {
            return;
        }
        self.frames.push(frame);
        if self.frames.len() == 256 {
            self.flush_frame_chunk();
        }
    }

    fn sample_frame_timeseries(&mut self, frame: &FrameRecord) {
        for policy in &self.timeseries_policy {
            if !policy.metric.starts_with("frame.")
                || !(self.frame_count as u64).is_multiple_of(policy.every_frames)
            {
                continue;
            }
            // The entry is created before the value is read, so a declared series that no frame could
            // answer — a GPU stage on a backend that cannot time it, an encode on a frame that
            // submitted nothing — is stored as an empty list rather than as a missing key. A missing
            // key refuses the run; an empty list is the answer.
            let points = self.timeseries.entry(policy.metric.clone()).or_default();
            let Some(value) = frame_metric_value(frame, &policy.metric) else {
                continue;
            };
            if points.len() < policy.max_points {
                points.push(TimeseriesPoint {
                    sample_index: self.frame_count as u64,
                    frame_id: frame.frame_id,
                    value,
                });
            }
        }
    }

    fn on_event(&mut self, event: EventRecord) {
        self.event_count += 1;
        self.record_process_memory(&event);
        self.record_system_metric(&event);
        self.record_marker_metric(&event);
        self.record_metadata(&event);
        self.record_milestone(&event);
        self.record_lifecycle(&event);
        self.record_action(&event);
        if !self.retain_raw_chunks {
            return;
        }
        self.events.push(event);
        if self.events.len() == 256 {
            self.flush_event_chunk();
        }
    }

    fn record_process_memory(&mut self, event: &EventRecord) {
        if event.kind != "counter" {
            return;
        }
        let Some(BenchValue::U64(bytes)) = event.value.as_ref() else {
            return;
        };
        match event.name.as_str() {
            "process_rss_bytes" => self.process_rss_samples.push(*bytes),
            "process_pss_bytes" => self.process_pss_samples.push(*bytes),
            "process_uss_bytes" => self.process_uss_samples.push(*bytes),
            _ => {}
        }
    }

    fn record_system_metric(&mut self, event: &EventRecord) {
        if event.kind != "counter"
            || !event.name.starts_with("system.")
            || self
                .demanded_metrics
                .as_ref()
                .is_some_and(|metrics| !metrics.contains(&event.name))
        {
            return;
        }
        if let Some(value) = numeric_value(event.value.as_ref()) {
            self.system_metric_samples
                .entry(event.name.clone())
                .or_default()
                .push(value);
        }
    }

    fn record_marker_metric(&mut self, event: &EventRecord) {
        if event.kind != "counter" || !event.name.starts_with("marker.") {
            return;
        }
        let base_id = event
            .name
            .strip_prefix("marker.")
            .and_then(|id| id.strip_suffix(".calls").or(Some(id)));
        let demanded = base_id
            .and_then(Marker::from_id)
            .is_some_and(|marker| self.demanded_markers.contains(&marker));
        if !demanded || event.name.ends_with(".calls") {
            return;
        }
        let Some(value) = numeric_value(event.value.as_ref()) else {
            return;
        };
        let first_of_frame = self
            .marker_sample_frames
            .entry(event.name.clone())
            .or_default()
            .insert(event.frame_id);
        // A marker that fires once per batch rather than once per frame is normal — one glyph run,
        // one raster batch — so a second invocation in a frame is *work*, not a lost record. The
        // frame's value is the sum of its invocations, which is what the event path aggregates to
        // and what makes the per-frame distribution one sample per frame either way.
        let samples = self
            .semantic_metric_samples
            .entry(event.name.clone())
            .or_default();
        if first_of_frame {
            samples.push(value);
        } else if let Some(last) = samples.last_mut() {
            *last += value;
        }
        for policy in &self.timeseries_policy {
            if policy.metric != event.name
                || !(self.frame_count as u64).is_multiple_of(policy.every_frames)
            {
                continue;
            }
            let points = self.timeseries.entry(policy.metric.clone()).or_default();
            if first_of_frame {
                if points.len() < policy.max_points {
                    points.push(TimeseriesPoint {
                        sample_index: self.frame_count as u64,
                        frame_id: event.frame_id,
                        value,
                    });
                }
            } else if let Some(point) = points.last_mut() {
                // The same frame again: fold the extra invocation into the point it belongs to
                // rather than counting it as loss or storing a second point for one frame.
                if point.frame_id == event.frame_id {
                    point.value += value;
                }
            }
        }
    }

    fn record_metadata(&mut self, event: &EventRecord) {
        if event.kind != "metadata" {
            return;
        }
        if let Some(value) = event.value.as_ref() {
            let bounded = !matches!(
                value,
                BenchValue::String(value) if value.len() > MAX_SUMMARY_METADATA_VALUE_BYTES
            );
            if event.name.len() > 128
                || !bounded
                || (!self.metadata.contains_key(&event.name)
                    && self.metadata.len() >= MAX_SUMMARY_METADATA_KEYS)
            {
                self.note_drop(1);
            } else {
                self.metadata.insert(event.name.clone(), value.clone());
            }
        }
        if let Some(marker) = event.name.strip_prefix("marker_status.") {
            if let Some(BenchValue::String(status)) = event.value.as_ref() {
                self.marker_availability
                    .insert(marker.to_owned(), status.clone());
            }
        }
    }

    fn record_milestone(&mut self, event: &EventRecord) {
        if event.kind != "milestone" {
            return;
        }
        if let Some(BenchValue::String(origin)) = event.value.as_ref() {
            self.milestones
                .entry(event.name.clone())
                .or_insert(MilestoneSummary {
                    elapsed_ns: event.elapsed_ns,
                    origin: origin.clone(),
                });
        }
    }

    fn record_lifecycle(&mut self, event: &EventRecord) {
        match event.kind.as_str() {
            "scenario_start" => {
                if !self.scenarios_started.contains(&event.name)
                    && self.scenarios_started.len() >= MAX_SUMMARY_SCENARIOS
                {
                    self.note_drop(1);
                } else {
                    self.scenarios_started.insert(event.name.clone());
                }
            }
            "scenario_end" => {
                if !self.scenarios_ended.contains(&event.name)
                    && self.scenarios_ended.len() >= MAX_SUMMARY_SCENARIOS
                {
                    self.note_drop(1);
                } else {
                    self.scenarios_ended.insert(event.name.clone());
                }
            }
            "treatment_start" => self.start_treatment(event),
            "treatment_end" => {
                self.active_treatments.remove(&event.name);
                self.active_treatment = None;
            }
            _ => {}
        }
    }

    fn start_treatment(&mut self, event: &EventRecord) {
        if event.name.len() > 128
            || (!self.active_treatments.contains(&event.name)
                && self.active_treatments.len() >= MAX_SUMMARY_ACTION_NAMES)
        {
            self.note_drop(1);
            return;
        }
        self.active_treatments.insert(event.name.clone());
        if event.value.is_some() {
            let value = serde_json::to_string(&event.value).unwrap_or_default();
            self.active_treatment = Some((event.name.clone(), value));
        }
    }

    fn record_action(&mut self, event: &EventRecord) {
        match event.kind.as_str() {
            "action_start" => self.start_action(event),
            "action_end" => self.end_action(event),
            "frame_present" => self.resolve_action_presents(event),
            _ => {}
        }
    }

    fn tracks_action(&self, name: &str) -> bool {
        self.retained_actions
            .as_ref()
            .is_none_or(|actions| actions.contains(name))
    }

    fn start_action(&mut self, event: &EventRecord) {
        if !self.tracks_action(&event.name) {
            return;
        }
        let Some(BenchValue::U64(sequence)) = event.value.as_ref() else {
            return;
        };
        let too_many = event.name.len() > 128
            || self.action_starts.len() >= MAX_ACTION_SAMPLES_PER_NAME
            || (!self.action_samples.contains_key(&event.name)
                && !self
                    .action_starts
                    .values()
                    .any(|(name, _, _)| name == &event.name)
                && self.action_samples.len() + self.action_starts.len()
                    >= MAX_SUMMARY_ACTION_NAMES);
        if too_many {
            self.note_drop(1);
            return;
        }
        self.action_starts.insert(
            *sequence,
            (
                event.name.clone(),
                event.elapsed_ns,
                self.active_treatment.clone(),
            ),
        );
    }

    fn end_action(&mut self, event: &EventRecord) {
        let sequence = match event.value.as_ref() {
            Some(BenchValue::U64(sequence)) => Some(*sequence),
            _ => None,
        };
        if let Some((name, started, treatment)) =
            sequence.and_then(|sequence| self.action_starts.remove(&sequence))
        {
            if event.elapsed_ns >= started {
                self.push_action_sample(name.clone(), (event.elapsed_ns - started) as f64);
                if let Some((treatment_name, value)) = treatment {
                    let samples = self
                        .treatment_action_samples
                        .entry((treatment_name, value, name))
                        .or_default();
                    if samples.len() < self.action_limit {
                        samples.push((event.elapsed_ns - started) as f64);
                    } else {
                        self.note_drop(1);
                    }
                }
            }
        }
        if self.tracks_action(&event.name)
            && self.pending_action_presents.len() < MAX_ACTION_SAMPLES_PER_NAME
        {
            self.pending_action_presents.push((
                event.name.clone(),
                event.elapsed_ns,
                event.frame_id,
            ));
        } else {
            self.note_drop(1);
        }
    }

    fn push_action_sample(&mut self, name: String, sample: f64) {
        let samples = self.action_samples.entry(name).or_default();
        if samples.len() < self.action_limit {
            samples.push(sample);
        } else {
            self.note_drop(1);
        }
    }

    fn resolve_action_presents(&mut self, event: &EventRecord) {
        let mut pending = Vec::with_capacity(self.pending_action_presents.len());
        let mut dropped_here = 0u64;
        for (name, ended_ns, action_frame_id) in self.pending_action_presents.drain(..) {
            if event.frame_id > action_frame_id && event.elapsed_ns >= ended_ns {
                let samples = self.action_present_samples.entry(name).or_default();
                if samples.len() < self.action_limit {
                    samples.push((event.elapsed_ns - ended_ns) as f64);
                } else {
                    dropped_here += 1;
                }
            } else {
                pending.push((name, ended_ns, action_frame_id));
            }
        }
        self.pending_action_presents = pending;
        self.note_drop(dropped_here);
    }

    fn flush_if_retained(&mut self) {
        if self.retain_raw_chunks {
            self.flush_chunks();
        }
    }

    fn flush_chunks(&mut self) {
        if !self.frames.is_empty() {
            if self
                .store
                .write_frame_chunk(&self.run_id, self.frame_chunk_id, &self.frames)
                .is_err()
            {
                self.note_drop(self.frames.len() as u64);
            }
            self.frame_chunk_id += 1;
            self.frames.clear();
        }
        if !self.events.is_empty() {
            if self
                .store
                .write_event_chunk(&self.run_id, self.event_chunk_id, &self.events)
                .is_err()
            {
                self.note_drop(self.events.len() as u64);
            }
            self.event_chunk_id += 1;
            self.events.clear();
        }
    }

    fn flush_frame_chunk(&mut self) {
        if self
            .store
            .write_frame_chunk(&self.run_id, self.frame_chunk_id, &self.frames)
            .is_err()
        {
            self.note_drop(self.frames.len() as u64);
        }
        self.frame_chunk_id += 1;
        self.frames.clear();
    }

    fn flush_event_chunk(&mut self) {
        if self
            .store
            .write_event_chunk(&self.run_id, self.event_chunk_id, &self.events)
            .is_err()
        {
            self.note_drop(self.events.len() as u64);
        }
        self.event_chunk_id += 1;
        self.events.clear();
    }

    /// Stamps the run's provenance when the process was not launched by the runner.
    ///
    /// `ensure_run` leaves `{}` in the metadata slot and the runner is what fills it, so a workload
    /// started by hand records a complete summary that nothing can read — every read path validates
    /// the metadata first, and a run that fails validation is a run whose numbers exist and cannot be
    /// looked at. See `provenance` for what the recorder can state and what it refuses to invent. A
    /// run the runner started already carries `schema_version`, and is left alone.
    fn stamp_provenance(&self) {
        let stamped = self
            .store
            .metadata(&self.run_id)
            .ok()
            .and_then(|raw| serde_json::from_slice::<serde_json::Value>(&raw).ok())
            .is_some_and(|value| value.get("schema_version").is_some());
        if stamped {
            return;
        }
        if let Ok(raw) = serde_json::to_vec(&crate::provenance::recorded_run_metadata()) {
            drop(self.store.put_metadata(&self.run_id, &raw));
        }
    }

    fn write_summary(&mut self) {
        self.stamp_provenance();
        let summary = make_summary(self);
        let summary = serde_json::to_vec(&summary).unwrap_or_default();
        drop(
            self.store
                .finish_run(&self.run_id, &summary, self.dropped.load(Ordering::Relaxed)),
        );
    }
}

pub(crate) fn writer_loop(receiver: mpsc::Receiver<Record>, config: WriterConfig) {
    Writer::new(config).run(receiver);
}

/// The columns a run that demands `demanded` will summarize.
///
/// The demanded set holds metric ids; this set holds the *columns* the writer records, which is what
/// `record` gates on. A column is reached by its own name or, for the work counters, by the short id a
/// scenario writes.
///
/// Public because the validator has to filter by the same answer. It used to keep its own copy of the
/// exhaust, and the copy had lost eighteen columns — so a run that demanded nothing (a hand run) had
/// a summary the validator could not recompute, and a run that demanded everything only agreed by
/// coincidence.
pub fn demanded_columns<'a>(demanded: impl IntoIterator<Item = &'a str>) -> BTreeSet<&'static str> {
    let mut columns: BTreeSet<&'static str> = BTreeSet::new();
    for id in demanded {
        let Some(name) = id.strip_prefix("frame.") else {
            continue;
        };
        if let Some(column) = FRAME_METRIC_NAMES.iter().copied().find(|held| *held == name) {
            columns.insert(column);
        } else if let Some((_, column)) = FRAME_METRIC_ALIASES
            .iter()
            .find(|(alias, _)| *alias == name)
        {
            columns.insert(column);
        }
    }
    columns
}

/// Every frame metric a run's summary can hold, appended to `samples` for one frame.
///
/// The one exhaust: the recorder summarizes with it and the validator recomputes with it, so a metric
/// added here is added to both. Public for that second caller — two hand-kept lists of the same thing
/// is how `frame.dirtied_nodes`, `frame.drain_ns` and the three fixed-floor spans came to be missing
/// from validation while sitting in every stored frame.
pub fn collect_frame_metrics(
    frame: &FrameRecord,
    samples: &mut BTreeMap<&'static str, Vec<f64>>,
    demanded: Option<&BTreeSet<&'static str>>,
) {
    let mut record = |name: &'static str, value: f64| {
        if demanded.is_none_or(|demanded| demanded.contains(name)) {
            samples.entry(name).or_default().push(value);
        }
    };
    record("total_ns", frame.total_ns as f64);
    record("reactivity_ns", frame.reactivity_ns as f64);
    record("motion_ns", frame.motion_ns as f64);
    record("drain_ns", frame.drain_ns as f64);
    record("input_ns", frame.input_ns as f64);
    record("overlay_ns", frame.overlay_ns as f64);
    record("unattributed_ns", frame.unattributed_ns as f64);
    record("dirtied_nodes", frame.dirtied_nodes as f64);
    record("reactive_bindings", frame.reactive_bindings as f64);
    record("paint_bindings", frame.paint_bindings as f64);
    record("damage_nodes", frame.damage_nodes as f64);
    record("layout_visits", frame.layout_visits as f64);
    record("layout_ns", frame.layout_ns as f64);
    record("post_layout_ns", frame.post_layout_ns as f64);
    record("spatial_ns", frame.spatial_ns as f64);
    record("compile_ns", frame.compile_ns as f64);
    record("raster_ns", frame.raster_ns as f64);
    record("present_ns", frame.present_ns as f64);
    if let Some(value) = frame.present_interval_ns {
        record("present_interval_ns", value as f64);
    }
    // A lateness, and whether this frame had any: the interval alone is a gap between two present
    // calls, and a p99 over a ninety-frame window is one frame. The mean of `missed_deadline` is the
    // fraction of the window that missed, which is the statistic that stays put when the window does.
    if let Some(overrun) = frame.present_overrun_ns {
        record("present_overrun_ns", overrun as f64);
        record("missed_deadline", f64::from(u8::from(overrun > 0)));
    }
    record("input_events", frame.input_events as f64);
    // The queue half and the frame half of one click, as the pair that says which of the two the
    // user waited in. Absent together, because a frame that dispatched nothing has no wait to add.
    if let Some(wait) = frame.input_wait_ns {
        record("input_wait_ns", wait as f64);
    }
    if let Some(latency) = frame.input_latency_ns {
        record("input_latency_ns", latency as f64);
    }
    record("reconcile_depth", frame.reconcile_depth as f64);
    if let Some(value) = frame.allocations {
        record("allocations", value as f64);
        record("allocated_bytes", frame.allocated_bytes.unwrap_or(0) as f64);
    }
    let optional = [
        ("scene_build_ns", frame.scene_build_ns),
        ("upload_cpu_ns", frame.upload_cpu_ns),
        ("encode_submit_cpu_ns", frame.encode_submit_cpu_ns),
        ("renderer_uploaded_bytes", frame.renderer_uploaded_bytes),
        ("renderer_chunk_cache_hits", frame.renderer_chunk_cache_hits),
        (
            "renderer_chunk_cache_misses",
            frame.renderer_chunk_cache_misses,
        ),
        ("renderer_scene_ops", frame.renderer_scene_ops),
        ("renderer_draw_calls", frame.renderer_draw_calls),
        ("renderer_passes", frame.renderer_passes),
        ("renderer_submit_cpu_ns", frame.renderer_submit_cpu_ns),
        ("renderer_acquire_cpu_ns", frame.renderer_acquire_cpu_ns),
        // The three spans the fixed floor was split into. They were added to the frame record and to
        // the scenario that demands them, and not to this list — so every run of that scenario was
        // refused as "missing demanded metric" while the value sat in the record beside it.
        (
            "renderer_pre_encode_cpu_ns",
            frame.renderer_pre_encode_cpu_ns,
        ),
        ("renderer_plan_cpu_ns", frame.renderer_plan_cpu_ns),
        ("renderer_view_cpu_ns", frame.renderer_view_cpu_ns),
        (
            "renderer_present_call_cpu_ns",
            frame.renderer_present_call_cpu_ns,
        ),
        ("renderer_rect_vertices", frame.renderer_rect_vertices),
        ("renderer_glyph_vertices", frame.renderer_glyph_vertices),
        ("renderer_image_vertices", frame.renderer_image_vertices),
        ("renderer_merged_draws", frame.renderer_merged_draws),
        ("renderer_texture_blocked", frame.renderer_texture_blocked),
        ("renderer_instance_blocked", frame.renderer_instance_blocked),
        ("renderer_culled_draws", frame.renderer_culled_draws),
        ("renderer_replayed_vertices", frame.renderer_replayed_vertices),
        ("renderer_compositions", frame.renderer_compositions),
        ("compose_cpu_ns", frame.compose_cpu_ns),
        ("gpu_scene_ns", frame.gpu_scene_ns),
        ("gpu_layer_ns", frame.gpu_layer_ns),
        ("gpu_chain_ns", frame.gpu_chain_ns),
        ("gpu_composite_ns", frame.gpu_composite_ns),
        ("gpu_restore_ns", frame.gpu_restore_ns),
        ("gpu_backdrop_ns", frame.gpu_backdrop_ns),
        ("gpu_overlay_ns", frame.gpu_overlay_ns),
        ("gpu_blit_ns", frame.gpu_blit_ns),
    ];
    for (name, value) in optional {
        if let Some(value) = value {
            record(name, value as f64);
        }
    }
    if let Some(triangles) = frame_triangles(frame) {
        record("renderer_triangles", triangles as f64);
    }
    record("layout_nodes", frame.layout_nodes as f64);
    record("damage_rects", frame.damage_rects as f64);
    record("chunks", frame.chunks as f64);
    record("commands", frame.commands as f64);
    record("cached_chunks", frame.cached_chunks as f64);
    record("layers", frame.layers as f64);
    record("surface_draws", frame.surface_draws as f64);
}

/// One frame metric the timeseries path can store: how to read it off a frame, and whether a frame
/// can be missing it.
///
/// The two are written together because they are one fact. A metric backed by an `Option` field is
/// absent on every frame that did no such work — a frame whose content did not change submits no
/// encode — so a sampling window over it holds fewer points than it sampled frames. The store
/// validator has to know that, or it refuses a truthful run for not having one point per frame;
/// and the way it learns it is this table, so the projection and the optionality cannot drift into
/// two hand-kept lists that disagree.
struct FrameMetricArm {
    id: &'static str,
    value: fn(&FrameRecord) -> Option<f64>,
    optional: bool,
}

/// The GPU stages are all optional, and without their rows the timeseries path would skip the
/// value outright (`let Some(value) = … else { continue }`), so a profile that captures a GPU stage
/// would store no point at all and the report would render an empty distribution with no reason
/// beside it — the one shape of absence this suite is supposed to never produce.
const FRAME_METRIC_ARMS: &[FrameMetricArm] = &[
    FrameMetricArm { id: "frame.total_ns", value: |frame| Some(frame.total_ns as f64), optional: false },
    FrameMetricArm { id: "frame.reactivity_ns", value: |frame| Some(frame.reactivity_ns as f64), optional: false },
    FrameMetricArm { id: "frame.motion_ns", value: |frame| Some(frame.motion_ns as f64), optional: false },
    FrameMetricArm { id: "frame.drain_ns", value: |frame| Some(frame.drain_ns as f64), optional: false },
    FrameMetricArm { id: "frame.input_ns", value: |frame| Some(frame.input_ns as f64), optional: false },
    FrameMetricArm { id: "frame.overlay_ns", value: |frame| Some(frame.overlay_ns as f64), optional: false },
    FrameMetricArm { id: "frame.unattributed_ns", value: |frame| Some(frame.unattributed_ns as f64), optional: false },
    FrameMetricArm { id: "frame.dirtied_nodes", value: |frame| Some(frame.dirtied_nodes as f64), optional: false },
    FrameMetricArm { id: "frame.reactive_bindings", value: |frame| Some(frame.reactive_bindings as f64), optional: false },
    FrameMetricArm { id: "frame.paint_bindings", value: |frame| Some(frame.paint_bindings as f64), optional: false },
    FrameMetricArm { id: "frame.damage_nodes", value: |frame| Some(frame.damage_nodes as f64), optional: false },
    FrameMetricArm { id: "frame.layout_visits", value: |frame| Some(frame.layout_visits as f64), optional: false },
    FrameMetricArm { id: "frame.layout_nodes", value: |frame| Some(frame.layout_nodes as f64), optional: false },
    FrameMetricArm { id: "frame.layout_ns", value: |frame| Some(frame.layout_ns as f64), optional: false },
    FrameMetricArm { id: "frame.post_layout_ns", value: |frame| Some(frame.post_layout_ns as f64), optional: false },
    FrameMetricArm { id: "frame.spatial_ns", value: |frame| Some(frame.spatial_ns as f64), optional: false },
    FrameMetricArm { id: "frame.compile_ns", value: |frame| Some(frame.compile_ns as f64), optional: false },
    FrameMetricArm { id: "frame.raster_ns", value: |frame| Some(frame.raster_ns as f64), optional: false },
    FrameMetricArm { id: "frame.present_ns", value: |frame| Some(frame.present_ns as f64), optional: false },
    FrameMetricArm { id: "frame.present_interval_ns", value: |frame| frame.present_interval_ns.map(|value| value as f64), optional: true },
    // Optional together with the interval they are measured against: a backend that cannot see
    // presents has no lateness either, and the two absences have the same cause.
    FrameMetricArm { id: "frame.present_overrun_ns", value: |frame| frame.present_overrun_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.missed_deadline", value: |frame| frame.present_overrun_ns.map(|value| f64::from(u8::from(value > 0))), optional: true },
    // Counts, never optional: a frame that dispatched no input dispatched zero events, and one whose
    // tree was already reconciled recursed no levels.
    FrameMetricArm { id: "frame.input_events", value: |frame| Some(frame.input_events as f64), optional: false },
    FrameMetricArm { id: "frame.reconcile_depth", value: |frame| Some(frame.reconcile_depth as f64), optional: false },
    // Optional, and absent together: a frame that dispatched no input waited for nothing, so a zero
    // here would be a wait that was measured, and it was not.
    FrameMetricArm { id: "frame.input_wait_ns", value: |frame| frame.input_wait_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.input_latency_ns", value: |frame| frame.input_latency_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.allocations", value: |frame| frame.allocations.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.allocated_bytes", value: |frame| frame.allocated_bytes.map(|value| value as f64), optional: true },
    // Counts the census stores for every frame: isolation layers opened, and chunks a replay reused.
    FrameMetricArm { id: "frame.layers", value: |frame| Some(frame.layers as f64), optional: false },
    FrameMetricArm { id: "frame.cached_chunks", value: |frame| Some(frame.cached_chunks as f64), optional: false },
    FrameMetricArm { id: "frame.scene_build_ns", value: |frame| frame.scene_build_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.upload_cpu_ns", value: |frame| frame.upload_cpu_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.encode_submit_cpu_ns", value: |frame| frame.encode_submit_cpu_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.submit_cpu_ns", value: |frame| frame.renderer_submit_cpu_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.acquire_cpu_ns", value: |frame| frame.renderer_acquire_cpu_ns.map(|value| value as f64), optional: true },
    // The backend's fixed floor, split into the three spans it had no name for. Optional because a
    // headless run never presents: it has no view to create and no `present` to call, and a workload
    // that renders offscreen is telling the truth when those two are absent. `pre_encode` is absent
    // only for a frame that never reached the batch.
    FrameMetricArm { id: "frame.pre_encode_ns", value: |frame| frame.renderer_pre_encode_cpu_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.plan_ns", value: |frame| frame.renderer_plan_cpu_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.view_ns", value: |frame| frame.renderer_view_cpu_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.present_call_ns", value: |frame| frame.renderer_present_call_cpu_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.compose_cpu_ns", value: |frame| frame.compose_cpu_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.triangles", value: |frame| frame_triangles(frame).map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.passes", value: |frame| frame.renderer_passes.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.draw_calls", value: |frame| frame.renderer_draw_calls.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.scene_ops", value: |frame| frame.renderer_scene_ops.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.merged_draws", value: |frame| frame.renderer_merged_draws.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.texture_blocked", value: |frame| frame.renderer_texture_blocked.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.instance_blocked", value: |frame| frame.renderer_instance_blocked.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.culled_draws", value: |frame| frame.renderer_culled_draws.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.replayed_vertices", value: |frame| frame.renderer_replayed_vertices.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.uploaded_bytes", value: |frame| frame.renderer_uploaded_bytes.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.compositions", value: |frame| frame.renderer_compositions.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.gpu_scene_ns", value: |frame| frame.gpu_scene_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.gpu_layer_ns", value: |frame| frame.gpu_layer_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.gpu_chain_ns", value: |frame| frame.gpu_chain_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.gpu_composite_ns", value: |frame| frame.gpu_composite_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.gpu_restore_ns", value: |frame| frame.gpu_restore_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.gpu_backdrop_ns", value: |frame| frame.gpu_backdrop_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.gpu_overlay_ns", value: |frame| frame.gpu_overlay_ns.map(|value| value as f64), optional: true },
    FrameMetricArm { id: "frame.gpu_blit_ns", value: |frame| frame.gpu_blit_ns.map(|value| value as f64), optional: true },
];

fn frame_metric_arm(metric: &str) -> Option<&'static FrameMetricArm> {
    FRAME_METRIC_ARMS.iter().find(|arm| arm.id == metric)
}

pub fn frame_metric_value(frame: &FrameRecord, metric: &str) -> Option<f64> {
    frame_metric_arm(metric).and_then(|arm| (arm.value)(frame))
}

/// Whether a frame metric can be absent on a sampled frame, which is what tells the store
/// validator to accept fewer points than the sampling window had frames.
pub fn frame_metric_is_optional(metric: &str) -> bool {
    frame_metric_arm(metric).is_some_and(|arm| arm.optional)
}

fn marker_availability_summary(writer: &Writer) -> BTreeMap<String, MarkerAvailabilitySummary> {
    writer
        .marker_availability
        .iter()
        .map(|(marker, status)| {
            let status = if status == "available" {
                MarkerAvailabilitySummary::Available
            } else {
                MarkerAvailabilitySummary::Unavailable {
                    reason: "no probe invocation was observed during warmup or sampling".into(),
                }
            };
            (marker.clone(), status)
        })
        .collect()
}

fn treatment_series(writer: &Writer) -> Vec<TreatmentActionSeries> {
    writer
        .treatment_action_samples
        .iter()
        .map(
            |((treatment, value, action), samples)| TreatmentActionSeries {
                treatment: treatment.clone(),
                value: value.clone(),
                action: action.clone(),
                samples: samples.clone(),
            },
        )
        .collect()
}

fn make_summary(writer: &Writer) -> Summary {
    let retained_action_samples = writer.action_samples.clone();
    let retained_action_present_samples = writer.action_present_samples.clone();
    let metrics = writer
        .metric_samples
        .iter()
        .filter(|(_, values)| !values.is_empty())
        .map(|(name, values)| {
            (
                format!("frame.{}", metric_id_name(name)),
                summarize(values.clone()),
            )
        })
        .collect();
    let actions = writer
        .action_samples
        .iter()
        .filter(|(_, values)| !values.is_empty())
        .map(|(name, values)| (name.clone(), summarize(values.clone())))
        .collect();
    let action_to_present = writer
        .action_present_samples
        .iter()
        .filter(|(_, values)| !values.is_empty())
        .map(|(name, values)| (name.clone(), summarize(values.clone())))
        .collect();
    let semantic_metrics = writer
        .semantic_metric_samples
        .iter()
        .filter(|(_, values)| !values.is_empty())
        .map(|(id, values)| {
            (
                id.clone(),
                SemanticMetricSummary {
                    unit: "ns",
                    direction: "lower",
                    capability: "host_cpu",
                    distribution: summarize(values.clone()),
                },
            )
        })
        .collect();
    let system_metrics = writer
        .system_metric_samples
        .iter()
        .filter(|(_, values)| !values.is_empty())
        .map(|(id, values)| (id.clone(), summarize(values.clone())))
        .collect();
    let marker_availability = marker_availability_summary(writer);
    // A kernel without `smaps_rollup` reports no PSS/USS at all, and the summary would then carry
    // zero bytes for both — a measurement that never happened, printed as "0.0 MiB". The sentence
    // is the same shape every other absence in this recorder takes.
    let mut metadata = writer.metadata.clone();
    if writer.process_pss_samples.is_empty() || writer.process_uss_samples.is_empty() {
        metadata.insert(
            "memory_detail_status".to_owned(),
            BenchValue::String(
                "unavailable: the kernel reported no PSS/USS (needs /proc/self/smaps_rollup)"
                    .to_owned(),
            ),
        );
    }
    Summary {
        schema_version: 2,
        dropped_records: writer.dropped.load(Ordering::Relaxed),
        frame_count: writer.frame_count,
        event_count: writer.event_count,
        metrics,
        startup_frame_total_ns: writer.startup_frame_total_ns.clone(),
        actions,
        action_to_present,
        action_samples: retained_action_samples,
        action_present_samples: retained_action_present_samples,
        process_memory: summarize_process_memory(&writer.process_rss_samples).map(|mut summary| {
            summary.proportional_baseline_bytes =
                writer.process_pss_samples.first().copied().unwrap_or(0);
            summary.proportional_mean_bytes = mean_bytes(&writer.process_pss_samples);
            summary.proportional_peak_bytes = writer
                .process_pss_samples
                .iter()
                .copied()
                .max()
                .unwrap_or(0);
            summary.proportional_end_bytes =
                writer.process_pss_samples.last().copied().unwrap_or(0);
            summary.unique_baseline_bytes =
                writer.process_uss_samples.first().copied().unwrap_or(0);
            summary.unique_mean_bytes = mean_bytes(&writer.process_uss_samples);
            summary.unique_peak_bytes = writer
                .process_uss_samples
                .iter()
                .copied()
                .max()
                .unwrap_or(0);
            summary.unique_end_bytes = writer.process_uss_samples.last().copied().unwrap_or(0);
            summary
        }),
        system_metrics,
        semantic_metrics,
        marker_availability,
        milestones: writer.milestones.clone(),
        timeseries: writer.timeseries.clone(),
        metadata,
        scenarios_started: writer.scenarios_started.clone(),
        scenarios_ended: writer.scenarios_ended.clone(),
        incomplete_actions: writer.action_starts.len(),
        active_treatments: writer.active_treatments.clone(),
        treatment_action_samples: treatment_series(writer),
    }
}

fn summarize_process_memory(samples: &[u64]) -> Option<ProcessMemorySummary> {
    Some(ProcessMemorySummary {
        source: "Linux /proc/self/status VmRSS",
        sample_count: samples.len(),
        baseline_bytes: *samples.first()?,
        mean_bytes: samples.iter().map(|value| *value as f64).sum::<f64>() / samples.len() as f64,
        peak_bytes: *samples.iter().max()?,
        end_bytes: *samples.last()?,
        proportional_baseline_bytes: 0,
        proportional_mean_bytes: 0.0,
        proportional_peak_bytes: 0,
        proportional_end_bytes: 0,
        unique_baseline_bytes: 0,
        unique_mean_bytes: 0.0,
        unique_peak_bytes: 0,
        unique_end_bytes: 0,
    })
}

fn mean_bytes(samples: &[u64]) -> f64 {
    samples.iter().map(|value| *value as f64).sum::<f64>() / samples.len().max(1) as f64
}

/// Records live engine-owned GPU bytes when the active backend accounts for
/// them. Unlike the startup bytes, this is the steady-state total.
fn record_gpu_bytes(handle: &BenchHandle, diagnostics: &FrameDiagnostics) {
    if let Some(bytes) = diagnostics.renderer.gpu_bytes {
        drop(handle.counter("system.process_gpu_bytes", bytes));
    }
}

/// Records one memory sample. On Linux this carries RSS plus PSS/USS; elsewhere
/// it degrades to RSS so the existing series keep working.
fn record_process_memory(handle: &BenchHandle) {
    #[cfg(target_os = "linux")]
    if let Some(sample) = crate::memory::sample() {
        drop(handle.counter("process_rss_bytes", sample.resident_bytes));
        drop(handle.counter("process_pss_bytes", sample.proportional_bytes));
        drop(handle.counter("process_uss_bytes", sample.unique_bytes));
        return;
    }
    record_process_rss(handle);
}

fn record_process_rss(handle: &BenchHandle) {
    if let Some(bytes) = process_rss_bytes() {
        drop(handle.counter("process_rss_bytes", bytes));
    }
}

fn process_cpu_times_ns() -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
        // SAFETY: `usage` is a valid MaybeUninit pointer for `getrusage`.
        let result = unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) };
        if result != 0 {
            return None;
        }
        // SAFETY: `getrusage` succeeded, so `usage` is fully initialized.
        let usage = unsafe { usage.assume_init() };
        let to_ns = |time: libc::timeval| {
            let secs = u64::try_from(time.tv_sec.max(0)).unwrap_or(u64::MAX);
            let micros = u64::try_from(time.tv_usec.max(0)).unwrap_or(u64::MAX);
            secs.saturating_mul(1_000_000_000)
                .saturating_add(micros.saturating_mul(1_000))
        };
        Some((to_ns(usage.ru_utime), to_ns(usage.ru_stime)))
    }
    #[cfg(not(unix))]
    {
        None
    }
}

fn gpu_telemetry_loop(
    handle: BenchHandle,
    preferred_device: Option<String>,
    stop: Arc<AtomicBool>,
) {
    let preferred_device = preferred_device.unwrap_or_default().to_lowercase();
    let read_device_utilization = || -> Result<f64, String> {
        let output = Command::new("nvidia-smi")
            .args([
                "--query-gpu=name,utilization.gpu",
                "--format=csv,noheader,nounits",
            ])
            .output()
            .map_err(|error| format!("nvidia-smi unavailable: {error}"))?;
        if !output.status.success() {
            return Err(format!("nvidia-smi exited with {}", output.status));
        }
        let text = String::from_utf8_lossy(&output.stdout);
        for line in text.lines() {
            let Some((name, utilization)) = line.rsplit_once(',') else {
                continue;
            };
            if !preferred_device.is_empty()
                && !name.trim().to_lowercase().contains(&preferred_device)
                && !preferred_device.contains(&name.trim().to_lowercase())
            {
                continue;
            }
            let value = utilization
                .trim()
                .parse::<f64>()
                .map_err(|error| format!("invalid nvidia-smi utilization: {error}"))?;
            if value.is_finite() && (0.0..=100.0).contains(&value) {
                return Ok(value);
            }
            return Err(format!(
                "nvidia-smi returned out-of-range utilization {value}"
            ));
        }
        Err("backend GPU was not found in nvidia-smi output".into())
    };

    match read_device_utilization() {
        Ok(value) => {
            if stop.load(Ordering::Relaxed) {
                drop(handle.set_metadata(
                    "gpu_telemetry_status",
                    "unavailable: sample window ended before the first GPU sample",
                ));
                return;
            }
            drop(handle.set_metadata(
                "gpu_telemetry_source",
                "nvidia-smi device-global utilization",
            ));
            drop(handle.set_metadata("gpu_telemetry_status", "available"));
            drop(handle.counter("system.gpu_utilization_pct", value));
        }
        Err(reason) => {
            drop(handle.set_metadata("gpu_telemetry_status", format!("unavailable: {reason}")));
            return;
        }
    }

    while !stop.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(500));
        if stop.load(Ordering::Relaxed) {
            break;
        }
        match read_device_utilization() {
            Ok(value) => {
                if !stop.load(Ordering::Relaxed) {
                    drop(handle.counter("system.gpu_utilization_pct", value));
                }
            }
            Err(reason) => {
                drop(handle.set_metadata("gpu_telemetry_status", format!("interrupted: {reason}")));
                break;
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn process_rss_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let kibibytes = status
        .lines()
        .find(|line| line.starts_with("VmRSS:"))?
        .split_whitespace()
        .nth(1)?
        .parse::<u64>()
        .ok()?;
    kibibytes.checked_mul(1024)
}

#[cfg(not(target_os = "linux"))]
fn process_rss_bytes() -> Option<u64> {
    None
}

fn summarize(values: Vec<f64>) -> SummaryDistribution {
    let distribution = crate::stats::distribution(&values);
    SummaryDistribution {
        count: values.len(),
        mean: distribution.mean,
        min: distribution.min,
        p50: distribution.p50,
        p90: distribution.p90,
        p95: distribution.p95,
        p99: distribution.p99,
        max: distribution.max,
    }
}

fn numeric_value(value: Option<&BenchValue>) -> Option<f64> {
    match value {
        Some(BenchValue::U64(value)) => Some(*value as f64),
        Some(BenchValue::I64(value)) => Some(*value as f64),
        Some(BenchValue::F64(value)) => Some(*value),
        _ => None,
    }
}

fn duration_ns(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// A work counter is demanded and read by its metric id, and stored in a frame record under the
    /// column that measured it. Keying the summary by the column instead is silent: the number is
    /// in the store, and every run is refused as "missing demanded metric" with it sitting there.
    #[test]
    fn work_counters_are_summarised_under_the_metric_id_that_names_them() {
        for (metric_id, column) in [
            ("draw_calls", "renderer_draw_calls"),
            ("scene_ops", "renderer_scene_ops"),
            ("triangles", "renderer_triangles"),
    ("submit_cpu_ns", "renderer_submit_cpu_ns"),
    ("acquire_cpu_ns", "renderer_acquire_cpu_ns"),
            ("passes", "renderer_passes"),
            ("compositions", "renderer_compositions"),
            ("merged_draws", "renderer_merged_draws"),
    ("texture_blocked", "renderer_texture_blocked"),
    ("instance_blocked", "renderer_instance_blocked"),
            ("culled_draws", "renderer_culled_draws"),
            ("replayed_vertices", "renderer_replayed_vertices"),
            ("uploaded_bytes", "renderer_uploaded_bytes"),
        ] {
            assert_eq!(metric_id_name(column), metric_id);
        }
        // A column that is already spelled like its id is left alone, including the GPU stages and
        // the durations.
        for column in ["raster_ns", "gpu_scene_ns", "total_ns"] {
            assert_eq!(metric_id_name(column), column);
        }
    }

    /// Optionality is declared, so nothing stops a row from claiming a metric is always present
    /// while its projection returns `None` on a frame that did no such work — and that pair makes
    /// the store validator refuse every truthful run over it. A frame with no work at all is the
    /// case that separates the two: a present metric must answer even then, an optional one must
    /// not.
    #[test]
    fn optionality_matches_what_the_projection_answers() {
        let empty = FrameRecord::default();
        for arm in FRAME_METRIC_ARMS {
            let answered = (arm.value)(&empty).is_some();
            assert_eq!(
                answered, !arm.optional,
                "{} answers {answered} on an empty frame but declares optional={}",
                arm.id, arm.optional
            );
        }
    }

    /// The counted primitives win over the projection, and the projection stays for old runs.
    ///
    /// The case the counter exists for: a batch is one shared unit quad drawn across N instances, so
    /// the vertex buffers hold six vertices for 2 048 primitives. The projection reads that frame as
    /// 2, which is why it is a fallback rather than the answer.
    #[test]
    fn counted_primitives_win_over_the_vertex_projection() {
        let batched = FrameRecord {
            renderer_triangles: Some(2_048),
            renderer_rect_vertices: Some(6),
            renderer_glyph_vertices: Some(0),
            renderer_image_vertices: Some(0),
            ..Default::default()
        };
        assert_eq!(frame_triangles(&batched), Some(2_048));
        let old = FrameRecord {
            renderer_rect_vertices: Some(48),
            renderer_glyph_vertices: Some(60),
            renderer_image_vertices: Some(6),
            ..Default::default()
        };
        assert_eq!(
            frame_triangles(&old),
            Some(38),
            "a run recorded before the counter still reports its vertex projection"
        );
        assert_eq!(frame_triangles(&FrameRecord::default()), None);
    }

    /// Every id a scenario can spell has a summary arm, because the arm is what a summary is keyed
    /// by and what optionality is read from.
    ///
    /// This is the invariant whose absence hid a real defect: `FRAME_METRIC_ALIASES` lets the writer
    /// *record* `frame.pre_encode_ns` (and its two siblings) under `renderer_pre_encode_cpu_ns`, so
    /// the number reached the store — while `FRAME_METRIC_ARMS`, which is what `frame_metric_value`
    /// and `frame_metric_is_optional` read, had no entry for it. Every run of the one workload that
    /// demanded those three was therefore refused as "missing demanded metric", with the numbers
    /// sitting in the store beside it, and the optionality test could not see it because a metric
    /// with no arm is not iterated at all.
    #[test]
    fn every_demandable_metric_id_has_a_summary_arm() {
        for (alias, column) in FRAME_METRIC_ALIASES {
            let id = format!("frame.{alias}");
            let arm = frame_metric_arm(&id)
                .unwrap_or_else(|| panic!("{id} is recorded as {column} but has no arm to be summarised by"));
            assert_eq!(
                metric_id_name(column),
                *alias,
                "{id} and {column} disagree about which id names the stored number"
            );
            assert_eq!(
                (arm.value)(&FrameRecord::default()).is_some(),
                !arm.optional,
                "{id} declares optional={} but its projection disagrees on an empty frame",
                arm.optional
            );
        }
    }

    /// A column the frame can answer is a column the summary holds, for every metric an arm names.
    ///
    /// The collection list and the arm table are two hand-kept lists about one fact, and the seam
    /// between them is where this file has already lost a metric twice: `collect_frame_metrics` had
    /// no entry for `renderer_pre_encode_cpu_ns` (or its two siblings), so a `Some` never reached the
    /// summary, and the one scenario that demanded them refused every run with the number sitting in
    /// the record. This walks the arms that *can* answer and requires the collection to have taken
    /// each one, so a metric added to one list and not the other fails here instead of on a ladder.
    #[test]
    fn every_arm_a_full_frame_answers_is_collected() {
        let full = FrameRecord {
            present_interval_ns: Some(1),
            scene_build_ns: Some(1),
            upload_cpu_ns: Some(1),
            encode_submit_cpu_ns: Some(1),
            renderer_submit_cpu_ns: Some(1),
            renderer_acquire_cpu_ns: Some(1),
            renderer_pre_encode_cpu_ns: Some(1),
            renderer_view_cpu_ns: Some(1),
            renderer_present_call_cpu_ns: Some(1),
            renderer_uploaded_bytes: Some(1),
            renderer_chunk_cache_hits: Some(1),
            renderer_chunk_cache_misses: Some(1),
            renderer_scene_ops: Some(1),
            renderer_compositions: Some(1),
            compose_cpu_ns: Some(1),
            renderer_draw_calls: Some(1),
            renderer_passes: Some(1),
            renderer_rect_vertices: Some(6),
            renderer_merged_draws: Some(1),
            renderer_texture_blocked: Some(1),
            renderer_instance_blocked: Some(1),
            renderer_culled_draws: Some(1),
            renderer_replayed_vertices: Some(1),
            renderer_triangles: Some(2),
            gpu_scene_ns: Some(1),
            gpu_layer_ns: Some(1),
            gpu_chain_ns: Some(1),
            gpu_composite_ns: Some(1),
            gpu_restore_ns: Some(1),
            gpu_backdrop_ns: Some(1),
            gpu_overlay_ns: Some(1),
            gpu_blit_ns: Some(1),
            ..FrameRecord::default()
        };
        let mut samples = BTreeMap::new();
        collect_frame_metrics(&full, &mut samples, None);
        let collected: std::collections::BTreeSet<String> = samples
            .keys()
            .map(|column| format!("frame.{}", metric_id_name(column)))
            .collect();
        for arm in FRAME_METRIC_ARMS {
            if (arm.value)(&full).is_none() {
                continue;
            }
            assert!(
                collected.contains(arm.id),
                "{} is projected by an arm and answered by the frame, but no column collects it",
                arm.id
            );
        }
    }

    /// The alias table has to be a bijection: two ids on one column would make which id a stored
    /// number belongs to a matter of table order.
    #[test]
    fn the_metric_alias_table_has_one_entry_per_column() {
        let mut columns: Vec<&str> = FRAME_METRIC_ALIASES
            .iter()
            .map(|(_, column)| *column)
            .collect();
        columns.sort_unstable();
        let unique = columns.len();
        columns.dedup();
        assert_eq!(columns.len(), unique, "two metric ids name one frame column");
    }

    #[test]
    fn optional_renderer_timings_are_collected_only_when_available() {
        let mut samples = BTreeMap::new();
        collect_frame_metrics(
            &FrameRecord {
                scene_build_ns: Some(11),
                upload_cpu_ns: Some(22),
                encode_submit_cpu_ns: None,
                ..Default::default()
            },
            &mut samples,
            None,
        );
        assert_eq!(samples["scene_build_ns"], vec![11.0]);
        assert_eq!(samples["upload_cpu_ns"], vec![22.0]);
        assert!(!samples.contains_key("encode_submit_cpu_ns"));
    }

    /// Drives a full extension session (three frames, a treatment with one
    /// action, metadata, markers, counters) into a fresh store and returns
    /// the re-opened store for assertion.
    fn recorded_client_run() -> (std::path::PathBuf, BenchStore) {
        let path = std::env::temp_dir().join(format!(
            "riode-bench-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let (mut extension, handle) =
            BenchExtension::create_inner(&path, "client-run", None).unwrap();
        handle.scenario_start("smoke");
        extension.on_frame(&FrameDiagnostics {
            frame_index: 6,
            timings: riode_core::runtime::FrameTimings {
                present_interval: Some(Duration::from_millis(16)),
                ..Default::default()
            },
            ..Default::default()
        });
        handle.treatment_start("update_strategy", "fine").unwrap();
        let action = handle.action("update");
        handle.set_metadata("dataset_rows", 5000).unwrap();
        handle.counter("visible_rows", 80).unwrap();
        assert!(handle.counter("not_numeric", "80").is_err());
        assert!(handle.set_metadata("", true).is_err());
        assert!(handle.set_metadata("non_finite", f64::NAN).is_err());
        let diagnostics = FrameDiagnostics {
            frame_index: 7,
            presented: true,
            timings: riode_core::runtime::FrameTimings {
                present_interval: Some(Duration::from_millis(16)),
                ..Default::default()
            },
            renderer: riode_core::runtime::RendererCounters {
                uploaded_bytes: Some(123),
                chunk_cache_hits: Some(2),
                ..Default::default()
            },
            component_builds: vec![riode_core::runtime::ComponentBuildMetric {
                name: "demo::Widget",
                calls: 2,
                total_ns: 900,
                max_ns: 600,
            }],
            ..Default::default()
        };
        extension.on_frame(&diagnostics);
        drop(action);
        handle.treatment_end("update_strategy").unwrap();
        extension.on_frame(&FrameDiagnostics {
            frame_index: 8,
            timings: riode_core::runtime::FrameTimings {
                present_interval: Some(Duration::from_millis(16)),
                ..Default::default()
            },
            ..Default::default()
        });
        handle.scenario_end("smoke");
        handle.counter("process_rss_bytes", 1024u64).unwrap();
        handle.counter("process_rss_bytes", 2048u64).unwrap();
        handle.counter("process_rss_bytes", 1536u64).unwrap();
        drop(extension);
        handle.finish();
        let store = BenchStore::open(&path).unwrap();
        (path, store)
    }

    #[test]
    fn records_markers_frames_and_summary_without_losing_queued_records() {
        let (path, store) = recorded_client_run();
        assert_eq!(store.status("client-run").unwrap(), "complete");
        assert_eq!(store.list_runs().unwrap(), ["client-run"]);
        let frames: Vec<FrameRecord> = store
            .read_frame_chunks("client-run")
            .unwrap()
            .into_iter()
            .flatten()
            .collect();
        let events: Vec<EventRecord> = store
            .read_event_chunks("client-run")
            .unwrap()
            .into_iter()
            .flatten()
            .collect();
        let summary: serde_json::Value =
            serde_json::from_slice(&store.summary("client-run").unwrap()).unwrap();
        assert_eq!(frames[1].frame_id, 7);
        assert_eq!(frames[1].renderer_uploaded_bytes, Some(123));
        assert_eq!(frames[1].renderer_chunk_cache_hits, Some(2));
        assert_eq!(events[0].kind, "scenario_start");
        assert!(events.iter().any(|event| event.kind == "treatment_start"));
        assert!(events.iter().any(|event| event.kind == "treatment_end"));
        assert!(events.iter().any(|event| event.kind == "scenario_end"));
        assert!(events.iter().any(|event| {
            event.kind == "milestone" && event.name == "first_render" && event.frame_id == 7
        }));
        assert!(events.iter().any(|event| {
            event.kind == "metadata"
                && event.name == "dataset_rows"
                && event.value == Some(BenchValue::I64(5000))
        }));
        assert!(events.iter().any(|event| {
            event.kind == "counter"
                && event.name == "visible_rows"
                && event.value == Some(BenchValue::I64(80))
        }));
        assert_eq!(summary["dropped_records"], 0);
        assert_eq!(summary["frame_count"], 3);
        assert!(summary["event_count"].as_u64().unwrap() < 52);
        assert!(summary["metrics"]["frame.total_ns"].is_object());
        assert_eq!(summary["actions"]["update"]["count"], 1);
        assert_eq!(summary["action_to_present"]["update"]["count"], 1);
        assert_eq!(summary["process_memory"]["baseline_bytes"], 1024);
        assert_eq!(summary["process_memory"]["peak_bytes"], 2048);
        assert_eq!(summary["process_memory"]["end_bytes"], 1536);
        assert_eq!(summary["milestones"]["first_render"]["origin"], "engine");
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn process_start_to_first_render_is_recorded_at_successful_presentation() {
        let path = std::env::temp_dir().join(format!(
            "riode-bench-startup-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let (mut extension, handle) =
            BenchExtension::create_inner(&path, "startup-run", None).unwrap();
        extension
            .demanded_metrics
            .insert("system.process_start_to_first_render_ns".into());
        extension.set_process_started_at(Instant::now() - Duration::from_millis(25));
        extension.on_frame(&FrameDiagnostics {
            frame_index: 3,
            presented: true,
            ..Default::default()
        });
        drop(extension);
        handle.finish();

        let store = BenchStore::open(&path).unwrap();
        let summary: serde_json::Value =
            serde_json::from_slice(&store.summary("startup-run").unwrap()).unwrap();
        assert!(
            summary["system_metrics"]["system.process_start_to_first_render_ns"]["mean"]
                .as_f64()
                .unwrap()
                >= 25_000_000.0
        );
        assert_eq!(
            summary["metadata"]["process_startup_status"]["String"],
            "available: process main entry to successful presentation"
        );
        drop(store);
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn unsupported_window_visibility_is_reported_without_fabricating_a_milestone() {
        let path = std::env::temp_dir().join(format!(
            "riode-bench-window-visibility-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let (mut extension, handle) =
            BenchExtension::create_inner(&path, "window-visibility-run", None).unwrap();
        extension.observe_window_visibility(None);
        drop(extension);
        handle.finish();

        let store = BenchStore::open(&path).unwrap();
        let summary: serde_json::Value =
            serde_json::from_slice(&store.summary("window-visibility-run").unwrap()).unwrap();
        assert_eq!(
            summary["metadata"]["window_appeared_status"]["String"],
            "unavailable: platform does not expose native window visibility"
        );
        assert!(summary["milestones"].get("window_appeared").is_none());
        drop(store);
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn overlapping_same_name_actions_pair_by_token_and_milestones_are_ordered() {
        let path = std::env::temp_dir().join(format!(
            "riode-bench-typed-actions-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let (extension, handle) =
            BenchExtension::create_inner(&path, "typed-actions-run", None).unwrap();
        let first = handle.action_start("update");
        let second = handle.action_start("update");
        handle.action_end(second).unwrap();
        handle.action_end(first).unwrap();
        handle
            .milestone(Milestone::WindowAppeared, MilestoneOrigin::Backend)
            .unwrap();
        assert!(handle
            .milestone(Milestone::WindowAppeared, MilestoneOrigin::Backend)
            .is_err());
        handle
            .milestone(Milestone::FirstRender, MilestoneOrigin::Engine)
            .unwrap();
        assert!(handle
            .milestone(Milestone::WindowAppeared, MilestoneOrigin::Client)
            .is_err());
        handle
            .milestone(Milestone::VisualSettled, MilestoneOrigin::Client)
            .unwrap();
        drop(extension);
        let run_id = handle.run_id().to_owned();
        handle.finish();

        let store = BenchStore::open(&path).unwrap();
        let mut action_starts = BTreeSet::new();
        let mut action_ends = BTreeSet::new();
        let mut milestones = Vec::new();
        store
            .for_each_event_chunk::<EventRecord>(&run_id, |chunk| {
                for event in chunk {
                    match event.kind.as_str() {
                        "action_start" => {
                            let Some(BenchValue::U64(sequence)) = event.value else {
                                panic!("action start omitted its token")
                            };
                            action_starts.insert(sequence);
                        }
                        "action_end" => {
                            let Some(BenchValue::U64(sequence)) = event.value else {
                                panic!("action end omitted its token")
                            };
                            action_ends.insert(sequence);
                        }
                        "milestone" => milestones.push(event.name),
                        _ => {}
                    }
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(action_starts, BTreeSet::from([1, 2]));
        assert_eq!(action_ends, action_starts);
        assert_eq!(
            milestones,
            ["window_appeared", "first_render", "visual_settled"]
        );
    }

    #[test]
    fn schema_two_summary_keeps_qualified_metrics_and_unavailable_reasons() {
        // The summary reads a writer, so the test seeds one: `make_summary` takes the writer
        // and derives every field from it, including the ones this test is about.
        let root = std::env::temp_dir().join(format!(
            "riode-bench-schema-two-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut writer = Writer::new(WriterConfig {
            store: BenchStore::open(&root).unwrap(),
            run_id: "schema-two-run".into(),
            dropped: Arc::new(AtomicU64::new(0)),
            timeseries_policy: Vec::new(),
            demanded_metrics: None,
            retained_actions: None,
            action_limit: MAX_ACTION_SAMPLES_PER_NAME,
            demanded_markers: Vec::new(),
            retain_raw_chunks: false,
        });
        writer.frame_count = 2;
        writer.semantic_metric_samples =
            BTreeMap::from([("marker.text_cache".into(), vec![0.0, 25.0])]);
        writer.marker_availability = BTreeMap::from([
            ("text_cache".into(), "available".into()),
            ("gpu_upload".into(), "unavailable".into()),
        ]);
        writer.milestones = BTreeMap::from([(
            "window_appeared".into(),
            MilestoneSummary {
                elapsed_ns: 10,
                origin: "backend".into(),
            },
        )]);
        writer.timeseries = BTreeMap::from([(
            "frame.total_ns".into(),
            vec![TimeseriesPoint {
                sample_index: 1,
                frame_id: 4,
                value: 100.0,
            }],
        )]);
        let json = serde_json::to_value(make_summary(&writer)).unwrap();
        assert_eq!(json["schema_version"], 2);
        assert_eq!(json["semantic_metrics"]["marker.text_cache"]["unit"], "ns");
        assert_eq!(
            json["semantic_metrics"]["marker.text_cache"]["distribution"]["count"],
            2
        );
        assert_eq!(
            json["semantic_metrics"]["marker.text_cache"]["distribution"]["p50"],
            0.0
        );
        assert_eq!(
            json["marker_availability"]["text_cache"]["status"],
            "available"
        );
        assert_eq!(
            json["marker_availability"]["gpu_upload"]["status"],
            "unavailable"
        );
        assert!(json["marker_availability"]["gpu_upload"]["reason"]
            .as_str()
            .is_some());
        assert_eq!(json["milestones"]["window_appeared"]["origin"], "backend");
        assert_eq!(json["timeseries"]["frame.total_ns"][0]["frame_id"], 4);
    }

    /// Sends three frame/counter pairs through the writer loop under the
    /// bounded timeseries policy and returns the re-opened store.
    fn write_bounded_series(root: &Path) -> BenchStore {
        let store = BenchStore::open(root).unwrap();
        store.ensure_run("series-run").unwrap();
        let (sender, receiver) = mpsc::channel();
        for (frame_id, total_ns, marker_ns) in [(11, 100, 10), (12, 200, 20), (13, 300, 30)] {
            sender
                .send(Record::Frame(Box::new(FrameRecord {
                    frame_id,
                    total_ns,
                    ..FrameRecord::default()
                })))
                .unwrap();
            sender
                .send(Record::Event(EventRecord {
                    frame_id,
                    kind: "counter".into(),
                    name: "marker.text_cache".into(),
                    value: Some(BenchValue::U64(marker_ns)),
                    ..EventRecord::default()
                }))
                .unwrap();
        }
        let (ack_tx, ack_rx) = mpsc::sync_channel(1);
        sender.send(Record::Finish(ack_tx)).unwrap();
        drop(sender);
        writer_loop(
            receiver,
            WriterConfig {
                store,
                run_id: "series-run".into(),
                dropped: Arc::new(AtomicU64::new(0)),
                timeseries_policy: vec![
                    TimeseriesPolicy {
                        metric: "frame.total_ns".into(),
                        every_frames: 2,
                        max_points: 1,
                    },
                    TimeseriesPolicy {
                        metric: "marker.text_cache".into(),
                        every_frames: 1,
                        max_points: 2,
                    },
                ],
                demanded_metrics: None,
                retained_actions: None,
                action_limit: MAX_ACTION_SAMPLES_PER_NAME,
                demanded_markers: vec![Marker::TextCache],
                retain_raw_chunks: false,
            },
        );
        ack_rx.recv().unwrap();
        BenchStore::open(root).unwrap()
    }

    #[test]
    fn bounded_timeseries_obeys_resolution_and_point_limit() {
        let root = std::env::temp_dir().join(format!(
            "riode-bench-timeseries-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = write_bounded_series(&root);
        let summary: serde_json::Value =
            serde_json::from_slice(&store.summary("series-run").unwrap()).unwrap();
        assert_eq!(
            summary["timeseries"]["frame.total_ns"],
            serde_json::json!([{"sample_index": 2, "frame_id": 12, "value": 200.0}])
        );
        assert_eq!(
            summary["timeseries"]["marker.text_cache"],
            serde_json::json!([
                {"sample_index": 1, "frame_id": 11, "value": 10.0},
                {"sample_index": 2, "frame_id": 12, "value": 20.0}
            ])
        );
        assert!(store
            .read_frame_chunks::<FrameRecord>("series-run")
            .unwrap()
            .is_empty());
        assert!(store
            .read_event_chunks::<EventRecord>("series-run")
            .unwrap()
            .is_empty());
        drop(store);
        fs::remove_dir_all(root).unwrap();
    }

    /// A declared series that no frame could answer — an encode on a frame that submitted nothing — is
    /// stored as an empty list. Without the key the store refuses the whole run for a missing series,
    /// which turns the honest answer "nothing to report" into a failed measurement.
    #[test]
    fn a_declared_series_nothing_answered_is_stored_empty() {
        let root = std::env::temp_dir().join(format!(
            "riode-bench-empty-series-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = BenchStore::open(&root).unwrap();
        store.ensure_run("empty-series-run").unwrap();
        let (sender, receiver) = mpsc::channel();
        for frame_id in [1, 2] {
            sender
                .send(Record::Frame(Box::new(FrameRecord {
                    frame_id,
                    total_ns: 100,
                    encode_submit_cpu_ns: None,
                    ..FrameRecord::default()
                })))
                .unwrap();
        }
        let (ack_tx, ack_rx) = mpsc::sync_channel(1);
        sender.send(Record::Finish(ack_tx)).unwrap();
        drop(sender);
        writer_loop(
            receiver,
            WriterConfig {
                store,
                run_id: "empty-series-run".into(),
                dropped: Arc::new(AtomicU64::new(0)),
                timeseries_policy: vec![TimeseriesPolicy {
                    metric: "frame.encode_submit_cpu_ns".into(),
                    every_frames: 1,
                    max_points: 2,
                }],
                demanded_metrics: None,
                retained_actions: None,
                action_limit: MAX_ACTION_SAMPLES_PER_NAME,
                demanded_markers: Vec::new(),
                retain_raw_chunks: false,
            },
        );
        ack_rx.recv().unwrap();
        let store = BenchStore::open(&root).unwrap();
        let summary: serde_json::Value =
            serde_json::from_slice(&store.summary("empty-series-run").unwrap()).unwrap();
        assert_eq!(
            summary["timeseries"]["frame.encode_submit_cpu_ns"],
            serde_json::json!([])
        );
        drop(store);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn process_memory_summary_keeps_baseline_peak_and_end() {
        let summary = summarize_process_memory(&[100, 140, 120]).unwrap();
        assert_eq!(summary.sample_count, 3);
        assert_eq!(summary.baseline_bytes, 100);
        assert_eq!(summary.mean_bytes, 120.0);
        assert_eq!(summary.peak_bytes, 140);
        assert_eq!(summary.end_bytes, 120);
        assert!(summarize_process_memory(&[]).is_none());
    }

    #[test]
    fn backend_startup_facts_are_recorded_as_typed_metadata() {
        let path = std::env::temp_dir().join(format!(
            "riode-bench-backend-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let (mut extension, handle) =
            BenchExtension::create_inner(&path, "backend-facts-run", None).unwrap();
        let run_id = handle.run_id().to_owned();
        extension.on_backend_startup(&riode_core::app::runner::BackendStartupInfo {
            renderer: "wgpu".into(),
            device: Some("test GPU".into()),
            device_driver: Some("test driver 1".into()),
            surface: Some("Vulkan / Fifo".into()),
            surface_width_px: Some(800),
            surface_height_px: Some(600),
            scale_factor: Some(1.5),
            software_rendering: false,
        });
        drop(extension);
        handle.finish();

        let store = BenchStore::open(&path).unwrap();
        let events: Vec<EventRecord> = store
            .read_event_chunks(&run_id)
            .unwrap()
            .into_iter()
            .flatten()
            .collect();
        for (name, expected) in [
            ("backend_renderer", BenchValue::String("wgpu".into())),
            ("backend_device", BenchValue::String("test GPU".into())),
            (
                "backend_device_driver",
                BenchValue::String("test driver 1".into()),
            ),
            (
                "backend_surface",
                BenchValue::String("Vulkan / Fifo".into()),
            ),
            ("backend_surface_width_px", BenchValue::U64(800)),
            ("backend_surface_height_px", BenchValue::U64(600)),
            ("backend_scale_factor", BenchValue::F64(1.5)),
            ("backend_software_rendering", BenchValue::Bool(false)),
        ] {
            assert!(events.iter().any(|event| {
                event.kind == "metadata"
                    && event.name == name
                    && event.value == Some(expected.clone())
            }));
        }
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn bounded_window_records_only_samples_and_requests_event_loop_exit() {
        let path = std::env::temp_dir().join(format!(
            "riode-bench-window-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let (mut extension, handle) = BenchExtension::create_bounded()
            .store_root(&path)
            .run_id("bounded-run")
            .scenario_id("bounded")
            .warmup_frames(2)
            .sample_frames(3)
            .call()
            .unwrap();
        for frame_index in 1..=5 {
            extension.on_frame(&FrameDiagnostics {
                frame_index,
                ..Default::default()
            });
            assert_eq!(extension.should_exit(), frame_index == 5);
        }
        drop(extension);
        handle.finish();

        let store = BenchStore::open(&path).unwrap();
        let frame_ids: Vec<_> = store
            .read_frame_chunks::<FrameRecord>("bounded-run")
            .unwrap()
            .into_iter()
            .flatten()
            .map(|frame| frame.frame_id)
            .collect();
        assert_eq!(frame_ids, [3, 4, 5]);
        let events: Vec<EventRecord> = store
            .read_event_chunks("bounded-run")
            .unwrap()
            .into_iter()
            .flatten()
            .collect();
        assert!(events.iter().any(|event| event.kind == "scenario_start"));
        assert!(events.iter().any(|event| event.kind == "scenario_end"));
        fs::remove_dir_all(path).unwrap();
    }
}
