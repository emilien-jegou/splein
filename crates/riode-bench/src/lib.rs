//! Client-side benchmark markers and asynchronous engine-frame recording.
//!
//! Applications keep ownership of their UI and actions. Register
//! [`BenchExtension`] with `AppConfig::extension`, keep the returned
//! [`BenchHandle`], and use the handle to mark scenario/action boundaries.

use riode::app::AppExtension;
use riode::runtime::FrameDiagnostics;
use serde::Serialize;
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, SyncSender, TrySendError},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

const RECORD_QUEUE_CAPACITY: usize = 256;

enum Record {
    Frame(FrameRecord),
    Event(EventRecord),
    Finish(SyncSender<()>),
}

#[derive(Serialize)]
struct FrameRecord {
    frame_id: u64,
    total_ns: u64,
    reactivity_ns: u64,
    layout_ns: u64,
    spatial_ns: u64,
    compile_ns: u64,
    raster_ns: u64,
    present_ns: u64,
    present_interval_ns: Option<u64>,
    layout_nodes: usize,
    laid_out: bool,
    damage_rects: usize,
    chunks: usize,
    commands: usize,
    cached_chunks: usize,
    layers: usize,
    material_draws: usize,
    renderer_uploaded_bytes: Option<u64>,
    renderer_chunk_cache_hits: Option<u64>,
    renderer_chunk_cache_misses: Option<u64>,
    renderer_scene_ops: Option<u64>,
    renderer_rect_vertices: Option<u64>,
    renderer_glyph_vertices: Option<u64>,
    renderer_image_vertices: Option<u64>,
}

#[derive(Serialize)]
struct EventRecord {
    elapsed_ns: u64,
    frame_id: u64,
    kind: &'static str,
    name: String,
}

#[derive(Serialize)]
struct Summary {
    schema_version: u32,
    dropped_records: u64,
}

/// A cloneable client handle for scenario and action markers.
#[derive(Clone)]
pub struct BenchHandle {
    sender: SyncSender<Record>,
    started: Instant,
    frame_id: Arc<AtomicU64>,
    dropped: Arc<AtomicU64>,
}

impl BenchHandle {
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

    /// Flush all queued records and wait for `summary.json` to be written.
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
            kind,
            name: name.into(),
        }));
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
/// in `summary.json` when all handles are dropped.
pub struct BenchExtension {
    handle: BenchHandle,
}

impl BenchExtension {
    /// Create `frames.jsonl`, `events.jsonl`, and `summary.json` in `run_dir`.
    ///
    /// The returned handle may be retained by target-side controls and used to
    /// mark scenario and action boundaries.
    pub fn create(run_dir: impl AsRef<Path>) -> std::io::Result<(Self, BenchHandle)> {
        let run_dir = run_dir.as_ref();
        fs::create_dir_all(run_dir)?;
        let frames = BufWriter::new(File::create(run_dir.join("frames.jsonl"))?);
        let events = BufWriter::new(File::create(run_dir.join("events.jsonl"))?);
        let (sender, receiver) = mpsc::sync_channel(RECORD_QUEUE_CAPACITY);
        let dropped = Arc::new(AtomicU64::new(0));
        let worker_dropped = Arc::clone(&dropped);
        let worker_summary = run_dir.join("summary.json");
        thread::Builder::new()
            .name("riode-bench-writer".into())
            .spawn(move || {
                writer_loop(receiver, frames, events, &worker_summary, worker_dropped)
            })?;

        let handle = BenchHandle {
            sender,
            started: Instant::now(),
            frame_id: Arc::new(AtomicU64::new(0)),
            dropped,
        };
        Ok((
            Self {
                handle: handle.clone(),
            },
            handle,
        ))
    }

    /// Path helper for a run directory named by a caller-provided run ID.
    pub fn run_dir(root: impl AsRef<Path>, run_id: &str) -> PathBuf {
        root.as_ref().join(run_id)
    }
}

impl AppExtension for BenchExtension {
    fn on_frame(&mut self, diagnostics: &FrameDiagnostics) {
        let frame_id = diagnostics.frame_index;
        self.handle.frame_id.store(frame_id, Ordering::Relaxed);
        let timings = &diagnostics.timings;
        let layout = &diagnostics.layout;
        let spatial = &diagnostics.spatial;
        let compile = &diagnostics.compile;
        self.handle.send(Record::Frame(FrameRecord {
            frame_id,
            total_ns: duration_ns(timings.total),
            reactivity_ns: duration_ns(timings.reactivity),
            layout_ns: duration_ns(timings.layout),
            spatial_ns: duration_ns(timings.spatial),
            compile_ns: duration_ns(timings.compile),
            raster_ns: duration_ns(timings.raster),
            present_ns: duration_ns(timings.present),
            present_interval_ns: timings.present_interval.map(duration_ns),
            layout_nodes: layout.total_nodes,
            laid_out: layout.laid_out,
            damage_rects: spatial.damaged_rects.len(),
            chunks: compile.chunks_emitted,
            commands: compile.commands_emitted,
            cached_chunks: compile.cached_chunks,
            layers: compile.layers_opened,
            material_draws: compile.material_draws,
            renderer_uploaded_bytes: diagnostics.renderer.uploaded_bytes,
            renderer_chunk_cache_hits: diagnostics.renderer.chunk_cache_hits,
            renderer_chunk_cache_misses: diagnostics.renderer.chunk_cache_misses,
            renderer_scene_ops: diagnostics.renderer.scene_ops,
            renderer_rect_vertices: diagnostics.renderer.rect_vertices,
            renderer_glyph_vertices: diagnostics.renderer.glyph_vertices,
            renderer_image_vertices: diagnostics.renderer.image_vertices,
        }));
    }
}

fn writer_loop(
    receiver: mpsc::Receiver<Record>,
    mut frames: BufWriter<File>,
    mut events: BufWriter<File>,
    summary_path: &Path,
    dropped: Arc<AtomicU64>,
) {
    while let Ok(record) = receiver.recv() {
        match record {
            Record::Frame(frame) => {
                if write_json_line(&mut frames, &frame).is_err() {
                    dropped.fetch_add(1, Ordering::Relaxed);
                }
            }
            Record::Event(event) => {
                if write_json_line(&mut events, &event).is_err() {
                    dropped.fetch_add(1, Ordering::Relaxed);
                }
            }
            Record::Finish(ack) => {
                let _ = frames.flush();
                let _ = events.flush();
                let summary = Summary {
                    schema_version: 1,
                    dropped_records: dropped.load(Ordering::Relaxed),
                };
                if let Ok(file) = File::create(summary_path) {
                    let mut writer = BufWriter::new(file);
                    let _ = serde_json::to_writer_pretty(&mut writer, &summary);
                    let _ = writer.write_all(b"\n");
                    let _ = writer.flush();
                }
                let _ = ack.send(());
                return;
            }
        }
    }
    let _ = frames.flush();
    let _ = events.flush();
    let summary = Summary {
        schema_version: 1,
        dropped_records: dropped.load(Ordering::Relaxed),
    };
    if let Ok(file) = File::create(summary_path) {
        let mut writer = BufWriter::new(file);
        let _ = serde_json::to_writer_pretty(&mut writer, &summary);
        let _ = writer.write_all(b"\n");
    }
}

fn write_json_line(writer: &mut impl Write, value: &impl Serialize) -> std::io::Result<()> {
    serde_json::to_writer(&mut *writer, value).map_err(std::io::Error::other)?;
    writer.write_all(b"\n")
}

fn duration_ns(duration: Duration) -> u64 {
    duration.as_nanos().min(u64::MAX as u128) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let (mut extension, handle) = BenchExtension::create(&path).unwrap();
        handle.scenario_start("smoke");
        handle.action_start("update");
        let diagnostics = FrameDiagnostics {
            frame_index: 7,
            renderer: riode::runtime::RendererCounters {
                uploaded_bytes: Some(123),
                chunk_cache_hits: Some(2),
                ..Default::default()
            },
            ..Default::default()
        };
        extension.on_frame(&diagnostics);
        handle.action_end("update");
        handle.scenario_end("smoke");
        drop(extension);
        handle.finish();

        let frames = fs::read_to_string(path.join("frames.jsonl")).unwrap();
        let events = fs::read_to_string(path.join("events.jsonl")).unwrap();
        let summary = fs::read_to_string(path.join("summary.json")).unwrap();
        assert!(frames.contains("\"frame_id\":7"));
        assert!(frames.contains("\"renderer_uploaded_bytes\":123"));
        assert!(frames.contains("\"renderer_chunk_cache_hits\":2"));
        assert!(events.contains("\"kind\":\"scenario_start\""));
        assert!(events.contains("\"kind\":\"action_end\""));
        assert!(summary.contains("\"dropped_records\": 0"));
        fs::remove_dir_all(path).unwrap();
    }
}
