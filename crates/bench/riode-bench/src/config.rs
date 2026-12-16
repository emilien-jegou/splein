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
    TextShape,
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
    #[serde(rename = "frame.motion_ns")]
    FrameMotionNs,
    #[serde(rename = "frame.drain_ns")]
    FrameDrainNs,
    #[serde(rename = "frame.input_ns")]
    FrameInputNs,
    #[serde(rename = "frame.overlay_ns")]
    FrameOverlayNs,
    #[serde(rename = "frame.unattributed_ns")]
    FrameUnattributedNs,
    #[serde(rename = "frame.dirtied_nodes")]
    FrameDirtiedNodes,
    #[serde(rename = "frame.reactive_bindings")]
    FrameReactiveBindings,
    #[serde(rename = "frame.paint_bindings")]
    FramePaintBindings,
    #[serde(rename = "frame.damage_nodes")]
    FrameDamageNodes,
    #[serde(rename = "frame.layout_visits")]
    FrameLayoutVisits,
    #[serde(rename = "frame.layout_nodes")]
    FrameLayoutNodes,
    #[serde(rename = "frame.layout_ns")]
    FrameLayoutNs,
    #[serde(rename = "frame.post_layout_ns")]
    FramePostLayoutNs,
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
    // The pacing pair a tail statistic needs: how far past the run's own budget a present landed, and
    // whether it landed past it at all. The second is a 0/1 count, so its mean over a window is the
    // fraction of frames that missed rather than one frame's bad afternoon.
    #[serde(rename = "frame.present_overrun_ns")]
    FramePresentOverrunNs,
    #[serde(rename = "frame.missed_deadline")]
    FrameMissedDeadline,
    // Counts a duration cannot express: input delivery is per event, and the reconciler's limit is a
    // depth rather than a time. Allocations is the frame's own allocation rate, which the resident-byte
    // sampler cannot see.
    #[serde(rename = "frame.input_events")]
    FrameInputEvents,
    #[serde(rename = "frame.reconcile_depth")]
    FrameReconcileDepth,
    // Input latency, in the two halves a person's click is spent in the engine. `input_wait_ns` is
    // time the oldest event this frame dispatched had already waited when the frame took it — the
    // part a slow frame *before* this one caused. `input_latency_ns` is that wait plus this frame
    // whole, which is the click-to-pixels number: the wait because the event sat in the queue, the
    // frame because the frame that dispatched the event is the frame that has to paint it.
    #[serde(rename = "frame.input_wait_ns")]
    FrameInputWaitNs,
    #[serde(rename = "frame.input_latency_ns")]
    FrameInputLatencyNs,
    #[serde(rename = "frame.allocations")]
    FrameAllocations,
    #[serde(rename = "frame.allocated_bytes")]
    FrameAllocatedBytes,
    // Two counts the census has stored since it existed and no scenario could demand: the isolation
    // layers a frame opened, and the chunks it reused from the previous frame.
    #[serde(rename = "frame.layers")]
    FrameLayers,
    #[serde(rename = "frame.cached_chunks")]
    FrameCachedChunks,
    #[serde(rename = "frame.scene_build_ns")]
    FrameSceneBuildNs,
    #[serde(rename = "frame.upload_cpu_ns")]
    FrameUploadCpuNs,
    #[serde(rename = "frame.encode_submit_cpu_ns")]
    FrameEncodeSubmitCpuNs,
    #[serde(rename = "frame.compose_cpu_ns")]
    FrameComposeCpuNs,
    #[serde(rename = "frame.triangles")]
    FrameTriangles,
    #[serde(rename = "frame.passes")]
    FramePasses,
    #[serde(rename = "frame.draw_calls")]
    FrameDrawCalls,
    #[serde(rename = "frame.scene_ops")]
    FrameSceneOps,
    #[serde(rename = "frame.uploaded_bytes")]
    FrameUploadedBytes,
    #[serde(rename = "frame.compositions")]
    FrameCompositions,
    // The batching and caching counters: three numbers the renderer already computed and no report
    // could see. They are the *attribution* half of the work counters — a pass count says the frame
    // did less, these say what stopped doing it.
    #[serde(rename = "frame.merged_draws")]
    FrameMergedDraws,
    #[serde(rename = "frame.culled_draws")]
    FrameCulledDraws,
    #[serde(rename = "frame.replayed_vertices")]
    FrameReplayedVertices,
    // The counterfactual half of the same question: what a bindless lane and an instance lane would
    // each have merged, and the two stages of a frame that belong to the driver — the submit, and the
    // wait for a swapchain image.
    #[serde(rename = "frame.texture_blocked")]
    FrameTextureBlocked,
    #[serde(rename = "frame.instance_blocked")]
    FrameInstanceBlocked,
    #[serde(rename = "frame.submit_cpu_ns")]
    FrameSubmitCpuNs,
    #[serde(rename = "frame.acquire_cpu_ns")]
    FrameAcquireCpuNs,
    // The backend's fixed floor, split into three spans it had no name for. `pre_encode_ns` is the
    // containing span of the frame's own pre-recording work (it contains `scene_build_ns` and
    // `upload_cpu_ns`), `view_ns` and `present_call_ns` are the two calls around it.
    #[serde(rename = "frame.pre_encode_ns")]
    FramePreEncodeNs,
    #[serde(rename = "frame.plan_ns")]
    FramePlanNs,
    #[serde(rename = "frame.view_ns")]
    FrameViewNs,
    #[serde(rename = "frame.present_call_ns")]
    FramePresentCallNs,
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
    #[serde(rename = "marker.text_shape")]
    MarkerTextShape,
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
    // The hardware counters, per frame. These are the suite's most stable numbers and the reason
    // they are worth recording at all: retired instructions, taken branches, elapsed cycles and
    // cache misses are properties of the code that ran, so a busy host and an idle one report nearly
    // the same value where a wall-clock phase moves twenty percent. Per *frame* rather than per
    // window, because a window's length is a property of the scenario rather than of the work.
    //
    // A locked-down kernel turns all four into nothing rather than into a zero — `pmu_status` and
    // `pmu_measurement` carry the sentence, and a report that cannot tell "could not read" from
    // "measured nothing" reads like an optimization win.
    #[serde(rename = "system.pmu_instructions_per_frame")]
    SystemPmuInstructionsPerFrame,
    #[serde(rename = "system.pmu_branches_per_frame")]
    SystemPmuBranchesPerFrame,
    #[serde(rename = "system.pmu_cycles_per_frame")]
    SystemPmuCyclesPerFrame,
    #[serde(rename = "system.pmu_cache_misses_per_frame")]
    SystemPmuCacheMissesPerFrame,
}

impl MetricId {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "frame.total_ns" => Self::FrameTotalNs,
            "frame.reactivity_ns" => Self::FrameReactivityNs,
            "frame.motion_ns" => Self::FrameMotionNs,
            "frame.drain_ns" => Self::FrameDrainNs,
            "frame.input_ns" => Self::FrameInputNs,
            "frame.overlay_ns" => Self::FrameOverlayNs,
            "frame.unattributed_ns" => Self::FrameUnattributedNs,
            "frame.dirtied_nodes" => Self::FrameDirtiedNodes,
            "frame.reactive_bindings" => Self::FrameReactiveBindings,
            "frame.paint_bindings" => Self::FramePaintBindings,
            "frame.damage_nodes" => Self::FrameDamageNodes,
            "frame.layout_visits" => Self::FrameLayoutVisits,
            "frame.layout_nodes" => Self::FrameLayoutNodes,
            "frame.layout_ns" => Self::FrameLayoutNs,
            "frame.post_layout_ns" => Self::FramePostLayoutNs,
            "frame.spatial_ns" => Self::FrameSpatialNs,
            "frame.compile_ns" => Self::FrameCompileNs,
            "frame.raster_ns" => Self::FrameRasterNs,
            "frame.present_ns" => Self::FramePresentNs,
            "frame.present_interval_ns" => Self::FramePresentIntervalNs,
            "frame.present_overrun_ns" => Self::FramePresentOverrunNs,
            "frame.missed_deadline" => Self::FrameMissedDeadline,
            "frame.input_events" => Self::FrameInputEvents,
            "frame.reconcile_depth" => Self::FrameReconcileDepth,
            "frame.input_wait_ns" => Self::FrameInputWaitNs,
            "frame.input_latency_ns" => Self::FrameInputLatencyNs,
            "frame.allocations" => Self::FrameAllocations,
            "frame.allocated_bytes" => Self::FrameAllocatedBytes,
            "frame.layers" => Self::FrameLayers,
            "frame.cached_chunks" => Self::FrameCachedChunks,
            "frame.scene_build_ns" => Self::FrameSceneBuildNs,
            "frame.upload_cpu_ns" => Self::FrameUploadCpuNs,
            "frame.encode_submit_cpu_ns" => Self::FrameEncodeSubmitCpuNs,
            "frame.compose_cpu_ns" => Self::FrameComposeCpuNs,
            "frame.triangles" => Self::FrameTriangles,
            "frame.passes" => Self::FramePasses,
            "frame.draw_calls" => Self::FrameDrawCalls,
            "frame.scene_ops" => Self::FrameSceneOps,
            "frame.uploaded_bytes" => Self::FrameUploadedBytes,
            "frame.compositions" => Self::FrameCompositions,
            "frame.merged_draws" => Self::FrameMergedDraws,
            "frame.culled_draws" => Self::FrameCulledDraws,
            "frame.replayed_vertices" => Self::FrameReplayedVertices,
            "frame.texture_blocked" => Self::FrameTextureBlocked,
            "frame.instance_blocked" => Self::FrameInstanceBlocked,
            "frame.submit_cpu_ns" => Self::FrameSubmitCpuNs,
            "frame.acquire_cpu_ns" => Self::FrameAcquireCpuNs,
            "frame.pre_encode_ns" => Self::FramePreEncodeNs,
            "frame.plan_ns" => Self::FramePlanNs,
            "frame.view_ns" => Self::FrameViewNs,
            "frame.present_call_ns" => Self::FramePresentCallNs,
            "frame.gpu_scene_ns" => Self::FrameGpuSceneNs,
            "frame.gpu_layer_ns" => Self::FrameGpuLayerNs,
            "frame.gpu_chain_ns" => Self::FrameGpuChainNs,
            "frame.gpu_composite_ns" => Self::FrameGpuCompositeNs,
            "frame.gpu_restore_ns" => Self::FrameGpuRestoreNs,
            "frame.gpu_backdrop_ns" => Self::FrameGpuBackdropNs,
            "frame.gpu_overlay_ns" => Self::FrameGpuOverlayNs,
            "frame.gpu_blit_ns" => Self::FrameGpuBlitNs,
            "marker.text_cache" => Self::MarkerTextCache,
            "marker.text_shape" => Self::MarkerTextShape,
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
            "system.pmu_instructions_per_frame" => Self::SystemPmuInstructionsPerFrame,
            "system.pmu_branches_per_frame" => Self::SystemPmuBranchesPerFrame,
            "system.pmu_cycles_per_frame" => Self::SystemPmuCyclesPerFrame,
            "system.pmu_cache_misses_per_frame" => Self::SystemPmuCacheMissesPerFrame,
            _ => return None,
        })
    }

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::FrameTotalNs => "frame.total_ns",
            Self::FrameReactivityNs => "frame.reactivity_ns",
            Self::FrameMotionNs => "frame.motion_ns",
            Self::FrameDrainNs => "frame.drain_ns",
            Self::FrameInputNs => "frame.input_ns",
            Self::FrameOverlayNs => "frame.overlay_ns",
            Self::FrameUnattributedNs => "frame.unattributed_ns",
            Self::FrameDirtiedNodes => "frame.dirtied_nodes",
            Self::FrameReactiveBindings => "frame.reactive_bindings",
            Self::FramePaintBindings => "frame.paint_bindings",
            Self::FrameDamageNodes => "frame.damage_nodes",
            Self::FrameLayoutVisits => "frame.layout_visits",
            Self::FrameLayoutNodes => "frame.layout_nodes",
            Self::FrameLayoutNs => "frame.layout_ns",
            Self::FramePostLayoutNs => "frame.post_layout_ns",
            Self::FrameSpatialNs => "frame.spatial_ns",
            Self::FrameCompileNs => "frame.compile_ns",
            Self::FrameRasterNs => "frame.raster_ns",
            Self::FramePresentNs => "frame.present_ns",
            Self::FramePresentIntervalNs => "frame.present_interval_ns",
            Self::FramePresentOverrunNs => "frame.present_overrun_ns",
            Self::FrameMissedDeadline => "frame.missed_deadline",
            Self::FrameInputEvents => "frame.input_events",
            Self::FrameReconcileDepth => "frame.reconcile_depth",
            Self::FrameInputWaitNs => "frame.input_wait_ns",
            Self::FrameInputLatencyNs => "frame.input_latency_ns",
            Self::FrameAllocations => "frame.allocations",
            Self::FrameAllocatedBytes => "frame.allocated_bytes",
            Self::FrameLayers => "frame.layers",
            Self::FrameCachedChunks => "frame.cached_chunks",
            Self::FrameSceneBuildNs => "frame.scene_build_ns",
            Self::FrameUploadCpuNs => "frame.upload_cpu_ns",
            Self::FrameEncodeSubmitCpuNs => "frame.encode_submit_cpu_ns",
            Self::FrameComposeCpuNs => "frame.compose_cpu_ns",
            Self::FrameTriangles => "frame.triangles",
            Self::FramePasses => "frame.passes",
            Self::FrameDrawCalls => "frame.draw_calls",
            Self::FrameSceneOps => "frame.scene_ops",
            Self::FrameUploadedBytes => "frame.uploaded_bytes",
            Self::FrameCompositions => "frame.compositions",
            Self::FrameMergedDraws => "frame.merged_draws",
            Self::FrameCulledDraws => "frame.culled_draws",
            Self::FrameReplayedVertices => "frame.replayed_vertices",
            Self::FrameTextureBlocked => "frame.texture_blocked",
            Self::FrameInstanceBlocked => "frame.instance_blocked",
            Self::FrameSubmitCpuNs => "frame.submit_cpu_ns",
            Self::FrameAcquireCpuNs => "frame.acquire_cpu_ns",
            Self::FramePreEncodeNs => "frame.pre_encode_ns",
            Self::FramePlanNs => "frame.plan_ns",
            Self::FrameViewNs => "frame.view_ns",
            Self::FramePresentCallNs => "frame.present_call_ns",
            Self::FrameGpuSceneNs => "frame.gpu_scene_ns",
            Self::FrameGpuLayerNs => "frame.gpu_layer_ns",
            Self::FrameGpuChainNs => "frame.gpu_chain_ns",
            Self::FrameGpuCompositeNs => "frame.gpu_composite_ns",
            Self::FrameGpuRestoreNs => "frame.gpu_restore_ns",
            Self::FrameGpuBackdropNs => "frame.gpu_backdrop_ns",
            Self::FrameGpuOverlayNs => "frame.gpu_overlay_ns",
            Self::FrameGpuBlitNs => "frame.gpu_blit_ns",
            Self::MarkerTextCache => "marker.text_cache",
            Self::MarkerTextShape => "marker.text_shape",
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
            Self::SystemPmuInstructionsPerFrame => "system.pmu_instructions_per_frame",
            Self::SystemPmuBranchesPerFrame => "system.pmu_branches_per_frame",
            Self::SystemPmuCyclesPerFrame => "system.pmu_cycles_per_frame",
            Self::SystemPmuCacheMissesPerFrame => "system.pmu_cache_misses_per_frame",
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
                // The hardware counters are read once, when the window closes, and divided by the
                // frames they covered: one value per run, like the process counters above, not a
                // per-frame point. Demanding a timeseries for them would ask a profile for samples
                // that the recorder never produces.
                | Self::SystemPmuInstructionsPerFrame
                | Self::SystemPmuBranchesPerFrame
                | Self::SystemPmuCyclesPerFrame
                | Self::SystemPmuCacheMissesPerFrame
        )
    }
}

impl Marker {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::TextCache => "text_cache",
            Self::TextShape => "text_shape",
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
    /// The measured window's frame cap.
    ///
    /// Not the count a run has: with `sample_seconds` set the window closes on the clock, and this
    /// is only the ceiling that keeps a cheap workload from sampling for longer than it took.
    pub(crate) sample_frames: u64,
    /// How long the measured window runs for, in seconds, when it closes on time rather than count.
    ///
    /// A count alone makes a cheap workload's window a blink — forty frames of a small tree finish
    /// in fifty milliseconds — so a run that has to be long enough to see, and long enough for a
    /// percentile to mean something, declares a duration and lets the count cap it.
    #[serde(default)]
    pub(crate) sample_seconds: Option<f64>,
    /// The rate the app is asked to present at, or `0` for uncapped.
    ///
    /// A cap makes every window cost its own duration in wall time — 600 frames at 60 Hz is ten
    /// seconds whatever the work is — and pins the frame to the deadline, so a frame that got
    /// cheaper shows up as the same interval. Work is measured uncapped, in short bursts, many
    /// times; a rate is declared only where the deadline is the subject (`pacing`).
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
    /// The load ladder this scenario can be climbed, when it has one.
    #[serde(default)]
    pub(crate) climb: Option<Climb>,
}

/// The load ladder a scenario is climbed by: which workload dimension rises, from where, and how
/// far.
///
/// A fixed sweep records the same few levels on every run and answers "what does level N cost"
/// for levels someone picked in advance. A climb answers the question the sweep cannot: at what
/// load does the build stop keeping the budget. It starts cheap, multiplies the knob until a step
/// breaks, and keeps the frontier — which is one number that survives a busy host, because it is a
/// ratio of the build's own capability rather than a duration read off the machine.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Climb {
    /// The workload parameter to raise, which the workload reads from its environment.
    pub(crate) parameter: String,
    /// The first level, which must be cheap enough to pass on the slowest host that runs it.
    pub(crate) start: u64,
    #[serde(default = "default_climb_factor")]
    pub(crate) factor: f64,
    /// The highest level worth trying; a climb never launches past it.
    pub(crate) ceiling: u64,
    /// The budget a step has to keep to count as a pass, read off the step's own samples.
    pub(crate) budget: ClimbBudget,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct ClimbBudget {
    pub(crate) metric: MetricId,
    pub(crate) statistic: Statistic,
    pub(crate) max: f64,
}

fn default_climb_factor() -> f64 {
    2.0
}

/// The smallest step a ladder may climb by.
///
/// A rung costs a build check and a measured window, and a level that rises by less than a few per
/// cent is inside the noise the run is trying to resolve.
const MIN_CLIMB_FACTOR: f64 = 1.05;

/// The most rungs a ladder may launch, which bounds what a declaration can cost to run.
const MAX_CLIMB_RUNGS: u32 = 64;

impl Climb {
    /// Rungs this ladder would take, counted the way [`crate::runner`] climbs it.
    ///
    /// Counting stops one past [`MAX_CLIMB_RUNGS`], which is enough to tell "at the limit" from "over
    /// it" without walking a ladder of millions.
    pub(crate) fn rungs(&self) -> u32 {
        let mut rungs = 1u32;
        let mut level = self.start;
        while rungs <= MAX_CLIMB_RUNGS {
            let next = (level as f64 * self.factor).round().max(1.0);
            let next = if next.is_finite() && next >= 1.0 {
                next.min(u64::MAX as f64) as u64
            } else {
                level
            }
            .max(level.saturating_add(1));
            if next > self.ceiling {
                break;
            }
            level = next;
            rungs += 1;
        }
        rungs
    }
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
    /// The measured window's frame cap. A window can also close on `sample_seconds`, so this is a
    /// ceiling rather than the count a run is expected to have.
    pub(crate) sample_frames: u64,
    /// How long the measured window ran for, when the scenario closed it on time instead of count.
    #[serde(default)]
    pub(crate) sample_seconds: Option<f64>,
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
            // The work counters: counted, not timed — the one frame family whose unit is not `ns`,
            // and the reason a report can compare two hosts at all.
            MetricId::FrameTriangles
            | MetricId::FramePasses
            | MetricId::FrameDrawCalls
            | MetricId::FrameSceneOps
            | MetricId::FrameCompositions
            | MetricId::FrameMergedDraws
            | MetricId::FrameCulledDraws
            | MetricId::FrameTextureBlocked
            | MetricId::FrameInstanceBlocked => {
                metric.unit == "count"
                    && metric.source == "frame"
                    && metric.capability == "engine_gpu"
                    && metric.direction == "lower"
            }
            // The traversal counters: the tree's own workload, counted on the CPU that walked it.
            MetricId::FrameReplayedVertices
            | MetricId::FrameDirtiedNodes
            | MetricId::FrameReactiveBindings
            | MetricId::FramePaintBindings
            | MetricId::FrameDamageNodes
            | MetricId::FrameLayoutVisits
            | MetricId::FrameLayoutNodes => {
                metric.unit == "count"
                    && metric.source == "frame"
                    && metric.capability == "host_cpu"
                    && metric.direction == "lower"
            }
            MetricId::FrameUploadedBytes => {
                metric.unit == "B"
                    && metric.source == "frame"
                    && metric.capability == "engine_gpu"
                    && metric.direction == "lower"
            }
            // The counts that are not durations of a stage: measured on the host that dispatched,
            // walked or reconciled the work.
            MetricId::FrameMissedDeadline
            | MetricId::FrameInputEvents
            | MetricId::FrameReconcileDepth
            | MetricId::FrameAllocations
            | MetricId::FrameLayers
            | MetricId::FrameCachedChunks => {
                metric.unit == "count"
                    && metric.source == "frame"
                    && metric.capability == "host_cpu"
                    && metric.direction == "lower"
            }
            MetricId::FrameAllocatedBytes => {
                metric.unit == "B"
                    && metric.source == "frame"
                    && metric.capability == "host_cpu"
                    && metric.direction == "lower"
            }
            MetricId::FrameGpuSceneNs
            | MetricId::FrameGpuLayerNs
            | MetricId::FrameGpuChainNs
            | MetricId::FrameGpuCompositeNs
            | MetricId::FrameGpuRestoreNs
            | MetricId::FrameGpuBackdropNs
            | MetricId::FrameGpuOverlayNs
            | MetricId::FrameGpuBlitNs => {
                metric.unit == "ns"
                    && metric.source == "frame"
                    && metric.capability == "engine_gpu"
                    && metric.direction == "lower"
            }
            // Counted on the host, so the source is `system` while the capability is the CPU the
            // numbers describe. A rate or an average would be a different metric with a different
            // name; these four are counts.
            MetricId::SystemPmuInstructionsPerFrame
            | MetricId::SystemPmuBranchesPerFrame
            | MetricId::SystemPmuCyclesPerFrame
            | MetricId::SystemPmuCacheMissesPerFrame => {
                metric.unit == "count"
                    && metric.source == "system"
                    && metric.capability == "host_cpu"
                    && metric.direction == "lower"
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
    if scenario.timeout_seconds == 0 {
        return Err(format!(
            "scenario {:?} must request a positive timeout_seconds",
            scenario.id
        ));
    }
    if let Some(seconds) = scenario.sample_seconds {
        // The window has to fit inside the timeout, or every run of the scenario is guaranteed to be
        // killed before it can report anything: the timeout covers the launch as well as the frames.
        if !seconds.is_finite() || seconds <= 0.0 {
            return Err(format!(
                "scenario {:?} sample_seconds {seconds} must be a positive duration",
                scenario.id
            ));
        }
        if seconds >= scenario.timeout_seconds as f64 {
            return Err(format!(
                "scenario {:?} samples for {seconds}s inside a {}s timeout; the window has to fit, launch included",
                scenario.id, scenario.timeout_seconds
            ));
        }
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
                | MetricId::MarkerTextShape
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
    validate_climb(scenario, demanded_metrics)?;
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

/// A climb raises one workload dimension past everything the sweep would try, so its declaration
/// has to be checked for the ways it can silently measure nothing.
fn validate_climb(
    scenario: &Scenario,
    demanded_metrics: &std::collections::HashSet<MetricId>,
) -> Result<(), String> {
    let Some(climb) = &scenario.climb else {
        return Ok(());
    };
    if !is_canonical_id(&climb.parameter) {
        return Err(format!(
            "scenario {:?} climb names parameter {:?}, which is not a workload dimension name",
            scenario.id, climb.parameter
        ));
    }
    // Both feed the same environment variable, so a swept parameter and a climbed one would fight
    // over it and the stored run would not say which load it recorded.
    if scenario.parameters.contains_key(&climb.parameter) {
        return Err(format!(
            "scenario {:?} climbs parameter {:?} and also sweeps it",
            scenario.id, climb.parameter
        ));
    }
    if climb.start == 0 || climb.ceiling < climb.start {
        return Err(format!(
            "scenario {:?} climb starts at {} with ceiling {}; it needs a positive start at or under the ceiling",
            scenario.id, climb.start, climb.ceiling
        ));
    }
    // A factor barely above one is the same endless ladder with a different spelling: `next_level`
    // guarantees the level rises, so 1.0001 from 100 to 20 000 is five million recorded runs, each a
    // build check and a measured window, and nothing in the loop would ever stop it early.
    if !(climb.factor.is_finite() && climb.factor >= MIN_CLIMB_FACTOR) {
        return Err(format!(
            "scenario {:?} climb factor {} must be at least {MIN_CLIMB_FACTOR}; below that the ladder is \\
             a long sequence of rungs that differ by less than the noise it measures",
            scenario.id, climb.factor
        ));
    }
    let rungs = climb.rungs();
    if rungs > MAX_CLIMB_RUNGS {
        return Err(format!(
            "scenario {:?} climb needs {rungs} rungs from {} to {} by {}; at most {MAX_CLIMB_RUNGS} are \
             worth recording",
            scenario.id, climb.start, climb.ceiling, climb.factor
        ));
    }
    if !(climb.budget.max.is_finite() && climb.budget.max > 0.0) {
        return Err(format!(
            "scenario {:?} climb budget {} must be positive, or no step can pass",
            scenario.id, climb.budget.max
        ));
    }
    if !demanded_metrics.contains(&climb.budget.metric) {
        return Err(format!(
            "scenario {:?} climb judges {} but does not demand it",
            scenario.id,
            climb.budget.metric.id()
        ));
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
            // Any registered `frame.*` metric. A report row names a metric id, and the id's family
            // is what says whether it belongs in the table — not its unit. A whitelist of the
            // duration ids here would make the counted half of a report undeclarable, which is
            // exactly the half that survives a loaded host.
            let registered = MetricId::parse(metric)
                .filter(|id| id.id().starts_with("frame."))
                .is_some_and(|id| registered_metrics.contains(&id));
            if !registered {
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

/// The unit, direction and capability one metric id is defined by.
///
/// One definition, two readers: the manifest's registry, which publishes it, and the report
/// projection, which used to infer a unit from the id's spelling and so labelled every counted
/// metric as nanoseconds and gave each of them a "share of the frame" that was a count divided
/// by a duration.
pub(crate) fn classify(id: MetricId) -> (&'static str, &'static str, &'static str) {
    match id {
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
        // The work counters: the frame's own workloads, counted rather than timed.
        //
        // These are what a before/after can rest on when the host is not a measurement
        // instrument. A pass count, a draw count, an op count and a triangle count do not
        // move with the scheduler, the compositor or a neighbouring process, and they are
        // what "the framework did less work" actually means.
        MetricId::FrameTriangles
        | MetricId::FramePasses
        | MetricId::FrameDrawCalls
        | MetricId::FrameSceneOps
        | MetricId::FrameCompositions
        | MetricId::FrameMergedDraws
        | MetricId::FrameCulledDraws => ("count", "lower", "engine_gpu"),
        // Vertices a chunk-cache replay copied back into the live buffers: CPU work, so it
        // is a count of host work rather than of submitted geometry.
        MetricId::FrameReplayedVertices => ("count", "lower", "host_cpu"),
        // The two lanes the batching does not have, in draws: submitted geometry that no lane took,
        // so they are counted beside the draws that were issued.
        MetricId::FrameTextureBlocked | MetricId::FrameInstanceBlocked => {
            ("count", "lower", "engine_gpu")
        }
        // The two halves of a frame that belong to the driver: `queue.submit`, and the wait for a
        // swapchain image. Host CPU time, and lower is better — but a host that reads them as a
        // regression of our work would be wrong, which is why they are named for the driver.
        // The three spans that answer where the backend's fixed per-frame cost is. Host CPU time,
        // all three, and `pre_encode_ns` is a ceiling rather than a sibling of the two above.
        MetricId::FrameSubmitCpuNs
        | MetricId::FrameAcquireCpuNs
        | MetricId::FramePreEncodeNs
        | MetricId::FramePlanNs
        | MetricId::FrameViewNs
        | MetricId::FramePresentCallNs => ("ns", "lower", "host_cpu"),
        // The traversal counters: how much of the tree a pass walked, in the unit the
        // proportionality question is asked in. Counts, not times, so a busy host does not move
        // them — which is the only way an O(tree) pass can be told from a proportional one on a
        // machine somebody is also using.
        MetricId::FrameDirtiedNodes
        | MetricId::FrameReactiveBindings
        | MetricId::FramePaintBindings
        | MetricId::FrameDamageNodes
        | MetricId::FrameLayoutVisits
        | MetricId::FrameLayoutNodes => ("count", "lower", "host_cpu"),
        MetricId::FrameUploadedBytes => ("B", "lower", "engine_gpu"),
        // Whether a present landed past the run's budget: a 0/1 count, so a mean over a window is a
        // fraction of frames rather than one frame's bad afternoon. The overrun it is derived from is
        // an ordinary frame duration, so it belongs to the default arm below.
        MetricId::FrameMissedDeadline => ("count", "lower", "host_cpu"),
        // What a duration cannot express: input delivery is per event, the reconciler's limit is a
        // depth, and a frame's allocation rate is a count the resident-byte sampler cannot see.
        MetricId::FrameInputEvents
        | MetricId::FrameReconcileDepth
        | MetricId::FrameAllocations
        | MetricId::FrameLayers
        | MetricId::FrameCachedChunks => ("count", "lower", "host_cpu"),
        MetricId::FrameAllocatedBytes => ("B", "lower", "host_cpu"),
        // The GPU stages, attributed per pass. A stage's time is the device's, not the
        // host's, so the capability names the GPU rather than the CPU that read it back.
        MetricId::FrameGpuSceneNs
        | MetricId::FrameGpuLayerNs
        | MetricId::FrameGpuChainNs
        | MetricId::FrameGpuCompositeNs
        | MetricId::FrameGpuRestoreNs
        | MetricId::FrameGpuBackdropNs
        | MetricId::FrameGpuOverlayNs
        | MetricId::FrameGpuBlitNs => ("ns", "lower", "engine_gpu"),
        // The hardware counters: counted per frame, from the host's own PMU. `lower` because a
        // workload that retires fewer instructions to draw the same frame is the improvement
        // this whole family exists to detect.
        MetricId::SystemPmuInstructionsPerFrame
        | MetricId::SystemPmuBranchesPerFrame
        | MetricId::SystemPmuCyclesPerFrame
        | MetricId::SystemPmuCacheMissesPerFrame => ("count", "lower", "host_cpu"),
        _ => ("ns", "lower", "host_cpu"),
    }
}

fn metric_definitions() -> Vec<MetricDefinition> {
    let metrics = all_metric_ids()
        .into_iter()
        .map(|id| {
            let source = id.id().split('.').next().unwrap();
            let (unit, direction, capability) = classify(id);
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
    // Two workloads naming the same marker is not a conflict: `Marker` is a closed enum, so the
    // registration is the same value twice, not a redefinition. Merging appends, which used to make
    // a shared marker (RasterBatch, GpuUpload) load-fatal as soon as two workloads demanded it.
    {
        let mut seen = std::collections::HashSet::new();
        manifest.markers.retain(|marker| seen.insert(*marker));
    }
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
        FrameMotionNs,
        FrameDrainNs,
        FrameInputNs,
        FrameOverlayNs,
        FrameUnattributedNs,
        FrameDirtiedNodes,
        FrameReactiveBindings,
        FramePaintBindings,
        FrameDamageNodes,
        FrameLayoutVisits,
        FrameLayoutNodes,
        FrameLayoutNs,
        FramePostLayoutNs,
        FrameSpatialNs,
        FrameCompileNs,
        FrameRasterNs,
        FramePresentNs,
        FramePresentIntervalNs,
        FramePresentOverrunNs,
        FrameMissedDeadline,
        FrameInputEvents,
        FrameReconcileDepth,
        FrameInputWaitNs,
        FrameInputLatencyNs,
        FrameAllocations,
        FrameAllocatedBytes,
        FrameLayers,
        FrameCachedChunks,
        FrameSceneBuildNs,
        FrameUploadCpuNs,
        FrameEncodeSubmitCpuNs,
        FrameComposeCpuNs,
        FrameTriangles,
        FramePasses,
        FrameDrawCalls,
        FrameSceneOps,
        FrameUploadedBytes,
        FrameCompositions,
        FrameMergedDraws,
        FrameTextureBlocked,
        FrameInstanceBlocked,
        FrameSubmitCpuNs,
        FrameAcquireCpuNs,
        FramePreEncodeNs,
        FramePlanNs,
        FrameViewNs,
        FramePresentCallNs,
        FrameCulledDraws,
        FrameReplayedVertices,
        FrameGpuSceneNs,
        FrameGpuLayerNs,
        FrameGpuChainNs,
        FrameGpuCompositeNs,
        FrameGpuRestoreNs,
        FrameGpuBackdropNs,
        FrameGpuOverlayNs,
        FrameGpuBlitNs,
        MarkerTextCache,
        MarkerTextShape,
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
        SystemPmuInstructionsPerFrame,
        SystemPmuBranchesPerFrame,
        SystemPmuCyclesPerFrame,
        SystemPmuCacheMissesPerFrame,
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
            "/../../../bench/benchmark.ron"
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
            "/../../../bench/benchmark.ron"
        )))
        .unwrap();
        // Counted from the directory rather than written as a literal: every workload's `defs.ron` is
        // imported by the glob, so a literal would turn each new workload into a test edit, while
        // asserting nothing would let the glob quietly skip one. The aggregate manifest is the one
        // file that is not a workload.
        let defs = std::fs::read_dir(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../bench"
        )))
        .unwrap()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().join("defs.ron").is_file())
        .count();
        assert_eq!(source_files.len(), defs + 1, "every workload's defs.ron is imported");
        for expected in [
            "glass/defs.ron",
            "scroll_demo/defs.ron",
            "startup/defs.ron",
            "proportion/defs.ron",
            "scale_ladder/defs.ron",
            "pacing/defs.ron",
            "edit_latency/defs.ron",
            "cold_arm/defs.ron",
            "overload/defs.ron",
            "material_density/defs.ron",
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

    /// A metric's direction is pinned by what it measures rather than left to whoever registers it:
    /// a frame duration is the author's call, while a work counter can only be `lower` and a
    /// utilization reading is `informational`, because a busy GPU is not a better one.
    #[test]
    fn metric_directions_are_pinned_to_what_each_metric_measures() {
        let mut manifest = repository_manifest();
        for metric in manifest
            .metrics
            .iter_mut()
            .filter(|metric| metric.source == "frame" && metric.unit == "ns" && metric.capability == "host_cpu")
        {
            metric.direction = "higher".into();
        }
        assert!(
            validate_manifest(&manifest).is_ok(),
            "a duration may be read as higher-is-better"
        );

        let mut manifest = repository_manifest();
        let counter = manifest
            .metrics
            .iter_mut()
            .find(|metric| metric.id == MetricId::FrameTriangles)
            .expect("the catalog registers the triangle counter");
        counter.direction = "higher".into();
        assert!(validate_manifest(&manifest)
            .unwrap_err()
            .contains("frame.triangles"));

        let mut manifest = repository_manifest();
        let utilization = manifest
            .metrics
            .iter_mut()
            .find(|metric| metric.id == MetricId::SystemGpuUtilizationPct)
            .expect("the catalog registers GPU utilization");
        utilization.direction = "lower".into();
        assert!(validate_manifest(&manifest)
            .unwrap_err()
            .contains("gpu_utilization"));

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

    /// The scenario a run is read by is the scenario's own primary reading, so a metric it never
    /// demands describes a run that cannot answer it — and the run would be judged on a number no
    /// one asked the workload for.
    #[test]
    fn primary_metric_must_be_demanded_and_use_supported_statistic() {
        assert!(
            ron::from_str::<PrimaryMetric>("(metric: \"frame.total_ns\", statistic: P100)")
                .is_err()
        );

        let mut manifest = repository_manifest();
        let scenario = &manifest.scenarios[0];
        let demanded_markers: Vec<MetricId> = scenario
            .demanded_markers
            .iter()
            .map(|marker| MetricId::parse(&format!("marker.{}", marker.id())).expect("a marker id"))
            .collect();
        let undemanded = all_metric_ids()
            .into_iter()
            .find(|metric| {
                !scenario.demanded_metrics.contains(metric) && !demanded_markers.contains(metric)
            })
            .expect("a scenario demands some metric, so another is undemanded");
        manifest.scenarios[0].primary_metric.metric = undemanded;
        assert!(validate_manifest(&manifest)
            .unwrap_err()
            .contains("primary metric"));
    }

    /// A ladder's cost is its rung count, and the count is a property of the declaration. A factor
    /// barely above one is the same ladder as an endless run: `next_level` always rises, so nothing
    /// downstream would ever stop it early.
    #[test]
    fn a_climb_must_step_by_enough_and_fit_in_a_bounded_number_of_rungs() {
        let mut manifest = repository_manifest();
        let climbing = manifest
            .scenarios
            .iter_mut()
            .find(|scenario| scenario.climb.is_some())
            .expect("the catalog declares at least one ladder");
        let climb = climbing.climb.as_mut().expect("checked above");
        let start = climb.start;
        climb.factor = 1.0001;
        assert!(validate_manifest(&manifest)
            .unwrap_err()
            .contains("at least"));

        let mut manifest = repository_manifest();
        let climbing = manifest
            .scenarios
            .iter_mut()
            .find(|scenario| scenario.climb.is_some())
            .expect("the catalog declares at least one ladder");
        let climb = climbing.climb.as_mut().expect("checked above");
        climb.start = 1;
        climb.factor = 1.05;
        climb.ceiling = 1_000_000;
        assert!(validate_manifest(&manifest)
            .unwrap_err()
            .contains("rungs"));

        // And the counting itself: doubling from a start to a ceiling twice that size is two rungs.
        let ladder = Climb {
            parameter: "proportion_rows".into(),
            start,
            factor: 2.0,
            ceiling: start * 2,
            budget: ClimbBudget {
                metric: MetricId::FrameTotalNs,
                statistic: Statistic::P95,
                max: 16_666_667.0,
            },
        };
        assert_eq!(ladder.rungs(), 2);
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
