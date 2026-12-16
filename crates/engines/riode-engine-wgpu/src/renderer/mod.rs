pub(crate) mod buffers;
pub(crate) mod graph;
pub(crate) mod layers;
pub(crate) mod material_runner;
pub(crate) mod readback;
pub(crate) mod scene_pass;

pub(crate) mod encode_census;
pub(crate) mod gpu_time;
mod frame_coverage;
mod glyph_stats;
mod init;
mod presenting;
mod scene;
mod scene_build;
mod verify;
mod scroll;
mod upload;

mod imports {
    pub(super) use crate::cache::{
        chunk_key, chunk_translation, CachedChunk, ChunkBases, ChunkCache, ChunkVerts,
    };
    pub(super) use crate::command::{Batch, ChunkResources, LayerKey};
    pub(super) use crate::context::WgpuContext;
    pub(super) use crate::options::RenderOptions;
    pub(super) use crate::glyph::atlas::GlyphAtlas;
    pub(super) use crate::glyph::raster::GlyphRasterizer;
    pub(super) use crate::image::ImageCache;
    pub(super) use crate::material_pipeline::MaterialPipelineCache;
    pub(super) use crate::pipeline::{
        create_pipelines, BlitSpec, GlyphVertex, ImageVertex, Pipelines, RectVertex,
    };
    pub(super) use crate::counts;
    pub(super) use crate::renderer::buffers::StagingBuffers;
    pub(super) use crate::texel::{self, Rounding};
    pub(super) use crate::renderer::encode_census;
    pub(super) use crate::renderer::frame_coverage::FrameCoverage;
    pub(super) use crate::renderer::gpu_time::GpuPhase;
    pub(super) use crate::renderer::layers::LayerPool;
    pub(super) use crate::renderer::scene_build::SelectionIndex;
    pub(super) use crate::renderer::scene_pass::ScenePassExecutor;
    pub(super) use crate::report::{
        chain_levels_bytes, texture_bytes, GpuAllocation, GpuMemoryReport,
    };
    pub(super) use crate::compose::Fusion;
    pub(super) use crate::{PlanCensus, SourceCoverage};
    pub(super) use riode_core::foundation::{Color, Geo, Outsets, Point, ResolvedRect};
    pub(super) use riode_core::render::DamageRegion;
    pub(super) use riode_core::render::BackendError;
    pub(super) use riode_core::scene::scene::Scene;
    pub(super) use riode_core::scene::chunk_index::TileChunkIndex;
    pub(super) use riode_core::scene::tiles::TileMask;
    pub(super) use riode_core::scene::SceneCommand;
}

use self::imports::*;
pub use presenting::Presenting;
pub use readback::ReadbackBuffer;
pub use encode_census::EncodeCensus;
pub use encode_census::set_enabled as set_encode_census_enabled;
pub use verify::FrameVerify;

pub struct WgpuRenderer {
    pub(crate) gpu: WgpuContext,
    pub(crate) pipes: Pipelines,
    pub(crate) batch: Batch,
    pub(crate) atlas: GlyphAtlas,
    pub(crate) raster: GlyphRasterizer,
    pub(crate) buffers: StagingBuffers,
    rect_upload_shadow: Vec<u8>,
    glyph_upload_shadow: Vec<u8>,
    image_upload_shadow: Vec<u8>,
    path_upload_shadow: Vec<u8>,
    ortho_upload_shadow: Vec<u8>,
    blit_bg: wgpu::BindGroup,
    pub(crate) images: ImageCache,
    pub(crate) scale: f32,
    /// The surface's device scale factor, **before** the supersample dial is folded in.
    ///
    /// `scale` answers "how many texels is a point"; this answers "how many pixels does the user
    /// have", which is the only number a `px` in a paint property can resolve against — a hairline
    /// must not get thinner because render scale went up.
    pub(crate) density: f32,
    pub(crate) chunks: ChunkCache,
    /// The tile-to-chunk index the damage selection queries, retained across frames and rebuilt
    /// only when the chunk set it describes changes (see `scene_build/selection.rs`).
    selection: SelectionIndex,
    pub(crate) clear_next: bool,
    pub(crate) readback: ReadbackBuffer,
    pub(crate) layers: LayerPool,
    /// Whether the frame's execution plan is recorded. Off unless asked: recording allocates per
    /// layer and per group, and nothing on the shipped path reads it yet.
    pub(crate) plan_recording: bool,
    /// The last recorded frame's census, when recording was on.
    pub(crate) last_census: Option<PlanCensus>,
    /// What the last frame's passes needed versus what it wrote (see `frame_coverage.rs`).
    pub(crate) last_coverage: SourceCoverage,
    /// What the last frame's encoding did, when collection was on (see `encode_census.rs`).
    pub(crate) last_encode: Option<EncodeCensus>,
    /// Time the frame waited in `get_current_texture`, when the renderer was asked to measure.
    ///
    /// The one stage of a frame that is *driver* time rather than work: a swapchain with no spare
    /// image, or a compositor throttling, shows up here and nowhere else — which is why a frame that
    /// looks expensive and computes nothing is the case this answers.
    pub(crate) acquire_cpu_ns: Option<u64>,
    /// Time the frame spent between entering the engine's render entry point and handing the first
    /// command to an encoder: `timing.begin`, `begin_frame`, the chunk raster, the coverage audit, the
    /// batch plan, the damage tint, the material ring reservation and the upload flush.
    ///
    /// The containing span of the frame's *pre-recording* work, and the reason it exists is that
    /// `frame.raster_ns` had 0.37 ms of a 35-draw frame with no name inside it. `scene_build_ns` and
    /// `upload_cpu_ns` are both parts of this, so this number is never added to them: the residual a
    /// report wants is `pre_encode_ns - scene_build_ns - upload_cpu_ns`, and the plan is inside it
    /// too (timed separately, but only when the trace is on).
    pub(crate) pre_encode_cpu_ns: Option<u64>,
    /// The batch decision alone, measured every frame (see `RendererCounters::plan_cpu_ns`).
    pub(crate) plan_cpu_ns: Option<u64>,
    /// Time the frame spent creating the view over the acquired swapchain image.
    ///
    /// One `create_view` per frame, which should be nothing and is measured because "should be
    /// nothing" is the assumption that has been wrong in this renderer before.
    pub(crate) view_cpu_ns: Option<u64>,
    /// Time the frame spent inside `queue.present` — the call that hands the acquired image back.
    ///
    /// Not `frame.present_ns`, which is the host's own span around presentation: this is the driver
    /// call's own duration, inside the renderer, and it is the one candidate for the floor that is
    /// neither our work nor the GPU's.
    pub(crate) present_call_cpu_ns: Option<u64>,
    /// Time the frame spent inside `queue.submit`, split off the combined encode-and-submit number.
    ///
    /// `encode_submit_cpu_ns` stays the sum, so a report that never asked for the split reads as it
    /// always did; this one is the half that is driver submission rather than command recording.
    pub(crate) submit_cpu_ns: Option<u64>,
    /// The reference arm: every pass materialises in a group of its own, no layer is retained,
    /// no chunk is replayed and every frame repaints. Booted from the context's arm
    /// (`RIODE_REFERENCE`) and owned per renderer, so two renderers in one process cannot change
    /// each other's mind — see [`Self::set_reference_mode`].
    pub(crate) reference: bool,
    /// Tint every repainted region after the frame (`RIODE_SHOW_DAMAGE`).
    pub(crate) damage_overlay: bool,
    /// The tint rects this frame appended to the rect batch, as a vertex range.
    pub(crate) damage_tint: Option<(u32, u32)>,
    pub(crate) materials: MaterialPipelineCache,
    /// The previous frame's absolute glyph totals, so a frame reports deltas: the caches are
    /// monotonic counters, and "11520 bitmap hits" is not an answer to what one frame did.
    /// Occupancy fields are copied through, not differenced — a byte count is a state, not a rate.
    pub(crate) last_glyph: crate::glyph::GlyphStats,
    scroll_scratch: wgpu::Texture,
    /// GPU byte booking for the texture whose handle this struct owns. Driver
    /// objects still belong to wgpu; the booking only keeps the process total
    /// (see `report.rs`) honest for memory measurement. The persistent target
    /// is booked by `WgpuContext`, which owns that texture.
    gpu_bytes: RendererGpuBytes,
}

#[derive(Default)]
struct RendererGpuBytes {
    scroll_scratch: Option<GpuAllocation>,
}

impl WgpuRenderer {
    /// The context behind this renderer — device, queue, target size. `probe` only.
    ///
    /// Gated for the reason the context's own raw accessors are: a renderer that hands out its
    /// device is one call away from every cache the engine books. A probe asks for it explicitly by
    /// enabling the feature; code that only renders cannot name it.
    #[cfg(feature = "probe")]
    #[must_use]
    pub fn gpu(&self) -> &WgpuContext {
        &self.gpu
    }

    /// The dials this renderer booted with.
    ///
    /// Ungated, unlike [`Self::gpu`]: a caller asking what the renderer decided is asking for an
    /// answer, not for the device.
    #[must_use]
    pub fn options(&self) -> &RenderOptions {
        self.gpu.options()
    }

    /// Writes the accumulated pipeline cache back to disk when a compile burst has settled.
    ///
    /// Exposed on the renderer rather than reached through [`Self::gpu`] because the caller is the
    /// per-frame present path, which runs before every early return a frame can take — including
    /// the one an idle page takes, which is exactly the frame after a burst.
    pub fn flush_pipeline_cache(&self) {
        self.gpu.pipeline_cache.flush();
    }

    /// Writes the pipeline cache back however recent the last compile was: the shutdown path.
    ///
    /// Separate from [`Self::flush_pipeline_cache`] because the debounce that keeps a burst from
    /// being written six times is the same gate that would drop the last burst of a short-lived
    /// process, and that burst is the one that cost the user a click.
    pub fn flush_pipeline_cache_on_exit(&self) {
        self.gpu.pipeline_cache.flush_on_exit();
    }

    /// Current device scale factor used by the renderer.
    #[must_use]
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Whether the renderer is on the reference arm.
    #[must_use]
    pub fn reference_mode(&self) -> bool {
        self.reference
    }

    /// Turns the reference arm on or off for this renderer alone.
    ///
    /// The arm is the conservative one every equivalence probe compares against: every pass
    /// materialises in a group of its own (`fusion`), no layer is retained, no chunk is replayed
    /// from the compile cache, and every frame is a full repaint. Each of those reads this field,
    /// not a process-wide switch, so a probe can render both arms side by side.
    ///
    /// The composed-pipeline cache is keyed by the partition too, so flipping the arm cannot serve
    /// one arm's module to the other.
    pub fn set_reference_mode(&mut self, on: bool) {
        self.reference = on;
    }

    /// The fusion partition this renderer's arm asks for.
    pub(crate) fn fusion(&self) -> Fusion {
        Fusion::of(self.reference)
    }

    /// Turns the damage overlay on or off.
    ///
    /// On, every region the frame repaints is tinted after the frame is drawn, so a partial
    /// frame says what it repainted instead of leaving it to be inferred from the counters.
    /// The environment variable `RIODE_SHOW_DAMAGE` sets it at construction; this is the same
    /// switch, for a probe that needs both arms in one process.
    pub fn set_damage_overlay(&mut self, on: bool) {
        self.damage_overlay = on;
    }

    /// Whether the damage overlay is on.
    #[must_use]
    pub fn damage_overlay(&self) -> bool {
        self.damage_overlay
    }

    /// Turns plan recording on or off.
    ///
    /// Off by default, and the whole cost when off is one empty `FramePlan` per frame. A probe
    /// turns it on for a frame and reads [`Self::last_census`]; the frame trace turns it on too.
    pub fn set_plan_recording(&mut self, on: bool) {
        self.plan_recording = on;
    }

    /// What the last frame's passes read outside the region it wrote.
    ///
    /// `intermediate_px > 0` is a defect: a pass sampled an intermediate texture outside the part of
    /// it this frame painted, so it read transparent where it wanted content. `frame_px > 0` is
    /// normal on a partial frame -- it records passes that read the frame target where this frame
    /// wrote nothing, which is only legal because the damage plan said that region was unchanged.
    #[must_use]
    pub fn last_coverage(&self) -> SourceCoverage {
        self.last_coverage
    }

    /// What the last frame's encoding did, or `None` when collection is off.
    ///
    /// Diagnostic, and the only way to tell a frame that is slow because it began two hundred render
    /// passes from one that is slow because two passes are enormous.
    #[must_use]
    pub fn last_encode_census(&self) -> Option<EncodeCensus> {
        self.last_encode
    }

    /// The census of the last recorded frame, or `None` when recording is off.
    #[must_use]
    pub fn last_census(&self) -> Option<PlanCensus> {
        self.last_census
    }

    /// GPU bytes this renderer holds right now: every texture, buffer, and
    /// pipeline it created, persistent target and scroll scratch included.
    #[must_use]
    pub fn gpu_memory_report(&self) -> GpuMemoryReport {
        let mut report = GpuMemoryReport {
            pipeline_objects: crate::pipeline::RENDER_PIPELINE_COUNT,
            ..GpuMemoryReport::default()
        };
        // The persistent target is the context's allocation; report its size
        // without booking it again.
        report.allocated_bytes = report
            .allocated_bytes
            .saturating_add(self.gpu.persistent_bytes());
        report.texture_objects += 1;
        if let Some(scratch) = self.gpu_bytes.scroll_scratch.as_ref() {
            report.allocated_bytes = report.allocated_bytes.saturating_add(scratch.bytes());
            report.texture_objects += 1;
        }
        report.add(self.atlas.gpu_memory_report());
        report.add(self.images.gpu_memory_report());
        report.add(self.buffers.gpu_memory_report());
        report.add(self.layers.gpu_memory_report());
        report.add(self.readback.gpu_memory_report());
        report
    }
}
