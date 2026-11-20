//! Client-side benchmark markers and asynchronous engine-frame recording.
//!
//! Applications keep ownership of their UI and actions. Register
//! [`BenchExtension`] with `AppConfig::extension`, keep the returned
//! [`BenchHandle`], and use the handle to mark scenario/action boundaries.

mod store;
pub use store::BenchStore;

use riode::app::AppExtension;
use riode::runtime::FrameDiagnostics;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, SyncSender, TrySendError},
        Arc,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const RECORD_QUEUE_CAPACITY: usize = 256;
const RSS_SAMPLE_INTERVAL_FRAMES: u64 = 30;

enum Record {
    Frame(FrameRecord),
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
    pub layout_nodes: u64,
    pub laid_out: bool,
    pub damage_rects: u64,
    pub chunks: u64,
    pub commands: u64,
    pub cached_chunks: u64,
    pub layers: u64,
    pub material_draws: u64,
    pub renderer_uploaded_bytes: Option<u64>,
    pub renderer_chunk_cache_hits: Option<u64>,
    pub renderer_chunk_cache_misses: Option<u64>,
    pub renderer_scene_ops: Option<u64>,
    pub renderer_rect_vertices: Option<u64>,
    pub renderer_glyph_vertices: Option<u64>,
    pub renderer_image_vertices: Option<u64>,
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

#[derive(Serialize)]
pub struct Summary {
    pub schema_version: u32,
    pub dropped_records: u64,
    pub frame_count: usize,
    pub event_count: usize,
    pub metrics: BTreeMap<&'static str, SummaryDistribution>,
    pub actions: BTreeMap<String, SummaryDistribution>,
    pub action_to_present: BTreeMap<String, SummaryDistribution>,
    pub process_memory: Option<ProcessMemorySummary>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProcessMemorySummary {
    pub source: &'static str,
    pub sample_count: usize,
    pub baseline_bytes: u64,
    pub peak_bytes: u64,
    pub end_bytes: u64,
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
    pub fn action_start(&self, name: impl Into<String>) {
        self.event("action_start", name);
    }

    /// Mark the end of a named action.
    pub fn action_end(&self, name: impl Into<String>) {
        self.event("action_end", name);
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
            let _ = finished.recv();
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

/// App extension that records frame metrics without blocking the frame thread.
///
/// Each frame record captures engine phase timings and generic compile/layout
/// counters. The bounded writer reports any records dropped under backpressure
/// in the stored run summary when all handles are dropped.
pub struct BenchExtension {
    handle: BenchHandle,
    window: Option<FrameWindow>,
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

impl BenchExtension {
    /// Create an unbounded recording in `store_root` with a generated run ID.
    ///
    /// The returned handle may be retained by target-side controls and used to
    /// mark scenario and action boundaries.
    pub fn create(store_root: impl AsRef<Path>) -> std::io::Result<(Self, BenchHandle)> {
        let run_id = format!(
            "client-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        );
        Self::create_inner(store_root.as_ref(), &run_id, None)
    }

    /// Create a recorder that marks one scenario after warmup and exits the
    /// desktop event loop after exactly `sample_frames` recorded frames.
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
        riode::runtime::set_component_build_metrics_enabled(true);
        let store = BenchStore::open(store_root).map_err(std::io::Error::other)?;
        store.ensure_run(run_id).map_err(std::io::Error::other)?;
        let (sender, receiver) = mpsc::sync_channel(RECORD_QUEUE_CAPACITY);
        let dropped = Arc::new(AtomicU64::new(0));
        let worker_dropped = Arc::clone(&dropped);
        let worker_run_id = run_id.to_owned();
        thread::Builder::new()
            .name("riode-bench-writer".into())
            .spawn(move || writer_loop(receiver, store, worker_run_id, worker_dropped))?;

        let handle = BenchHandle {
            sender,
            started: Instant::now(),
            frame_id: Arc::new(AtomicU64::new(0)),
            dropped,
            run_id: run_id.to_owned(),
        };
        riode::runtime::set_renderer_timing_enabled(true);
        Ok((
            Self {
                handle: handle.clone(),
                window,
            },
            handle,
        ))
    }
}

impl AppExtension for BenchExtension {
    fn on_backend_startup(&mut self, info: &riode::app::runner::BackendStartupInfo) {
        let _ = self
            .handle
            .set_metadata("backend_renderer", info.renderer.as_str());
        if let Some(device) = &info.device {
            let _ = self.handle.set_metadata("backend_device", device.as_str());
        }
        if let Some(driver) = &info.device_driver {
            let _ = self
                .handle
                .set_metadata("backend_device_driver", driver.as_str());
        }
        if let Some(surface) = &info.surface {
            let _ = self
                .handle
                .set_metadata("backend_surface", surface.as_str());
        }
        if let Some(width) = info.surface_width_px {
            let _ = self.handle.set_metadata("backend_surface_width_px", width);
        }
        if let Some(height) = info.surface_height_px {
            let _ = self
                .handle
                .set_metadata("backend_surface_height_px", height);
        }
        if let Some(scale_factor) = info.scale_factor {
            let _ = self
                .handle
                .set_metadata("backend_scale_factor", scale_factor);
        }
        let _ = self
            .handle
            .set_metadata("backend_software_rendering", info.software_rendering);
    }

    fn on_frame(&mut self, diagnostics: &FrameDiagnostics) {
        let frame_id = diagnostics.frame_index;
        let handle = &self.handle;
        if let Some(window) = &mut self.window {
            window.frames_seen += 1;
            handle.frame_id.store(frame_id, Ordering::Relaxed);
            if window.frames_seen <= window.warmup_frames || window.stop {
                return;
            }
            if !window.started {
                handle.scenario_start(window.scenario_id.clone());
                window.started = true;
            }
            let next_measured = window.measured_frames + 1;
            let sample_rss = window.measured_frames == 0
                || next_measured % RSS_SAMPLE_INTERVAL_FRAMES == 0
                || next_measured == window.sample_frames;
            Self::send_frame(handle, diagnostics);
            Self::send_engine_counters(handle, diagnostics);
            Self::send_component_builds(handle, diagnostics);
            if sample_rss {
                record_process_rss(handle);
            }
            window.measured_frames += 1;
            if window.measured_frames == window.sample_frames {
                handle.scenario_end(window.scenario_id.clone());
                window.stop = true;
            }
            return;
        }
        handle.frame_id.store(frame_id, Ordering::Relaxed);
        Self::send_frame(handle, diagnostics);
        Self::send_engine_counters(handle, diagnostics);
        Self::send_component_builds(handle, diagnostics);
        if frame_id == 1 || frame_id % RSS_SAMPLE_INTERVAL_FRAMES == 0 {
            record_process_rss(handle);
        }
    }

    fn should_exit(&self) -> bool {
        self.window.as_ref().is_some_and(|window| window.stop)
    }
}

impl Drop for BenchExtension {
    fn drop(&mut self) {
        riode::runtime::set_component_build_metrics_enabled(false);
        riode::runtime::set_renderer_timing_enabled(false);
    }
}

impl BenchExtension {
    fn send_engine_counters(handle: &BenchHandle, diagnostics: &FrameDiagnostics) {
        handle
            .frame_id
            .store(diagnostics.frame_index, Ordering::Relaxed);
        let invalidation = &diagnostics.invalidation;
        let layout = &diagnostics.layout;
        let compile = &diagnostics.compile;
        let sink = diagnostics.sink;
        let renderer = diagnostics.renderer;
        for (name, value) in [
            ("engine.invalidation.flags", invalidation.flags.0 as u64),
            (
                "engine.invalidation.nodes_dirtied",
                invalidation.nodes_dirtied as u64,
            ),
            (
                "engine.invalidation.drain_passes",
                invalidation.drain_passes as u64,
            ),
            (
                "engine.invalidation.paint_passes",
                invalidation.paint_passes as u64,
            ),
            (
                "engine.layout.recomputed_nodes",
                layout.recomputed_nodes.len() as u64,
            ),
            (
                "engine.layout.cached_nodes",
                layout.cached_nodes.len() as u64,
            ),
            (
                "engine.layout.boundary_nodes",
                layout.boundary_nodes.len() as u64,
            ),
            (
                "engine.compile.stacking_contexts",
                compile.stacking_contexts as u64,
            ),
            ("engine.sink.ignored_glyph_runs", sink.ignored_glyph_runs),
            ("engine.sink.ignored_images", sink.ignored_image),
            ("engine.sink.ignored_materials", sink.ignored_material),
        ] {
            let _ = handle.counter(name, value);
        }
        for (name, value) in [
            ("renderer.scene_build_ns", renderer.scene_build_ns),
            ("renderer.upload_cpu_ns", renderer.upload_cpu_ns),
            (
                "renderer.encode_submit_cpu_ns",
                renderer.encode_submit_cpu_ns,
            ),
        ] {
            if let Some(value) = value {
                let _ = handle.counter(name, value);
            }
        }
    }

    fn send_component_builds(handle: &BenchHandle, diagnostics: &FrameDiagnostics) {
        for component in &diagnostics.component_builds {
            let base = component_metric_name(component.name);
            let _ = handle.counter(format!("{base}.calls"), component.calls);
            let _ = handle.counter(format!("{base}.total_ns"), component.total_ns);
            let _ = handle.counter(format!("{base}.max_ns"), component.max_ns);
        }
    }

    fn send_frame(handle: &BenchHandle, diagnostics: &FrameDiagnostics) {
        let frame_id = diagnostics.frame_index;
        let timings = &diagnostics.timings;
        let layout = &diagnostics.layout;
        let spatial = &diagnostics.spatial;
        let compile = &diagnostics.compile;
        handle.send(Record::Frame(FrameRecord {
            frame_id,
            total_ns: duration_ns(timings.total),
            reactivity_ns: duration_ns(timings.reactivity),
            layout_ns: duration_ns(timings.layout),
            spatial_ns: duration_ns(timings.spatial),
            compile_ns: duration_ns(timings.compile),
            raster_ns: duration_ns(timings.raster),
            present_ns: duration_ns(timings.present),
            present_interval_ns: timings.present_interval.map(duration_ns),
            layout_nodes: layout.total_nodes as u64,
            laid_out: layout.laid_out,
            damage_rects: spatial.damaged_rects.len() as u64,
            chunks: compile.chunks_emitted as u64,
            commands: compile.commands_emitted as u64,
            cached_chunks: compile.cached_chunks as u64,
            layers: compile.layers_opened as u64,
            material_draws: compile.material_draws as u64,
            renderer_uploaded_bytes: diagnostics.renderer.uploaded_bytes,
            renderer_chunk_cache_hits: diagnostics.renderer.chunk_cache_hits,
            renderer_chunk_cache_misses: diagnostics.renderer.chunk_cache_misses,
            renderer_scene_ops: diagnostics.renderer.scene_ops,
            renderer_rect_vertices: diagnostics.renderer.rect_vertices,
            renderer_glyph_vertices: diagnostics.renderer.glyph_vertices,
            renderer_image_vertices: diagnostics.renderer.image_vertices,
        }));
        if diagnostics.timings.present_interval.is_some() {
            handle.event("frame_present", "");
        }
    }
}

fn component_metric_name(name: &str) -> String {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in name.bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    let readable: String = name
        .chars()
        .rev()
        .take(64)
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    format!("component.{readable}.{hash:016x}")
}

fn writer_loop(
    receiver: mpsc::Receiver<Record>,
    store: BenchStore,
    run_id: String,
    dropped: Arc<AtomicU64>,
) {
    let mut frame_count = 0;
    let mut event_count = 0;
    let mut metric_samples: BTreeMap<&'static str, Vec<f64>> = BTreeMap::new();
    let mut action_starts = HashMap::<String, u64>::new();
    let mut action_samples = BTreeMap::<String, Vec<f64>>::new();
    let mut pending_action_presents = Vec::<(String, u64, u64)>::new();
    let mut action_present_samples = BTreeMap::<String, Vec<f64>>::new();
    let mut process_rss_samples = Vec::<u64>::new();
    let mut frames = Vec::with_capacity(256);
    let mut events = Vec::with_capacity(256);
    let mut frame_chunk_id = 0;
    let mut event_chunk_id = 0;
    while let Ok(record) = receiver.recv() {
        match record {
            Record::Frame(frame) => {
                frame_count += 1;
                collect_frame_metrics(&frame, &mut metric_samples);
                frames.push(frame);
                if frames.len() == 256 {
                    if store
                        .write_frame_chunk(&run_id, frame_chunk_id, &frames)
                        .is_err()
                    {
                        dropped.fetch_add(frames.len() as u64, Ordering::Relaxed);
                    }
                    frame_chunk_id += 1;
                    frames.clear();
                }
            }
            Record::Event(event) => {
                event_count += 1;
                if event.kind == "counter" && event.name == "process_rss_bytes" {
                    if let Some(BenchValue::U64(bytes)) = event.value.as_ref() {
                        process_rss_samples.push(*bytes);
                    }
                }
                match event.kind.as_str() {
                    "action_start" => {
                        action_starts.insert(event.name.clone(), event.elapsed_ns);
                    }
                    "action_end" => {
                        if let Some(started) = action_starts.remove(&event.name) {
                            if event.elapsed_ns >= started {
                                action_samples
                                    .entry(event.name.clone())
                                    .or_default()
                                    .push((event.elapsed_ns - started) as f64);
                            }
                        }
                        pending_action_presents.push((
                            event.name.clone(),
                            event.elapsed_ns,
                            event.frame_id,
                        ));
                    }
                    "frame_present" => {
                        let mut pending = Vec::with_capacity(pending_action_presents.len());
                        for (name, ended_ns, action_frame_id) in pending_action_presents.drain(..) {
                            if event.frame_id > action_frame_id && event.elapsed_ns >= ended_ns {
                                action_present_samples
                                    .entry(name)
                                    .or_default()
                                    .push((event.elapsed_ns - ended_ns) as f64);
                            } else {
                                pending.push((name, ended_ns, action_frame_id));
                            }
                        }
                        pending_action_presents = pending;
                    }
                    _ => {}
                }
                events.push(event);
                if events.len() == 256 {
                    if store
                        .write_event_chunk(&run_id, event_chunk_id, &events)
                        .is_err()
                    {
                        dropped.fetch_add(events.len() as u64, Ordering::Relaxed);
                    }
                    event_chunk_id += 1;
                    events.clear();
                }
            }
            Record::Finish(ack) => {
                flush_chunks(
                    &store,
                    &run_id,
                    &mut frames,
                    &mut frame_chunk_id,
                    &mut events,
                    &mut event_chunk_id,
                    &dropped,
                );
                let summary = make_summary(
                    dropped.load(Ordering::Relaxed),
                    frame_count,
                    event_count,
                    metric_samples,
                    action_samples,
                    action_present_samples,
                    process_rss_samples,
                );
                let summary = serde_json::to_vec(&summary).unwrap_or_default();
                let _ = store.finish_run(&run_id, &summary, dropped.load(Ordering::Relaxed));
                let _ = ack.send(());
                return;
            }
        }
    }
    flush_chunks(
        &store,
        &run_id,
        &mut frames,
        &mut frame_chunk_id,
        &mut events,
        &mut event_chunk_id,
        &dropped,
    );
    let summary = make_summary(
        dropped.load(Ordering::Relaxed),
        frame_count,
        event_count,
        metric_samples,
        action_samples,
        action_present_samples,
        process_rss_samples,
    );
    let summary = serde_json::to_vec(&summary).unwrap_or_default();
    let _ = store.finish_run(&run_id, &summary, dropped.load(Ordering::Relaxed));
}

fn flush_chunks(
    store: &BenchStore,
    run_id: &str,
    frames: &mut Vec<FrameRecord>,
    frame_chunk_id: &mut u64,
    events: &mut Vec<EventRecord>,
    event_chunk_id: &mut u64,
    dropped: &AtomicU64,
) {
    if !frames.is_empty() {
        if store
            .write_frame_chunk(run_id, *frame_chunk_id, frames)
            .is_err()
        {
            dropped.fetch_add(frames.len() as u64, Ordering::Relaxed);
        }
        *frame_chunk_id += 1;
        frames.clear();
    }
    if !events.is_empty() {
        if store
            .write_event_chunk(run_id, *event_chunk_id, events)
            .is_err()
        {
            dropped.fetch_add(events.len() as u64, Ordering::Relaxed);
        }
        *event_chunk_id += 1;
        events.clear();
    }
}

fn collect_frame_metrics(frame: &FrameRecord, samples: &mut BTreeMap<&'static str, Vec<f64>>) {
    macro_rules! collect {
        ($field:ident) => {
            samples
                .entry(stringify!($field))
                .or_default()
                .push(frame.$field as f64);
        };
    }
    collect!(total_ns);
    collect!(reactivity_ns);
    collect!(layout_ns);
    collect!(spatial_ns);
    collect!(compile_ns);
    collect!(raster_ns);
    collect!(present_ns);
    if let Some(value) = frame.present_interval_ns {
        samples
            .entry("present_interval_ns")
            .or_default()
            .push(value as f64);
    }
    collect!(layout_nodes);
    collect!(damage_rects);
    collect!(chunks);
    collect!(commands);
    collect!(cached_chunks);
    collect!(layers);
    collect!(material_draws);
    macro_rules! collect_optional {
        ($field:ident) => {
            if let Some(value) = frame.$field {
                samples
                    .entry(stringify!($field))
                    .or_default()
                    .push(value as f64);
            }
        };
    }
    collect_optional!(renderer_uploaded_bytes);
    collect_optional!(renderer_chunk_cache_hits);
    collect_optional!(renderer_chunk_cache_misses);
    collect_optional!(renderer_scene_ops);
    collect_optional!(renderer_rect_vertices);
    collect_optional!(renderer_glyph_vertices);
    collect_optional!(renderer_image_vertices);
}

fn make_summary(
    dropped_records: u64,
    frame_count: usize,
    event_count: usize,
    samples: BTreeMap<&'static str, Vec<f64>>,
    action_samples: BTreeMap<String, Vec<f64>>,
    action_present_samples: BTreeMap<String, Vec<f64>>,
    process_rss_samples: Vec<u64>,
) -> Summary {
    let metrics = samples
        .into_iter()
        .filter_map(|(name, values)| (!values.is_empty()).then(|| (name, summarize(values))))
        .collect();
    let actions = action_samples
        .into_iter()
        .filter_map(|(name, values)| (!values.is_empty()).then(|| (name, summarize(values))))
        .collect();
    let action_to_present = action_present_samples
        .into_iter()
        .filter_map(|(name, values)| (!values.is_empty()).then(|| (name, summarize(values))))
        .collect();
    Summary {
        schema_version: 1,
        dropped_records,
        frame_count,
        event_count,
        metrics,
        actions,
        action_to_present,
        process_memory: summarize_process_memory(&process_rss_samples),
    }
}

fn summarize_process_memory(samples: &[u64]) -> Option<ProcessMemorySummary> {
    Some(ProcessMemorySummary {
        source: "Linux /proc/self/status VmRSS",
        sample_count: samples.len(),
        baseline_bytes: *samples.first()?,
        peak_bytes: *samples.iter().max()?,
        end_bytes: *samples.last()?,
    })
}

fn record_process_rss(handle: &BenchHandle) {
    if let Some(bytes) = process_rss_bytes() {
        let _ = handle.counter("process_rss_bytes", bytes);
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

fn summarize(mut values: Vec<f64>) -> SummaryDistribution {
    values.sort_by(f64::total_cmp);
    let percentile = |p: f64| {
        let index = ((values.len() as f64 * p).ceil() as usize).clamp(1, values.len()) - 1;
        values[index]
    };
    SummaryDistribution {
        count: values.len(),
        mean: values.iter().sum::<f64>() / values.len() as f64,
        min: values[0],
        p50: percentile(0.50),
        p90: percentile(0.90),
        p95: percentile(0.95),
        p99: percentile(0.99),
        max: values[values.len() - 1],
    }
}

fn duration_ns(duration: Duration) -> u64 {
    duration.as_nanos().min(u64::MAX as u128) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn records_markers_frames_and_summary_without_losing_queued_records() {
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
            timings: riode::runtime::FrameTimings {
                present_interval: Some(Duration::from_millis(16)),
                ..Default::default()
            },
            ..Default::default()
        });
        handle.treatment_start("update_strategy", "fine").unwrap();
        handle.action_start("update");
        handle.set_metadata("dataset_rows", 5000).unwrap();
        handle.counter("visible_rows", 80).unwrap();
        assert!(handle.counter("not_numeric", "80").is_err());
        assert!(handle.set_metadata("", true).is_err());
        assert!(handle.set_metadata("non_finite", f64::NAN).is_err());
        let diagnostics = FrameDiagnostics {
            frame_index: 7,
            timings: riode::runtime::FrameTimings {
                present_interval: Some(Duration::from_millis(16)),
                ..Default::default()
            },
            renderer: riode::runtime::RendererCounters {
                uploaded_bytes: Some(123),
                chunk_cache_hits: Some(2),
                ..Default::default()
            },
            component_builds: vec![riode::runtime::ComponentBuildMetric {
                name: "demo::Widget",
                calls: 2,
                total_ns: 900,
                max_ns: 600,
            }],
            ..Default::default()
        };
        extension.on_frame(&diagnostics);
        handle.action_end("update");
        handle.treatment_end("update_strategy").unwrap();
        extension.on_frame(&FrameDiagnostics {
            frame_index: 8,
            timings: riode::runtime::FrameTimings {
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
        assert_eq!(summary["event_count"], 50);
        assert!(summary["metrics"]["total_ns"].is_object());
        assert_eq!(summary["actions"]["update"]["count"], 1);
        assert_eq!(summary["action_to_present"]["update"]["count"], 1);
        assert_eq!(summary["process_memory"]["baseline_bytes"], 1024);
        assert_eq!(summary["process_memory"]["peak_bytes"], 2048);
        assert_eq!(summary["process_memory"]["end_bytes"], 1536);
        let component_name = component_metric_name("demo::Widget");
        for (suffix, expected) in [("calls", 2), ("total_ns", 900), ("max_ns", 600)] {
            assert!(events.iter().any(|event| {
                event.kind == "counter"
                    && event.name == format!("{component_name}.{suffix}")
                    && event.value == Some(BenchValue::U64(expected))
            }));
        }
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn process_memory_summary_keeps_baseline_peak_and_end() {
        let summary = summarize_process_memory(&[100, 140, 120]).unwrap();
        assert_eq!(summary.sample_count, 3);
        assert_eq!(summary.baseline_bytes, 100);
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
        let (mut extension, handle) = BenchExtension::create(&path).unwrap();
        let run_id = handle.run_id().to_owned();
        extension.on_backend_startup(&riode::app::runner::BackendStartupInfo {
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
    fn engine_frame_counters_are_exported_with_frame_correlation() {
        let path = std::env::temp_dir().join(format!(
            "riode-bench-engine-counters-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let (extension, handle) = BenchExtension::create(&path).unwrap();
        let run_id = handle.run_id().to_owned();
        let mut diagnostics = FrameDiagnostics {
            frame_index: 19,
            ..Default::default()
        };
        diagnostics.invalidation.nodes_dirtied = 7;
        diagnostics.sink.ignored_image = 2;
        diagnostics.renderer.upload_cpu_ns = Some(1234);
        BenchExtension::send_engine_counters(&handle, &diagnostics);
        drop(extension);
        handle.finish();

        let store = BenchStore::open(&path).unwrap();
        let events: Vec<EventRecord> = store
            .read_event_chunks(&run_id)
            .unwrap()
            .into_iter()
            .flatten()
            .collect();
        assert!(events.iter().any(|event| {
            event.frame_id == 19
                && event.name == "engine.invalidation.nodes_dirtied"
                && event.value == Some(BenchValue::U64(7))
        }));
        assert!(events.iter().any(|event| {
            event.frame_id == 19
                && event.name == "engine.sink.ignored_images"
                && event.value == Some(BenchValue::U64(2))
        }));
        assert!(events.iter().any(|event| {
            event.frame_id == 19
                && event.name == "renderer.upload_cpu_ns"
                && event.value == Some(BenchValue::U64(1234))
        }));
        drop(store);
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
        let (mut extension, handle) =
            BenchExtension::create_bounded(&path, "bounded-run", "bounded", 2, 3).unwrap();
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
