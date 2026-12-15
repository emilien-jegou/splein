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
    pub layout_ns: u64,
    pub spatial_ns: u64,
    pub compile_ns: u64,
    pub raster_ns: u64,
    pub present_ns: u64,
    pub present_interval_ns: Option<u64>,
    pub scene_build_ns: Option<u64>,
    pub upload_cpu_ns: Option<u64>,
    pub encode_submit_cpu_ns: Option<u64>,
    pub layout_nodes: u64,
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
    pub renderer_rect_vertices: Option<u64>,
    pub renderer_glyph_vertices: Option<u64>,
    pub renderer_image_vertices: Option<u64>,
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
    first_render: bool,
    demanded_metrics: BTreeSet<String>,
    process_cpu_start: Option<(Instant, u64, u64)>,
    process_started_at: Option<Instant>,
    gpu_sampler: Option<NvidiaGpuSampler>,
    backend_device: Option<String>,
    startup_frames_seen: u64,
    startup_frame_limit: u64,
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
    frames_seen: u64,
    measured_frames: u64,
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
    ) -> std::io::Result<(Self, BenchHandle)> {
        if sample_frames == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "sample_frames must be greater than zero",
            ));
        }
        Self::create_inner(
            store_root.as_ref(),
            run_id,
            Some(FrameWindow {
                scenario_id: scenario_id.into(),
                warmup_frames,
                sample_frames,
                frames_seen: 0,
                measured_frames: 0,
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
                first_render: false,
                demanded_metrics: extension_demanded_metrics,
                process_cpu_start: None,
                process_started_at: None,
                gpu_sampler: None,
                backend_device: None,
                startup_frames_seen: 0,
                startup_frame_limit: pacing_hz,
            },
            handle,
        ))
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

    fn on_update(&mut self, _engine: &mut riode_core::runtime::Engine) -> bool {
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
        let started_scenario = {
            let Some(window) = &mut self.window else {
                return;
            };
            window.frames_seen += 1;
            if window.frames_seen <= window.warmup_frames || window.stop {
                return;
            }
            if window.started {
                None
            } else {
                window.started = true;
                Some(window.scenario_id.clone())
            }
        };
        self.observed_markers.extend(
            self.demanded_markers
                .iter()
                .copied()
                .filter(|marker| marker_samples.duration_ns(*marker).is_some()),
        );
        if let Some(scenario_id) = started_scenario {
            self.start_window_measurement(&scenario_id);
        }
        let handle = &self.handle;
        let completed = {
            let window = self.window.as_mut().expect("window checked above");
            let next_measured = window.measured_frames + 1;
            let sample_rss = window.measured_frames == 0
                || next_measured.is_multiple_of(RSS_SAMPLE_INTERVAL_FRAMES)
                || next_measured == window.sample_frames;
            Self::send_frame(handle, diagnostics);
            Self::send_semantic_markers(handle, marker_samples, &self.demanded_markers);
            if sample_rss {
                record_process_memory(handle);
                record_gpu_bytes(handle, diagnostics);
            }
            window.measured_frames += 1;
            if window.measured_frames == window.sample_frames {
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
        let handle = &self.handle;
        Self::send_frame(handle, diagnostics);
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

    fn send_frame(handle: &BenchHandle, diagnostics: &FrameDiagnostics) {
        let frame_id = diagnostics.frame_index;
        let timings = &diagnostics.timings;
        let layout = &diagnostics.layout;
        let spatial = &diagnostics.spatial;
        let compile = &diagnostics.compile;
        let gpu = diagnostics.renderer.gpu_ns;
        handle.send(Record::Frame(Box::new(FrameRecord {
            frame_id,
            total_ns: duration_ns(timings.total),
            reactivity_ns: duration_ns(timings.reactivity),
            layout_ns: duration_ns(timings.layout),
            spatial_ns: duration_ns(timings.spatial),
            compile_ns: duration_ns(timings.compile),
            raster_ns: duration_ns(timings.raster),
            present_ns: duration_ns(timings.present),
            present_interval_ns: timings.present_interval.map(duration_ns),
            scene_build_ns: diagnostics.renderer.scene_build_ns,
            upload_cpu_ns: diagnostics.renderer.upload_cpu_ns,
            encode_submit_cpu_ns: diagnostics.renderer.encode_submit_cpu_ns,
            layout_nodes: layout.total_nodes as u64,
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
            renderer_rect_vertices: diagnostics.renderer.rect_vertices,
            renderer_glyph_vertices: diagnostics.renderer.glyph_vertices,
            renderer_image_vertices: diagnostics.renderer.image_vertices,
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
    "layout_ns",
    "spatial_ns",
    "compile_ns",
    "raster_ns",
    "present_ns",
    "present_interval_ns",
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
    "renderer_rect_vertices",
    "renderer_glyph_vertices",
    "renderer_image_vertices",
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

impl Writer {
    fn new(config: WriterConfig) -> Self {
        let demanded_frame_metrics = config.demanded_metrics.as_ref().map(|demanded| {
            FRAME_METRIC_NAMES
                .iter()
                .copied()
                .filter(|name| demanded.contains(&format!("frame.{name}")))
                .collect()
        });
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
            timeseries: BTreeMap::new(),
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
            let Some(value) = frame_metric_value(frame, &policy.metric) else {
                continue;
            };
            let points = self.timeseries.entry(policy.metric.clone()).or_default();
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
        let seen = self
            .marker_sample_frames
            .entry(event.name.clone())
            .or_default();
        if !seen.insert(event.frame_id) {
            self.note_drop(1);
            return;
        }
        self.semantic_metric_samples
            .entry(event.name.clone())
            .or_default()
            .push(value);
        for policy in &self.timeseries_policy {
            if policy.metric != event.name
                || !(self.frame_count as u64).is_multiple_of(policy.every_frames)
            {
                continue;
            }
            let points = self.timeseries.entry(policy.metric.clone()).or_default();
            if points.len() < policy.max_points {
                points.push(TimeseriesPoint {
                    sample_index: self.frame_count as u64,
                    frame_id: event.frame_id,
                    value,
                });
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

    fn write_summary(&mut self) {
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

fn collect_frame_metrics(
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
    record("layout_ns", frame.layout_ns as f64);
    record("spatial_ns", frame.spatial_ns as f64);
    record("compile_ns", frame.compile_ns as f64);
    record("raster_ns", frame.raster_ns as f64);
    record("present_ns", frame.present_ns as f64);
    if let Some(value) = frame.present_interval_ns {
        record("present_interval_ns", value as f64);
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
        ("renderer_rect_vertices", frame.renderer_rect_vertices),
        ("renderer_glyph_vertices", frame.renderer_glyph_vertices),
        ("renderer_image_vertices", frame.renderer_image_vertices),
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
    record("layout_nodes", frame.layout_nodes as f64);
    record("damage_rects", frame.damage_rects as f64);
    record("chunks", frame.chunks as f64);
    record("commands", frame.commands as f64);
    record("cached_chunks", frame.cached_chunks as f64);
    record("layers", frame.layers as f64);
    record("surface_draws", frame.surface_draws as f64);
}

fn frame_metric_value(frame: &FrameRecord, metric: &str) -> Option<f64> {
    Some(match metric {
        "frame.total_ns" => frame.total_ns as f64,
        "frame.reactivity_ns" => frame.reactivity_ns as f64,
        "frame.layout_ns" => frame.layout_ns as f64,
        "frame.spatial_ns" => frame.spatial_ns as f64,
        "frame.compile_ns" => frame.compile_ns as f64,
        "frame.raster_ns" => frame.raster_ns as f64,
        "frame.present_ns" => frame.present_ns as f64,
        "frame.present_interval_ns" => frame.present_interval_ns? as f64,
        "frame.scene_build_ns" => frame.scene_build_ns? as f64,
        "frame.upload_cpu_ns" => frame.upload_cpu_ns? as f64,
        "frame.encode_submit_cpu_ns" => frame.encode_submit_cpu_ns? as f64,
        "frame.compose_cpu_ns" => frame.compose_cpu_ns? as f64,
        _ => return None,
    })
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
        .map(|(name, values)| (format!("frame.{name}"), summarize(values.clone())))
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
        metadata: writer.metadata.clone(),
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
