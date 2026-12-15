//! Per-command benchmark store session.
//!
//! Analysis paths used to take a store *path* and open a fresh Fjall database
//! per helper, per tier, and per report. `StoreSession` owns exactly one
//! handle for the lifetime of a command and caches the run census, so callers
//! share identity instead of re-opening. The store opens lazily: commands that
//! never read runs (`list`, `scenarios`, `markers`, `audit`) do not touch it.
//!
//! Cache-invalidation rule: within one command the session is the only reader.
//! Recording writes happen through their own `BenchStore` (a separate process
//! for `run`; the same process for `compare --ref`). Callers that record
//! in-process must `close()` first — Fjall holds an exclusive lock — and the
//! next read re-opens and re-censuses.

use super::BenchStore;
use crate::config::ParameterValue;
use crate::stats::Distribution;
use crate::{BenchValue, TreatmentActionSeries};
use serde::{Deserialize, Serialize};
use std::{
    cell::{OnceCell, Ref, RefCell},
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    rc::Rc,
};

/// Strict read-side copy of the current schema-2 summary.
///
/// `Default` is an all-empty view, which is what a test that only cares about one field builds
/// with `..Default::default()`. It does not loosen `Deserialize`: a stored summary still has to
/// carry every field this schema names.
#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
pub(crate) struct SummaryView {
    pub(super) schema_version: u32,
    pub(super) dropped_records: u64,
    pub(super) frame_count: usize,
    pub(super) event_count: usize,
    pub(super) metrics: BTreeMap<String, DistributionView>,
    pub(super) startup_frame_total_ns: Vec<u64>,
    pub(super) actions: BTreeMap<String, DistributionView>,
    pub(super) action_to_present: BTreeMap<String, DistributionView>,
    pub(super) action_samples: BTreeMap<String, Vec<f64>>,
    pub(super) action_present_samples: BTreeMap<String, Vec<f64>>,
    pub(super) treatment_action_samples: Vec<TreatmentActionSeries>,
    pub(super) process_memory: Option<ProcessMemoryView>,
    pub(super) system_metrics: BTreeMap<String, DistributionView>,
    pub(super) semantic_metrics: BTreeMap<String, SemanticMetricView>,
    pub(super) marker_availability: BTreeMap<String, MarkerAvailabilityView>,
    pub(super) milestones: BTreeMap<String, MilestoneView>,
    pub(super) timeseries: BTreeMap<String, Vec<TimeseriesView>>,
    pub(super) metadata: BTreeMap<String, BenchValue>,
    pub(super) scenarios_started: BTreeSet<String>,
    pub(super) scenarios_ended: BTreeSet<String>,
    pub(super) incomplete_actions: usize,
    pub(super) active_treatments: BTreeSet<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[allow(dead_code)]
pub(crate) struct SemanticMetricView {
    pub(super) distribution: DistributionView,
}

#[derive(Clone, Debug, Deserialize)]
#[allow(dead_code)]
pub(crate) struct DistributionView {
    pub(super) count: usize,
    pub(super) mean: f64,
    pub(super) min: f64,
    pub(super) p50: f64,
    pub(super) p90: f64,
    pub(super) p95: f64,
    pub(super) p99: f64,
    pub(super) max: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[allow(dead_code)]
pub(crate) struct TimeseriesView {
    pub(super) sample_index: u64,
    pub(super) frame_id: u64,
    pub(super) value: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[allow(dead_code)]
pub(crate) struct ProcessMemoryView {
    pub(super) source: String,
    pub(super) sample_count: usize,
    pub(super) baseline_bytes: u64,
    pub(super) mean_bytes: f64,
    pub(super) peak_bytes: u64,
    pub(super) end_bytes: u64,
}

#[derive(Clone, Debug, Deserialize)]
#[allow(dead_code)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(crate) enum MarkerAvailabilityView {
    Available,
    Unavailable { reason: String },
}

#[derive(Clone, Debug, Deserialize)]
#[allow(dead_code)]
pub(crate) struct MilestoneView {
    pub(super) elapsed_ns: u64,
    pub(super) origin: String,
}

/// Metric name to sampled values.
pub(super) type SampledSeries = BTreeMap<String, Vec<f64>>;
/// Present and absent action series.
pub(super) type ActionSeries = (SampledSeries, SampledSeries);
/// (treatment, value, action) tuple used as a treatment sample key.
pub(super) type TreatmentKey = (String, String, String);

pub(crate) struct RunView {
    pub(super) metadata: OnceCell<Rc<MetadataView>>,
    pub(super) metadata_value: OnceCell<Rc<serde_json::Value>>,
    pub(super) summary: OnceCell<Rc<SummaryView>>,
    pub(super) values: RefCell<BTreeMap<String, Rc<Vec<f64>>>>,
    pub(super) distributions: RefCell<BTreeMap<String, Distribution>>,
    pub(super) frame_times: OnceCell<Rc<BTreeMap<String, BTreeMap<u64, f64>>>>,
    pub(super) legacy_data: OnceCell<Rc<LegacyRunData>>,
    pub(super) counters: OnceCell<Rc<BTreeMap<String, Vec<f64>>>>,
    pub(super) actions: OnceCell<Rc<ActionSeries>>,
    pub(super) treatment_actions: OnceCell<Rc<BTreeMap<TreatmentKey, Vec<f64>>>>,
    pub(super) backend: OnceCell<Rc<BTreeMap<String, BenchValue>>>,
    pub(super) process_rss: OnceCell<Rc<Vec<f64>>>,
    pub(super) shape: OnceCell<RunDataShape>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RunDataShape {
    SummaryOnly,
    RawChunks,
}

pub(crate) struct LegacyRunData {
    pub(super) values: BTreeMap<String, Vec<f64>>,
    pub(super) frame_times: BTreeMap<String, BTreeMap<u64, f64>>,
    pub(super) counters: BTreeMap<String, Vec<f64>>,
    pub(super) process_rss: Vec<f64>,
}

pub(crate) struct LedgerRun {
    pub(super) run_id: String,
    pub(super) metadata: Rc<serde_json::Value>,
    pub(super) group_key: String,
}

pub(crate) struct RunLedger {
    pub(super) by_selection: BTreeMap<(String, String), Vec<LedgerRun>>,
}

impl RunView {
    fn new() -> Self {
        Self {
            metadata: OnceCell::new(),
            metadata_value: OnceCell::new(),
            summary: OnceCell::new(),
            values: RefCell::new(BTreeMap::new()),
            distributions: RefCell::new(BTreeMap::new()),
            frame_times: OnceCell::new(),
            legacy_data: OnceCell::new(),
            counters: OnceCell::new(),
            actions: OnceCell::new(),
            treatment_actions: OnceCell::new(),
            backend: OnceCell::new(),
            process_rss: OnceCell::new(),
            shape: OnceCell::new(),
        }
    }
}

/// Typed read-side copy of the recorder's metadata schema.
///
/// `#[serde(default)]` on the whole struct, because absence is a fact this schema has to be able to
/// express: a run recorded by a workload started by hand has no runner, so it has no manifest
/// schema, no resolved group, no launch command and no git branch — and a reader that refused those
/// absences could not read a run whose numbers are perfectly good. Completeness is not this struct's
/// job: every read path validates first (`validate_run_in_store`), and *that* is where a field the
/// run should have had is a defect rather than a fact.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
#[allow(dead_code)]
pub(crate) struct MetadataView {
    pub(super) schema_version: u32,
    pub(super) manifest_schema_version: u32,
    pub(super) manifest_git_blob: String,
    pub(super) target_id: String,
    pub(super) package: String,
    pub(super) binary: Option<String>,
    pub(super) scenarios: Vec<String>,
    pub(super) tags: Vec<String>,
    pub(super) required_metadata: Vec<String>,
    pub(super) required_actions: Vec<String>,
    pub(super) demanded_markers: Vec<String>,
    pub(super) demanded_metrics: Vec<String>,
    pub(super) timeseries: Vec<MetadataTimeseriesView>,
    pub(super) scenario_parameters: BTreeMap<String, ParameterValue>,
    pub(super) warmup_frames: u64,
    pub(super) sample_frames: u64,
    pub(super) pacing_hz: u64,
    pub(super) repetitions: u64,
    pub(super) repetition_index: u64,
    pub(super) run_group_id: String,
    pub(super) timeout_seconds: u64,
    pub(super) target_environment: BTreeMap<String, String>,
    pub(super) started_unix_ns: u128,
    pub(super) git_sha: String,
    pub(super) git_branch: String,
    pub(super) dirty_tree: bool,
    pub(super) os: String,
    pub(super) kernel: Option<String>,
    pub(super) arch: String,
    pub(super) cpu_model: Option<String>,
    pub(super) logical_cpu_count: Option<usize>,
    pub(super) memory_total_bytes: Option<u64>,
    pub(super) rustc: String,
    pub(super) cargo_version: String,
    pub(super) target_triple: String,
    pub(super) cargo_lock_git_blob: String,
    pub(super) profile: String,
    pub(super) features: String,
    pub(super) launch: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[allow(dead_code)]
pub(crate) struct MetadataTimeseriesView {
    pub(super) metric: String,
    pub(super) every_frames: u64,
    pub(super) max_points: usize,
}

pub(crate) struct StoreSession {
    root: PathBuf,
    db: RefCell<Option<BenchStore>>,
    run_ids: RefCell<Option<Rc<Vec<String>>>>,
    run_views: RefCell<BTreeMap<String, Rc<RunView>>>,
    ledger: RefCell<Option<Rc<RunLedger>>>,
}

impl StoreSession {
    pub(super) fn new(root: PathBuf) -> Self {
        Self {
            root,
            db: RefCell::new(None),
            run_ids: RefCell::new(None),
            run_views: RefCell::new(BTreeMap::new()),
            ledger: RefCell::new(None),
        }
    }

    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    /// Opens the database on first use and returns the shared handle.
    pub(super) fn store(&self) -> Result<Ref<'_, BenchStore>, String> {
        if self.db.borrow().is_none() {
            *self.db.borrow_mut() = Some(BenchStore::open(&self.root)?);
        }
        Ok(Ref::map(self.db.borrow(), |db| {
            db.as_ref().expect("store was just opened")
        }))
    }

    pub(super) fn status(&self, run_id: &str) -> Result<String, String> {
        self.store()?.status(run_id)
    }

    pub(super) fn run_view(&self, run_id: &str) -> Rc<RunView> {
        Rc::clone(
            self.run_views
                .borrow_mut()
                .entry(run_id.to_owned())
                .or_insert_with(|| Rc::new(RunView::new())),
        )
    }

    pub(super) fn summary(&self, run_id: &str) -> Result<Rc<SummaryView>, String> {
        let view = self.run_view(run_id);
        if let Some(summary) = view.summary.get() {
            return Ok(Rc::clone(summary));
        }
        let bytes = self.store()?.summary(run_id)?;
        let parsed: SummaryView =
            serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        drop(view.summary.set(Rc::new(parsed)));
        Ok(Rc::clone(
            view.summary.get().expect("summary was just cached"),
        ))
    }

    pub(super) fn metadata(&self, run_id: &str) -> Result<Rc<MetadataView>, String> {
        let view = self.run_view(run_id);
        if let Some(metadata) = view.metadata.get() {
            return Ok(Rc::clone(metadata));
        }
        let bytes = self.store()?.metadata(run_id)?;
        let parsed: MetadataView =
            serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        let shape = if !parsed.timeseries.is_empty() {
            RunDataShape::SummaryOnly
        } else {
            RunDataShape::RawChunks
        };
        _ = view.shape.set(shape);
        drop(view.metadata.set(Rc::new(parsed)));
        Ok(Rc::clone(
            view.metadata.get().expect("metadata was just cached"),
        ))
    }

    pub(super) fn metadata_value(&self, run_id: &str) -> Result<Rc<serde_json::Value>, String> {
        let view = self.run_view(run_id);
        if let Some(metadata) = view.metadata_value.get() {
            return Ok(Rc::clone(metadata));
        }
        let typed = self.metadata(run_id)?;
        let value = serde_json::to_value(&*typed).map_err(|error| error.to_string())?;
        drop(view.metadata_value.set(Rc::new(value)));
        Ok(Rc::clone(
            view.metadata_value
                .get()
                .expect("metadata value was just cached"),
        ))
    }

    /// Sorted run IDs, scanned at most once per command.
    pub(super) fn run_ids(&self) -> Result<Rc<Vec<String>>, String> {
        if let Some(ids) = self.run_ids.borrow().as_ref() {
            return Ok(Rc::clone(ids));
        }
        let ids = Rc::new(self.store()?.list_runs()?);
        *self.run_ids.borrow_mut() = Some(Rc::clone(&ids));
        Ok(ids)
    }

    pub(super) fn run_ledger(&self) -> Result<Rc<RunLedger>, String> {
        if let Some(ledger) = self.ledger.borrow().as_ref() {
            return Ok(Rc::clone(ledger));
        }
        let mut by_selection = BTreeMap::<(String, String), Vec<LedgerRun>>::new();
        for run_id in self.run_ids()?.iter() {
            if self.status(run_id)? != "complete" {
                continue;
            }
            let metadata = self.metadata_value(run_id)?;
            let scenarios = metadata["scenarios"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str);
            let parameters = &metadata["scenario_parameters"];
            let parameter_key =
                serde_json::to_string(parameters).map_err(|error| error.to_string())?;
            let mut key_metadata = metadata.as_ref().clone();
            key_metadata["started_unix_ns"] = serde_json::Value::Null;
            key_metadata["repetition_index"] = serde_json::Value::Null;
            key_metadata["scenario_parameters"] = parameters.clone();
            if metadata.get("run_group_id").is_none() {
                key_metadata["run_group_id"] = serde_json::Value::String(run_id.to_owned());
            }
            let group_key =
                serde_json::to_string(&key_metadata).map_err(|error| error.to_string())?;
            for scenario in scenarios {
                by_selection
                    .entry((scenario.to_owned(), parameter_key.clone()))
                    .or_default()
                    .push(LedgerRun {
                        run_id: run_id.to_owned(),
                        metadata: Rc::clone(&metadata),
                        group_key: group_key.clone(),
                    });
            }
        }
        let ledger = Rc::new(RunLedger { by_selection });
        *self.ledger.borrow_mut() = Some(Rc::clone(&ledger));
        Ok(ledger)
    }

    /// Drops the cached handle and census before in-process recording.
    pub(super) fn close(&self) {
        *self.db.borrow_mut() = None;
        *self.run_ids.borrow_mut() = None;
        self.run_views.borrow_mut().clear();
        *self.ledger.borrow_mut() = None;
    }
}
