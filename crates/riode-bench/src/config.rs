//! RON manifest model and defaults for the benchmark CLI.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize)]
pub(crate) struct Manifest {
    pub(crate) schema_version: u32,
    #[serde(default)]
    pub(crate) thresholds: Thresholds,
    #[serde(default)]
    pub(crate) markers: Vec<Marker>,
    #[serde(default)]
    pub(crate) metrics: Vec<MetricDefinition>,
    #[serde(default)]
    pub(crate) reports: Vec<Report>,
    #[serde(default)]
    pub(crate) targets: Vec<Target>,
    #[serde(default)]
    pub(crate) scenarios: Vec<Scenario>,
}

#[derive(Default, Deserialize)]
pub(crate) struct Thresholds {
    pub(crate) noticeable_pct: f64,
    pub(crate) critical_pct: f64,
}

#[derive(Deserialize)]
pub(crate) struct MetricDefinition {
    pub(crate) id: MetricId,
    pub(crate) unit: String,
    pub(crate) aggregation: String,
    pub(crate) direction: String,
    pub(crate) source: String,
    pub(crate) capability: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MetricDirection {
    Lower,
    Higher,
    Informational,
}

impl MetricDirection {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "lower" => Some(Self::Lower),
            "higher" => Some(Self::Higher),
            "informational" => Some(Self::Informational),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Marker {
    TextCache,
    LayoutResolve,
    RasterBatch,
    GpuUpload,
    EventDispatch,
}

impl<'de> Deserialize<'de> for Marker {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        match value.as_str() {
            "text_cache" => Ok(Self::TextCache),
            "layout_resolve" => Ok(Self::LayoutResolve),
            "raster_batch" => Ok(Self::RasterBatch),
            "gpu_upload" => Ok(Self::GpuUpload),
            "event_dispatch" => Ok(Self::EventDispatch),
            _ => Err(serde::de::Error::custom(format!(
                "unknown semantic marker {value:?}"
            ))),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
pub(crate) enum MetricId {
    #[serde(rename = "frame.total_ns")]
    FrameTotalNs,
    #[serde(rename = "frame.reactivity_ns")]
    FrameReactivityNs,
    #[serde(rename = "frame.layout_ns")]
    FrameLayoutNs,
    #[serde(rename = "frame.spatial_ns")]
    FrameSpatialNs,
    #[serde(rename = "frame.compile_ns")]
    FrameCompileNs,
    #[serde(rename = "frame.raster_ns")]
    FrameRasterNs,
    #[serde(rename = "frame.present_ns")]
    FramePresentNs,
    #[serde(rename = "frame.present_interval_ns")]
    FramePresentIntervalNs,
    #[serde(rename = "marker.text_cache")]
    MarkerTextCache,
    #[serde(rename = "marker.layout_resolve")]
    MarkerLayoutResolve,
    #[serde(rename = "marker.raster_batch")]
    MarkerRasterBatch,
    #[serde(rename = "marker.gpu_upload")]
    MarkerGpuUpload,
    #[serde(rename = "marker.event_dispatch")]
    MarkerEventDispatch,
    #[serde(rename = "system.process_cpu_user_ns")]
    SystemProcessCpuUserNs,
    #[serde(rename = "system.process_cpu_system_ns")]
    SystemProcessCpuSystemNs,
    #[serde(rename = "system.process_cpu_utilization_pct")]
    SystemProcessCpuUtilizationPct,
    #[serde(rename = "system.process_start_to_first_render_ns")]
    SystemProcessStartToFirstRenderNs,
    #[serde(rename = "system.gpu_utilization_pct")]
    SystemGpuUtilizationPct,
}

impl MetricId {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "frame.total_ns" => Self::FrameTotalNs,
            "frame.reactivity_ns" => Self::FrameReactivityNs,
            "frame.layout_ns" => Self::FrameLayoutNs,
            "frame.spatial_ns" => Self::FrameSpatialNs,
            "frame.compile_ns" => Self::FrameCompileNs,
            "frame.raster_ns" => Self::FrameRasterNs,
            "frame.present_ns" => Self::FramePresentNs,
            "frame.present_interval_ns" => Self::FramePresentIntervalNs,
            "marker.text_cache" => Self::MarkerTextCache,
            "marker.layout_resolve" => Self::MarkerLayoutResolve,
            "marker.raster_batch" => Self::MarkerRasterBatch,
            "marker.gpu_upload" => Self::MarkerGpuUpload,
            "marker.event_dispatch" => Self::MarkerEventDispatch,
            "system.process_cpu_user_ns" => Self::SystemProcessCpuUserNs,
            "system.process_cpu_system_ns" => Self::SystemProcessCpuSystemNs,
            "system.process_cpu_utilization_pct" => Self::SystemProcessCpuUtilizationPct,
            "system.process_start_to_first_render_ns" => Self::SystemProcessStartToFirstRenderNs,
            "system.gpu_utilization_pct" => Self::SystemGpuUtilizationPct,
            _ => return None,
        })
    }

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::FrameTotalNs => "frame.total_ns",
            Self::FrameReactivityNs => "frame.reactivity_ns",
            Self::FrameLayoutNs => "frame.layout_ns",
            Self::FrameSpatialNs => "frame.spatial_ns",
            Self::FrameCompileNs => "frame.compile_ns",
            Self::FrameRasterNs => "frame.raster_ns",
            Self::FramePresentNs => "frame.present_ns",
            Self::FramePresentIntervalNs => "frame.present_interval_ns",
            Self::MarkerTextCache => "marker.text_cache",
            Self::MarkerLayoutResolve => "marker.layout_resolve",
            Self::MarkerRasterBatch => "marker.raster_batch",
            Self::MarkerGpuUpload => "marker.gpu_upload",
            Self::MarkerEventDispatch => "marker.event_dispatch",
            Self::SystemProcessCpuUserNs => "system.process_cpu_user_ns",
            Self::SystemProcessCpuSystemNs => "system.process_cpu_system_ns",
            Self::SystemProcessCpuUtilizationPct => "system.process_cpu_utilization_pct",
            Self::SystemProcessStartToFirstRenderNs => "system.process_start_to_first_render_ns",
            Self::SystemGpuUtilizationPct => "system.gpu_utilization_pct",
        }
    }

    pub(crate) fn requires_timeseries(self) -> bool {
        !matches!(
            self,
            Self::SystemProcessCpuUserNs
                | Self::SystemProcessCpuSystemNs
                | Self::SystemProcessCpuUtilizationPct
                | Self::SystemProcessStartToFirstRenderNs
                | Self::SystemGpuUtilizationPct
        )
    }
}

impl Marker {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::TextCache => "text_cache",
            Self::LayoutResolve => "layout_resolve",
            Self::RasterBatch => "raster_batch",
            Self::GpuUpload => "gpu_upload",
            Self::EventDispatch => "event_dispatch",
        }
    }
}

impl<'de> Deserialize<'de> for MetricId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(&value).ok_or_else(|| {
            serde::de::Error::custom(format!("unknown benchmark metric ID {value:?}"))
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TargetKind {
    App,
    Microbenchmark,
    BuildOnly,
    NotApplicable,
}

impl<'de> Deserialize<'de> for TargetKind {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        match value.as_str() {
            "app" => Ok(Self::App),
            "microbenchmark" => Ok(Self::Microbenchmark),
            "build_only" => Ok(Self::BuildOnly),
            "not_applicable" => Ok(Self::NotApplicable),
            _ => Err(serde::de::Error::custom(format!(
                "unknown target kind {value:?}"
            ))),
        }
    }
}

impl std::fmt::Display for TargetKind {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::App => "app",
            Self::Microbenchmark => "microbenchmark",
            Self::BuildOnly => "build_only",
            Self::NotApplicable => "not_applicable",
        })
    }
}

#[derive(Deserialize)]
pub(crate) struct Report {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) scenarios: Vec<String>,
    #[serde(default)]
    pub(crate) required_metadata: BTreeMap<String, String>,
    pub(crate) group_by: String,
    pub(crate) frame_metrics: Vec<String>,
    #[serde(default)]
    pub(crate) counter_prefixes: Vec<String>,
    pub(crate) percentiles: Vec<u8>,
}

#[derive(Deserialize)]
pub(crate) struct Target {
    pub(crate) id: String,
    pub(crate) package: String,
    pub(crate) kind: TargetKind,
    #[serde(default)]
    pub(crate) binary: Option<String>,
    #[serde(default)]
    pub(crate) other_binaries: Vec<String>,
}

#[derive(Clone, Deserialize)]
pub(crate) struct Scenario {
    pub(crate) id: String,
    pub(crate) target: String,
    pub(crate) description: String,
    pub(crate) primary_metric: PrimaryMetric,
    pub(crate) warmup_frames: u64,
    pub(crate) sample_frames: u64,
    pub(crate) pacing_hz: u32,
    #[serde(default = "default_repetitions")]
    pub(crate) repetitions: u64,
    #[serde(default = "default_timeout_seconds")]
    pub(crate) timeout_seconds: u64,
    pub(crate) demanded_markers: Vec<Marker>,
    pub(crate) demanded_metrics: Vec<MetricId>,
    #[serde(default)]
    pub(crate) timeseries: Vec<TimeseriesDeclaration>,
    #[serde(default)]
    pub(crate) required_metadata: Vec<String>,
    #[serde(default)]
    pub(crate) required_actions: Vec<String>,
    /// Optional target size parameter values; each value produces a separate run.
    #[serde(default)]
    pub(crate) size_ladder: Vec<u64>,
    /// Numeric client metadata field that must equal the selected ladder value.
    #[serde(default)]
    pub(crate) size_metadata: Option<String>,
    #[serde(default)]
    pub(crate) resize_ramp: Option<ResizeRamp>,
    /// Typed target workload inputs. The runner transports these as private
    /// implementation details; scenario authors do not name environment keys.
    #[serde(default)]
    pub(crate) target_parameters: BTreeMap<String, ParameterValue>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct PrimaryMetric {
    pub(crate) metric: MetricId,
    pub(crate) statistic: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct TimeseriesDeclaration {
    pub(crate) metric: MetricId,
    pub(crate) every_frames: u64,
    pub(crate) max_points: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct ResizeRamp {
    pub(crate) from: (u32, u32),
    pub(crate) to: (u32, u32),
    pub(crate) duration_secs: f64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(untagged)]
pub(crate) enum ParameterValue {
    Bool(bool),
    I64(i64),
    U64(u64),
    F64(f64),
    String(String),
}

impl std::fmt::Display for ParameterValue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bool(value) => write!(formatter, "{value}"),
            Self::I64(value) => write!(formatter, "{value}"),
            Self::U64(value) => write!(formatter, "{value}"),
            Self::F64(value) => write!(formatter, "{value}"),
            Self::String(value) => formatter.write_str(value),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct RunMetadata {
    pub(crate) schema_version: u32,
    pub(crate) manifest_schema_version: u32,
    pub(crate) manifest_git_blob: String,
    pub(crate) target_id: String,
    pub(crate) package: String,
    pub(crate) binary: Option<String>,
    pub(crate) scenarios: Vec<String>,
    pub(crate) required_metadata: Vec<String>,
    pub(crate) required_actions: Vec<String>,
    pub(crate) demanded_markers: Vec<String>,
    pub(crate) demanded_metrics: Vec<String>,
    pub(crate) timeseries: Vec<TimeseriesDeclaration>,
    pub(crate) scenario_size: Option<u64>,
    pub(crate) size_metadata: Option<String>,
    pub(crate) warmup_frames: u64,
    pub(crate) sample_frames: u64,
    pub(crate) pacing_hz: u32,
    pub(crate) repetitions: u64,
    pub(crate) repetition_index: u64,
    pub(crate) run_group_id: String,
    pub(crate) timeout_seconds: u64,
    pub(crate) target_environment: BTreeMap<String, String>,
    pub(crate) target_parameters: BTreeMap<String, ParameterValue>,
    pub(crate) started_unix_ns: u128,
    pub(crate) git_sha: String,
    pub(crate) git_branch: String,
    pub(crate) dirty_tree: bool,
    pub(crate) os: &'static str,
    pub(crate) kernel: Option<String>,
    pub(crate) arch: &'static str,
    pub(crate) cpu_model: Option<String>,
    pub(crate) logical_cpu_count: Option<usize>,
    pub(crate) memory_total_bytes: Option<u64>,
    pub(crate) rustc: String,
    pub(crate) cargo_version: String,
    pub(crate) target_triple: String,
    pub(crate) cargo_lock_git_blob: String,
    pub(crate) profile: &'static str,
    pub(crate) features: &'static str,
    pub(crate) launch: String,
}

fn default_timeout_seconds() -> u64 {
    600
}

fn default_repetitions() -> u64 {
    1
}

pub(super) fn validate_manifest(manifest: &Manifest) -> Result<(), String> {
    use std::collections::HashSet;

    if !manifest.thresholds.noticeable_pct.is_finite()
        || !manifest.thresholds.critical_pct.is_finite()
        || manifest.thresholds.noticeable_pct < 0.0
        || manifest.thresholds.critical_pct <= manifest.thresholds.noticeable_pct
    {
        return Err("thresholds must be finite with 0 <= noticeable_pct < critical_pct".into());
    }
    let mut registered_markers = HashSet::new();
    for marker in &manifest.markers {
        if !registered_markers.insert(*marker) {
            return Err(format!("duplicate marker registration {:?}", marker));
        }
    }
    let mut registered_metrics = HashSet::new();
    for metric in &manifest.metrics {
        if !registered_metrics.insert(metric.id) {
            return Err(format!("duplicate metric definition {}", metric.id.id()));
        }
        let valid_source = match metric.id {
            MetricId::SystemProcessCpuUserNs
            | MetricId::SystemProcessCpuSystemNs
            | MetricId::SystemProcessStartToFirstRenderNs => {
                metric.unit == "ns"
                    && metric.source == "system"
                    && metric.capability == "host_process"
                    && metric.direction == "lower"
            }
            MetricId::SystemProcessCpuUtilizationPct | MetricId::SystemGpuUtilizationPct => {
                metric.unit == "%"
                    && metric.source == "system"
                    && metric.capability == "system_telemetry"
                    && metric.direction == "informational"
            }
            _ => {
                metric.unit == "ns"
                    && matches!(metric.source.as_str(), "frame" | "marker")
                    && metric.capability == "host_cpu"
                    && MetricDirection::parse(&metric.direction).is_some()
            }
        };
        if metric.aggregation != "distribution" || !valid_source {
            return Err(format!(
                "metric {} has unsupported unit/aggregation/direction/source/capability metadata",
                metric.id.id()
            ));
        }
        let is_marker = metric.id.id().starts_with("marker.");
        if is_marker != (metric.source == "marker") {
            return Err(format!(
                "metric {} has a source inconsistent with its ID",
                metric.id.id()
            ));
        }
    }
    let mut target_ids = HashSet::new();
    let mut package_names = HashSet::new();
    let mut runnable_ids = HashSet::new();
    for target in &manifest.targets {
        if !is_canonical_id(&target.id) || target.package.trim().is_empty() {
            return Err(format!(
                "target ID {:?} or package name is invalid",
                target.id
            ));
        }
        if !target_ids.insert(&target.id) {
            return Err(format!("duplicate target ID {:?}", target.id));
        }
        if !package_names.insert(&target.package) {
            return Err(format!(
                "workspace package {:?} is classified more than once",
                target.package
            ));
        }
        for binary in target.binary.iter().chain(target.other_binaries.iter()) {
            if binary.trim().is_empty()
                || !runnable_ids.insert((target.package.as_str(), binary.as_str()))
            {
                return Err(format!(
                    "runnable target names must be non-empty and unique: {}/{}",
                    target.package, binary
                ));
            }
        }
    }
    let mut scenario_ids = HashSet::new();
    for scenario in &manifest.scenarios {
        if !is_canonical_id(&scenario.id) || !is_canonical_id(&scenario.target) {
            return Err(format!(
                "scenario ID/target must be canonical lowercase IDs: {:?}",
                scenario.id
            ));
        }
        if !scenario_ids.insert(scenario.id.clone()) {
            return Err(format!("duplicate scenario ID {:?}", scenario.id));
        }
        let Some(target) = manifest.targets.iter().find(|t| t.id == scenario.target) else {
            return Err(format!(
                "scenario {:?} references unknown target {:?}",
                scenario.id, scenario.target
            ));
        };
        if target.kind != TargetKind::App && target.kind != TargetKind::Microbenchmark {
            return Err(format!(
                "scenario {:?} belongs to non-runnable target {:?}",
                scenario.id, target.id
            ));
        }
        if scenario.description.trim().is_empty() {
            return Err(format!(
                "scenario {:?} requires a non-empty description",
                scenario.id
            ));
        }
        validate_target_parameters(&scenario.target_parameters)
            .map_err(|error| format!("scenario {:?}: {error}", scenario.id))?;
        if scenario.sample_frames == 0 || scenario.repetitions == 0 {
            return Err(format!(
                "scenario {:?} must request positive samples and repetitions",
                scenario.id
            ));
        }
        if scenario.pacing_hz == 0 || scenario.timeout_seconds == 0 {
            return Err(format!(
                "scenario {:?} must request positive pacing_hz and timeout_seconds",
                scenario.id
            ));
        }
        if let Some(ramp) = &scenario.resize_ramp {
            if ramp.from.0 == 0
                || ramp.from.1 == 0
                || ramp.to.0 == 0
                || ramp.to.1 == 0
                || !ramp.duration_secs.is_finite()
                || ramp.duration_secs <= 0.0
            {
                return Err(format!(
                    "scenario {:?} has an invalid resize_ramp trajectory",
                    scenario.id
                ));
            }
        }
        let mut required_metadata = HashSet::new();
        for name in &scenario.required_metadata {
            if name.trim().is_empty() || name.contains('\0') || !required_metadata.insert(name) {
                return Err(format!(
                    "scenario {:?} has an invalid or duplicate required metadata name",
                    scenario.id
                ));
            }
        }
        let mut action_names = HashSet::new();
        for action in &scenario.required_actions {
            if action.is_empty() || action.len() > 128 || !action_names.insert(action) {
                return Err(format!(
                    "scenario {:?} required_actions must contain unique names of 1..=128 bytes",
                    scenario.id
                ));
            }
        }
        let mut demanded_markers = HashSet::new();
        for marker in &scenario.demanded_markers {
            if !registered_markers.contains(marker) || !demanded_markers.insert(marker) {
                return Err(format!(
                    "scenario {:?} demands an unregistered or duplicate marker {:?}",
                    scenario.id, marker
                ));
            }
        }
        let mut demanded_metrics = HashSet::new();
        for metric in &scenario.demanded_metrics {
            if !registered_metrics.contains(metric) {
                return Err(format!(
                    "scenario {:?} demands undefined metric {}",
                    scenario.id,
                    metric.id()
                ));
            }
            if !demanded_metrics.insert(*metric) {
                return Err(format!(
                    "scenario {:?} repeats demanded metric {}",
                    scenario.id,
                    metric.id()
                ));
            }
            if matches!(
                metric,
                MetricId::MarkerTextCache
                    | MetricId::MarkerLayoutResolve
                    | MetricId::MarkerRasterBatch
                    | MetricId::MarkerGpuUpload
                    | MetricId::MarkerEventDispatch
            ) {
                let marker_id = metric.id().strip_prefix("marker.").unwrap();
                if !scenario
                    .demanded_markers
                    .iter()
                    .any(|m| m.id() == marker_id)
                {
                    return Err(format!(
                        "scenario {:?} demands {} without demanding its marker",
                        scenario.id,
                        metric.id()
                    ));
                }
            }
        }
        if !matches!(
            scenario.primary_metric.statistic.as_str(),
            "mean" | "p50" | "p95" | "p99" | "max"
        ) {
            return Err(format!(
                "scenario {:?} uses unsupported primary statistic {:?}",
                scenario.id, scenario.primary_metric.statistic
            ));
        }
        let primary_is_demanded = demanded_metrics.contains(&scenario.primary_metric.metric)
            || scenario
                .primary_metric
                .metric
                .id()
                .strip_prefix("marker.")
                .is_some_and(|marker_id| {
                    scenario
                        .demanded_markers
                        .iter()
                        .any(|marker| marker.id() == marker_id)
                });
        if !primary_is_demanded {
            return Err(format!(
                "scenario {:?} primary metric {} must be demanded",
                scenario.id,
                scenario.primary_metric.metric.id()
            ));
        }
        let mut retained_metrics = HashSet::new();
        for series in &scenario.timeseries {
            let metric_is_demanded = demanded_metrics.contains(&series.metric)
                || series
                    .metric
                    .id()
                    .strip_prefix("marker.")
                    .is_some_and(|marker_id| {
                        scenario
                            .demanded_markers
                            .iter()
                            .any(|marker| marker.id() == marker_id)
                    });
            if !metric_is_demanded {
                return Err(format!(
                    "scenario {:?} retains undeclared metric {}",
                    scenario.id,
                    series.metric.id()
                ));
            }
            if series.every_frames == 0 || series.max_points == 0 {
                return Err(format!(
                    "scenario {:?} timeseries {} requires positive every_frames and max_points",
                    scenario.id,
                    series.metric.id()
                ));
            }
            let maximum_possible =
                (scenario.sample_frames / series.every_frames).min(usize::MAX as u64) as usize;
            if series.max_points > maximum_possible {
                return Err(format!(
                    "scenario {:?} timeseries {} max_points {} exceeds the sampled window bound {}",
                    scenario.id,
                    series.metric.id(),
                    series.max_points,
                    maximum_possible
                ));
            }
            if !retained_metrics.insert(series.metric) {
                return Err(format!(
                    "scenario {:?} repeats timeseries metric {}",
                    scenario.id,
                    series.metric.id()
                ));
            }
        }
        for metric in demanded_metrics.iter().copied().chain(
            scenario
                .demanded_markers
                .iter()
                .map(|marker| MetricId::parse(&format!("marker.{}", marker.id())).unwrap()),
        ) {
            if metric.requires_timeseries() && !retained_metrics.contains(&metric) {
                return Err(format!(
                    "scenario {:?} demands {} but has no bounded timeseries declaration",
                    scenario.id,
                    metric.id()
                ));
            }
        }
        if scenario.size_ladder.iter().any(|size| *size == 0)
            || scenario
                .size_ladder
                .windows(2)
                .any(|pair| pair[0] >= pair[1])
        {
            return Err(format!(
                "scenario {:?} size_ladder values must be positive and strictly increasing",
                scenario.id
            ));
        }
    }
    let mut report_ids = HashSet::new();
    for report in &manifest.reports {
        if !is_canonical_id(&report.id)
            || report.title.trim().is_empty()
            || report.scenarios.is_empty()
            || !report_ids.insert(&report.id)
        {
            return Err(format!(
                "invalid or duplicate report definition {:?}",
                report.id
            ));
        }
        if !matches!(
            report.group_by.as_str(),
            "scenario" | "scenario_size" | "scenario_cohort"
        ) {
            return Err(format!(
                "report {:?} has unsupported group_by {:?}",
                report.id, report.group_by
            ));
        }
        if report.percentiles.is_empty() || report.percentiles.iter().any(|value| *value > 100) {
            return Err(format!(
                "report {:?} percentiles must be in 0..=100",
                report.id
            ));
        }
        for scenario in &report.scenarios {
            if !scenario_ids.contains(scenario) {
                return Err(format!(
                    "report {:?} references unknown scenario {:?}",
                    report.id, scenario
                ));
            }
        }
        for metric in &report.frame_metrics {
            if MetricId::parse(metric).is_none_or(|metric| {
                !matches!(
                    metric,
                    MetricId::FrameTotalNs
                        | MetricId::FrameReactivityNs
                        | MetricId::FrameLayoutNs
                        | MetricId::FrameSpatialNs
                        | MetricId::FrameCompileNs
                        | MetricId::FrameRasterNs
                        | MetricId::FramePresentNs
                        | MetricId::FramePresentIntervalNs
                ) || !registered_metrics.contains(&metric)
            }) {
                return Err(format!(
                    "report {:?} references undefined/non-frame metric {:?}",
                    report.id, metric
                ));
            }
        }
    }
    Ok(())
}

pub(super) fn load_manifest(source: &str) -> Result<Manifest, String> {
    let manifest: Manifest =
        ron::from_str(source).map_err(|error| format!("invalid benchmark config: {error}"))?;
    if manifest.schema_version != 3 {
        return Err(format!(
            "unsupported benchmark config schema {}; expected 3 (migrate the schema-1/2 scenario catalog and declare primary metrics)",
            manifest.schema_version
        ));
    }
    validate_manifest(&manifest)?;
    Ok(manifest)
}

pub(super) fn is_canonical_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id.split('.').all(|segment| {
            let mut bytes = segment.bytes();
            let starts_alphanumeric = bytes
                .next()
                .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit());
            starts_alphanumeric
                && segment.bytes().all(|byte| {
                    byte.is_ascii_lowercase()
                        || byte.is_ascii_digit()
                        || matches!(byte, b'_' | b'-')
                })
                && segment
                    .bytes()
                    .last()
                    .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}

pub(super) fn validate_target_parameters(
    parameters: &BTreeMap<String, ParameterValue>,
) -> Result<(), String> {
    for (name, value) in parameters {
        let mut bytes = name.bytes();
        let valid_name = bytes.next().is_some_and(|byte| byte.is_ascii_lowercase())
            && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
        if !valid_name || name.len() > 128 {
            return Err(format!(
                "invalid target parameter name {name:?}; use lowercase snake_case"
            ));
        }
        match value {
            ParameterValue::String(value) if value.len() > 4096 || value.contains('\0') => {
                return Err(format!(
                    "invalid string value for target parameter {name:?}"
                ));
            }
            ParameterValue::F64(value) if !value.is_finite() => {
                return Err(format!("target parameter {name:?} must be finite"));
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &str = include_str!("../../../benchmark.ron");

    #[test]
    fn repository_catalog_parses_and_validates_as_schema_three() {
        let manifest = load_manifest(CATALOG).unwrap();
        assert_eq!(manifest.schema_version, 3);
    }

    #[test]
    fn config_rejects_unknown_marker_metric_and_capability_ids() {
        let unknown_marker = CATALOG.replacen("\"text_cache\"", "\"unknown_marker\"", 1);
        assert!(ron::from_str::<Manifest>(&unknown_marker).is_err());

        let unknown_metric = CATALOG.replacen("\"frame.total_ns\"", "\"frame.unknown_ns\"", 1);
        assert!(ron::from_str::<Manifest>(&unknown_metric).is_err());

        let unknown_capability =
            CATALOG.replacen("capability: \"host_cpu\"", "capability: \"gpu_clock\"", 1);
        let manifest: Manifest = ron::from_str(&unknown_capability).unwrap();
        assert!(
            validate_manifest(&manifest)
                .unwrap_err()
                .contains("capability")
        );
    }

    #[test]
    fn metric_registry_accepts_directional_and_informational_metrics() {
        for direction in ["higher", "informational"] {
            let catalog = CATALOG.replacen(
                "direction: \"lower\"",
                &format!("direction: \"{direction}\""),
                1,
            );
            let manifest: Manifest = ron::from_str(&catalog).unwrap();
            assert!(validate_manifest(&manifest).is_ok());
        }
        let invalid = CATALOG.replacen("direction: \"lower\"", "direction: \"faster\"", 1);
        let manifest: Manifest = ron::from_str(&invalid).unwrap();
        assert!(
            validate_manifest(&manifest)
                .unwrap_err()
                .contains("direction")
        );
    }

    #[test]
    fn config_rejects_invalid_thresholds_and_duplicate_markers() {
        let invalid_threshold = CATALOG.replace("critical_pct: 5.0", "critical_pct: -1.0");
        let manifest: Manifest = ron::from_str(&invalid_threshold).unwrap();
        assert!(
            validate_manifest(&manifest)
                .unwrap_err()
                .contains("thresholds")
        );

        let duplicate_marker = CATALOG.replace("\"event_dispatch\",", "\"text_cache\",");
        let manifest: Manifest = ron::from_str(&duplicate_marker).unwrap();
        assert!(
            validate_manifest(&manifest)
                .unwrap_err()
                .contains("duplicate marker")
        );
    }

    #[test]
    fn primary_metric_must_be_demanded_and_use_supported_statistic() {
        let wrong_stat = CATALOG.replacen("statistic: \"p50\"", "statistic: \"p100\"", 1);
        let manifest: Manifest = ron::from_str(&wrong_stat).unwrap();
        assert!(
            validate_manifest(&manifest)
                .unwrap_err()
                .contains("unsupported primary statistic")
        );

        let wrong_metric = CATALOG.replacen(
            "primary_metric: (metric: \"frame.total_ns\", statistic: \"p50\")",
            "primary_metric: (metric: \"marker.layout_resolve\", statistic: \"p50\")",
            1,
        );
        let manifest: Manifest = ron::from_str(&wrong_metric).unwrap();
        assert!(
            validate_manifest(&manifest)
                .unwrap_err()
                .contains("primary metric")
        );
    }

    #[test]
    fn config_bounds_and_requires_timeseries_for_demanded_metrics() {
        let excessive_points = CATALOG.replacen(
            "metric: \"frame.total_ns\", every_frames: 1, max_points: 600",
            "metric: \"frame.total_ns\", every_frames: 1, max_points: 601",
            1,
        );
        let manifest: Manifest = ron::from_str(&excessive_points).unwrap();
        assert!(
            validate_manifest(&manifest)
                .unwrap_err()
                .contains("exceeds the sampled window bound")
        );

        let missing_series = CATALOG.replacen(
            "                        (metric: \"frame.total_ns\", every_frames: 1, max_points: 600),\n",
            "",
            1,
        );
        let manifest: Manifest = ron::from_str(&missing_series).unwrap();
        assert!(
            validate_manifest(&manifest)
                .unwrap_err()
                .contains("no bounded timeseries declaration")
        );
    }

    #[test]
    fn schema_one_gets_a_migration_error_before_current_schema_validation() {
        let old_shape = "(schema_version: 1, target: [])";
        assert!(
            load_manifest(old_shape)
                .err()
                .unwrap()
                .contains("migrate the schema-1")
        );
    }
}
