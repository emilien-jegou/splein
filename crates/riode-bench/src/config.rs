//! RON manifest model and defaults for the benchmark CLI.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize)]
pub(crate) struct Manifest {
    #[serde(default)]
    pub(crate) schema_version: u32,
    #[serde(default)]
    pub(crate) thresholds: Thresholds,
    #[serde(default)]
    pub(crate) markers: Vec<Marker>,
    #[serde(skip)]
    pub(crate) metrics: Vec<MetricDefinition>,
    #[serde(default)]
    pub(crate) capture_profiles: Vec<CaptureProfile>,
    #[serde(default)]
    pub(crate) reports: Vec<Report>,
    #[serde(skip)]
    pub(crate) targets: Vec<Target>,
    #[serde(default)]
    pub(crate) scenarios: Vec<Scenario>,
    #[serde(default)]
    pub(crate) imports: Vec<String>,
    #[serde(default)]
    pub(crate) namespace: String,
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

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Default)]
pub(crate) enum MetricDirection {
    #[default]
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

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all(serialize = "snake_case", deserialize = "PascalCase"))]
pub(crate) enum Marker {
    TextCache,
    ReactiveUpdate,
    LayoutResolve,
    TickerAdvance,
    PostLayout,
    RasterBatch,
    GlyphRaster,
    GpuUpload,
    EventDispatch,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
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
    #[serde(rename = "frame.scene_build_ns")]
    FrameSceneBuildNs,
    #[serde(rename = "frame.upload_cpu_ns")]
    FrameUploadCpuNs,
    #[serde(rename = "frame.encode_submit_cpu_ns")]
    FrameEncodeSubmitCpuNs,
    #[serde(rename = "frame.compose_cpu_ns")]
    FrameComposeCpuNs,
    #[serde(rename = "frame.gpu_scene_ns")]
    FrameGpuSceneNs,
    #[serde(rename = "frame.gpu_layer_ns")]
    FrameGpuLayerNs,
    #[serde(rename = "frame.gpu_chain_ns")]
    FrameGpuChainNs,
    #[serde(rename = "frame.gpu_composite_ns")]
    FrameGpuCompositeNs,
    #[serde(rename = "frame.gpu_restore_ns")]
    FrameGpuRestoreNs,
    #[serde(rename = "frame.gpu_backdrop_ns")]
    FrameGpuBackdropNs,
    #[serde(rename = "frame.gpu_overlay_ns")]
    FrameGpuOverlayNs,
    #[serde(rename = "frame.gpu_blit_ns")]
    FrameGpuBlitNs,
    #[serde(rename = "marker.text_cache")]
    MarkerTextCache,
    #[serde(rename = "marker.reactive_update")]
    MarkerReactiveUpdate,
    #[serde(rename = "marker.layout_resolve")]
    MarkerLayoutResolve,
    #[serde(rename = "marker.ticker_advance")]
    MarkerTickerAdvance,
    #[serde(rename = "marker.post_layout")]
    MarkerPostLayout,
    #[serde(rename = "marker.raster_batch")]
    MarkerRasterBatch,
    #[serde(rename = "marker.glyph_raster")]
    MarkerGlyphRaster,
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
    #[serde(rename = "system.startup_logging_ns")]
    SystemStartupLoggingNs,
    #[serde(rename = "system.startup_window_ns")]
    SystemStartupWindowNs,
    #[serde(rename = "system.startup_ui_build_ns")]
    SystemStartupUiBuildNs,
    #[serde(rename = "system.startup_backend_ns")]
    SystemStartupBackendNs,
    #[serde(rename = "system.startup_hot_reload_ns")]
    SystemStartupHotReloadNs,
    #[serde(rename = "system.startup_wgpu_instance_surface_ns")]
    SystemStartupWgpuInstanceSurfaceNs,
    #[serde(rename = "system.startup_adapter_selection_ns")]
    SystemStartupAdapterSelectionNs,
    #[serde(rename = "system.startup_device_request_ns")]
    SystemStartupDeviceRequestNs,
    #[serde(rename = "system.startup_surface_setup_ns")]
    SystemStartupSurfaceSetupNs,
    #[serde(rename = "system.startup_renderer_pipelines_ns")]
    SystemStartupRendererPipelinesNs,
    #[serde(rename = "system.startup_renderer_resources_ns")]
    SystemStartupRendererResourcesNs,
    #[serde(rename = "system.startup_renderer_pipelines_gpu_bytes")]
    SystemStartupRendererPipelinesGpuBytes,
    #[serde(rename = "system.startup_renderer_resources_gpu_bytes")]
    SystemStartupRendererResourcesGpuBytes,
    #[serde(rename = "system.process_gpu_bytes")]
    SystemProcessGpuBytes,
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
            "frame.scene_build_ns" => Self::FrameSceneBuildNs,
            "frame.upload_cpu_ns" => Self::FrameUploadCpuNs,
            "frame.encode_submit_cpu_ns" => Self::FrameEncodeSubmitCpuNs,
            "frame.compose_cpu_ns" => Self::FrameComposeCpuNs,
            "frame.gpu_scene_ns" => Self::FrameGpuSceneNs,
            "frame.gpu_layer_ns" => Self::FrameGpuLayerNs,
            "frame.gpu_chain_ns" => Self::FrameGpuChainNs,
            "frame.gpu_composite_ns" => Self::FrameGpuCompositeNs,
            "frame.gpu_restore_ns" => Self::FrameGpuRestoreNs,
            "frame.gpu_backdrop_ns" => Self::FrameGpuBackdropNs,
            "frame.gpu_overlay_ns" => Self::FrameGpuOverlayNs,
            "frame.gpu_blit_ns" => Self::FrameGpuBlitNs,
            "marker.text_cache" => Self::MarkerTextCache,
            "marker.reactive_update" => Self::MarkerReactiveUpdate,
            "marker.layout_resolve" => Self::MarkerLayoutResolve,
            "marker.ticker_advance" => Self::MarkerTickerAdvance,
            "marker.post_layout" => Self::MarkerPostLayout,
            "marker.raster_batch" => Self::MarkerRasterBatch,
            "marker.glyph_raster" => Self::MarkerGlyphRaster,
            "marker.gpu_upload" => Self::MarkerGpuUpload,
            "marker.event_dispatch" => Self::MarkerEventDispatch,
            "system.process_cpu_user_ns" => Self::SystemProcessCpuUserNs,
            "system.process_cpu_system_ns" => Self::SystemProcessCpuSystemNs,
            "system.process_cpu_utilization_pct" => Self::SystemProcessCpuUtilizationPct,
            "system.process_start_to_first_render_ns" => Self::SystemProcessStartToFirstRenderNs,
            "system.startup_logging_ns" => Self::SystemStartupLoggingNs,
            "system.startup_window_ns" => Self::SystemStartupWindowNs,
            "system.startup_ui_build_ns" => Self::SystemStartupUiBuildNs,
            "system.startup_backend_ns" => Self::SystemStartupBackendNs,
            "system.startup_hot_reload_ns" => Self::SystemStartupHotReloadNs,
            "system.startup_wgpu_instance_surface_ns" => Self::SystemStartupWgpuInstanceSurfaceNs,
            "system.startup_adapter_selection_ns" => Self::SystemStartupAdapterSelectionNs,
            "system.startup_device_request_ns" => Self::SystemStartupDeviceRequestNs,
            "system.startup_surface_setup_ns" => Self::SystemStartupSurfaceSetupNs,
            "system.startup_renderer_pipelines_ns" => Self::SystemStartupRendererPipelinesNs,
            "system.startup_renderer_resources_ns" => Self::SystemStartupRendererResourcesNs,
            "system.startup_renderer_pipelines_gpu_bytes" => {
                Self::SystemStartupRendererPipelinesGpuBytes
            }
            "system.startup_renderer_resources_gpu_bytes" => {
                Self::SystemStartupRendererResourcesGpuBytes
            }
            "system.process_gpu_bytes" => Self::SystemProcessGpuBytes,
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
            Self::FrameSceneBuildNs => "frame.scene_build_ns",
            Self::FrameUploadCpuNs => "frame.upload_cpu_ns",
            Self::FrameEncodeSubmitCpuNs => "frame.encode_submit_cpu_ns",
            Self::FrameComposeCpuNs => "frame.compose_cpu_ns",
            Self::FrameGpuSceneNs => "frame.gpu_scene_ns",
            Self::FrameGpuLayerNs => "frame.gpu_layer_ns",
            Self::FrameGpuChainNs => "frame.gpu_chain_ns",
            Self::FrameGpuCompositeNs => "frame.gpu_composite_ns",
            Self::FrameGpuRestoreNs => "frame.gpu_restore_ns",
            Self::FrameGpuBackdropNs => "frame.gpu_backdrop_ns",
            Self::FrameGpuOverlayNs => "frame.gpu_overlay_ns",
            Self::FrameGpuBlitNs => "frame.gpu_blit_ns",
            Self::MarkerTextCache => "marker.text_cache",
            Self::MarkerReactiveUpdate => "marker.reactive_update",
            Self::MarkerLayoutResolve => "marker.layout_resolve",
            Self::MarkerTickerAdvance => "marker.ticker_advance",
            Self::MarkerPostLayout => "marker.post_layout",
            Self::MarkerRasterBatch => "marker.raster_batch",
            Self::MarkerGlyphRaster => "marker.glyph_raster",
            Self::MarkerGpuUpload => "marker.gpu_upload",
            Self::MarkerEventDispatch => "marker.event_dispatch",
            Self::SystemProcessCpuUserNs => "system.process_cpu_user_ns",
            Self::SystemProcessCpuSystemNs => "system.process_cpu_system_ns",
            Self::SystemProcessCpuUtilizationPct => "system.process_cpu_utilization_pct",
            Self::SystemProcessStartToFirstRenderNs => "system.process_start_to_first_render_ns",
            Self::SystemStartupLoggingNs => "system.startup_logging_ns",
            Self::SystemStartupWindowNs => "system.startup_window_ns",
            Self::SystemStartupUiBuildNs => "system.startup_ui_build_ns",
            Self::SystemStartupBackendNs => "system.startup_backend_ns",
            Self::SystemStartupHotReloadNs => "system.startup_hot_reload_ns",
            Self::SystemStartupWgpuInstanceSurfaceNs => "system.startup_wgpu_instance_surface_ns",
            Self::SystemStartupAdapterSelectionNs => "system.startup_adapter_selection_ns",
            Self::SystemStartupDeviceRequestNs => "system.startup_device_request_ns",
            Self::SystemStartupSurfaceSetupNs => "system.startup_surface_setup_ns",
            Self::SystemStartupRendererPipelinesNs => "system.startup_renderer_pipelines_ns",
            Self::SystemStartupRendererResourcesNs => "system.startup_renderer_resources_ns",
            Self::SystemStartupRendererPipelinesGpuBytes => {
                "system.startup_renderer_pipelines_gpu_bytes"
            }
            Self::SystemStartupRendererResourcesGpuBytes => {
                "system.startup_renderer_resources_gpu_bytes"
            }
            Self::SystemProcessGpuBytes => "system.process_gpu_bytes",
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
                | Self::SystemStartupLoggingNs
                | Self::SystemStartupWindowNs
                | Self::SystemStartupUiBuildNs
                | Self::SystemStartupBackendNs
                | Self::SystemStartupHotReloadNs
                | Self::SystemStartupWgpuInstanceSurfaceNs
                | Self::SystemStartupAdapterSelectionNs
                | Self::SystemStartupDeviceRequestNs
                | Self::SystemStartupSurfaceSetupNs
                | Self::SystemStartupRendererPipelinesNs
                | Self::SystemStartupRendererResourcesNs
                | Self::SystemStartupRendererPipelinesGpuBytes
                | Self::SystemStartupRendererResourcesGpuBytes
                | Self::SystemProcessGpuBytes
                | Self::SystemGpuUtilizationPct
        )
    }
}

impl Marker {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::TextCache => "text_cache",
            Self::ReactiveUpdate => "reactive_update",
            Self::LayoutResolve => "layout_resolve",
            Self::TickerAdvance => "ticker_advance",
            Self::PostLayout => "post_layout",
            Self::RasterBatch => "raster_batch",
            Self::GlyphRaster => "glyph_raster",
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
    #[serde(default)]
    pub(crate) overview_metrics: Vec<String>,
    #[serde(default)]
    pub(crate) overview_percentiles: Vec<u8>,
    pub(crate) percentiles: Vec<u8>,
}

#[derive(Clone)]
pub(crate) struct Target {
    pub(crate) id: String,
    pub(crate) package: String,
}

#[derive(Clone, Deserialize)]
pub(crate) struct CaptureProfile {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) extends: Option<String>,
    #[serde(default)]
    pub(crate) frames: Vec<MetricId>,
    #[serde(default)]
    pub(crate) markers: Vec<Marker>,
    #[serde(default)]
    pub(crate) system: Vec<MetricId>,
    #[serde(default = "default_capture_every")]
    pub(crate) every_frames: u64,
}

#[derive(Clone, Deserialize)]
pub(crate) struct Scenario {
    pub(crate) id: String,
    #[serde(skip)]
    pub(crate) namespace: Option<String>,
    pub(crate) target: String,
    pub(crate) description: String,
    #[serde(default)]
    pub(crate) tags: Vec<String>,
    pub(crate) capture: String,
    pub(crate) primary_metric: PrimaryMetric,
    pub(crate) warmup_frames: u64,
    pub(crate) sample_frames: u64,
    pub(crate) pacing_hz: u32,
    #[serde(default = "default_repetitions")]
    pub(crate) repetitions: u64,
    #[serde(default = "default_timeout_seconds")]
    pub(crate) timeout_seconds: u64,
    #[serde(skip)]
    pub(crate) demanded_markers: Vec<Marker>,
    #[serde(skip)]
    pub(crate) demanded_metrics: Vec<MetricId>,
    #[serde(skip)]
    pub(crate) timeseries: Vec<TimeseriesDeclaration>,
    #[serde(default)]
    pub(crate) required_metadata: Vec<String>,
    #[serde(default)]
    pub(crate) required_actions: Vec<String>,
    /// Named workload dimensions. Every Cartesian combination creates a run.
    #[serde(default)]
    pub(crate) parameters: BTreeMap<String, Vec<ParameterValue>>,
    #[serde(default)]
    pub(crate) resize_ramp: Option<ResizeRamp>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct PrimaryMetric {
    pub(crate) metric: MetricId,
    pub(crate) statistic: Statistic,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(crate) enum Statistic {
    Mean,
    P50,
    P95,
    P99,
    Max,
}

impl Statistic {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Mean => "mean",
            Self::P50 => "p50",
            Self::P95 => "p95",
            Self::P99 => "p99",
            Self::Max => "max",
        }
    }
}

impl std::fmt::Display for Statistic {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str((*self).as_str())
    }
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

pub(crate) fn parameter_combinations(
    dimensions: &BTreeMap<String, Vec<ParameterValue>>,
) -> Vec<BTreeMap<String, ParameterValue>> {
    dimensions
        .iter()
        .fold(vec![BTreeMap::new()], |combinations, (name, values)| {
            combinations
                .into_iter()
                .flat_map(|combination| {
                    values.iter().cloned().map(move |value| {
                        let mut expanded = combination.clone();
                        expanded.insert(name.clone(), value);
                        expanded
                    })
                })
                .collect()
        })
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
    pub(crate) tags: Vec<String>,
    pub(crate) required_metadata: Vec<String>,
    pub(crate) required_actions: Vec<String>,
    pub(crate) demanded_markers: Vec<String>,
    pub(crate) demanded_metrics: Vec<String>,
    pub(crate) timeseries: Vec<TimeseriesDeclaration>,
    pub(crate) scenario_parameters: BTreeMap<String, ParameterValue>,
    pub(crate) warmup_frames: u64,
    pub(crate) sample_frames: u64,
    pub(crate) pacing_hz: u32,
    pub(crate) repetitions: u64,
    pub(crate) repetition_index: u64,
    pub(crate) run_group_id: String,
    pub(crate) timeout_seconds: u64,
    pub(crate) target_environment: BTreeMap<String, String>,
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

fn default_capture_every() -> u64 {
    1
}

pub(crate) fn validate_manifest(manifest: &Manifest) -> Result<(), String> {
    if !manifest.thresholds.noticeable_pct.is_finite()
        || !manifest.thresholds.critical_pct.is_finite()
        || manifest.thresholds.noticeable_pct < 0.0
        || manifest.thresholds.critical_pct <= manifest.thresholds.noticeable_pct
    {
        return Err("thresholds must be finite with 0 <= noticeable_pct < critical_pct".into());
    }
    let (registered_markers, registered_metrics) = validate_metrics(manifest)?;
    let scenario_ids = validate_scenarios(manifest, &registered_markers, &registered_metrics)?;
    validate_reports(manifest, &scenario_ids, &registered_metrics)?;
    Ok(())
}

fn validate_metrics(
    manifest: &Manifest,
) -> Result<
    (
        std::collections::HashSet<Marker>,
        std::collections::HashSet<MetricId>,
    ),
    String,
> {
    use std::collections::HashSet;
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
            | MetricId::SystemProcessStartToFirstRenderNs
            | MetricId::SystemStartupLoggingNs
            | MetricId::SystemStartupWindowNs
            | MetricId::SystemStartupUiBuildNs
            | MetricId::SystemStartupBackendNs
            | MetricId::SystemStartupWgpuInstanceSurfaceNs
            | MetricId::SystemStartupAdapterSelectionNs
            | MetricId::SystemStartupDeviceRequestNs
            | MetricId::SystemStartupSurfaceSetupNs
            | MetricId::SystemStartupRendererPipelinesNs
            | MetricId::SystemStartupRendererResourcesNs
            | MetricId::SystemStartupHotReloadNs => {
                metric.unit == "ns"
                    && metric.source == "system"
                    && metric.capability == "host_process"
                    && metric.direction == "lower"
            }
            MetricId::SystemProcessGpuBytes
            | MetricId::SystemStartupRendererPipelinesGpuBytes
            | MetricId::SystemStartupRendererResourcesGpuBytes => {
                metric.unit == "B"
                    && metric.source == "system"
                    && metric.capability == "engine_gpu"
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
    Ok((registered_markers, registered_metrics))
}

fn validate_scenarios(
    manifest: &Manifest,
    registered_markers: &std::collections::HashSet<Marker>,
    registered_metrics: &std::collections::HashSet<MetricId>,
) -> Result<std::collections::HashSet<String>, String> {
    let mut scenario_ids = std::collections::HashSet::new();
    for scenario in &manifest.scenarios {
        if !scenario_ids.insert(scenario.id.clone()) {
            return Err(format!("duplicate scenario ID {:?}", scenario.id));
        }
        validate_scenario_basics(scenario)?;
        validate_scenario_requirements(scenario, registered_markers, registered_metrics)?;
    }
    Ok(scenario_ids)
}

fn validate_scenario_basics(scenario: &Scenario) -> Result<(), String> {
    if !is_canonical_id(&scenario.id)
        || scenario.target.trim().is_empty()
        || !scenario
            .target
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(format!(
            "scenario ID or Cargo package name is invalid: {:?}",
            scenario.id
        ));
    }
    if scenario.description.trim().is_empty() {
        return Err(format!(
            "scenario {:?} requires a non-empty description",
            scenario.id
        ));
    }
    for (name, values) in &scenario.parameters {
        for value in values {
            validate_target_parameters(&BTreeMap::from([(name.clone(), value.clone())]))
                .map_err(|error| format!("scenario {:?}: {error}", scenario.id))?;
        }
    }
    if scenario.tags.iter().any(|tag| !is_canonical_id(tag)) {
        return Err(format!(
            "scenario {:?} has an invalid tag; tags must be canonical lowercase IDs",
            scenario.id
        ));
    }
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
    Ok(())
}

fn validate_scenario_requirements(
    scenario: &Scenario,
    registered_markers: &std::collections::HashSet<Marker>,
    registered_metrics: &std::collections::HashSet<MetricId>,
) -> Result<(), String> {
    let demanded_metrics =
        validate_scenario_demands(scenario, registered_markers, registered_metrics)?;
    validate_scenario_series(scenario, &demanded_metrics)
}

fn validate_scenario_demands(
    scenario: &Scenario,
    registered_markers: &std::collections::HashSet<Marker>,
    registered_metrics: &std::collections::HashSet<MetricId>,
) -> Result<std::collections::HashSet<MetricId>, String> {
    use std::collections::HashSet;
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
    Ok(demanded_metrics)
}

fn validate_scenario_series(
    scenario: &Scenario,
    demanded_metrics: &std::collections::HashSet<MetricId>,
) -> Result<(), String> {
    use std::collections::HashSet;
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
        let sampled = scenario.sample_frames / series.every_frames;
        let maximum_possible = usize::try_from(sampled).unwrap_or(usize::MAX);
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
    for (name, values) in &scenario.parameters {
        if values.is_empty()
            || values
                .iter()
                .any(|value| values.iter().filter(|other| *other == value).count() > 1)
        {
            return Err(format!(
                "scenario {:?} parameter {name:?} must have non-empty unique values",
                scenario.id
            ));
        }
    }
    Ok(())
}

fn validate_reports(
    manifest: &Manifest,
    scenario_ids: &std::collections::HashSet<String>,
    registered_metrics: &std::collections::HashSet<MetricId>,
) -> Result<(), String> {
    use std::collections::HashSet;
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
            "scenario" | "scenario_parameters" | "scenario_cohort"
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
                        | MetricId::FrameSceneBuildNs
                        | MetricId::FrameUploadCpuNs
                        | MetricId::FrameEncodeSubmitCpuNs
                        | MetricId::FrameComposeCpuNs
                ) || !registered_metrics.contains(&metric)
            }) {
                return Err(format!(
                    "report {:?} references undefined/non-frame metric {:?}",
                    report.id, metric
                ));
            }
        }
        for metric in &report.overview_metrics {
            if !report.frame_metrics.contains(metric)
                && !report
                    .counter_prefixes
                    .iter()
                    .any(|prefix| metric.starts_with(prefix))
            {
                return Err(format!(
                    "report {:?} overview metric {:?} must be declared as a frame metric or match a counter prefix",
                    report.id, metric
                ));
            }
        }
        if report
            .overview_percentiles
            .iter()
            .any(|percentile| !report.percentiles.contains(percentile))
        {
            return Err(format!(
                "report {:?} overview percentiles must be included in percentiles",
                report.id
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn load_manifest(source: &str) -> Result<Manifest, String> {
    let manifest: Manifest =
        ron::from_str(source).map_err(|error| format!("invalid benchmark config: {error}"))?;
    if !manifest.imports.is_empty() {
        return Err("manifest imports require loading from a file path".into());
    }
    finish_manifest(manifest)
}

pub(crate) fn load_manifest_file(path: &std::path::Path) -> Result<Manifest, String> {
    let mut manifest =
        load_manifest_tree(path, &mut Vec::new(), &mut std::collections::HashSet::new())?;
    manifest.imports.clear();
    finish_manifest(manifest)
}

pub(crate) fn manifest_source_files(
    path: &std::path::Path,
) -> Result<Vec<std::path::PathBuf>, String> {
    fn collect(
        path: &std::path::Path,
        stack: &mut Vec<std::path::PathBuf>,
        files: &mut std::collections::BTreeSet<std::path::PathBuf>,
    ) -> Result<(), String> {
        let absolute = std::fs::canonicalize(path)
            .map_err(|error| format!("cannot resolve manifest {}: {error}", path.display()))?;
        if stack.contains(&absolute) {
            return Err(format!("manifest import cycle includes {}", path.display()));
        }
        stack.push(absolute.clone());
        files.insert(absolute.clone());
        let source = std::fs::read_to_string(&absolute)
            .map_err(|error| format!("cannot read manifest {}: {error}", absolute.display()))?;
        let manifest: Manifest = ron::from_str(&source)
            .map_err(|error| format!("invalid benchmark config {}: {error}", absolute.display()))?;
        let base = absolute
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."));
        for pattern in manifest.imports {
            if std::path::Path::new(&pattern).is_absolute()
                || std::path::Path::new(&pattern)
                    .components()
                    .any(|component| component == std::path::Component::ParentDir)
            {
                return Err(format!(
                    "manifest import must stay within its directory: {pattern:?}"
                ));
            }
            let matches = expand_manifest_import(base, &pattern)?;
            if matches.is_empty() {
                return Err(format!("manifest import {pattern:?} matched no files"));
            }
            for imported in matches {
                collect(&imported, stack, files)?;
            }
        }
        stack.pop();
        Ok(())
    }

    let mut files = std::collections::BTreeSet::new();
    collect(path, &mut Vec::new(), &mut files)?;
    Ok(files.into_iter().collect())
}

fn load_manifest_tree(
    path: &std::path::Path,
    stack: &mut Vec<std::path::PathBuf>,
    loaded: &mut std::collections::HashSet<std::path::PathBuf>,
) -> Result<Manifest, String> {
    let absolute = std::fs::canonicalize(path)
        .map_err(|error| format!("cannot resolve manifest {}: {error}", path.display()))?;
    if stack.contains(&absolute) {
        return Err(format!("manifest import cycle includes {}", path.display()));
    }
    if !loaded.insert(absolute.clone()) {
        return Err(format!(
            "manifest file imported more than once: {}",
            path.display()
        ));
    }
    stack.push(absolute.clone());
    let source = std::fs::read_to_string(&absolute)
        .map_err(|error| format!("cannot read manifest {}: {error}", absolute.display()))?;
    let mut manifest: Manifest = ron::from_str(&source)
        .map_err(|error| format!("invalid benchmark config {}: {error}", absolute.display()))?;
    let imports = std::mem::take(&mut manifest.imports);
    let namespace = std::mem::take(&mut manifest.namespace);
    if !namespace.is_empty() && !imports.is_empty() {
        return Err(format!(
            "namespaced definition file {} may not import other files",
            absolute.display()
        ));
    }
    let base = absolute
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));
    for pattern in imports {
        if std::path::Path::new(&pattern).is_absolute()
            || std::path::Path::new(&pattern)
                .components()
                .any(|component| component == std::path::Component::ParentDir)
        {
            return Err(format!(
                "manifest import must stay within its directory: {pattern:?}"
            ));
        }
        let matches = expand_manifest_import(base, &pattern)?;
        if matches.is_empty() {
            return Err(format!("manifest import {pattern:?} matched no files"));
        }
        for imported_path in matches {
            let imported = load_manifest_tree(&imported_path, stack, loaded)?;
            merge_manifest_fragment(&mut manifest, imported)?;
        }
    }
    if !namespace.is_empty() {
        apply_namespace(&mut manifest, &namespace)?;
    }
    stack.pop();
    Ok(manifest)
}

fn apply_namespace(manifest: &mut Manifest, namespace: &str) -> Result<(), String> {
    if !is_canonical_id(namespace) || namespace.contains('.') {
        return Err(format!(
            "manifest namespace must be one canonical ID segment, got {namespace:?}"
        ));
    }
    let qualify = |id: &str| {
        if id.starts_with("scenario.") {
            format!("{namespace}.{id}")
        } else if id.contains('.') {
            id.to_owned()
        } else {
            format!("{namespace}.{id}")
        }
    };
    for profile in &mut manifest.capture_profiles {
        profile.id = qualify(&profile.id);
        profile.extends = profile.extends.as_deref().map(qualify);
    }
    for scenario in &mut manifest.scenarios {
        scenario.namespace = Some(namespace.to_owned());
        scenario.id = if scenario.id.starts_with("scenario.") {
            format!("{namespace}.{}", scenario.id)
        } else {
            format!("{namespace}.scenario.{}", scenario.id)
        };
        scenario.capture = qualify(&scenario.capture);
    }
    for report in &mut manifest.reports {
        if report.id.contains('.') {
            return Err(format!(
                "report IDs in namespaced definitions must be local IDs, got {:?}",
                report.id
            ));
        }
        report.id = format!("{namespace}.report.{}", report.id);
        for scenario in &mut report.scenarios {
            *scenario = qualify(scenario);
        }
    }
    Ok(())
}

fn merge_manifest_fragment(target: &mut Manifest, mut fragment: Manifest) -> Result<(), String> {
    if fragment.schema_version != 0
        || fragment.thresholds.noticeable_pct != 0.0
        || fragment.thresholds.critical_pct != 0.0
    {
        return Err(
            "imported benchmark definitions may not override root schema, thresholds, or metric defaults"
                .into(),
        );
    }
    target.markers.append(&mut fragment.markers);
    target
        .capture_profiles
        .append(&mut fragment.capture_profiles);
    target.reports.append(&mut fragment.reports);
    target.scenarios.append(&mut fragment.scenarios);
    Ok(())
}

fn expand_manifest_import(
    base: &std::path::Path,
    pattern: &str,
) -> Result<Vec<std::path::PathBuf>, String> {
    fn matches_component(pattern: &str, value: &str) -> bool {
        let (mut p, mut v, mut star, mut retry) = (0, 0, None, 0);
        let p_bytes = pattern.as_bytes();
        let v_bytes = value.as_bytes();
        while v < v_bytes.len() {
            if p < p_bytes.len() && p_bytes[p] == v_bytes[v] {
                p += 1;
                v += 1;
            } else if p < p_bytes.len() && p_bytes[p] == b'*' {
                star = Some(p);
                p += 1;
                retry = v;
            } else if let Some(star_index) = star {
                p = star_index + 1;
                retry += 1;
                v = retry;
            } else {
                return false;
            }
        }
        while p < p_bytes.len() && p_bytes[p] == b'*' {
            p += 1;
        }
        p == p_bytes.len()
    }

    fn walk(
        current: &std::path::Path,
        components: &[String],
        index: usize,
        results: &mut Vec<std::path::PathBuf>,
    ) -> Result<(), String> {
        if index == components.len() {
            if current.is_file() {
                results.push(current.to_path_buf());
            }
            return Ok(());
        }
        if components[index] == "**" {
            walk(current, components, index + 1, results)?;
            for entry in std::fs::read_dir(current)
                .map_err(|error| format!("read import directory {}: {error}", current.display()))?
            {
                let entry = entry.map_err(|error| error.to_string())?;
                if entry.path().is_dir() {
                    walk(&entry.path(), components, index, results)?;
                }
            }
            return Ok(());
        }
        for entry in std::fs::read_dir(current)
            .map_err(|error| format!("read import directory {}: {error}", current.display()))?
        {
            let entry = entry.map_err(|error| error.to_string())?;
            if matches_component(&components[index], &entry.file_name().to_string_lossy()) {
                walk(&entry.path(), components, index + 1, results)?;
            }
        }
        Ok(())
    }

    let components = pattern
        .split('/')
        .filter(|component| !component.is_empty() && *component != ".")
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut matches = Vec::new();
    walk(base, &components, 0, &mut matches)?;
    matches.sort();
    Ok(matches)
}

fn metric_definitions() -> Vec<MetricDefinition> {
    let metrics = all_metric_ids()
        .into_iter()
        .map(|id| {
            let source = id.id().split('.').next().unwrap();
            let (unit, direction, capability) = match id {
                MetricId::SystemProcessCpuUtilizationPct | MetricId::SystemGpuUtilizationPct => {
                    ("%", "informational", "system_telemetry")
                }
                MetricId::SystemProcessCpuUserNs
                | MetricId::SystemProcessCpuSystemNs
                | MetricId::SystemProcessStartToFirstRenderNs
                | MetricId::SystemStartupLoggingNs
                | MetricId::SystemStartupWindowNs
                | MetricId::SystemStartupUiBuildNs
                | MetricId::SystemStartupBackendNs
                | MetricId::SystemStartupWgpuInstanceSurfaceNs
                | MetricId::SystemStartupAdapterSelectionNs
                | MetricId::SystemStartupDeviceRequestNs
                | MetricId::SystemStartupSurfaceSetupNs
                | MetricId::SystemStartupRendererPipelinesNs
                | MetricId::SystemStartupRendererResourcesNs
                | MetricId::SystemStartupHotReloadNs => ("ns", "lower", "host_process"),
                MetricId::SystemProcessGpuBytes
                | MetricId::SystemStartupRendererPipelinesGpuBytes
                | MetricId::SystemStartupRendererResourcesGpuBytes => ("B", "lower", "engine_gpu"),
                _ => ("ns", "lower", "host_cpu"),
            };
            MetricDefinition {
                id,
                unit: unit.into(),
                aggregation: "distribution".into(),
                direction: direction.into(),
                source: source.into(),
                capability: capability.into(),
            }
        })
        .collect();
    metrics
}

fn apply_capture_profiles(manifest: &mut Manifest) -> Result<(), String> {
    for scenario in &mut manifest.scenarios {
        let profile = manifest
            .capture_profiles
            .iter()
            .find(|profile| profile.id == scenario.capture)
            .ok_or_else(|| {
                format!(
                    "scenario {:?} references unknown capture profile {:?}",
                    scenario.id, scenario.capture
                )
            })?;
        scenario.demanded_markers = profile.markers.clone();
        scenario.demanded_metrics = profile
            .frames
            .iter()
            .chain(&profile.system)
            .copied()
            .collect();
        let mut retained = profile.frames.clone();
        retained.extend(
            profile
                .markers
                .iter()
                .filter_map(|marker| MetricId::parse(&format!("marker.{}", marker.id()))),
        );
        scenario.timeseries = retained
            .into_iter()
            .map(|metric| TimeseriesDeclaration {
                metric,
                every_frames: profile.every_frames,
                max_points: usize::try_from(scenario.sample_frames / profile.every_frames)
                    .unwrap_or(usize::MAX),
            })
            .collect();
    }
    Ok(())
}

fn finish_manifest(mut manifest: Manifest) -> Result<Manifest, String> {
    if manifest.schema_version != 6 {
        return Err(format!(
            "unsupported benchmark config schema {}; expected 6 (migrate earlier scenario catalogs)",
            manifest.schema_version
        ));
    }
    manifest.metrics = metric_definitions();
    let mut profile_ids = std::collections::HashSet::new();
    for profile in &manifest.capture_profiles {
        if !is_canonical_id(&profile.id)
            || !profile_ids.insert(profile.id.clone())
            || profile.every_frames == 0
        {
            return Err(format!(
                "invalid or duplicate capture profile {:?}",
                profile.id
            ));
        }
    }
    let unresolved_profiles = manifest.capture_profiles.clone();
    for index in 0..manifest.capture_profiles.len() {
        let mut visiting = std::collections::HashSet::new();
        manifest.capture_profiles[index] =
            resolve_capture_profile(index, &unresolved_profiles, &mut visiting)?;
    }
    apply_capture_profiles(&mut manifest)?;
    let packages = manifest
        .scenarios
        .iter()
        .map(|scenario| scenario.target.clone())
        .collect::<std::collections::BTreeSet<_>>();
    manifest.targets = packages
        .into_iter()
        .map(|package| Target {
            id: package.clone(),
            package,
        })
        .collect();
    validate_manifest(&manifest)?;
    Ok(manifest)
}

fn resolve_capture_profile(
    index: usize,
    profiles: &[CaptureProfile],
    visiting: &mut std::collections::HashSet<usize>,
) -> Result<CaptureProfile, String> {
    if !visiting.insert(index) {
        return Err(format!(
            "capture profile inheritance cycle at {:?}",
            profiles[index].id
        ));
    }
    let mut profile = profiles[index].clone();
    if let Some(parent_id) = &profile.extends {
        let parent_index = profiles
            .iter()
            .position(|candidate| &candidate.id == parent_id)
            .ok_or_else(|| {
                format!(
                    "capture profile {:?} extends unknown profile {:?}",
                    profile.id, parent_id
                )
            })?;
        let parent = resolve_capture_profile(parent_index, profiles, visiting)?;
        profile.frames = parent.frames.into_iter().chain(profile.frames).collect();
        profile.markers = parent.markers.into_iter().chain(profile.markers).collect();
        profile.system = parent.system.into_iter().chain(profile.system).collect();
        if profile.every_frames == default_capture_every() {
            profile.every_frames = parent.every_frames;
        }
        profile.extends = None;
    }
    visiting.remove(&index);
    Ok(profile)
}

fn all_metric_ids() -> Vec<MetricId> {
    use MetricId::*;
    vec![
        FrameTotalNs,
        FrameReactivityNs,
        FrameLayoutNs,
        FrameSpatialNs,
        FrameCompileNs,
        FrameRasterNs,
        FramePresentNs,
        FramePresentIntervalNs,
        FrameSceneBuildNs,
        FrameUploadCpuNs,
        FrameEncodeSubmitCpuNs,
        FrameComposeCpuNs,
        MarkerTextCache,
        MarkerReactiveUpdate,
        MarkerLayoutResolve,
        MarkerTickerAdvance,
        MarkerPostLayout,
        MarkerRasterBatch,
        MarkerGlyphRaster,
        MarkerGpuUpload,
        MarkerEventDispatch,
        SystemProcessCpuUserNs,
        SystemProcessCpuSystemNs,
        SystemProcessCpuUtilizationPct,
        SystemProcessStartToFirstRenderNs,
        SystemStartupLoggingNs,
        SystemStartupWindowNs,
        SystemStartupUiBuildNs,
        SystemStartupBackendNs,
        SystemStartupHotReloadNs,
        SystemStartupWgpuInstanceSurfaceNs,
        SystemStartupAdapterSelectionNs,
        SystemStartupDeviceRequestNs,
        SystemStartupSurfaceSetupNs,
        SystemStartupRendererPipelinesNs,
        SystemStartupRendererResourcesNs,
        SystemStartupRendererPipelinesGpuBytes,
        SystemStartupRendererResourcesGpuBytes,
        SystemProcessGpuBytes,
        SystemGpuUtilizationPct,
    ]
}

pub(crate) fn is_canonical_id(id: &str) -> bool {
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

pub(crate) fn validate_target_parameters(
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

    fn repository_manifest() -> Manifest {
        load_manifest_file(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../bench/benchmark.ron"
        )))
        .unwrap()
    }

    #[test]
    fn repository_catalog_parses_and_validates_as_schema_six() {
        let manifest = repository_manifest();
        assert_eq!(manifest.schema_version, 6);
        let metric = |id| {
            manifest
                .metrics
                .iter()
                .find(|metric| metric.id.id() == id)
                .unwrap()
        };
        let cpu_percent = metric("system.process_cpu_utilization_pct");
        assert_eq!(cpu_percent.unit, "%");
        assert_eq!(cpu_percent.direction, "informational");
        assert_eq!(cpu_percent.capability, "system_telemetry");
        let frame = metric("frame.total_ns");
        assert_eq!(frame.unit, "ns");
        assert_eq!(frame.direction, "lower");
        assert_eq!(frame.capability, "host_cpu");
        for id in [
            "frame.scene_build_ns",
            "frame.upload_cpu_ns",
            "frame.encode_submit_cpu_ns",
            "marker.reactive_update",
            "marker.ticker_advance",
            "marker.post_layout",
            "marker.glyph_raster",
        ] {
            assert!(
                manifest.metrics.iter().any(|metric| metric.id.id() == id),
                "{id}"
            );
        }
        for id in [
            "reactive_update",
            "ticker_advance",
            "post_layout",
            "glyph_raster",
        ] {
            assert!(
                manifest.markers.iter().any(|marker| marker.id() == id),
                "{id}"
            );
        }
        let source_files = manifest_source_files(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../bench/benchmark.ron"
        )))
        .unwrap();
        assert_eq!(source_files.len(), 4);
        for expected in [
            "glass/defs.ron",
            "scroll_demo/defs.ron",
            "startup/defs.ron",
        ] {
            assert!(
                source_files.iter().any(|path| path.ends_with(expected)),
                "{expected}"
            );
        }
        let capture = |id: &str| {
            manifest
                .capture_profiles
                .iter()
                .find(|profile| profile.id == id)
                .unwrap()
        };
        let base = capture("scroll.base");
        let virtual_scroll = capture("scroll.virtual_scroll");
        assert!(virtual_scroll.frames.contains(&MetricId::FrameTotalNs));
        assert!(virtual_scroll
            .frames
            .contains(&MetricId::FramePresentIntervalNs));
        assert!(virtual_scroll.frames.contains(&MetricId::FrameSceneBuildNs));
        assert_eq!(virtual_scroll.system, base.system);
        assert!(capture("scroll.frame_workload")
            .frames
            .contains(&MetricId::FrameTotalNs));
        assert!(!capture("scroll.frame_workload")
            .frames
            .contains(&MetricId::FramePresentIntervalNs));
        let resize_ramp = manifest
            .scenarios
            .iter()
            .find(|scenario| scenario.id == "scroll.scenario.resize_ramp")
            .unwrap();
        assert_eq!(resize_ramp.capture, "scroll.resize_ramp");
        assert_eq!(resize_ramp.primary_metric.metric, MetricId::FrameTotalNs);
        assert!(!resize_ramp
            .demanded_metrics
            .contains(&MetricId::FramePresentIntervalNs));
        assert!(manifest
            .reports
            .iter()
            .any(|report| report.id == "scroll.report.frame_attribution"));
    }

    #[test]
    fn config_rejects_unknown_marker_metric_and_capability_ids() {
        let mut manifest = repository_manifest();
        manifest.metrics[0].capability = "gpu_clock".into();
        assert!(validate_manifest(&manifest)
            .unwrap_err()
            .contains("capability"));
    }

    #[test]
    fn metric_registry_accepts_directional_and_informational_metrics() {
        for direction in ["higher", "informational"] {
            let mut manifest = repository_manifest();
            for metric in manifest
                .metrics
                .iter_mut()
                .filter(|metric| metric.source == "frame")
            {
                metric.direction = direction.into();
            }
            assert!(validate_manifest(&manifest).is_ok());
        }
        let mut manifest = repository_manifest();
        manifest.metrics[0].direction = "faster".into();
        assert!(validate_manifest(&manifest)
            .unwrap_err()
            .contains("direction"));
    }

    #[test]
    fn config_rejects_invalid_thresholds_and_duplicate_markers() {
        let mut manifest = repository_manifest();
        manifest.thresholds.critical_pct = -1.0;
        assert!(validate_manifest(&manifest)
            .unwrap_err()
            .contains("thresholds"));

        let mut manifest = repository_manifest();
        manifest.markers.push(Marker::TextCache);
        assert!(validate_manifest(&manifest)
            .unwrap_err()
            .contains("duplicate marker"));
    }

    #[test]
    fn primary_metric_must_be_demanded_and_use_supported_statistic() {
        assert!(
            ron::from_str::<PrimaryMetric>("(metric: \"frame.total_ns\", statistic: P100)")
                .is_err()
        );

        let mut manifest = repository_manifest();
        manifest.scenarios[0].primary_metric.metric = MetricId::MarkerLayoutResolve;
        assert!(validate_manifest(&manifest)
            .unwrap_err()
            .contains("primary metric"));
    }

    #[test]
    fn config_bounds_and_requires_timeseries_for_demanded_metrics() {
        let mut manifest = repository_manifest();
        for scenario in &manifest.scenarios {
            for series in &scenario.timeseries {
                assert!(series.max_points as u64 <= scenario.sample_frames);
                assert!(series.max_points > 0);
            }
        }
        manifest.scenarios[0].timeseries[0].every_frames = 0;
        assert!(validate_manifest(&manifest)
            .unwrap_err()
            .contains("requires positive every_frames"));
    }

    #[test]
    fn schema_one_gets_a_migration_error_before_current_schema_validation() {
        let old_shape = "(schema_version: 1, target: [])";
        assert!(load_manifest(old_shape)
            .err()
            .unwrap()
            .contains("migrate earlier scenario catalogs"));
    }
}
